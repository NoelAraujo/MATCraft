// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lógica pura do Command Window como REPL: quando um texto já é um comando completo (ou falta continuar um bloco,
//! um parêntese, uma string), qual recuo vem na linha seguinte e qual prompt mostrar.

use crate::lang::Lang;

/// O texto sem strings e comentários (trocados por espaços, quebras de linha mantidas) e o que ficou aberto.
struct Scan {
    code: String,
    /// string (ou comentário de bloco) ainda aberta no fim do texto
    open_string: bool,
    /// delimitadores `([{` ainda abertos
    brackets: Vec<char>,
}

fn scan(lang: Lang, text: &str) -> Scan {
    let chars: Vec<char> = text.chars().collect();
    let mut code = String::with_capacity(text.len());
    let mut brackets = Vec::new();
    let triple = matches!(lang, Lang::Python | Lang::Julia);
    // Python não deixa uma string de aspa simples atravessar linhas; Julia e R deixam (só as de aspa dupla, aqui)
    let single_multiline = lang != Lang::Python;
    let mut i = 0;
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    while i < chars.len() {
        let c = chars[i];
        let rest = |n: usize| chars.get(i + n).copied();
        // comentários
        if c == '#' {
            if lang == Lang::Julia && rest(1) == Some('=') {
                let mut j = i + 2;
                let mut depth = 1;
                while j < chars.len() && depth > 0 {
                    if chars[j] == '#' && chars.get(j + 1) == Some(&'=') {
                        depth += 1;
                        j += 2;
                    } else if chars[j] == '=' && chars.get(j + 1) == Some(&'#') {
                        depth -= 1;
                        j += 2;
                    } else {
                        j += 1;
                    }
                }
                code.extend(chars[i..j.min(chars.len())].iter().map(|c| blank(*c)));
                if depth > 0 {
                    return Scan { code, open_string: true, brackets };
                }
                i = j;
                continue;
            }
            while i < chars.len() && chars[i] != '\n' {
                code.push(' ');
                i += 1;
            }
            continue;
        }
        // strings
        if c == '"' || c == '\'' {
            // em Julia, `'` também é o transposto (`a'`) e o literal de caractere (`'a'`): só vale como string se fechar logo
            if lang == Lang::Julia && c == '\'' {
                let close = if rest(1) == Some('\\') { 3 } else { 2 };
                if rest(close) == Some('\'') {
                    code.push('S');
                    for _ in 0..close {
                        code.push(' ');
                    }
                    i += close + 1;
                } else {
                    code.push(c);
                    i += 1;
                }
                continue;
            }
            let is_triple = triple && rest(1) == Some(c) && rest(2) == Some(c);
            let end_len = if is_triple { 3 } else { 1 };
            let mut j = i + end_len;
            let mut closed = false;
            while j < chars.len() {
                if chars[j] == '\\' && lang != Lang::Julia || (chars[j] == '\\' && c == '"') {
                    j += 2;
                    continue;
                }
                if chars[j] == '\n' && !is_triple && !(single_multiline && c == '"') {
                    break; // string simples interrompida pela quebra de linha: erro de sintaxe, o kernel avisa
                }
                if chars[j] == c && (!is_triple || (chars.get(j + 1) == Some(&c) && chars.get(j + 2) == Some(&c))) {
                    j += end_len;
                    closed = true;
                    break;
                }
                j += 1;
            }
            let j = j.min(chars.len());
            // a string fecha como um operando (um `S`): sem isso `s = "abc"` pareceria terminar no `=`
            code.extend(chars[i..j].iter().enumerate().map(|(k, ch)| if k == 0 { 'S' } else { blank(*ch) }));
            if !closed && j >= chars.len() && (is_triple || (single_multiline && c == '"')) {
                return Scan { code, open_string: true, brackets };
            }
            i = j;
            continue;
        }
        match c {
            '(' | '[' | '{' => brackets.push(c),
            ')' | ']' | '}' => {
                brackets.pop();
            }
            _ => {}
        }
        code.push(c);
        i += 1;
    }
    Scan { code, open_string: false, brackets }
}

