// SPDX-License-Identifier: AGPL-3.0-or-later
//! Criar, copiar, mover, renomear e apagar itens da pasta.
//!
//! As operações passam pela camada de plataforma: no desktop respondem no mesmo quadro, no
//! navegador são pedidos ao servidor local. Uma fila executa um passo de cada vez e só volta a
//! pedir quando a resposta chega. Apagar, mover e renomear atuam no link simbólico, não no destino.

use super::MATCraft;
use std::{
    collections::VecDeque,
    ffi::OsStr,
    path::{Component, Path, PathBuf},
};
use web_time::Instant;

use crate::platform::Reply;

enum Operation {
    Create { parent: PathBuf, folder: bool },
    Rename(PathBuf),
    Delete(Vec<PathBuf>),
    Replace { source: PathBuf, destination: PathBuf, cut: bool },
}

pub(super) struct FilePrompt {
    operation: Operation,
    name: String,
    error: Option<String>,
}

impl FilePrompt {
    pub(super) fn new(parent: PathBuf, folder: bool) -> Self {
        Self { operation: Operation::Create { parent, folder }, name: String::new(), error: None }
    }

    pub(super) fn rename(path: PathBuf, name: String) -> Self {
        Self { operation: Operation::Rename(path), name, error: None }
    }

    pub(super) fn delete(paths: Vec<PathBuf>) -> Self {
        Self { operation: Operation::Delete(paths), name: String::new(), error: None }
    }
}

#[derive(Clone)]
pub(super) struct InlineFolderName {
    pub path: PathBuf,
    pub name: String,
    pub focus: bool,
}

/// Um passo da fila de operações de arquivo.
#[derive(Clone)]
enum Step {
    CreateFile(PathBuf),
    CreateDir(PathBuf),
    Rename { from: PathBuf, to: PathBuf, name: String },
    Copy { from: PathBuf, to: PathBuf },
    Move { from: PathBuf, to: PathBuf },
    Delete(PathBuf),
    Replace { from: PathBuf, to: PathBuf, cut: bool },
    /// Confere o destino antes de oferecer a substituição (só arquivos comuns).
    CheckDestination { from: PathBuf, to: PathBuf, cut: bool },
    CheckSource { from: PathBuf, to: PathBuf, cut: bool },
}

/// Operações de arquivo enfileiradas. Só uma está em andamento por vez.
#[derive(Default)]
pub(super) struct FileJob {
    steps: VecDeque<Step>,
    current: Option<Step>,
    issues: Vec<String>,
    /// prompt devolvido com a mensagem quando o passo falha
    on_error_prompt: Option<FilePrompt>,
    /// pasta nova inline devolvida quando o renomear falha
    on_error_inline: Option<InlineFolderName>,
    /// prefixo da mensagem de falha de cada passo (colar, excluir…)
    error_label: Option<String>,
    refresh: bool,
    select: Option<PathBuf>,
    inline: Option<InlineFolderName>,
    /// a fila está criando "New Folder", "New Folder 2"… e para no primeiro nome livre
    new_folder: bool,
    /// a fila está colando: falha de destino existente oferece substituir
    paste: bool,
}

impl FileJob {
    fn new() -> Self {
        Self::default()
    }

}

impl MATCraft {
    pub(super) fn new_folder_inline(&mut self) {
        let mut job = FileJob::new();
        job.new_folder = true;
        job.refresh = true;
        let names = std::iter::once("New Folder".to_owned())
            .chain((2..).map(|number| format!("New Folder {number}")))
            .take(1000);
        for name in names {
            job.steps.push_back(Step::CreateDir(self.cwd.join(name)));
        }
        self.file_job = Some(job);
        self.run_file_job();
    }

    pub(super) fn confirm_inline_folder(&mut self, mut edit: InlineFolderName) {
        let name = edit.name.trim().to_string();
        let mut components = Path::new(&name).components();
        let valid = matches!(components.next(), Some(Component::Normal(part)) if part == OsStr::new(&name))
            && components.next().is_none();
        if !valid {
            self.toast("Falha ao renomear pasta: informe apenas o nome do item.".into());
            edit.focus = true;
            self.inline_folder_name = Some(edit);
            return;
        }
        let destination = edit.path.with_file_name(&name);
        let mut job = FileJob::new();
        job.refresh = true;
        job.select = Some(destination.clone());
        job.on_error_inline = Some(edit.clone());
        if destination != edit.path {
            job.steps.push_back(Step::Rename { from: edit.path, to: destination, name });
        }
        self.file_job = Some(job);
        self.run_file_job();
    }

