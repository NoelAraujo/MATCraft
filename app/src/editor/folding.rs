// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{char_to_byte, Lang};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::OnceLock;

/// Maps a block's opening line to its last line, both zero-based.
pub fn blocks(text: &str, lang: Lang, matlab: bool) -> BTreeMap<usize, usize> {
    if lang == Lang::Other && !matlab {
        return BTreeMap::new();
    }
    let literals = literals(lang, matlab);
    let code = literals.replace_all(text, |caps: &regex::Captures<'_>| {
        let literal = &caps[0];
        // Keep indentation and line boundaries, and mark strings as expressions.
        let mut masked = literal.replace(|ch| ch != '\n', " ");
        if !literal.starts_with(['#', '%']) {
            masked.replace_range(..1, "_");
        }
        masked
    });

    let mut ranges = BTreeMap::new();
    let mut stack = Vec::new();
    let mut depth = 0usize;
    let mut pending = None;
    let mut last_code = 0;
    for (line, raw) in code.split('\n').enumerate() {
        let code = raw.trim();
        if code.is_empty() {
            continue;
        }
        let first = code.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
        match lang {
            Lang::Python if !matlab => {
                if depth == 0 {
                    let indent = raw.bytes().take_while(|b| matches!(b, b' ' | b'\t'))
                        .fold(0, |width, b| if b == b'\t' { (width / 8 + 1) * 8 } else { width + 1 });
                    while stack.last().is_some_and(|&(_, width)| width >= indent) {
                        let (start, _) = stack.pop().unwrap();
                        ranges.insert(start, last_code);
                    }
                    if let Some((start, width)) = pending.take().filter(|&(_, width)| width < indent) {
                        stack.push((start, width));
                    }
                    if matches!(first, "def" | "async" | "class" | "for" | "while" | "if" | "elif"
                        | "else" | "try" | "except" | "finally" | "with" | "match" | "case") {
                        pending = Some((line, indent));
                    }
                }
                for ch in code.chars() {
                    update_depth(&mut depth, ch);
                }
                if depth == 0 && !code.ends_with(':') {
                    pending = None;
                }
            }
            Lang::R if !matlab => {
                for ch in code.chars() {
                    if ch == '{' {
                        stack.push((line, 0));
                    } else if ch == '}' {
                        close(&mut ranges, &mut stack, line);
                    }
                }
            }
            _ => {
                static TOKENS: OnceLock<regex::Regex> = OnceLock::new();
                let tokens = TOKENS.get_or_init(|| {
                    regex::Regex::new(r"[\p{L}\p{N}_!]+|[^\s]").unwrap()
                });
                let mut previous = "";
                let mut statement_start = true;
                for token in tokens.find_iter(code).map(|token| token.as_str()) {
                    if depth == 0 {
                        let starts_block = statement_start
                            || (!matlab && (previous == "=" || code.starts_with('@')));
                        let opens = starts_block
                            && (matches!(token, "function" | "for" | "while" | "if" | "try")
                                || if matlab {
                                    matches!(token, "parfor" | "spmd" | "switch" | "classdef" | "methods"
                                        | "properties" | "events" | "enumeration" | "arguments" | "unwind_protect")
                                } else {
                                    matches!(token, "begin" | "let" | "struct" | "mutable" | "module"
                                        | "baremodule" | "macro" | "quote")
                                });
                        if opens || (!matlab && token == "do" && !matches!(previous, ":" | ".")) {
                            stack.push((line, 0));
                        } else if (token == "end" && !matches!(previous, ":" | "."))
                            || (matlab && statement_start && super::OCTAVE_BLOCK_ENDS.contains(&token))
                        {
                            close(&mut ranges, &mut stack, line);
                        }
                    }
                    if token.len() == 1 {
                        update_depth(&mut depth, token.as_bytes()[0] as char);
                    }
                    statement_start = token == ";";
                    previous = token;
                }
            }
        }
        last_code = line;
    }
    if lang == Lang::Python && !matlab {
        for (start, _) in stack {
            ranges.insert(start, last_code);
        }
    }
    ranges
}