const JULIA_OPENERS: [&str; 12] = ["function", "macro", "module", "baremodule", "struct", "if", "for", "while", "begin", "let", "try", "quote"];

/// Palavras do código (sem strings/comentários) fora de colchetes, em Julia: (abre, fecha) blocos.
fn julia_block_delta(code: &str) -> i32 {
    let chars: Vec<char> = code.chars().collect();
    let mut depth = 0i32;
    let mut bracket = 0i32;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '(' | '[' | '{' => bracket += 1,
            ')' | ']' | '}' => bracket = (bracket - 1).max(0),
            _ => {}
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let mut word: String = chars[start..i].iter().collect();
            if chars.get(i) == Some(&'!') && chars.get(i + 1) != Some(&'=') {
                word.push('!');
                i += 1;
            }
            let after_dot = start > 0 && chars[start - 1] == '.';
            if bracket == 0 && !after_dot {
                if word == "do" || JULIA_OPENERS.contains(&word.as_str()) {
                    depth += 1;
                } else if word == "end" {
                    depth -= 1;
                }
            }
            continue;
        }
        i += 1;
    }
    depth
}

fn julia_depth(code: &str) -> i32 {
    // `abstract type A end` e outras linhas que se fecham sozinhas não devem deixar a conta negativa
    let mut depth = 0;
    for line in code.lines() {
        depth = (depth + julia_block_delta(line)).max(0);
    }
    depth
}

fn ends_with_operator(lang: Lang, code: &str) -> bool {
    let line = code.trim_end();
    match lang {
        Lang::Julia => line.ends_with("->") || line.ends_with(['=', ',', '+', '*', '/', '^', '&', '|']) || (line.ends_with('-') && !line.ends_with("--")),
        Lang::R => {
            let pct = line.rfind('%').is_some_and(|p| line.len() - p == 1 && line[..p].contains('%'));
            line.ends_with(['+', '-', '*', '/', '^', ',', '|', '&', '=', '<', '>', '~']) || pct
        }
        _ => false,
    }
}

/// O texto já pode ser enviado ao kernel? (`false`: falta fechar um bloco, um parêntese ou uma string.)
pub fn is_complete(lang: Lang, text: &str) -> bool {
    let trimmed = text.trim_start();
    if trimmed.is_empty() {
        return true;
    }
    // modos do kernel (`]` pacotes, `;` shell, `?` ajuda no Julia; `!` shell, `%` magics e `?` ajuda no Python): uma linha só
    let first = trimmed.chars().next().unwrap_or(' ');
    if (lang == Lang::Julia && matches!(first, ']' | ';' | '?')) || (lang == Lang::Python && matches!(first, '!' | '%' | '?')) {
        return true;
    }
    let s = scan(lang, text);
    if s.open_string || !s.brackets.is_empty() {
        return false;
    }
    match lang {
        Lang::Python => {
            if s.code.trim_end().ends_with('\\') {
                return false;
            }
            let lines: Vec<&str> = s.code.lines().collect();
            let block = lines.iter().any(|l| l.trim_end().ends_with(':')) || lines.first().is_some_and(|l| l.trim_start().starts_with('@'));
            if !block {
                return true;
            }
            // um bloco só termina com uma linha em branco
            text.contains('\n') && text.rsplit('\n').next().is_none_or(|l| l.trim().is_empty())
        }
        Lang::Julia => julia_depth(&s.code) == 0 && !ends_with_operator(lang, &s.code),
        Lang::R => !ends_with_operator(lang, &s.code),
        Lang::Matlab | Lang::Other => true,
    }
}