    pub(super) fn file_prompt_window(&mut self, ctx: &egui::Context) {
        let Some(mut prompt) = self.file_prompt.take() else { return };
        let title = match &prompt.operation {
            Operation::Create { folder: true, .. } => "Nova pasta",
            Operation::Create { folder: false, .. } => "Novo arquivo",
            Operation::Rename(_) => "Renomear",
            Operation::Delete(_) => "Excluir permanentemente",
            Operation::Replace { .. } => "Confirmar substituição",
        };
        let mut open = true;
        let mut cancel = false;
        let mut submit = false;
        egui::Window::new(title).open(&mut open).collapsible(false).show(ctx, |ui| {
            if let Operation::Delete(paths) = &prompt.operation {
                ui.label(format!("Excluir permanentemente {} item(ns), incluindo o conteúdo das pastas?", paths.len()));
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                    for path in paths { ui.label(path.display().to_string()); }
                });
            } else if let Operation::Replace { destination, .. } = &prompt.operation {
                ui.label(format!("Substituir o arquivo existente?\n{}", destination.display()));
            } else {
                ui.label("Nome");
                ui.text_edit_singleline(&mut prompt.name);
            }
            if let Some(error) = &prompt.error {
                ui.label(error);
            }
            ui.horizontal(|ui| {
                cancel = ui.button("Cancelar").clicked();
                submit = ui.button(match &prompt.operation {
                    Operation::Delete(_) => "Excluir",
                    Operation::Replace { .. } => "Substituir",
                    _ => "Confirmar",
                }).clicked();
            });
        });
        if submit {
            match self.start_file_prompt(prompt) {
                Ok(()) => return,
                Err((mut rejected, error)) => {
                    rejected.error = Some(error);
                    prompt = rejected;
                }
            }
        }
        if open && !cancel {
            self.file_prompt = Some(prompt);
        }
    }

    /// Valida e enfileira o pedido. Devolve o prompt com a mensagem quando não dá para começar.
    fn start_file_prompt(&mut self, prompt: FilePrompt) -> Result<(), (FilePrompt, String)> {
        let mut job = FileJob::new();
        match &prompt.operation {
            Operation::Delete(paths) => {
                for path in paths {
                    if let Err(error) = self.check_open_scripts(path) {
                        return Err((prompt, error.to_string()));
                    }
                }
                for path in paths {
                    job.steps.push_back(Step::Delete(path.clone()));
                }
                job.refresh = true;
                job.error_label = Some("excluir".into());
            }
            Operation::Replace { source, destination, cut } => {
                if let Err(error) = self.check_open_scripts(destination) {
                    return Err((prompt, error.to_string()));
                }
                if *cut {
                    if let Err(error) = self.check_open_scripts(source) {
                        return Err((prompt, error.to_string()));
                    }
                }
                job.steps.push_back(Step::Replace { from: source.clone(), to: destination.clone(), cut: *cut });
                job.refresh = true;
                job.error_label = Some("substituir".into());
                job.on_error_prompt = Some(prompt);
            }
            Operation::Create { .. } | Operation::Rename(_) => {
                let name = prompt.name.trim();
                let mut components = Path::new(name).components();
                let valid = matches!(components.next(), Some(Component::Normal(part)) if part == OsStr::new(name))
                    && components.next().is_none();
                if !valid {
                    return Err((prompt, "Informe apenas o nome do item.".into()));
                }
                match &prompt.operation {
                    Operation::Create { parent, folder: true } => {
                        job.steps.push_back(Step::CreateDir(parent.join(name)));
                    }
                    Operation::Create { parent, folder: false } => {
                        job.steps.push_back(Step::CreateFile(parent.join(name)));
                    }
                    Operation::Rename(path) => {
                        let destination = path.with_file_name(name);
                        if destination != *path {
                            job.steps.push_back(Step::Rename { from: path.clone(), to: destination.clone(), name: name.to_string() });
                            job.select = Some(destination);
                        }
                    }
                    Operation::Delete(_) | Operation::Replace { .. } => unreachable!(),
                }
                job.refresh = true;
                job.error_label = Some(if matches!(prompt.operation, Operation::Rename(_)) { "renomear".into() } else { "criar".into() });
                job.on_error_prompt = Some(prompt);
            }
        }
        self.file_job = Some(job);
        self.run_file_job();
        Ok(())
    }

    fn check_open_scripts(&self, path: &Path) -> std::io::Result<()> {
        let canonical = path.canonicalize().ok();
        let is_open = self.scripts.iter().filter_map(|script| script.path.as_deref()).any(|script| {
            script.starts_with(path) || canonical.as_ref().is_some_and(|root| {
                script.canonicalize().is_ok_and(|script| script.starts_with(root))
            })
        });
        if is_open {
            return Err(std::io::Error::other("Feche os scripts abertos nesse item antes de continuar."));
        }
        Ok(())
    }

    /// Manda o próximo passo. No desktop a resposta é imediata e a fila avança no mesmo quadro;
    /// no navegador o passo fica à espera e `finish_file_step` continua quando o evento chega.
    pub(super) fn run_file_job(&mut self) {
        loop {
            let Some(mut job) = self.file_job.take() else { return };
            let Some(step) = job.steps.pop_front() else {
                self.finish_file_job(job);
                return;
            };
            job.current = Some(step.clone());
            self.file_job = Some(job);
            match self.send_step(&step) {
                Some(result) => {
                    if !self.finish_file_step(result) {
                        return;
                    }
                }
                None => return,
            }
        }
    }

    /// Envia o passo. `None` quer dizer que a resposta chega depois.
    fn send_step(&mut self, step: &Step) -> Option<Result<(), String>> {
        let reply = match step {
            Step::CreateFile(path) => self.platform.create_file(path),
            Step::CreateDir(path) => self.platform.create_dir(path),
            Step::Rename { from, name, .. } => self.platform.rename(from, name),
            Step::Copy { from, to } => self.platform.copy(from, to),
            Step::Move { from, to } => self.platform.move_entry(from, to),
            Step::Delete(path) => self.platform.delete(path),
            Step::Replace { from, to, .. } => self.platform.replace(from, to),
            Step::CheckDestination { .. } | Step::CheckSource { .. } => unreachable!(),
        };
        match reply {
            Reply::Ready(result) => Some(result),
            Reply::Pending(id) => {
                self.platform_wait.insert(id, super::PlatformWait::File);
                None
            }
        }
    }

    /// Consulta o tipo do destino antes de oferecer a substituição.
    fn check_destination(&mut self, from: PathBuf, to: PathBuf, cut: bool) {
        match self.platform.stat(&to) {
            Reply::Ready(Ok(entry)) => self.replace_check_result(false, from, to, cut, Ok(entry.is_dir)),
            Reply::Ready(Err(error)) => self.replace_check_result(false, from, to, cut, Err(error)),
            Reply::Pending(id) => {
                self.platform_wait.insert(id, super::PlatformWait::FileStat { source: false });
            }
        }
    }

    /// Resultado da consulta de substituição; `is_dir` é o tipo do item consultado.
    pub(super) fn finish_file_stat(&mut self, source: bool, result: Result<bool, String>) {
        let Some((from, to, cut)) = self.current_check() else { return };
        self.replace_check_result(source, from, to, cut, result);
    }

    fn current_check(&self) -> Option<(PathBuf, PathBuf, bool)> {
        let job = self.file_job.as_ref()?;
        match job.current.as_ref()? {
            Step::CheckDestination { from, to, cut } | Step::CheckSource { from, to, cut } => {
                Some((from.clone(), to.clone(), *cut))
            }
            _ => None,
        }
    }

    fn replace_check_result(&mut self, source: bool, from: PathBuf, to: PathBuf, cut: bool, result: Result<bool, String>) {
        match result {
            Ok(is_dir) if !source && !is_dir => {
                // o destino é arquivo comum; confere a origem
                match self.platform.stat(&from) {
                    Reply::Ready(Ok(entry)) => self.replace_check_result(true, from, to, cut, Ok(entry.is_dir)),
                    Reply::Ready(Err(error)) => self.replace_check_result(true, from, to, cut, Err(error)),
                    Reply::Pending(id) => {
                        if let Some(job) = self.file_job.as_mut() {
                            job.current = Some(Step::CheckSource { from, to, cut });
                        }
                        self.platform_wait.insert(id, super::PlatformWait::FileStat { source: true });
                    }
                }
            }
            Ok(is_dir) if source && !is_dir => {
                // os dois são arquivos comuns: oferece substituir, como o Colar fazia
                self.file_prompt = Some(FilePrompt {
                    operation: Operation::Replace { source: from, destination: to, cut },
                    name: String::new(),
                    error: None,
                });
                self.file_job = None;
                self.refresh_files();
            }
            Ok(_) => {
                let message = if source {
                    "A substituição só aceita arquivos comuns."
                } else {
                    "Já existe uma pasta com esse nome."
                };
                if let Some(job) = self.file_job.as_mut() {
                    job.issues.push(format!("{}: {message}", to.display()));
                    job.current = None;
                }
                self.run_file_job();
            }
            Err(error) => {
                if let Some(job) = self.file_job.as_mut() {
                    job.issues.push(format!("{}: {error}", to.display()));
                    job.current = None;
                }
                self.run_file_job();
            }
        }
    }

    /// Trata a resposta de um passo e avança. `true` quando a fila continua neste ciclo.
    pub(super) fn finish_file_step(&mut self, result: Result<(), String>) -> bool {
        let Some(mut job) = self.file_job.take() else { return false };
        let Some(step) = job.current.clone() else {
            self.finish_file_job(job);
            return false;
        };
        match result {
            Ok(()) => self.finish_file_success(&mut job, &step),
            Err(message) => match self.finish_file_error(&mut job, &step, message) {
                FileError::Continue => {
                    self.file_job = Some(job);
                    return true;
                }
                FileError::Stop => return false,
                FileError::ReplaceCheck { from, to, cut } => {
                    job.current = Some(Step::CheckDestination { from: from.clone(), to: to.clone(), cut });
                    self.file_job = Some(job);
                    self.check_destination(from, to, cut);
                    return false;
                }
            },
        }
        self.file_job = Some(job);
        true
    }

    fn finish_file_success(&mut self, job: &mut FileJob, step: &Step) {
        match step {
            Step::CreateFile(path) | Step::CreateDir(path) => {
                job.select = Some(path.clone());
                if job.new_folder {
                    job.inline = Some(InlineFolderName {
                        path: path.clone(),
                        name: path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
                        focus: true,
                    });
                    // o primeiro nome livre basta
                    job.steps.clear();
                }
            }
            Step::Rename { to, .. } => job.select = Some(to.clone()),
            Step::Copy { .. } | Step::Move { .. } | Step::Delete(_) => {}
            Step::Replace { from, cut, .. } => {
                if *cut {
                    self.remove_cut_source(from);
                }
            }
            Step::CheckDestination { .. } | Step::CheckSource { .. } => {}
        }
    }

    /// Trata a falha de um passo.
    fn finish_file_error(&mut self, job: &mut FileJob, step: &Step, message: String) -> FileError {
        if job.new_folder {
            if is_exists(&message) {
                if !job.steps.is_empty() {
                    return FileError::Continue; // tenta o próximo nome
                }
                self.toast("Falha ao criar pasta: já existe um item com esse nome.".into());
                return FileError::Stop;
            }
            self.toast(format!("Falha ao criar pasta: {message}"));
            return FileError::Stop;
        }
        if let Step::Copy { from, to } | Step::Move { from, to } = step {
            if job.paste && is_exists(&message) {
                return FileError::ReplaceCheck { from: from.clone(), to: to.clone(), cut: matches!(step, Step::Move { .. }) };
            }
        }
        if matches!(step, Step::Delete(_)) && is_not_found(&message) {
            return FileError::Continue; // o que já não existe não é erro
        }
        if let Some(mut inline) = job.on_error_inline.take() {
            inline.focus = true;
            self.toast(format!("Falha ao renomear pasta: {message}"));
            self.inline_folder_name = Some(inline);
            job.steps.clear();
            return FileError::Stop;
        }
        if let Some(mut prompt) = job.on_error_prompt.take() {
            prompt.error = Some(message);
            self.file_prompt = Some(prompt);
            job.steps.clear();
            return FileError::Stop;
        }
        job.issues.push(format!("{}: {message}", step_label(step)));
        FileError::Continue
    }

    fn finish_file_job(&mut self, job: FileJob) {
        if job.refresh {
            self.refresh_files();
        }
        if let Some(path) = job.select {
            self.file_sel = Some(path);
        }
        if let Some(inline) = job.inline {
            self.file_sel = Some(inline.path.clone());
            self.inline_folder_name = Some(inline);
        }
        if !job.issues.is_empty() {
            let label = job.error_label.as_deref().unwrap_or("colar");
            self.toast(format!("Falha ao {label} {} item(ns): {}", job.issues.len(), job.issues[0]));
        }
    }
    fn remove_cut_source(&mut self, source: &Path) {
        if let Some((paths, true)) = &mut self.file_clipboard {
            paths.retain(|path| path != source);
            if paths.is_empty() { self.file_clipboard = None; }
        }
    }

    pub(super) fn paste_file(&mut self) {
        let Some((sources, cut)) = self.file_clipboard.clone() else { return };
        let mut job = FileJob::new();
        job.refresh = true;
        job.paste = true;
        job.error_label = Some("colar".into());
        for source in sources {
            let Some(name) = source.file_name() else { continue };
            let destination = self.cwd.join(name);
            if self.same_or_inside(&source, &destination) {
                job.issues.push(format!("{}: escolha um destino diferente da origem.", source.display()));
                continue;
            }
            if cut {
                if let Err(error) = self.check_open_scripts(&source) {
                    job.issues.push(format!("{}: {error}", source.display()));
                    continue;
                }
                job.steps.push_back(Step::Move { from: source, to: destination });
            } else {
                job.steps.push_back(Step::Copy { from: source, to: destination });
            }
        }
        self.file_job = Some(job);
        self.run_file_job();
    }

    /// Recusar colar uma pasta dentro dela mesma. No desktop usa os caminhos canônicos, como antes.
    fn same_or_inside(&self, source: &Path, destination: &Path) -> bool {
        if self.platform.is_web() {
            return self.cwd == source || self.cwd.starts_with(source) || destination == source;
        }
        let Ok(parent) = self.cwd.canonicalize() else { return false };
        let Ok(root) = source.canonicalize() else { return false };
        parent.starts_with(&root) || destination.canonicalize().is_ok_and(|destination| destination == root)
    }

    pub(super) fn change_search_path(&mut self, folder: &Path, add: bool, recursive: bool) {
        let Some(kernel) = self.active.as_ref().filter(|k| self.status(k) == super::KStatus::Idle && !self.busy(k)) else { return };
        let lang = self.lang_of(kernel);
        let quoted = crate::lang::quote_for(lang, &folder.to_string_lossy());
        let code = match lang {
            super::Lang::Python => {
                let dirs = if recursive {
                    format!("[folder for folder, _, _ in __import__('os').walk({quoted})]")
                } else { format!("[{quoted}]") };
                let path = "__import__('sys').path";
                if add {
                    format!("{path}[:0] = [folder for folder in {dirs} if folder not in {path}]")
                } else {
                    format!("{path}[:] = (lambda removed: [entry for entry in {path} if entry not in removed])(set({dirs}))")
                }
            }
            super::Lang::Julia => {
                let dirs = if recursive {
                    format!("[item[1] for item in walkdir({quoted})]")
                } else { format!("[{quoted}]") };
                if add {
                    format!("prepend!(LOAD_PATH, filter(dir -> !(dir in LOAD_PATH), {dirs}));")
                } else {
                    format!("let dirs = Set({dirs}); filter!(dir -> !(dir in dirs), LOAD_PATH); end;")
                }
            }
            _ => return,
        };
        self.run_active(&code, Some(if add { "% adicionar pasta ao caminho" } else { "% remover pasta do caminho" }.into()));
        self.file_view.search_paths = None;
        self.file_view.paths_requested = false;
    }

    /// Saída do `git` na pasta atual: direta no desktop, pelo servidor no navegador.
    fn git_output(&mut self, args: &[&str]) {
        let dir = self.cwd.clone();
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
        match self.platform.git(&dir, &args) {
            crate::platform::Reply::Ready(Ok(output)) | crate::platform::Reply::Ready(Err(output)) => {
                self.file_view.git_output = Some(output);
            }
            crate::platform::Reply::Pending(id) => {
                self.platform_actions.insert(id, Box::new(|app, result| match result {
                    crate::platform::PlatformResult::Git { output } => app.file_view.git_output = Some(output),
                    crate::platform::PlatformResult::Error { message, .. } => app.file_view.git_output = Some(message),
                    _ => {}
                }));
            }
        }
    }

    pub(super) fn open_file_external(&mut self, path: &Path, reveal: bool) {
        let mut command = if reveal && cfg!(target_os = "linux") {
            let mut uri = String::from("file://");
            for byte in path.as_os_str().as_encoded_bytes() {
                if byte.is_ascii_alphanumeric() || matches!(*byte, b'/' | b'-' | b'_' | b'.' | b'~') {
                    uri.push(char::from(*byte));
                } else {
                    use std::fmt::Write;
                    let _ = write!(uri, "%{byte:02X}");
                }
            }
            let mut command = std::process::Command::new("gdbus");
            command.args(["call", "--session", "--dest", "org.freedesktop.FileManager1",
                "--object-path", "/org/freedesktop/FileManager1", "--method",
                "org.freedesktop.FileManager1.ShowItems", &format!("['{uri}']"), ""]);
            command
        } else if cfg!(target_os = "macos") {
            let mut command = std::process::Command::new("open");
            if reveal { command.arg("-R"); }
            command.arg(path);
            command
        } else if cfg!(target_os = "windows") {
            let mut command = std::process::Command::new("explorer.exe");
            if reveal { command.arg(format!("/select,{}", path.display())); }
            else { command.arg(path); }
            command
        } else {
            let mut command = std::process::Command::new("xdg-open");
            command.arg(path);
            command
        };
        match command.spawn() {
            Ok(mut child) => { std::thread::spawn(move || { let _ = child.wait(); }); }
            Err(error) => self.toast(format!("Não foi possível abrir o item: {error}")),
        }
    }

    /// Envia arquivos de fora da pasta (só no navegador): escolhe no sistema e grava no projeto.
    pub(super) fn upload_files(&mut self) {
        if let Err(error) = self.platform.upload(&self.cwd.clone()) {
            self.toast(format!("Falha ao enviar arquivos: {error}"));
        }
    }

    /// Baixa o arquivo do projeto pelo navegador (só na web).
    pub(super) fn download_file(&mut self, path: PathBuf) {
        if let Err(error) = self.platform.download(&path) {
            self.toast(format!("Falha ao baixar {}: {error}", path.display()));
        }
    }

    pub(super) fn open_current_folder(&mut self) {
        let mut command = if cfg!(target_os = "windows") {
            std::process::Command::new("explorer.exe")
        } else if cfg!(target_os = "macos") {
            std::process::Command::new("open")
        } else {
            std::process::Command::new("xdg-open")
        };
        match command.arg(&self.cwd).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || { let _ = child.wait(); });
            }
            Err(error) => self.toast(format!("Falha ao abrir a pasta: {error}")),
        }
    }

    pub(super) fn file_action_targets(&self, target: &Path) -> Vec<PathBuf> {
        if !self.file_selection.contains(target) {
            return vec![target.to_path_buf()];
        }
        self.file_selection.iter().filter(|path| {
            !self.file_selection.iter().any(|parent| parent != *path && path.starts_with(parent))
        }).cloned().collect()
    }

    pub(super) fn folder_context_menu(&mut self, ui: &mut egui::Ui) {
        if ui.add_enabled(self.open_external_ok(), egui::Button::new("Open Current Folder in File Manager"))
            .on_disabled_hover_text("Abrir no sistema não existe no navegador.")
            .clicked()
        {
            self.open_current_folder();
            ui.close();
        }
        if self.platform.is_web() {
            if ui.button("Enviar arquivo…").on_hover_text("Trazer um arquivo de fora da pasta para o projeto").clicked() {
                self.upload_files();
                ui.close();
            }
        }
        if ui.button("Refresh").clicked() {
            self.refresh_files();
            ui.close();
        }
        if ui.add_enabled(self.file_clipboard.is_some(), egui::Button::new("Paste")).clicked() {
            self.paste_file();
            ui.close();
        }
        ui.separator();
        self.new_file_menu(ui);
        ui.separator();
        ui.menu_button("Source Control", |ui| {
            for (label, args) in [
                ("Git Status", &["status", "--short", "--branch"][..]),
                ("Git History", &["log", "-20", "--oneline"][..]),
            ] {
                if ui.add_enabled(self.git_ok(), egui::Button::new(label))
                    .on_disabled_hover_text("Git não está disponível nesta plataforma.")
                    .clicked()
                {
                    self.git_output(args);
                    ui.close();
                }
            }
        });
        ui.separator();
        let lang = self.active_lang();
        let ready = self.active.as_ref().is_some_and(|k| self.status(k) == super::KStatus::Idle && !self.busy(k));
        let path_supported = matches!(lang, super::Lang::Python | super::Lang::Julia);
        if ui.add_enabled(ready && path_supported, egui::Button::new("Add Current Folder to Path"))
            .on_disabled_hover_text("Disponível com um kernel Python ou Julia pronto.").clicked()
        {
            self.change_search_path(&self.cwd.clone(), true, false);
            ui.close();
        }
        ui.add_enabled_ui(ready && path_supported, |ui| {
            ui.menu_button("Search Path", |ui| {
                for (label, add, recursive) in [
                    ("Add with Subfolders", true, true),
                    ("Remove Current Folder", false, false),
                    ("Remove with Subfolders", false, true),
                ] {
                    if ui.button(label).clicked() {
                        self.change_search_path(&self.cwd.clone(), add, recursive);
                        ui.close();
                    }
                }
            });
        });
        if ui.add_enabled(ready && path_supported, egui::Checkbox::new(&mut self.file_view.mark_off_path, "Indicate Files Not on Path")).changed() {
            self.file_view.search_paths = None;
            self.file_view.paths_requested = false;
        }
        ui.separator();
        ui.menu_button("Show", |ui| {
            if ui.checkbox(&mut self.file_view.hidden, "Arquivos ocultos").changed() {
                self.refresh_files();
            }
            let mut show_size = !self.file_view.hide_size;
            if ui.checkbox(&mut show_size, "Coluna de tamanho").changed() {
                self.file_view.hide_size = !show_size;
            }
        });
        ui.menu_button("Views", |ui| {
            let pinned = self.pinned_folders.contains(&self.cwd);
            if ui.button(if pinned { "Remove Current View" } else { "Add Current Folder as View" }).clicked() {
                self.toggle_pinned_folder(self.cwd.clone());
                ui.close();
            }
            ui.separator();
            for path in &self.pinned_folders {
                let label = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                if ui.add_enabled(path.is_dir(), egui::Button::new(label)).on_hover_text(path.display().to_string()).clicked() {
                    self.actions.push(super::Action::ChangeDir(path.clone()));
                    ui.close();
                }
            }
        });
        ui.menu_button("Sort By", |ui| {
            ui.radio_value(&mut self.file_view.sort_by_size, false, "Nome");
            ui.radio_value(&mut self.file_view.sort_by_size, true, "Tamanho");
            ui.separator();
            ui.radio_value(&mut self.file_view.descending, false, "Crescente");
            ui.radio_value(&mut self.file_view.descending, true, "Decrescente");
        });
        ui.menu_button("Group By", |ui| {
            ui.radio_value(&mut self.file_view.group_by_type, false, "Sem agrupamento");
            ui.radio_value(&mut self.file_view.group_by_type, true, "Tipo");
        });
    }

    pub(super) fn git_output_window(&mut self, ctx: &egui::Context) {
        let Some(output) = &self.file_view.git_output else { return };
        let mut open = true;
        egui::Window::new("Controle de versão").open(&mut open).show(ctx, |ui| {
            egui::ScrollArea::both().max_height(400.0).show(ui, |ui| {
                ui.monospace(output);
            });
        });
        if !open {
            self.file_view.git_output = None;
        }
    }
}

