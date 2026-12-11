// SPDX-License-Identifier: AGPL-3.0-or-later
//! Editor: realce de sintaxe e operações de texto (seções, comentários, seleção).

pub mod folding;

use crate::lang::Lang;
use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId};

pub const BASE_FONT_SIZE: f32 = 13.0;

/// Espessura do sublinhado que marca um cabeçalho de seção (`%%`) no realce.
const HAIRLINE: f32 = 1.0;

pub const KW: Color32 = Color32::from_rgb(0x0e, 0x00, 0xff);
pub const STR: Color32 = Color32::from_rgb(0xa7, 0x09, 0xf5);
pub const COMMENT: Color32 = Color32::from_rgb(0x00, 0x80, 0x13);
pub const NUM: Color32 = Color32::from_rgb(0x21, 0x21, 0x21);

pub fn highlight(text: &str, lang: Lang, size: f32) -> LayoutJob {
    let font = FontId::monospace(size);
    let mut job = LayoutJob::default();
    let fmt = |c: Color32| TextFormat { font_id: font.clone(), color: c, ..Default::default() };
    let kws = lang.keywords();
    let mut block_comment = None;
    for (li, line) in text.split('\n').enumerate() {
        if li > 0 {
            job.append("\n", 0.0, fmt(crate::theme::text()));
        }
        if lang == Lang::Matlab {
            let delimiter = line.trim();
            if let Some(end) = block_comment {
                job.append(line, 0.0, fmt(COMMENT));
                if delimiter == end {
                    block_comment = None;
                }
                continue;
            }
            block_comment = match delimiter {
                "%{" => Some("%}"),
                "#{" => Some("#}"),
                _ => None,
            };
            if block_comment.is_some() {
                job.append(line, 0.0, fmt(COMMENT));
                continue;
            }
        }
        if lang.is_section_break(line) {
            let mut f = fmt(COMMENT);
            f.font_id = FontId::monospace(size);
            f.underline = egui::Stroke::new(HAIRLINE, Color32::from_rgb(0xb0, 0xc4, 0xde));
            job.append(line, 0.0, TextFormat { color: Color32::from_rgb(0x02, 0x60, 0x07), ..f });
            continue;
        }
        let b = line.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let c = line[i..].chars().next().unwrap();
            if c == '#' || (c == '%' && matches!(lang, Lang::Matlab | Lang::Other)) {
                job.append(&line[i..], 0.0, fmt(COMMENT));
                break;
            }
            if lang == Lang::Matlab && c == '\'' {
                let before = line[..i].strip_suffix('.').unwrap_or(&line[..i]);
                if before.chars().next_back().is_some_and(|ch| {
                    identifier_continue(ch, lang) || matches!(ch, ')' | ']' | '}' | '\'')
                }) {
                    job.append("'", 0.0, fmt(crate::theme::text()));
                    i += 1;
                    continue;
                }
            }
            if c == '"' || (c == '\'' && lang != Lang::Julia) {
                let q = b[i];
                let mut j = i + 1;
                while j < b.len() {
                    if b[j] == q {
                        if lang == Lang::Matlab && b.get(j + 1) == Some(&q) {
                            j += 2;
                            continue;
                        }
                        break;
                    }
                    if b[j] == b'\\' && lang != Lang::Matlab {
                        j += 1;
                    }
                    j += 1;
                }
                let end = (j + 1).min(b.len());
                job.append(&line[i..end], 0.0, fmt(STR));
                i = end;
                continue;
            }
            if identifier_start(c) {
                let rest = &line[i + c.len_utf8()..];
                let tail = rest.find(|ch| !identifier_continue(ch, lang)).unwrap_or(rest.len());
                let mut j = i + c.len_utf8() + tail;
                if lang == Lang::Julia && line[i..j].ends_with('!') && b.get(j) == Some(&b'=') {
                    j -= 1;
                }
                let w = &line[i..j];
                job.append(w, 0.0, fmt(if kws.contains(&w) || (lang == Lang::Matlab && OCTAVE_BLOCK_ENDS.contains(&w)) { KW } else { crate::theme::text() }));
                i = j;
                continue;
            }
            if c.is_ascii_digit() {
                let mut j = i;
                while j < b.len() && ((b[j] as char).is_ascii_alphanumeric() || b[j] == b'.') {
                    j += 1;
                }
                job.append(&line[i..j], 0.0, fmt(NUM));
                i = j;
                continue;
            }
            let rest = &line[i + c.len_utf8()..];
            let tail = rest.find(|ch: char| {
                matches!(ch, '#' | '%' | '"' | '\'') || ch.is_alphanumeric() || ch == '_'
            }).unwrap_or(rest.len());
            let j = i + c.len_utf8() + tail;
            job.append(&line[i..j], 0.0, fmt(crate::theme::text()));
            i = j;
        }
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

fn identifier_start(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

fn identifier_continue(ch: char, lang: Lang) -> bool {
    ch.is_alphanumeric() || ch == '_' || (lang == Lang::Julia && ch == '!')
}

pub fn highlight_identifier(job: &mut LayoutJob, lang: Lang, matlab: bool, cursor: usize) {
    // O epaint 0.37 junta seções vizinhas de formato igual no `LayoutJob::append`, então uma
    // seção pode cobrir `ação = 1` inteiro. Aqui o trabalho é por palavra: acha a palavra sob
    // o cursor no texto, confere que ela está em código (fora de literal e de comentário) e
    // repinta as seções que a contêm, partindo-as quando preciso.
    let byte = char_to_byte(&job.text, cursor);
    let literals = folding::literals(lang, matlab).find_iter(&job.text)
        .map(|literal| literal.range()).collect::<Vec<_>>();
    let is_code = |range: &std::ops::Range<usize>| {
        let next = literals.partition_point(|literal| literal.end <= range.start);
        literals.get(next).is_none_or(|literal| literal.start >= range.end)
    };

    let mut words = Vec::new();
    let mut start = None;
    for (offset, ch) in job.text.char_indices() {
        if start.is_none() && identifier_start(ch) {
            start = Some(offset);
        } else if start.is_some() && !identifier_continue(ch, lang) {
            let from = start.take().expect("palavra aberta");
            words.push(from..offset);
        }
    }
    if let Some(from) = start {
        words.push(from..job.text.len());
    }

    let commentary = |range: &std::ops::Range<usize>| {
        job.sections.iter().any(|section| {
            section.format.color == COMMENT
                && section.byte_range.start.0 < range.end
                && range.start < section.byte_range.end.0
        })
    };
    let usable = |range: &std::ops::Range<usize>| {
        is_code(range) && !commentary(range) && !(matlab && MATLAB_KEYWORDS.contains(&&job.text[range.clone()]))
    };

    let Some(active) = words.iter().find(|word| word.start <= byte && byte <= word.end) else {
        return;
    };
    if !usable(active) {
        return;
    }
    let wanted = &job.text[active.clone()];
    let ranges: Vec<_> = words.iter()
        .filter(|word| &job.text[(*word).clone()] == wanted && usable(word))
        .cloned()
        .collect();
    if ranges.is_empty() {
        return;
    }

    let background = Color32::from_rgb(0xd0, 0xf9, 0xf4);
    let mut sections = Vec::with_capacity(job.sections.len() + ranges.len() * 2);
    for section in job.sections.drain(..) {
        let (from, to) = (section.byte_range.start.0, section.byte_range.end.0);
        let mut cursor = from;
        for range in ranges.iter().filter(|range| range.start < to && from < range.end) {
            let (start, end) = (range.start.max(from), range.end.min(to));
            if start >= end {
                continue;
            }
            if start > cursor {
                let mut plain = section.clone();
                plain.byte_range = egui::text::ByteIndex(cursor)..egui::text::ByteIndex(start);
                sections.push(plain);
            }
            let mut lit = section.clone();
            lit.byte_range = egui::text::ByteIndex(start)..egui::text::ByteIndex(end);
            lit.format.background = background;
            sections.push(lit);
            cursor = end;
        }
        if cursor < to {
            let mut plain = section.clone();
            plain.byte_range = egui::text::ByteIndex(cursor)..egui::text::ByteIndex(to);
            sections.push(plain);
        }
    }
    job.sections = sections;
}

const OCTAVE_BLOCK_ENDS: &[&str] = &[
    "endfor", "endwhile", "endif", "endfunction", "endswitch", "end_try_catch",
    "end_unwind_protect", "endclassdef", "endmethods", "endproperties", "endevents",
    "endenumeration",
];

pub(crate) const MATLAB_KEYWORDS: &[&str] = &[
    "arguments", "break", "case", "catch", "classdef", "continue", "else", "elseif", "end",
    "enumeration", "events", "for", "function", "global", "if", "methods", "otherwise", "parfor",
    "persistent", "properties", "return", "spmd", "switch", "try", "while",
    "unwind_protect", "unwind_protect_cleanup",
];

pub fn char_to_byte(s: &str, ci: usize) -> usize {
    s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len())
}

/// Linha (0-based) do índice de caractere.
pub fn line_of(s: &str, ci: usize) -> usize {
    let b = char_to_byte(s, ci);
    s[..b].matches('\n').count()
}

/// (linha inicial, linha final exclusiva) da seção que contém `line`.
pub fn section_bounds(text: &str, lang: Lang, line: usize) -> (usize, usize) {
    let lines: Vec<&str> = text.split('\n').collect();
    let line = line.min(lines.len().saturating_sub(1));
    let mut start = 0;
    for i in (0..=line).rev() {
        if lang.is_section_break(lines[i]) {
            start = i;
            break;
        }
    }
    let mut end = lines.len();
    for (i, l) in lines.iter().enumerate().skip(line + 1) {
        if lang.is_section_break(l) {
            end = i;
            break;
        }
    }
    (start, end)
}

pub fn lines_text(text: &str, a: usize, b: usize) -> String {
    text.split('\n').skip(a).take(b.saturating_sub(a)).collect::<Vec<_>>().join("\n")
}

/// Índice de caractere do início da linha `line`.
pub fn line_start_char(text: &str, line: usize) -> usize {
    if line == 0 {
        return 0;
    }
    let mut n = 0;
    for (ci, ch) in text.chars().enumerate() {
        if ch == '\n' {
            n += 1;
            if n == line {
                return ci + 1;
            }
        }
    }
    text.chars().count()
}

/// Comenta/descomenta as linhas [a, b] (inclusive).
pub fn toggle_comment(text: &str, a: usize, b: usize, lang: Lang) -> String {
    set_comment(text, a, b, lang, None)
}

pub fn set_comment(text: &str, a: usize, b: usize, lang: Lang, comment: Option<bool>) -> String {
    let c = lang.comment();
    let lines: Vec<&str> = text.split('\n').collect();
    let sel = &lines[a.min(lines.len() - 1)..=b.min(lines.len() - 1)];
    let all = sel.iter().filter(|l| !l.trim().is_empty()).all(|l| l.trim_start().starts_with(c));
    let comment = comment.unwrap_or(!all);
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if i < a || i > b || l.trim().is_empty() {
                return l.to_string();
            }
            let ind = l.len() - l.trim_start().len();
            let commented = l[ind..].starts_with(c);
            if comment == commented {
                return l.to_string();
            }
            if !comment {
                let rest = &l[ind + c.len()..];
                format!("{}{}", &l[..ind], rest.strip_prefix(' ').unwrap_or(rest))
            } else {
                format!("{}{} {}", &l[..ind], c, &l[ind..])
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn indent(text: &str, a: usize, b: usize, out: bool) -> String {
    text.split('\n')
        .enumerate()
        .map(|(i, l)| {
            if i < a || i > b {
                l.to_string()
            } else if out {
                let n = l.len() - l.trim_start_matches(' ').len();
                l[n.min(4)..].to_string()
            } else {
                format!("    {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn smart_indent(text: &str, a: usize, b: usize, lang: Lang) -> String {
    let mut depth: usize = 0;
    let mut python_body = None;
    text.split('\n')
        .enumerate()
        .map(|(index, line)| {
            let body = line.trim_start_matches([' ', '\t']);
            if body.is_empty() {
                return line.to_owned();
            }
            let syntax = highlight(body, lang, 12.0);
            let mut code = String::new();
            for section in syntax.sections {
                match section.format.color {
                    COMMENT => break,
                    STR => code.push('_'),
                    _ => code.push_str(&syntax.text[section.byte_range.start.0..section.byte_range.end.0]),
                }
            }
            let code = code.trim();
            let first = code.split(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or("");
            let existing = line[..line.len() - body.len()]
                .chars().map(|c| if c == '\t' { 4 } else { 1 }).sum::<usize>();
            let selected = (a..=b).contains(&index);
            let width = match lang {
                Lang::Python => {
                    // Existing dedents carry meaning in Python. Only infer a missing
                    // level for the first statement immediately after a block header.
                    let width = if selected && python_body.is_some_and(|header| existing <= header) {
                        python_body.unwrap_or(existing) + 4
                    } else {
                        existing
                    };
                    if !code.is_empty() {
                        python_body = code.ends_with(':').then_some(width);
                    }
                    width
                }
                Lang::Julia => {
                    let branch = matches!(first, "else" | "elseif" | "catch" | "finally");
                    if first == "end" || branch {
                        depth = depth.saturating_sub(1);
                    }
                    let width = depth * 4;
                    let opens = matches!(first, "begin" | "let" | "if" | "for" | "while" | "try"
                        | "function" | "macro" | "struct" | "module" | "baremodule" | "quote")
                        || code.starts_with("mutable struct ")
                        || code.ends_with("= begin") || code.ends_with("= let") || code.contains(" do ");
                    if branch || (opens && !code.split_whitespace().any(|word| word.trim_end_matches(';') == "end")) {
                        depth += 1;
                    }
                    width
                }
                Lang::R => {
                    let closing = code.chars().take_while(|c| *c == '}').count();
                    let width = depth.saturating_sub(closing) * 4;
                    for ch in code.chars() {
                        match ch {
                            '{' => depth += 1,
                            '}' => depth = depth.saturating_sub(1),
                            _ => {}
                        }
                    }
                    width
                }
                Lang::Matlab | Lang::Other => existing,
            };
            if selected && !matches!(lang, Lang::Matlab | Lang::Other) && (lang != Lang::Python || width != existing) {
                format!("{}{body}", " ".repeat(width))
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}


#[cfg(test)]
mod occurrence_tests {
    use super::*;

    #[test]
    fn highlights_complete_identifiers_only_in_code() {
        let source = r#"ação = 1
ação_total = ação + 1 # ação
texto = """
ação
""""#;
        let mut job = highlight(source, Lang::Python, BASE_FONT_SIZE);
        highlight_identifier(&mut job, Lang::Python, false, 1);

        let matches: Vec<_> = job.sections.iter()
            .filter(|section| section.format.background != Color32::TRANSPARENT)
            .map(|section| section.byte_range.start.0..section.byte_range.end.0)
            .collect();
        let use_site = source.find("ação +").unwrap();
        assert_eq!(matches, [0.."ação".len(), use_site..use_site + "ação".len()]);
    }
}