/// O recuo da linha que começa depois de `text` (o texto até o cursor): mantém o da linha atual e aprofunda depois de `:`,
/// de um bloco aberto em Julia ou de `{` em R.
pub fn next_indent(lang: Lang, text: &str) -> String {
    let line = text.rsplit('\n').next().unwrap_or("");
    let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let cleaned = scan(lang, line).code;
    let deeper = match lang {
        Lang::Python => cleaned.trim_end().ends_with(':'),
        Lang::Julia => julia_block_delta(&cleaned) > 0,
        Lang::R => cleaned.trim_end().ends_with('{'),
        Lang::Matlab | Lang::Other => false,
    };
    let step = if lang == Lang::R { "  " } else { "    " };
    if deeper { format!("{indent}{step}") } else { indent }
}

/// O prompt das linhas de continuação, alinhado ao prompt principal.
pub fn continuation_prompt(lang: Lang) -> &'static str {
    match lang {
        Lang::Python => "...",
        Lang::Julia => "      ",
        Lang::R => "+",
        Lang::Matlab | Lang::Other => "...",
    }
}

/// O prompt que vale para o que está sendo digitado: o Julia muda de modo com o primeiro caractere (`]`, `;`, `?`).
pub fn mode_prompt(lang: Lang, text: &str) -> &'static str {
    match (lang, text.chars().next()) {
        (Lang::Julia, Some(']')) => "pkg>",
        (Lang::Julia, Some(';')) => "shell>",
        (Lang::Julia | Lang::Python, Some('?')) => "help?>",
        (Lang::Python, Some('!')) => "shell>",
        _ => lang.prompt(),
    }
}

/// As teclas que o Command Window trata antes do campo de texto.
#[derive(Clone, Copy, Default, Debug)]
pub struct Keys {
    pub enter: bool,
    pub shift_enter: bool,
    pub up: bool,
    pub down: bool,
}

/// O que fazer com as teclas: nada, enviar o comando, ou trocar o texto (com o cursor em caracteres e a posição no histórico).
#[derive(Clone, PartialEq, Debug)]
pub enum Step {
    Nothing,
    Submit,
    Edit { text: String, cursor: usize, hist_pos: Option<usize> },
}

/// Enter envia se o comando está completo e senão continua o bloco, com o recuo da linha; Shift+Enter sempre continua.
/// Cima/Baixo percorrem o histórico quando o cursor está na primeira/última linha do texto (nas outras, movem o cursor).
pub fn step(lang: Lang, text: &str, cursor: usize, history: &[String], hist_pos: Option<usize>, keys: Keys) -> Step {
    let cursor = cursor.min(text.chars().count());
    let line = text.chars().take(cursor).filter(|c| *c == '\n').count();
    let last_line = text.matches('\n').count();
    if keys.shift_enter || (keys.enter && !is_complete(lang, text)) {
        let before: String = text.chars().take(cursor).collect();
        let after: String = text.chars().skip(cursor).collect();
        let indent = next_indent(lang, &before);
        let at = cursor + 1 + indent.chars().count();
        return Step::Edit { text: format!("{before}\n{indent}{after}"), cursor: at, hist_pos };
    }
    if keys.enter {
        return Step::Submit;
    }
    if keys.up && line == 0 && !history.is_empty() {
        let p = hist_pos.map(|p| p.saturating_sub(1)).unwrap_or(history.len() - 1);
        return Step::Edit { text: history[p].clone(), cursor: history[p].chars().count(), hist_pos: Some(p) };
    }
    if keys.down && line == last_line {
        if let Some(p) = hist_pos {
            return if p + 1 < history.len() {
                Step::Edit { text: history[p + 1].clone(), cursor: history[p + 1].chars().count(), hist_pos: Some(p + 1) }
            } else {
                Step::Edit { text: String::new(), cursor: 0, hist_pos: None }
            };
        }
    }
    Step::Nothing
}

/// Troca os caracteres `start..end` de `text` por `replacement`; devolve o novo texto e o cursor logo depois dele.
pub fn apply(text: &str, start: usize, end: usize, replacement: &str) -> (String, usize) {
    let n = text.chars().count();
    let (start, end) = (start.min(n), end.min(n).max(start.min(n)));
    let head: String = text.chars().take(start).collect();
    let tail: String = text.chars().skip(end).collect();
    (format!("{head}{replacement}{tail}"), start + replacement.chars().count())
}