fn step_label(step: &Step) -> String {
    match step {
        Step::CreateFile(path) | Step::CreateDir(path) | Step::Delete(path) => path.display().to_string(),
        Step::Rename { from, .. } => from.display().to_string(),
        Step::Copy { from, .. } | Step::Move { from, .. } | Step::Replace { from, .. } => from.display().to_string(),
        Step::CheckDestination { to, .. } | Step::CheckSource { to, .. } => to.display().to_string(),
    }
}

fn is_exists(message: &str) -> bool {
    message.contains("já existe") || message.contains("File exists") || message.contains("os error 17")
}

fn is_not_found(message: &str) -> bool {
    message.contains("não encontrado") || message.contains("not found") || message.contains("No such file") || message.contains("os error 2")
}

/// Resultado do tratamento de uma falha.
enum FileError {
    /// a fila continua no próximo passo
    Continue,
    /// a fila terminou (prompt devolvido ou erro mostrado)
    Stop,
    /// antes de substituir, confere o destino e a origem
    ReplaceCheck { from: PathBuf, to: PathBuf, cut: bool },
}

impl FileView {
    /// Clique no cabeçalho: escolhe a coluna em ordem crescente; na mesma coluna, inverte.
    pub(super) fn sort_by(&mut self, size: bool) {
        self.descending = self.sort_by_size == size && !self.descending;
        self.sort_by_size = size;
    }