pub(super) fn literals(lang: Lang, matlab: bool) -> &'static regex::Regex {
    static CODE: OnceLock<regex::Regex> = OnceLock::new();
    static MATLAB: OnceLock<regex::Regex> = OnceLock::new();
    static JULIA: OnceLock<regex::Regex> = OnceLock::new();
    if matlab {
        MATLAB.get_or_init(|| regex::Regex::new(r#"(?s)%\{.*?%\}|#\{.*?#\}|[%#][^\n]*|'(?:''|[^'\n])*'|"(?:""|[^"\n])*""#).unwrap())
    } else if lang == Lang::Julia {
        JULIA.get_or_init(|| regex::Regex::new(r##"(?s)#=.*?=#|#[^\n]*|"""(?:\\.|.)*?(?:"""|\z)|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])'"##).unwrap())
    } else {
        CODE.get_or_init(|| regex::Regex::new(r##"(?s)#[^\n]*|"""(?:\\.|.)*?(?:"""|\z)|'''(?:\\.|.)*?(?:'''|\z)|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|`(?:\\.|[^`\\\n])*`"##).unwrap())
    }
}

fn update_depth(depth: &mut usize, ch: char) {
    match ch {
        '(' | '[' | '{' => *depth += 1,
        ')' | ']' | '}' => *depth = depth.saturating_sub(1),
        _ => {}
    }
}

fn close(ranges: &mut BTreeMap<usize, usize>, stack: &mut Vec<(usize, usize)>, end: usize) {
    if let Some((start, _)) = stack.pop().filter(|&(start, _)| start < end) {
        ranges.entry(start).and_modify(|line| *line = (*line).max(end)).or_insert(end);
    }
}

/// The editor keeps native cursor and undo state in source coordinates.
#[derive(Clone, Default)]
pub struct Folds {
    pub collapsed: BTreeSet<usize>,
    pub source: String,
}

pub struct Projection {
    pub text: String,
    pub lines: Vec<usize>,
    // Source ranges replaced by one ellipsis, alongside its display position.
    hidden: Vec<(Range<usize>, usize)>,
}

impl Projection {
    pub fn new(source: &str, ranges: &BTreeMap<usize, usize>, folded: &BTreeSet<usize>) -> Self {
        let mut view = Self { text: String::new(), lines: Vec::new(), hidden: Vec::new() };
        let mut source_pos = 0;
        let mut view_pos = 0;
        let mut hide_through = None;
        for (line, content) in source.split_inclusive('\n').enumerate() {
            let len = content.chars().count();
            if hide_through.is_some_and(|end| line <= end) {
                // Preserve the last newline as the separator from the next visible line.
                let hidden = &mut view.hidden.last_mut().unwrap().0;
                hidden.end = source_pos + len;
                if hide_through == Some(line) && content.ends_with('\n') {
                    hidden.end -= 1;
                    view.text.push('\n');
                    view_pos += 1;
                }
            } else {
                view.lines.push(line);
                hide_through = ranges.get(&line).copied().filter(|_| folded.contains(&line));
                if hide_through.is_some() {
                    let header = content.trim_end_matches('\n');
                    view.text.push_str(header);
                    view.text.push('…');
                    let end = source_pos + header.chars().count();
                    view_pos += header.chars().count();
                    view.hidden.push((end..end, view_pos));
                    view_pos += 1;
                } else {
                    view.text.push_str(content);
                    view_pos += len;
                }
            }
            source_pos += len;
        }
        if source.is_empty() || source.ends_with('\n') {
            view.lines.push(view.lines.last().map_or(0, |line| hide_through.unwrap_or(*line) + 1));
        }
        view
    }

    pub fn markers(&self) -> impl Iterator<Item = usize> + '_ {
        self.hidden.iter().map(|(_, marker)| *marker)
    }

    pub fn to_source(&self, pos: usize) -> usize {
        let mut offset = 0;
        for (hidden, marker) in &self.hidden {
            if pos <= *marker {
                break;
            }
            offset += hidden.len() - 1;
        }
        pos + offset
    }

    pub fn to_view(&self, pos: usize) -> usize {
        let mut offset = 0;
        for (hidden, marker) in &self.hidden {
            if pos <= hidden.start {
                break;
            }
            if pos < hidden.end {
                return *marker;
            }
            offset += hidden.len() - 1;
        }
        pos - offset
    }
}

pub fn selection(text: &str, a: usize, b: usize) -> &str {
    &text[char_to_byte(text, a.min(b))..char_to_byte(text, a.max(b))]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_nested_blocks_in_supported_languages() {
        let python = "def f(\n    x,\n):\n    for i in x:\n        print(i)\n    return x\n\nf([])\n";
        assert_eq!(blocks(python, Lang::Python, false), BTreeMap::from([(0, 5), (3, 4)]));

        let julia = "function f(x)\n    for i in x\n        println(x[end], :end)\n    end\n    x = if true; 1; else; 0; end\nend\n";
        assert_eq!(blocks(julia, Lang::Julia, false), BTreeMap::from([(0, 5), (1, 3)]));

        let r = "f <- function(x) {\n  for (i in x) {\n    print('}')\n  }\n}\n";
        assert_eq!(blocks(r, Lang::R, false), BTreeMap::from([(0, 4), (1, 3)]));

        let matlab = "function y = f(x)\n    for i = x % end\n        y = x(end);\n    end\nend\n";
        assert_eq!(blocks(matlab, Lang::Other, true), BTreeMap::from([(0, 4), (1, 3)]));
        assert!(blocks(matlab, Lang::Other, false).is_empty());
    }

    #[test]
    fn folded_selection_maps_to_complete_source_including_hidden_text() {
        let source = "def soma():\n    for í in x:\n        print(í)\n    return 1\n\nprint('ação')\n";
        let ranges = blocks(source, Lang::Python, false);
        let view = Projection::new(source, &ranges, &BTreeSet::from([0, 1]));
        assert_eq!(view.text, "def soma():…\n\nprint('ação')\n");
        assert_eq!(view.lines, [0, 4, 5, 6]);
        let start = view.to_source(11);
        let end = view.to_source(12);
        assert_eq!(selection(source, start, end), "\n    for í in x:\n        print(í)\n    return 1");
        for pos in 0..=view.text.chars().count() {
            assert_eq!(view.to_view(view.to_source(pos)), pos);
        }
        let inner = Projection::new(source, &ranges, &BTreeSet::from([1]));
        assert_eq!(inner.lines, [0, 1, 3, 4, 5, 6]);
    }

    #[test]
    fn folds_final_block_with_or_without_trailing_newline() {
        for suffix in ["", "\n"] {
            let source = format!("for i = 1:2\n    disp(i)\nend{suffix}");
            let view = Projection::new(&source, &blocks(&source, Lang::Other, true), &BTreeSet::from([0]));
            assert_eq!(view.text, format!("for i = 1:2…{suffix}"));
            assert_eq!(view.to_source(view.text.chars().count()), source.chars().count());
        }
    }
}