/// O maior prefixo comum (em caracteres) de todas as sugestões.
pub fn common_prefix(matches: &[String]) -> String {
    let Some(first) = matches.first() else { return String::new() };
    let mut prefix: Vec<char> = first.chars().collect();
    for m in &matches[1..] {
        let common = prefix.iter().zip(m.chars()).take_while(|(a, b)| **a == *b).count();
        prefix.truncate(common);
    }
    prefix.into_iter().collect()
}

/// Tab no começo de uma linha (só espaços antes do cursor) insere recuo em vez de pedir sugestões.
pub fn tab_indents(text: &str, cursor: usize) -> bool {
    let before: String = text.chars().take(cursor).collect();
    before.rsplit('\n').next().is_some_and(|line| line.chars().all(|c| c == ' ' || c == '\t'))
}

/// O que fazer com as sugestões do kernel.
#[derive(Clone, PartialEq, Debug)]
pub enum Suggest {
    /// nada a fazer
    Nothing,
    /// uma sugestão só: insere
    Insert { text: String, cursor: usize },
    /// várias: insere o prefixo comum (se ele estende o que foi digitado) e mostra a lista
    Choose { prefix: Option<(String, usize)>, matches: Vec<String>, start: usize, end: usize },
}

pub fn suggest(text: &str, start: usize, end: usize, matches: &[String]) -> Suggest {
    match matches {
        [] => Suggest::Nothing,
        [one] => {
            let (text, cursor) = apply(text, start, end, one);
            Suggest::Insert { text, cursor }
        }
        _ => {
            let typed = end.saturating_sub(start);
            let common = common_prefix(matches);
            let prefix = (common.chars().count() > typed).then(|| apply(text, start, end, &common));
            Suggest::Choose { prefix, matches: matches.to_vec(), start, end }
        }
    }
}