    /// Pastas sempre antes dos arquivos; a ordem escolhida vale dentro de cada grupo.
    pub(super) fn sort(&self, entries: &mut [super::FileEntry]) {
        entries.sort_by_cached_key(|entry| {
            let size = if self.sort_by_size && !entry.is_dir { entry.size } else { 0 };
            (size, entry.name.to_lowercase())
        });
        if self.descending {
            entries.reverse();
        }
        entries.sort_by_key(|entry| !entry.is_dir);
    }
}

#[derive(Default)]
pub(super) struct FileView {
    pub(super) expanded: std::collections::HashSet<PathBuf>,
    pub(super) children: std::collections::HashMap<PathBuf, Result<Vec<super::FileEntry>, String>>,
    pub hidden: bool,
    pub hide_size: bool,
    pub sort_by_size: bool,
    pub descending: bool,
    pub group_by_type: bool,
    pub mark_off_path: bool,
    pub paths_requested: bool,
    pub search_paths: Option<Vec<String>>,
    pub last_refresh: Option<Instant>,
    git_output: Option<String>,
}

impl MATCraft {
    pub(super) fn toggle_pinned_folder(&mut self, folder: PathBuf) {
        if self.pinned_folders.contains(&folder) {
            self.pinned_folders.retain(|path| path != &folder);
        } else {
            self.pinned_folders.push(folder);
        }
        self.save_state();
    }
}

#[cfg(test)]
mod sort_tests {
    use super::FileView;

    #[test]
    fn folders_come_first_and_the_header_toggles_the_order() {
        let entry = |name: &str, is_dir: bool, size: u64| super::super::FileEntry {
            path: name.into(), is_dir, expandable: is_dir, size, modified: None, name: name.into(),
        };
        let mut entries = vec![entry("b.m", false, 1), entry("videos", true, 0), entry("A.m", false, 9), entry("Desktop", true, 0)];
        let mut view = FileView::default();
        let mut names = |view: &FileView| {
            view.sort(&mut entries);
            entries.iter().map(|entry| entry.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names(&view), ["Desktop", "videos", "A.m", "b.m"]);
        view.sort_by(false);
        assert_eq!(names(&view), ["videos", "Desktop", "b.m", "A.m"]);
        view.sort_by(true);
        assert!(!view.descending);
        assert_eq!(names(&view), ["Desktop", "videos", "b.m", "A.m"]);
    }
}
