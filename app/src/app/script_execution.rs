// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seleção, preparação e execução de scripts no kernel ativo.

use super::*;

/// Por que um arquivo MATLAB/Octave não pode ser executado agora.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum OctaveAbsence {
    /// Nenhum kernelspec com linguagem `octave`.
    NotRegistered,
    /// Há kernelspec, mas o executável indicado não existe.
    ExecutableMissing,
}

/// O GNU Octave está no PATH ou em `OCTAVE_EXECUTABLE`.
pub(super) fn octave_executable_present() -> bool {
    if let Some(path) = std::env::var_os("OCTAVE_EXECUTABLE") {
        if Path::new(&path).is_file() {
            return true;
        }
    }
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|dir| {
            ["octave", "octave-cli", "octave.exe", "octave-cli.exe"]
                .iter()
                .any(|name| dir.join(name).is_file())
        })
    })
}

/// Passos para instalar o GNU Octave e registrar o kernel Jupyter.
pub(super) fn octave_enable_message(kind: OctaveAbsence, octave_on_path: bool) -> String {
    let mut lines = Vec::new();
    match (kind, octave_on_path) {
        (OctaveAbsence::NotRegistered, true) => {
            lines.push("O GNU Octave está instalado, mas não há um kernel Jupyter Octave para executar este arquivo .m.".into());
        }
        (OctaveAbsence::NotRegistered, false) => {
            lines.push("Não há kernel Octave para executar este arquivo .m, e o executável do GNU Octave não foi encontrado no PATH.".into());
        }
        (OctaveAbsence::ExecutableMissing, true) => {
            lines.push("O kernel Octave está registrado, mas o executável indicado no kernelspec não existe. O GNU Octave aparece no PATH.".into());
        }
        (OctaveAbsence::ExecutableMissing, false) => {
            lines.push("O kernel Octave está registrado, mas nem o executável do kernelspec nem o GNU Octave no PATH foram encontrados.".into());
        }
    }
    lines.push(String::new());
    lines.push("Para habilitar a execução de arquivos .m:".into());
    let mut step = 1;
    if !octave_on_path {
        lines.push(format!("{step}. Instale o GNU Octave pelo gerenciador de pacotes e confira com:"));
        lines.push("   octave --version".into());
        step += 1;
    }
    lines.push(format!("{step}. Instale e registre o kernel Jupyter, com o mesmo Python:"));
    lines.push("   python -m pip install --user octave_kernel".into());
    lines.push("   python -m octave_kernel install --user".into());
    step += 1;
    lines.push(format!("{step}. Confira o registro:"));
    lines.push("   jupyter kernelspec list".into());
    lines.push("   A lista deve mostrar octave.".into());
    step += 1;
    lines.push(format!("{step}. No MATCraft, abra o menu Kernel e escolha Octave."));
    if kind == OctaveAbsence::ExecutableMissing {
        lines.push(String::new());
        lines.push("Se o kernel.json usar só `python` no argv, troque esse argumento pelo caminho absoluto do Python que importa octave_kernel.".into());
    }
    lines.push(String::new());
    lines.push("Kernel ▸ Diagnóstico de kernels lista as pastas consultadas. Para um kernelspec fora do lugar padrão, inicie o MATCraft com JUPYTER_PATH apontando para a pasta que contém kernels.".into());
    lines.join("\n")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OctaveFunction {
    pub name: Option<String>,
    pub required: Vec<String>,
    pub optional: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum OctaveUnit {
    Script,
    Class { name: String },
    Function(OctaveFunction),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct OctaveExecution {
    pub code: String,
    pub echo: String,
    pub notice: Option<String>,
}

/// Expressão Octave com os bytes do caminho, para espaços, aspas e acentos.
pub(crate) fn octave_path_expr(path: &Path) -> String {
    let bytes = path.as_os_str().as_encoded_bytes();
    let list = bytes.iter().map(|byte| byte.to_string()).collect::<Vec<_>>().join(" ");
    format!("char([{list}])")
}

/// Classifica um arquivo `.m`: script, função ou classe.
pub(super) fn classify_octave(text: &str) -> OctaveUnit {
    let rest = code_start(text);
    if starts_with_keyword(rest, "classdef") {
        let name = class_name(rest).unwrap_or_else(|| "Classe".into());
        return OctaveUnit::Class { name };
    }
    if starts_with_keyword(rest, "function") {
        return OctaveUnit::Function(parse_function(rest));
    }
    OctaveUnit::Script
}

/// Executa um arquivo já salvo: `source` no script, ou define a função pelo arquivo.
pub(super) fn octave_saved_execution(path: &Path, text: &str) -> OctaveExecution {
    let dir = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let file = octave_path_expr(path);
    let folder = octave_path_expr(dir);
    let display = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
    let stem = path.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    match classify_octave(text) {
        OctaveUnit::Script => OctaveExecution {
            code: format!("addpath({folder});\nsource({file});"),
            echo: format!("% source {display}"),
            notice: None,
        },
        OctaveUnit::Class { name } => OctaveExecution {
            code: format!("addpath({folder});"),
            echo: format!("% addpath para {display}"),
            notice: Some(format!(
                "{display} é um arquivo de classe ({name}). Não é um script: crie um objeto com {name}(...). A pasta do arquivo foi adicionada ao caminho de busca."
            )),
        },
        OctaveUnit::Function(fun) => function_execution(&display, &stem, &fun, true, &format!("addpath({folder});\nsource({file});")),
    }
}

/// Sem arquivo salvo, o texto do editor vai direto ao kernel.
pub(super) fn octave_buffer_execution(name: &str, text: &str) -> OctaveExecution {
    match classify_octave(text) {
        OctaveUnit::Script => OctaveExecution {
            code: text.to_string(),
            echo: format!("% executando {name}"),
            notice: Some(format!(
                "{name} foi executado a partir do texto do editor, sem contexto de arquivo. Salve o script para o Octave usar source, o caminho do arquivo e as funções auxiliares da mesma pasta."
            )),
        },
        OctaveUnit::Class { name: class_name } => OctaveExecution {
            code: String::new(),
            echo: String::new(),
            notice: Some(format!(
                "{name} parece um arquivo de classe ({class_name}). Salve-o com o nome da classe para o Octave conseguir construí-la. O texto não foi executado."
            )),
        },
        OctaveUnit::Function(fun) => function_execution(name, "", &fun, false, text),
    }
}

fn function_execution(display: &str, stem: &str, fun: &OctaveFunction, saved: bool, preamble: &str) -> OctaveExecution {
    let callable = fun.name.as_deref().filter(|name| is_octave_ident(name));
    let call = callable.filter(|_| fun.required.is_empty()).map(|name| format!("{name}()"));
    let mut notice = function_notice(display, stem, fun, saved, call.is_some());
    let code = match &call {
        Some(call) if saved => format!("{preamble}\n{call}"),
        Some(call) => {
            let mut body = preamble.trim_end().to_string();
            if !body.ends_with('\n') {
                body.push('\n');
            }
            body.push_str(call);
            body
        }
        None => preamble.to_string(),
    };
    if fun.name.is_none() {
        notice = format!("{display} parece um arquivo de função, mas a assinatura não foi reconhecida. Chame a função pelo nome declarado no arquivo, com os argumentos dela.");
    }
    OctaveExecution {
        echo: match &call {
            Some(call) => format!("% {call}"),
            None => format!("% definindo {}", fun.name.as_deref().unwrap_or(display)),
        },
        code,
        notice: Some(notice),
    }
}

fn function_notice(display: &str, stem: &str, fun: &OctaveFunction, saved: bool, called: bool) -> String {
    let Some(name) = fun.name.as_deref() else {
        return format!("{display} parece um arquivo de função, mas a assinatura não foi reconhecida.");
    };
    let mut parts = Vec::new();
    if saved && name == stem {
        parts.push(format!("{display} é um arquivo de função. O Octave a resolve pelo nome {name}, a partir deste arquivo."));
    } else if saved {
        parts.push(format!("O arquivo {display} define a função {name}. O Octave usa esse nome declarado, ligado a este arquivo, e não o nome do arquivo."));
    } else {
        parts.push(format!("O texto define a função {name}. Sem um arquivo salvo com esse nome, o Octave não a resolve pelo nome do arquivo."));
    }
    if called {
        if fun.optional.is_empty() {
            parts.push(format!("Executando {name}() porque ela não pede argumentos."));
        } else {
            parts.push(format!("Executando {name}() sem argumentos. Opcionais: {}.", fun.optional.join(", ")));
        }
    } else if !fun.required.is_empty() {
        let required = fun.required.join(", ");
        if fun.optional.is_empty() {
            parts.push(format!("Chame {name}({required}). Os argumentos {required} são obrigatórios."));
        } else {
            parts.push(format!(
                "Chame {name}({required}). Os argumentos {required} são obrigatórios; {} são opcionais.",
                fun.optional.join(", ")
            ));
        }
    }
    parts.join(" ")
}

fn code_start(text: &str) -> &str {
    let mut rest = text;
    loop {
        let trimmed = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        if let Some(after) = trimmed.strip_prefix("%{") {
            if let Some(end) = after.find("%}") {
                rest = &after[end + 2..];
                continue;
            }
            return "";
        }
        if trimmed.starts_with('%') || trimmed.starts_with('#') {
            rest = match trimmed.find('\n') {
                Some(index) => &trimmed[index + 1..],
                None => return "",
            };
            continue;
        }
        return trimmed;
    }
}

fn starts_with_keyword(text: &str, word: &str) -> bool {
    let Some(rest) = text.strip_prefix(word) else { return false };
    match rest.chars().next() {
        Some(ch) if ch.is_ascii_alphanumeric() || ch == '_' => false,
        _ => true,
    }
}

fn is_octave_ident(text: &str) -> bool {
    take_ident(text).is_some_and(|ident| ident.len() == text.len())
}

fn take_ident(text: &str) -> Option<&str> {
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let ok = if index == 0 { ch.is_ascii_alphabetic() || ch == '_' } else { ch.is_ascii_alphanumeric() || ch == '_' };
        if !ok {
            break;
        }
        end = index + ch.len_utf8();
    }
    if end == 0 { None } else { Some(&text[..end]) }
}

fn class_name(text: &str) -> Option<String> {
    let rest = text.strip_prefix("classdef")?.trim_start();
    let rest = if let Some(stripped) = rest.strip_prefix('(') { skip_balanced(stripped, ')')?.trim_start() } else { rest };
    take_ident(rest).map(str::to_string)
}

fn skip_balanced(text: &str, end: char) -> Option<&str> {
    let mut depth = 1i32;
    for (index, ch) in text.char_indices() {
        if ch == '(' {
            depth += 1;
        } else if ch == end {
            depth -= 1;
            if depth == 0 {
                return Some(&text[index + ch.len_utf8()..]);
            }
        }
    }
    None
}

fn parse_function(text: &str) -> OctaveFunction {
    let header = function_header(text);
    let Some(header) = header.strip_prefix("function") else {
        return OctaveFunction { name: None, required: Vec::new(), optional: Vec::new() };
    };
    let header = header.trim();
    let (decl, args) = match header.find('(') {
        Some(index) => {
            let inside = header[index + 1..].strip_suffix(')').unwrap_or(&header[index + 1..]);
            (header[..index].trim(), Some(inside.trim()))
        }
        None => (header.trim_end_matches(';').trim(), None),
    };
    let name_region = decl.rfind('=').map(|index| &decl[index + 1..]).unwrap_or(decl).trim();
    let name = take_ident(name_region).map(str::to_string);
    let (required, optional) = args.map(split_args).unwrap_or_default();
    OctaveFunction { name, required, optional }
}

fn function_header(text: &str) -> String {
    let mut header = String::new();
    let mut chars = text.chars().peekable();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    while let Some(ch) = chars.next() {
        if quote.is_some() {
            header.push(ch);
            if ch == '\\' && quote == Some('"') {
                if let Some(escaped) = chars.next() {
                    header.push(escaped);
                }
            } else if Some(ch) == quote {
                quote = None;
            }
            continue;
        }
        if ch == '%' || ch == '#' {
            while chars.peek().is_some_and(|next| *next != '\n') {
                chars.next();
            }
            continue;
        }
        if ch == '.' && chars.peek() == Some(&'.') {
            let mut dots = String::from(".");
            while chars.peek() == Some(&'.') {
                dots.push(chars.next().unwrap());
            }
            if dots == "..." {
                while chars.peek().is_some_and(|next| *next != '\n') {
                    chars.next();
                }
                chars.next();
                header.push(' ');
                continue;
            }
            header.push_str(&dots);
            continue;
        }
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            header.push(ch);
            if depth <= 0 {
                break;
            }
            continue;
        } else if ch == '\n' && depth <= 0 {
            break;
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
        }
        header.push(ch);
    }
    header
}

fn split_args(args: &str) -> (Vec<String>, Vec<String>) {
    let mut required = Vec::new();
    let mut optional = Vec::new();
    for piece in split_top_level(args) {
        let piece = piece.trim();
        if piece.is_empty() {
            continue;
        }
        let (name, default) = piece.split_once('=').map(|(name, value)| (name.trim(), Some(value))).unwrap_or((piece, None));
        let name = name.trim();
        if name.is_empty() {
            continue;
        }
        let optional_arg = default.is_some() || name == "varargin" || name == "varargout";
        if optional_arg {
            optional.push(name.to_string());
        } else {
            required.push(name.to_string());
        }
    }
    (required, optional)
}

fn split_top_level(args: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut chars = args.chars().peekable();
    while let Some(ch) = chars.next() {
        if let Some(mark) = quote {
            current.push(ch);
            if ch == '\\' && mark == '"' {
                if let Some(escaped) = chars.next() {
                    current.push(escaped);
                }
            } else if ch == mark {
                if mark == '\'' && chars.peek() == Some(&'\'') {
                    current.push(chars.next().unwrap());
                } else {
                    quote = None;
                }
            }
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                current.push(ch);
            }
            '(' | '[' | '{' => {
                depth += 1;
                current.push(ch);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                current.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    parts.push(current);
    parts
}

impl MATCraft {
    pub(super) fn wants_octave(&self, i: usize) -> bool {
        self.scripts[i].lang == Lang::Matlab
            || Path::new(&self.scripts[i].name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("m"))
    }

    pub(super) fn show_octave_help(&mut self) {
        let kind = if self.kernels.iter().any(|kernel| kernel.language.eq_ignore_ascii_case("octave")) {
            OctaveAbsence::ExecutableMissing
        } else {
            OctaveAbsence::NotRegistered
        };
        let text = octave_enable_message(kind, octave_executable_present());
        self.err(&text);
        self.octave_help = Some(text);
    }

    fn octave_kernel_name(&self) -> Option<String> {
        let mut octave = self.kernels.iter()
            .filter(|kernel| kernel.available && kernel.language.eq_ignore_ascii_case("octave"));
        octave.clone().find(|kernel| self.active.as_deref() == Some(kernel.name.as_str()))
            .or_else(|| octave.next())
            .map(|kernel| kernel.name.clone())
    }

    pub(super) fn octave_kernel(&mut self) -> Option<String> {
        let kernel = self.octave_kernel_name();
        match &kernel {
            Some(kernel) if self.active.as_deref() != Some(kernel) => self.select_kernel(kernel),
            None => self.show_octave_help(),
            _ => {}
        }
        kernel
    }

    pub(super) fn script_kernel(&mut self, i: usize) -> Option<String> {
        if self.wants_octave(i) {
            return self.octave_kernel();
        }

        let lang = self.scripts[i].lang;
        let k = self.kernel_for(lang).or_else(|| self.active.clone());
        match &k {
            Some(k) if self.active.as_deref() != Some(k) => self.select_kernel(k),
            None => self.err(&format!("Nenhum kernel de {} instalado.", lang.name())),
            _ => {}
        }
        k
    }

    pub(super) fn run_script(&mut self) {
        let Some(i) = self.cur_script() else { return };
        if self.wants_octave(i) {
            self.run_octave_editor(i);
            return;
        }
        let Some(k) = self.script_kernel(i) else { return };
        if self.scripts[i].path.is_some() && self.scripts[i].dirty {
            self.save(i, false);
        }
        self.run_saved_or_buffer(i, &k);
    }

    pub(super) fn run_octave_file(&mut self, path: PathBuf) {
        if let Some(i) = self.scripts.iter().position(|script| script.path.as_deref() == Some(path.as_path())) {
            self.doc = Doc::Script(i);
            self.tab = Tab::Editor;
            self.run_octave_editor(i);
            return;
        }
        // O arquivo pode estar no servidor: a leitura passa pela plataforma, como as demais.
        let read_path = path.clone();
        self.read_text_async(path, move |app, text| {
            let text = text.replace("\r\n", "\n");
            let Some(kernel) = app.octave_kernel() else { return };
            app.launch_octave(&kernel, octave_saved_execution(&read_path, &text));
        });
    }

    fn run_octave_editor(&mut self, i: usize) {
        if self.script_kernel(i).is_none() {
            return;
        }
        if self.scripts[i].path.is_none() || self.scripts[i].dirty {
            self.confirm_octave_run = Some(i);
            return;
        }
        self.run_saved_octave(i);
    }

    pub(super) fn run_saved_octave(&mut self, i: usize) {
        let Some(path) = self.scripts.get(i).and_then(|script| script.path.clone()) else { return };
        let text = self.scripts[i].text.clone();
        let Some(kernel) = self.script_kernel(i) else { return };
        self.launch_octave(&kernel, octave_saved_execution(&path, &text));
    }

    pub(super) fn run_octave_buffer(&mut self, i: usize) {
        let Some(kernel) = self.script_kernel(i) else { return };
        let name = self.scripts[i].name.clone();
        let text = self.scripts[i].text.clone();
        self.launch_octave(&kernel, octave_buffer_execution(&name, &text));
    }

    fn launch_octave(&mut self, kernel: &str, plan: OctaveExecution) {
        if let Some(notice) = &plan.notice {
            self.info(notice);
        }
        if plan.code.trim().is_empty() {
            return;
        }
        self.run_in(kernel, &plan.code, Some(plan.echo));
    }

    fn run_saved_or_buffer(&mut self, i: usize, kernel: &str) {
        let s = &self.scripts[i];
        match (&s.path, s.lang.run_file(&s.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default())) {
            (Some(_), Some(code)) if !s.dirty => {
                let echo = code.clone();
                self.run_in(kernel, &code, Some(echo));
            }
            _ => {
                let (code, name) = (s.text.clone(), s.name.clone());
                self.run_in(kernel, &code, Some(format!("% executando {name}")));
            }
        }
    }

    pub(super) fn selection_text(&self, i: usize) -> (String, usize, usize) {
        let s = &self.scripts[i];
        let (a, b) = (s.sel.0.min(s.sel.1), s.sel.0.max(s.sel.1));
        let (la, lb) = (editor::line_of(&s.text, a), editor::line_of(&s.text, b));
        if a == b {
            (editor::lines_text(&s.text, la, la + 1), la, lb)
        } else {
            (s.text[editor::char_to_byte(&s.text, a)..editor::char_to_byte(&s.text, b)].to_string(), la, lb)
        }
    }

    pub(super) fn run_selection(&mut self) {
        let Some(i) = self.cur_script() else { return };
        let (code, _, _) = self.selection_text(i);
        if code.trim().is_empty() {
            return;
        }
        let Some(k) = self.script_kernel(i) else { return };
        let echo = if code.lines().count() == 1 { code.trim().to_string() } else { format!("% seleção ({} linhas)", code.lines().count()) };
        // o que se roda por seleção entra no histórico do Command Window, para recuperar com a seta para cima
        let remembered = code.trim_end().to_string();
        if self.history.last() != Some(&remembered) {
            self.history.push(remembered);
        }
        self.hist_pos = None;
        self.run_in(&k, &code, Some(echo));
    }

    pub(super) fn run_section(&mut self, advance: bool, to_end: bool) {
        let Some(i) = self.cur_script() else { return };
        let s = &self.scripts[i];
        let line = editor::line_of(&s.text, s.sel.0);
        let (a, mut b) = editor::section_bounds(&s.text, s.lang, line);
        if to_end {
            b = s.text.split('\n').count();
        }
        let code = editor::lines_text(&s.text, a, b);
        let title = s.text.split('\n').nth(a).unwrap_or("").trim().trim_start_matches(['#', '%', ' ']).to_string();
        let next = editor::line_start_char(&s.text, b);
        let uid = s.uid;
        if code.trim().is_empty() {
            return;
        }
        let Some(k) = self.script_kernel(i) else { return };
        let label = if to_end { "% executando até o fim".to_string() } else if title.is_empty() { format!("% seção (linhas {}–{})", a + 1, b) } else { format!("% seção: {title}") };
        self.run_in(&k, &code, Some(label));
        if advance {
            self.scripts[i].sel = (next, next);
            set_cursor(&self.bridge_ctx(), uid, next, next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{classify_octave, octave_buffer_execution, octave_enable_message, octave_saved_execution, OctaveAbsence, OctaveUnit};
    use std::path::Path;

    #[test]
    fn missing_octave_explains_install_and_registration() {
        let text = octave_enable_message(OctaveAbsence::NotRegistered, false);
        assert!(text.contains("octave --version"));
        assert!(text.contains("python -m pip install --user octave_kernel"));
        assert!(text.contains("python -m octave_kernel install --user"));
        assert!(text.contains("jupyter kernelspec list"));
        assert!(text.contains("escolha Octave"));
        assert!(text.contains("JUPYTER_PATH"));
    }

    #[test]
    fn installed_octave_skips_the_package_step() {
        let text = octave_enable_message(OctaveAbsence::NotRegistered, true);
        assert!(text.contains("GNU Octave está instalado"));
        assert!(!text.contains("octave --version"));
        assert!(text.contains("octave_kernel"));
    }

    #[test]
    fn broken_kernelspec_mentions_argv() {
        let text = octave_enable_message(OctaveAbsence::ExecutableMissing, true);
        assert!(text.contains("kernelspec"));
        assert!(text.contains("kernel.json"));
        assert!(text.contains("python -m octave_kernel install --user"));
    }

    #[test]
    fn classifies_scripts_functions_and_classes() {
        assert_eq!(classify_octave("% comentario\n\nx = 1;\n"), OctaveUnit::Script);
        assert_eq!(classify_octave("s = \"function nope\";\n"), OctaveUnit::Script);
        assert!(matches!(classify_octave("%{\nbloco\n%}\nfunction y = soma(x, y)\nend\n"), OctaveUnit::Function(_)));
        assert_eq!(
            classify_octave("classdef (Sealed) Caixa < handle\nend\n"),
            OctaveUnit::Class { name: "Caixa".into() }
        );
    }

    #[test]
    fn function_signature_keeps_required_and_defaults() {
        let OctaveUnit::Function(fun) = classify_octave("function s = soma(x, y, z=2, varargin)\nend\n") else { panic!("função") };
        assert_eq!(fun.name.as_deref(), Some("soma"));
        assert_eq!(fun.required, vec!["x".to_string(), "y".to_string()]);
        assert_eq!(fun.optional, vec!["z".to_string(), "varargin".to_string()]);

        let OctaveUnit::Function(fun) = classify_octave("function y = longa(x, ...\n  y)\nend\n") else { panic!("função") };
        assert_eq!(fun.required, vec!["x".to_string(), "y".to_string()]);

        let OctaveUnit::Function(fun) = classify_octave("function ola\nend\n") else { panic!("função") };
        assert!(fun.required.is_empty());
    }

    #[test]
    fn saved_script_uses_source_and_keeps_path_bytes() {
        let path = Path::new("/tmp/ação com espaço/falha.m");
        let plan = octave_saved_execution(path, "disp(1)\n");
        assert!(plan.notice.is_none());
        assert!(plan.code.contains("source("));
        assert!(plan.code.contains("addpath("));
        let marker = "source(char([";
        let start = plan.code.find(marker).unwrap() + marker.len();
        let end = plan.code[start..].find("])").unwrap();
        let bytes: Vec<u8> = plan.code[start..start + end].split_whitespace().map(|n| n.parse().unwrap()).collect();
        assert_eq!(String::from_utf8(bytes).unwrap(), path.to_string_lossy());
    }

    #[test]
    fn function_file_is_resolved_by_name_and_not_called_with_missing_args() {
        let path = Path::new("/tmp/soma.m");
        let plan = octave_saved_execution(path, "function s = soma(x, y)\n  s = x + y;\nend\n");
        assert!(plan.code.contains("source("));
        assert!(!plan.code.contains("soma()"));
        let notice = plan.notice.unwrap();
        assert!(notice.contains("resolve pelo nome soma"));
        assert!(notice.contains("Chame soma(x, y)"));

        let mismatch = octave_saved_execution(Path::new("/tmp/arquivo.m"), "function y = outro(x)\nend\n");
        assert!(mismatch.notice.unwrap().contains("não o nome do arquivo"));

        let ready = octave_saved_execution(Path::new("/tmp/ola.m"), "function ola()\nend\n");
        assert!(ready.code.contains("ola()"));
    }

    #[test]
    fn unsaved_text_has_no_file_context() {
        let plan = octave_buffer_execution("untitled.m", "disp(1)\n");
        assert_eq!(plan.code, "disp(1)\n");
        assert!(plan.notice.unwrap().contains("sem contexto de arquivo"));
    }
}