/// O texto enviado, com prompts de continuação nas linhas seguintes, para o eco no Command Window.
pub fn echo(lang: Lang, code: &str) -> String {
    let cont = continuation_prompt(lang);
    code.lines().enumerate().map(|(i, l)| if i == 0 { l.to_string() } else { format!("{cont} {l}") }).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lang::*;

    #[test]
    fn one_line_commands_are_complete() {
        assert!(is_complete(Python, "x = 1"));
        assert!(is_complete(Python, "print('a: b')"));
        assert!(is_complete(Python, "d = {1: 2}"));
        assert!(is_complete(Julia, "x = [i^2 for i in 1:3]"));
        assert!(is_complete(Julia, "a[end]"));
        assert!(is_complete(R, "x <- c(1, 2)"));
        assert!(is_complete(Python, "  "));
    }

    #[test]
    fn open_brackets_and_strings_continue() {
        assert!(!is_complete(Python, "x = [1,"));
        assert!(!is_complete(Python, "f(a,\n  b"));
        assert!(!is_complete(Python, "s = \"\"\"abc"));
        assert!(is_complete(Python, "s = \"\"\"abc\"\"\""));
        assert!(!is_complete(Python, "x = 1 + \\"));
        assert!(!is_complete(Julia, "x = (1 +"));
        assert!(!is_complete(R, "f <- function(x) {"));
        assert!(is_complete(Python, "x = '(' # [ não conta"));
    }

    #[test]
    fn python_blocks_end_with_a_blank_line() {
        assert!(!is_complete(Python, "def f(x):"));
        assert!(!is_complete(Python, "def f(x):\n    return x"));
        assert!(is_complete(Python, "def f(x):\n    return x\n"));
        assert!(is_complete(Python, "def f(x):\n    return x\n    "));
        assert!(!is_complete(Python, "for i in range(3):\n    print(i)\nelse:"));
        assert!(!is_complete(Python, "@decorator"));
        assert!(is_complete(Python, "if x: y"));
    }

    #[test]
    fn julia_blocks_close_with_end() {
        assert!(!is_complete(Julia, "function f(x)"));
        assert!(!is_complete(Julia, "function f(x)\n  x + 1"));
        assert!(is_complete(Julia, "function f(x)\n  x + 1\nend"));
        assert!(is_complete(Julia, "if x > 0 println(x) end"));
        assert!(!is_complete(Julia, "for i in 1:3\n  if i == 2"));
        assert!(is_complete(Julia, "for i in 1:3\n  if i == 2\n  end\nend"));
        assert!(is_complete(Julia, "abstract type Animal end"));
        assert!(is_complete(Julia, "x = [i for i in 1:3 if i > 1]"));
        assert!(!is_complete(Julia, "x = 1 +"));
        assert!(!is_complete(Julia, "f(x) do y"));
        assert!(is_complete(Julia, "s = \"function if\""));
        assert!(is_complete(Julia, "y = a'"));
        assert!(is_complete(Julia, "c = 'x'"));
        assert!(!is_complete(Julia, "s = \"linha 1"));
    }

    #[test]
    fn kernel_modes_are_single_line() {
        assert!(is_complete(Julia, "]add Example"));
        assert!(is_complete(Julia, ";ls -l"));
        assert!(is_complete(Julia, "?sin"));
        assert!(is_complete(Python, "!ls"));
        assert!(is_complete(Python, "%timeit sum(range(10))"));
        assert!(is_complete(Python, "?len"));
        assert_eq!(mode_prompt(Julia, "]st"), "pkg>");
        assert_eq!(mode_prompt(Julia, ";ls"), "shell>");
        assert_eq!(mode_prompt(Julia, "?sin"), "help?>");
        assert_eq!(mode_prompt(Python, "x = 1"), ">>>");
    }

    #[test]
    fn r_waits_for_trailing_operators() {
        assert!(!is_complete(R, "x <- 1 +"));
        assert!(!is_complete(R, "df %>%"));
        assert!(is_complete(R, "x <- 1 + 2"));
        assert!(!is_complete(R, "f <- function(x) {\n  x"));
        assert!(is_complete(R, "f <- function(x) {\n  x\n}"));
    }

    #[test]
    fn next_line_indent_follows_the_block() {
        assert_eq!(next_indent(Python, "def f(x):"), "    ");
        assert_eq!(next_indent(Python, "def f(x):\n    return x"), "    ");
        assert_eq!(next_indent(Python, "if x:\n    if y:"), "        ");
        assert_eq!(next_indent(Python, "x = 1"), "");
        assert_eq!(next_indent(Python, "s = 'a:'"), "");
        assert_eq!(next_indent(Julia, "function f(x)"), "    ");
        assert_eq!(next_indent(Julia, "function f(x)\n    x + 1"), "    ");
        assert_eq!(next_indent(Julia, "for i in 1:3 println(i) end"), "");
        assert_eq!(next_indent(R, "f <- function(x) {"), "  ");
    }

    #[test]
    fn suggestions_replace_the_token_and_share_prefixes() {
        assert_eq!(apply("x = pri", 4, 7, "print"), ("x = print".to_string(), 9));
        assert_eq!(apply("a.b", 2, 3, "bar"), ("a.bar".to_string(), 5));
        assert_eq!(apply("abc", 99, 99, "x"), ("abcx".to_string(), 4));
        let m = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(common_prefix(&m(&["print", "printf", "printer"])), "print");
        assert_eq!(common_prefix(&m(&["sin", "cos"])), "");
        assert_eq!(common_prefix(&[]), "");
        assert_eq!(suggest("pri", 0, 3, &[]), Suggest::Nothing);
        assert_eq!(suggest("pri", 0, 3, &m(&["print"])), Suggest::Insert { text: "print".into(), cursor: 5 });
        // o prefixo comum só entra se estende o que foi digitado
        let Suggest::Choose { prefix, matches, .. } = suggest("pr", 0, 2, &m(&["print", "printf"])) else { panic!() };
        assert_eq!((prefix, matches.len()), (Some(("print".to_string(), 5)), 2));
        let Suggest::Choose { prefix, .. } = suggest("sin", 0, 3, &m(&["sin", "sinh"])) else { panic!() };
        assert_eq!(prefix, None);
    }

    #[test]
    fn tab_indents_only_at_the_start_of_a_line() {
        assert!(tab_indents("", 0));
        assert!(tab_indents("    ", 4));
        assert!(tab_indents("def f():\n", 9));
        assert!(!tab_indents("pri", 3));
        assert!(!tab_indents("x = 1\n  y", 10));
        assert!(tab_indents("x = 1\n  y", 8));
    }

    fn keys(enter: bool, shift_enter: bool, up: bool, down: bool) -> Keys {
        Keys { enter, shift_enter, up, down }
    }

    #[test]
    fn enter_submits_complete_commands_and_continues_blocks() {
        let none: &[String] = &[];
        assert_eq!(step(Python, "x = 1", 5, none, None, keys(true, false, false, false)), Step::Submit);
        // bloco aberto: Enter vira quebra de linha com recuo, cursor depois do recuo
        assert_eq!(
            step(Python, "def f(x):", 9, none, None, keys(true, false, false, false)),
            Step::Edit { text: "def f(x):\n    ".into(), cursor: 14, hist_pos: None }
        );
        // linha em branco no fim do bloco envia
        assert_eq!(step(Python, "def f(x):\n    return x\n    ", 27, none, None, keys(true, false, false, false)), Step::Submit);
        // Shift+Enter continua mesmo com o comando completo
        assert_eq!(
            step(Python, "x = 1", 5, none, None, keys(false, true, false, false)),
            Step::Edit { text: "x = 1\n".into(), cursor: 6, hist_pos: None }
        );
        // Enter no meio do texto divide a linha no cursor
        assert_eq!(
            step(Julia, "function f(x)", 8, none, None, keys(true, false, false, false)),
            Step::Edit { text: "function\n     f(x)".into(), cursor: 13, hist_pos: None }
        );
        assert_eq!(step(Python, "", 0, none, None, keys(false, false, false, false)), Step::Nothing);
    }

    #[test]
    fn arrows_walk_the_history_only_at_the_edges_of_the_text() {
        let history = vec!["a = 1".to_string(), "def f():\n    return 2\n".to_string()];
        let up = keys(false, false, true, false);
        let down = keys(false, false, false, true);
        // Cima na linha única recupera o último; de novo, o anterior
        let Step::Edit { text, cursor, hist_pos } = step(Python, "", 0, &history, None, up) else { panic!() };
        assert_eq!((text.as_str(), hist_pos), ("def f():\n    return 2\n", Some(1)));
        assert_eq!(cursor, text.chars().count());
        let Step::Edit { text, hist_pos, .. } = step(Python, &text, 0, &history, hist_pos, up) else { panic!() };
        assert_eq!((text.as_str(), hist_pos), ("a = 1", Some(0)));
        // Baixo volta e, passando do fim, limpa a linha
        let Step::Edit { text, hist_pos, .. } = step(Python, &text, 5, &history, hist_pos, down) else { panic!() };
        assert_eq!(hist_pos, Some(1));
        let Step::Edit { text: empty, hist_pos, .. } = step(Python, &text, text.chars().count(), &history, hist_pos, down) else { panic!() };
        assert_eq!((empty.as_str(), hist_pos), ("", None));
        // num bloco de várias linhas, Cima no meio só move o cursor
        assert_eq!(step(Python, "def f():\n    pass", 15, &history, None, up), Step::Nothing);
        assert_eq!(step(Python, "def f():\n    pass", 2, &history, None, down), Step::Nothing);
    }

    #[test]
    fn echo_marks_continuation_lines() {
        assert_eq!(echo(Python, "def f():\n    return 1"), "def f():\n...     return 1");
        assert_eq!(echo(Julia, "x = 1"), "x = 1");
        assert_eq!(echo(R, "f <- function() {\n  1\n}"), "f <- function() {\n+   1\n+ }");
    }
}
