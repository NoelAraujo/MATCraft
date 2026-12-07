// SPDX-License-Identifier: AGPL-3.0-or-later
//! Implementação dos pedidos de plataforma (`wire::platform`) no servidor local.
//! Tudo é relativo à pasta do projeto e passa pela mesma validação de `super::project_file`:
//! `..`, caminho absoluto e link que sai da pasta são recusados. Erro de disco vira evento, não fecha a sessão.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use tokio::sync::broadcast;
use wire::platform::{
    Capabilities, EnvironmentInfo, FileEntry, PlatformEvent, PlatformRequest, SearchHit, SearchOptions,
};
use wire::Envelope;

use super::{new_id, project_file, MAX_PROJECT_FILE};

/// Quantidade de ocorrências por parte enviada ao navegador.
const SEARCH_BATCH: usize = 50;
/// Tetos da busca, para não varrer uma pasta enorme por acidente.
const MAX_SEARCH_RESULTS: u64 = 10_000;
const MAX_SEARCH_FILE: u64 = 2 * 1024 * 1024;
const MAX_STATE: u64 = 4 * 1024 * 1024;
const SKIP_DIRS: [&str; 8] = ["node_modules", "target", "dist", "__pycache__", "venv", "build", "site-packages", ".git"];

/// O que o servidor guarda para a interface web. Fica separado do `state.json` do desktop.
pub(super) struct Platform {
    project: PathBuf,
    state_file: PathBuf,
    /// buscas em andamento, por `token`
    active: Arc<Mutex<HashSet<u64>>>,
    /// buscas que o cliente pediu para cancelar
    cancelled: Arc<Mutex<HashSet<u64>>>,
}

impl Platform {
    pub(super) fn new(project: PathBuf, state_file: PathBuf) -> Self {
        Platform {
            project,
            state_file,
            active: Arc::new(Mutex::new(HashSet::new())),
            cancelled: Arc::new(Mutex::new(HashSet::new())),
        }
    }

    /// Executa um pedido. Os eventos prontos voltam como texto para o socket;
    /// a busca é respondida depois, pelas partes enviadas em `events`.
    pub(super) fn dispatch(
        &self,
        request: PlatformRequest,
        id: &str,
        session: &str,
        events: &broadcast::Sender<String>,
    ) -> Vec<String> {
        match request {
            PlatformRequest::ListDir { path, show_hidden } => {
                self.reply(id, session, "list_dir", list_dir(&self.project, &path, show_hidden))
            }
            PlatformRequest::Read { path, max_bytes } => self.reply(id, session, "read", read_file(&self.project, &path, max_bytes)),
            PlatformRequest::Write { path, content } => self.reply(id, session, "write", write_file(&self.project, &path, &content)),
            PlatformRequest::CreateFile { path } => self.reply(id, session, "create_file", create_file(&self.project, &path)),
            PlatformRequest::CreateDir { path } => self.reply(id, session, "create_dir", create_dir(&self.project, &path)),
            PlatformRequest::Copy { from, to } => self.reply(id, session, "copy", copy(&self.project, &from, &to)),
            PlatformRequest::Move { from, to } => self.reply(id, session, "move", move_entry(&self.project, &from, &to)),
            PlatformRequest::Rename { path, name } => self.reply(id, session, "rename", rename(&self.project, &path, &name)),
            PlatformRequest::Delete { path } => self.reply(id, session, "delete", delete(&self.project, &path)),
            PlatformRequest::Replace { from, to } => self.reply(id, session, "replace", replace(&self.project, &from, &to)),
            PlatformRequest::Stat { path } => self.reply(id, session, "stat", stat(&self.project, &path)),
            PlatformRequest::Git { path, args } => self.reply(id, session, "git", git_output(&self.project, &path, &args)),
            PlatformRequest::Search { token, path, query, options } => {
                self.start_search(token, path, query, options, id, session, events)
            }
            PlatformRequest::CancelSearch { token } => self.cancel_search(token, id, session),
            PlatformRequest::ReadState => {
                let event = match self.read_state() {
                    Ok(event) => event,
                    Err(message) => PlatformEvent::Error { op: "read_state".into(), message },
                };
                vec![frame(session, id, event)]
            }
            PlatformRequest::WriteState { content } => {
                let event = match self.write_state(&content) {
                    Ok(bytes) => PlatformEvent::StateSaved { bytes },
                    Err(message) => PlatformEvent::Error { op: "write_state".into(), message },
                };
                vec![frame(session, id, event)]
            }
            PlatformRequest::Environment => vec![frame(session, id, PlatformEvent::Environment(environment(&self.project)))],
        }
    }

    fn reply(&self, id: &str, session: &str, op: &str, result: Result<PlatformEvent, String>) -> Vec<String> {
        let event = result.unwrap_or_else(|message| PlatformEvent::Error { op: op.to_string(), message });
        vec![frame(session, id, event)]
    }

    fn start_search(
        &self,
        token: u64,
        path: String,
        query: String,
        options: SearchOptions,
        id: &str,
        session: &str,
        events: &broadcast::Sender<String>,
    ) -> Vec<String> {
        let failed = |message: String| {
            vec![frame(
                session,
                id,
                PlatformEvent::SearchResults { token, hits: Vec::new(), done: true, cancelled: false, error: Some(message) },
            )]
        };
        if query.is_empty() {
            return failed("busca vazia".into());
        }
        let start = match resolve(&self.project, &path, false) {
            Ok(path) => path,
            Err(message) => return failed(message),
        };
        let pattern = match search_pattern(&query, &options) {
            Ok(pattern) => pattern,
            Err(message) => return failed(message),
        };
        if !self.active.lock().expect("buscas").insert(token) {
            return failed("já existe uma busca com esse token".into());
        }
        self.cancelled.lock().expect("buscas canceladas").remove(&token);

        let project = self.project.clone();
        let active = self.active.clone();
        let cancelled = self.cancelled.clone();
        let id = id.to_string();
        let session = session.to_string();
        let events = events.clone();
        tokio::task::spawn_blocking(move || {
            // Cada parte sai durante a varredura: a interface já mostra os primeiros resultados sem
            // esperar a pasta inteira. O cancelamento é consultado antes de cada arquivo e de cada linha.
            let mut emit_part = |hits: Vec<SearchHit>| {
                send_event(
                    &events,
                    &session,
                    &id,
                    PlatformEvent::SearchResults { token, hits, done: false, cancelled: false, error: None },
                );
            };
            let (_, mut was_cancelled) = collect_search(&project, &start, &pattern, &options, token, &cancelled, &mut emit_part);
            {
                // A remoção do token e a consulta ao cancelamento acontecem sob a mesma trava
                // de `active`, na mesma ordem usada por `cancel_search`.
                let mut running = active.lock().expect("buscas");
                running.remove(&token);
                was_cancelled |= cancelled.lock().expect("buscas canceladas").remove(&token);
            }
            send_event(
                &events,
                &session,
                &id,
                PlatformEvent::SearchResults { token, hits: Vec::new(), done: true, cancelled: was_cancelled, error: None },
            );
        });
        Vec::new()
    }

    fn cancel_search(&self, token: u64, id: &str, session: &str) -> Vec<String> {
        let running = self.active.lock().expect("buscas");
        if running.contains(&token) {
            self.cancelled.lock().expect("buscas canceladas").insert(token);
            return Vec::new();
        }
        drop(running);
        vec![frame(
            session,
            id,
            PlatformEvent::SearchResults { token, hits: Vec::new(), done: true, cancelled: true, error: None },
        )]
    }

    fn read_state(&self) -> Result<PlatformEvent, String> {
        match fs::metadata(&self.state_file) {
            Ok(meta) if meta.len() > MAX_STATE => return Err("estado grande demais".into()),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(PlatformEvent::State { content: None });
            }
            Err(error) => return Err(format!("não foi possível ler o estado: {error}")),
        }
        match fs::read_to_string(&self.state_file) {
            Ok(content) => Ok(PlatformEvent::State { content: Some(content) }),
            Err(error) => Err(format!("não foi possível ler o estado: {error}")),
        }
    }

    fn write_state(&self, content: &str) -> Result<u64, String> {
        if content.len() as u64 > MAX_STATE {
            return Err("estado grande demais".into());
        }
        let parent = self.state_file.parent().ok_or_else(|| "caminho de estado inválido".to_string())?;
        fs::create_dir_all(parent).map_err(|error| format!("não foi possível criar a pasta de estado: {error}"))?;
        let tmp = parent.join(format!(".state-{}", new_id()));
        fs::write(&tmp, content.as_bytes()).map_err(|error| {
            let _ = fs::remove_file(&tmp);
            format!("não foi possível gravar o estado: {error}")
        })?;
        fs::rename(&tmp, &self.state_file).map_err(|error| {
            let _ = fs::remove_file(&tmp);
            format!("não foi possível gravar o estado: {error}")
        })?;
        Ok(content.len() as u64)
    }
}

fn frame(session: &str, id: &str, event: PlatformEvent) -> String {
    serde_json::to_string(&Envelope::tagged(id, session, event))
        .unwrap_or_else(|_| r#"{"v":1,"id":"","session":"","body":{"event":"error","op":"","message":"evento ilegível"}}"#.to_string())
}

fn send_event(events: &broadcast::Sender<String>, session: &str, id: &str, event: PlatformEvent) {
    if let Ok(json) = serde_json::to_string(&Envelope::tagged(id, session, event)) {
        let _ = events.send(json);
    }
}

/// Reaproveita a validação de caminho da API HTTP. O `StatusCode` original não interessa aqui:
/// para o socket, todo caminho recusado vira uma mensagem legível.
fn resolve(root: &Path, rel: &str, create: bool) -> Result<PathBuf, String> {
    project_file(root, rel, create).map_err(|_| "caminho fora da pasta do projeto".to_string())
}

/// Para operações sobre o próprio item (apagar, mover, renomear, consultar): um link é o link,
/// não o destino dele. A validação continua a mesma de `resolve`; só o último trecho não é seguido.
fn resolve_item(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let followed = resolve(root, rel, false)?;
    let relative = Path::new(rel.trim_matches('/'));
    let Some(name) = relative.file_name() else { return Ok(followed) };
    let parent = relative.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    Ok(resolve(root, &parent, false)?.join(name))
}

fn label(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

fn entry(root: &Path, path: &Path) -> io::Result<FileEntry> {
    let meta = fs::symlink_metadata(path)?;
    Ok(FileEntry {
        name: path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        path: label(root, path),
        is_dir: meta.is_dir(),
        size: meta.len(),
        modified: meta.modified().ok().and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()),
        is_symlink: meta.file_type().is_symlink(),
    })
}

fn list_dir(root: &Path, rel: &str, show_hidden: bool) -> Result<PlatformEvent, String> {
    let dir = resolve(root, rel, false)?;
    if !dir.is_dir() {
        return Err("não é uma pasta".into());
    }
    let entries = fs::read_dir(&dir).map_err(|error| format!("não foi possível listar a pasta: {error}"))?;
    let mut rows = Vec::new();
    for item in entries.flatten() {
        let name = item.file_name();
        if !show_hidden && name.to_string_lossy().starts_with('.') {
            continue;
        }
        if let Ok(row) = entry(root, &item.path()) {
            rows.push(row);
        }
    }
    rows.sort_by_cached_key(|row| (!row.is_dir, row.name.to_lowercase()));
    Ok(PlatformEvent::Listed { path: label(root, &dir), entries: rows })
}

fn read_file(root: &Path, rel: &str, max_bytes: Option<u64>) -> Result<PlatformEvent, String> {
    let path = resolve(root, rel, false)?;
    if path.is_dir() {
        return Err("é uma pasta".into());
    }
    let limit = max_bytes.unwrap_or(MAX_PROJECT_FILE as u64).min(MAX_PROJECT_FILE as u64) as usize;
    let file = File::open(&path).map_err(|error| format!("não foi possível ler o arquivo: {error}"))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("não foi possível ler o arquivo: {error}"))?;
    let truncated = bytes.len() > limit;
    if truncated {
        bytes.truncate(limit);
        // não cortar um caractere UTF-8 ao meio
        while !bytes.is_empty() && std::str::from_utf8(&bytes).is_err() {
            bytes.pop();
        }
    }
    if bytes.contains(&0) {
        return Err("arquivo binário".into());
    }
    let content = String::from_utf8(bytes).map_err(|_| "não é texto UTF-8".to_string())?;
    let bytes = content.len() as u64;
    Ok(PlatformEvent::Read { path: label(root, &path), content, truncated, bytes })
}

fn write_file(root: &Path, rel: &str, content: &str) -> Result<PlatformEvent, String> {
    if rel.trim_matches('/').is_empty() {
        return Err("caminho fora da pasta do projeto".into());
    }
    if content.len() > MAX_PROJECT_FILE {
        return Err("arquivo grande demais".into());
    }
    let path = resolve(root, rel, true)?;
    if path.is_dir() {
        return Err("é uma pasta".into());
    }
    let parent = path.parent().ok_or_else(|| "caminho fora da pasta do projeto".to_string())?;
    let tmp = parent.join(format!(".matcraft-{}", new_id()));
    fs::write(&tmp, content.as_bytes()).map_err(|error| {
        let _ = fs::remove_file(&tmp);
        format!("não foi possível gravar: {error}")
    })?;
    fs::rename(&tmp, &path).map_err(|error| {
        let _ = fs::remove_file(&tmp);
        format!("não foi possível gravar: {error}")
    })?;
    Ok(PlatformEvent::Written { path: label(root, &path), bytes: content.len() as u64 })
}

fn create_file(root: &Path, rel: &str) -> Result<PlatformEvent, String> {
    if rel.trim_matches('/').is_empty() {
        return Err("caminho fora da pasta do projeto".into());
    }
    let path = resolve(root, rel, true)?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => "já existe".to_string(),
            _ => format!("não foi possível criar o arquivo: {error}"),
        })?;
    Ok(PlatformEvent::Created { path: label(root, &path), dir: false })
}

fn create_dir(root: &Path, rel: &str) -> Result<PlatformEvent, String> {
    if rel.trim_matches('/').is_empty() {
        return Err("caminho fora da pasta do projeto".into());
    }
    let path = resolve(root, rel, true)?;
    fs::create_dir(&path).map_err(|error| match error.kind() {
        io::ErrorKind::AlreadyExists => "já existe".to_string(),
        _ => format!("não foi possível criar a pasta: {error}"),
    })?;
    Ok(PlatformEvent::Created { path: label(root, &path), dir: true })
}

fn copy(root: &Path, from: &str, to: &str) -> Result<PlatformEvent, String> {
    let source = resolve(root, from, false)?;
    let project = root.canonicalize().map_err(|_| "pasta do projeto indisponível".to_string())?;
    if source == project {
        return Err("não é possível copiar a própria pasta do projeto".into());
    }
    if resolve(root, to, false).is_ok() {
        return Err("já existe".into());
    }
    let target = resolve(root, to, true)?;
    if source.is_dir() && target.starts_with(&source) {
        return Err("o destino está dentro da origem".into());
    }
    copy_recursive(&source, &target).map_err(|error| {
        let _ = remove_entry(&target);
        format!("não foi possível copiar: {error}")
    })?;
    Ok(PlatformEvent::Copied { from: label(root, &source), to: label(root, &target) })
}

fn copy_recursive(source: &Path, target: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(source)?;
    if meta.is_dir() {
        fs::create_dir(target)?;
        for item in fs::read_dir(source)? {
            let item = item?;
            copy_recursive(&item.path(), &target.join(item.file_name()))?;
        }
        return Ok(());
    }
    if !meta.is_file() {
        return Err(io::Error::other("a cópia aceita apenas arquivos comuns e pastas"));
    }
    let mut input = File::open(source)?;
    let mut output = OpenOptions::new().write(true).create_new(true).open(target)?;
    io::copy(&mut input, &mut output).map(drop)
}

fn move_entry(root: &Path, from: &str, to: &str) -> Result<PlatformEvent, String> {
    let source = resolve_item(root, from)?;
    let project = root.canonicalize().map_err(|_| "pasta do projeto indisponível".to_string())?;
    if source == project {
        return Err("não é possível mover a própria pasta do projeto".into());
    }
    if resolve(root, to, false).is_ok() {
        return Err("já existe".into());
    }
    let target = resolve(root, to, true)?;
    if source.is_dir() && target.starts_with(&source) {
        return Err("o destino está dentro da origem".into());
    }
    match fs::rename(&source, &target) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            // Entre sistemas de arquivos diferentes: copia e remove a origem.
            copy_recursive(&source, &target).map_err(|error| {
                let _ = remove_entry(&target);
                format!("não foi possível mover: {error}")
            })?;
            remove_entry(&source).map_err(|error| {
                format!("cópia completa, mas não foi possível remover toda a origem: {error}")
            })?;
        }
        Err(error) => return Err(format!("não foi possível mover: {error}")),
    }
    Ok(PlatformEvent::Moved { from: label(root, &source), to: label(root, &target) })
}

/// Substitui o destino (arquivo comum) por uma cópia da origem, gravada primeiro num temporário.
fn replace(root: &Path, from: &str, to: &str) -> Result<PlatformEvent, String> {
    let source = resolve(root, from, false)?;
    let target = resolve(root, to, false)?;
    if !fs::symlink_metadata(&source).map(|meta| meta.is_file()).unwrap_or(false)
        || !fs::symlink_metadata(&target).map(|meta| meta.is_file()).unwrap_or(false)
    {
        return Err("a substituição só aceita arquivos comuns".into());
    }
    let parent = target.parent().ok_or_else(|| "caminho fora da pasta do projeto".to_string())?;
    let tmp = parent.join(format!(".matcraft-{}", new_id()));
    let result = (|| -> io::Result<()> {
        let mut input = File::open(&source)?;
        let mut output = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        io::copy(&mut input, &mut output)?;
        drop(output);
        fs::rename(&tmp, &target)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&tmp);
        return Err(format!("não foi possível substituir: {error}"));
    }
    Ok(PlatformEvent::Replaced { from: label(root, &source), to: label(root, &target) })
}

fn rename(root: &Path, rel: &str, name: &str) -> Result<PlatformEvent, String> {
    let source = resolve_item(root, rel)?;
    let project = root.canonicalize().map_err(|_| "pasta do projeto indisponível".to_string())?;
    if source == project {
        return Err("não é possível renomear a própria pasta do projeto".into());
    }
    let name = name.trim();
    let mut parts = Path::new(name).components();
    let valid = matches!(parts.next(), Some(Component::Normal(part)) if part == OsStr::new(name)) && parts.next().is_none();
    if !valid {
        return Err("informe apenas o nome do item".into());
    }
    let parent = source.parent().ok_or_else(|| "caminho fora da pasta do projeto".to_string())?;
    let target = parent.join(name);
    if target == source {
        return Ok(PlatformEvent::Renamed { from: label(root, &source), to: label(root, &target) });
    }
    if fs::symlink_metadata(&target).is_ok() {
        return Err("já existe".into());
    }
    fs::rename(&source, &target).map_err(|error| format!("não foi possível renomear: {error}"))?;
    Ok(PlatformEvent::Renamed { from: label(root, &source), to: label(root, &target) })
}

fn delete(root: &Path, rel: &str) -> Result<PlatformEvent, String> {
    let path = resolve_item(root, rel)?;
    let project = root.canonicalize().map_err(|_| "pasta do projeto indisponível".to_string())?;
    if path == project {
        return Err("não é possível apagar a própria pasta do projeto".into());
    }
    remove_entry(&path).map_err(|error| format!("não foi possível apagar: {error}"))?;
    Ok(PlatformEvent::Deleted { path: label(root, &path) })
}

fn remove_entry(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn stat(root: &Path, rel: &str) -> Result<PlatformEvent, String> {
    let path = resolve_item(root, rel)?;
    let row = entry(root, &path).map_err(|error| format!("não foi possível consultar: {error}"))?;
    Ok(PlatformEvent::Stat { path: label(root, &path), entry: row })
}

/// Corre `git` dentro do projeto, só com as linhas de comando exatas que o menu Source Control
/// oferece: opções soltas como `--output` ou `--no-index` escreveriam ou leriam fora da pasta.
/// O processo é do servidor; a página só recebe o texto.
fn git_output(root: &Path, rel: &str, args: &[String]) -> Result<PlatformEvent, String> {
    const ALLOWED: [&[&str]; 2] = [&["status", "--short", "--branch"], &["log", "-20", "--oneline"]];
    let dir = resolve(root, rel, false)?;
    if !dir.is_dir() {
        return Err("a pasta do git não é uma pasta".into());
    }
    if !ALLOWED.iter().any(|allowed| args.iter().map(String::as_str).eq(allowed.iter().copied())) {
        return Err(format!("comando git não permitido: {}", args.join(" ")));
    }
    let output = std::process::Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .current_dir(&dir)
        .output()
        .map_err(|error| format!("não foi possível executar o git: {error}"))?;
    let text = if output.status.success() {
        String::from_utf8_lossy(&output.stdout).into_owned()
    } else {
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    Ok(PlatformEvent::Git { output: text })
}

fn environment(root: &Path) -> EnvironmentInfo {
    environment_with(root, &kernel_core::discover())
}

fn environment_with(root: &Path, kernels: &[kernel_core::KernelSpec]) -> EnvironmentInfo {
    EnvironmentInfo {
        project: root.to_string_lossy().into_owned(),
        separator: std::path::MAIN_SEPARATOR.to_string(),
        // o desktop usa a linguagem do kernel padrão (`default_kernel`); aqui a mesma ordem
        language: default_language(kernels),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        capabilities: Capabilities {
            files: true,
            search: true,
            state: true,
            git: command_available("git"),
            // o navegador não abre aplicativos do sistema nem tem terminal/PTY
            open_external: false,
            terminal: false,
            native_dialogs: false,
        },
    }
}

/// A linguagem que o desktop escolheria ao abrir (`default_kernel`): Julia, Python ou R, nesta ordem,
/// entre os kernels instalados; sem nenhum deles, o primeiro kernel disponível. Vazio se não houver kernel.
fn default_language(kernels: &[kernel_core::KernelSpec]) -> String {
    const ORDER: [&str; 3] = ["julia", "python", "r"];
    let available = |language: &str| kernels.iter().find(|spec| spec.is_available() && spec.language.eq_ignore_ascii_case(language));
    ORDER
        .iter()
        .find_map(|language| available(language))
        .or_else(|| kernels.iter().find(|spec| spec.is_available()))
        .map(|spec| spec.language.clone())
        .unwrap_or_default()
}

fn command_available(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
}

fn search_pattern(query: &str, options: &SearchOptions) -> Result<regex::Regex, String> {
    let literal = regex::escape(query);
    let pattern = if options.whole_word { format!(r"\b{literal}\b") } else { literal };
    regex::RegexBuilder::new(&pattern)
        .case_insensitive(!options.case_sensitive)
        .build()
        .map_err(|error| format!("busca inválida: {error}"))
}

fn is_cancelled(cancelled: &Mutex<HashSet<u64>>, token: u64) -> bool {
    cancelled.lock().map_or(true, |set| set.contains(&token))
}

fn skip_dir(name: &str) -> bool {
    name.starts_with('.') || SKIP_DIRS.contains(&name)
}

fn extension_ok(path: &Path, extensions: &[String]) -> bool {
    if extensions.is_empty() {
        return true;
    }
    match path.extension().and_then(OsStr::to_str) {
        Some(actual) => extensions.iter().any(|ext| ext.trim_start_matches('.').eq_ignore_ascii_case(actual)),
        None => false,
    }
}

fn read_candidate(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if meta.len() > MAX_SEARCH_FILE {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes[..bytes.len().min(4096)].contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// Acumula ocorrências e entrega uma parte a `emit` a cada [`SEARCH_BATCH`], durante a varredura.
struct Batches<'a> {
    hits: Vec<SearchHit>,
    total: usize,
    max: usize,
    emit: &'a mut dyn FnMut(Vec<SearchHit>),
}

impl Batches<'_> {
    /// Guarda uma ocorrência. Devolve `false` quando o limite pedido foi atingido.
    fn push(&mut self, hit: SearchHit) -> bool {
        if self.total >= self.max {
            return false;
        }
        self.total += 1;
        self.hits.push(hit);
        if self.hits.len() >= SEARCH_BATCH {
            self.flush();
        }
        self.total < self.max
    }

    fn flush(&mut self) {
        if !self.hits.is_empty() {
            (self.emit)(std::mem::take(&mut self.hits));
        }
    }

    fn full(&self) -> bool {
        self.total >= self.max
    }
}

/// Varre a pasta (ou o arquivo) de `start`, em ordem determinística, entregando cada parte de
/// `SEARCH_BATCH` ocorrências a `emit` enquanto varre. A trava de cancelamento é consultada antes
/// de cada arquivo e de cada linha; ao cancelar, o restante da varredura é abandonado.
fn collect_search(
    root: &Path,
    start: &Path,
    pattern: &regex::Regex,
    options: &SearchOptions,
    token: u64,
    cancelled: &Mutex<HashSet<u64>>,
    emit: &mut dyn FnMut(Vec<SearchHit>),
) -> (usize, bool) {
    let max = options.max_results.clamp(1, MAX_SEARCH_RESULTS) as usize;
    let mut batches = Batches { hits: Vec::new(), total: 0, max, emit };
    let mut was_cancelled = false;
    if start.is_file() {
        if extension_ok(start, &options.extensions) {
            search_file(root, start, pattern, options, &mut batches, cancelled, token, &mut was_cancelled);
        }
        batches.flush();
        return (batches.total, was_cancelled);
    }
    let mut dirs = vec![start.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        if is_cancelled(cancelled, token) {
            was_cancelled = true;
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        let mut items: Vec<_> = entries.flatten().collect();
        items.sort_by_key(|item| item.file_name());
        for item in items {
            if is_cancelled(cancelled, token) {
                was_cancelled = true;
                break;
            }
            let Ok(kind) = item.file_type() else { continue };
            let name = item.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if options.recursive && !skip_dir(&name) {
                    dirs.push(item.path());
                }
                continue;
            }
            if !kind.is_file() || !extension_ok(&item.path(), &options.extensions) {
                continue;
            }
            search_file(root, &item.path(), pattern, options, &mut batches, cancelled, token, &mut was_cancelled);
            if batches.full() || was_cancelled {
                break;
            }
        }
        if batches.full() || was_cancelled {
            break;
        }
    }
    batches.flush();
    (batches.total, was_cancelled)
}

#[allow(clippy::too_many_arguments)]
fn search_file(
    root: &Path,
    path: &Path,
    pattern: &regex::Regex,
    options: &SearchOptions,
    batches: &mut Batches,
    cancelled: &Mutex<HashSet<u64>>,
    token: u64,
    was_cancelled: &mut bool,
) {
    if options.include_names {
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        if pattern.is_match(&name) {
            if !batches.push(SearchHit { path: label(root, path), line: 0, text: name }) {
                return;
            }
        }
    }
    if options.name_only {
        return;
    }
    let Some(text) = read_candidate(path) else { return };
    for (index, line) in text.lines().enumerate() {
        if is_cancelled(cancelled, token) {
            *was_cancelled = true;
            return;
        }
        if pattern.is_match(line) {
            let hit = SearchHit {
                path: label(root, path),
                line: index as u64 + 1,
                text: line.trim().chars().take(240).collect(),
            };
            if !batches.push(hit) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        (dir, root)
    }

    fn event(result: Result<PlatformEvent, String>) -> PlatformEvent {
        result.expect("operação devia funcionar")
    }

    fn listed(event: PlatformEvent) -> (String, Vec<FileEntry>) {
        match event {
            PlatformEvent::Listed { path, entries } => (path, entries),
            other => panic!("esperava Listed: {other:?}"),
        }
    }

    #[test]
    fn delete_move_and_rename_act_on_the_link_and_not_on_its_target() {
        let (_guard, root) = setup();
        std::fs::create_dir(root.join("dados")).unwrap();
        std::fs::write(root.join("dados/a.m"), b"disp(1)\n").unwrap();
        for link in ["um", "dois", "tres"] {
            std::os::unix::fs::symlink(root.join("dados"), root.join(link)).unwrap();
        }
        assert!(matches!(event(stat(&root, "um")), PlatformEvent::Stat { entry, .. } if entry.is_symlink));
        event(delete(&root, "um"));
        event(rename(&root, "dois", "outro"));
        event(move_entry(&root, "tres", "movido"));
        assert!(root.join("dados/a.m").is_file(), "o destino do link tem de continuar no lugar");
        assert!(root.join("um").symlink_metadata().is_err());
        for link in ["outro", "movido"] {
            assert!(root.join(link).symlink_metadata().unwrap().file_type().is_symlink(), "{link}");
        }
    }

    #[test]
    fn list_dir_brings_metadata_and_hides_dot_files() {
        let (_guard, root) = setup();
        std::fs::write(root.join("a.m"), b"disp(1)\n").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join(".oculto"), b"x").unwrap();

        let (path, rows) = listed(event(list_dir(&root, "", false)));
        assert_eq!(path, "");
        let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["sub", "a.m"], "{rows:?}");
        assert!(rows[0].is_dir);
        assert_eq!(rows[1].size, 8);
        assert_eq!(rows[1].path, "a.m");
        assert!(rows[1].modified.is_some());

        let (_, rows) = listed(event(list_dir(&root, "", true)));
        assert!(rows.iter().any(|row| row.name == ".oculto"), "{rows:?}");
    }

    #[test]
    fn read_returns_text_and_respects_the_byte_limit() {
        let (_guard, root) = setup();
        std::fs::write(root.join("a.m"), "disp(1)\n").unwrap();
        std::fs::write(root.join("bin.dat"), [0u8, 1, 2]).unwrap();

        match event(read_file(&root, "a.m", None)) {
            PlatformEvent::Read { content, truncated, bytes, .. } => {
                assert_eq!(content, "disp(1)\n");
                assert!(!truncated);
                assert_eq!(bytes, 8);
            }
            other => panic!("esperava Read: {other:?}"),
        }
        match event(read_file(&root, "a.m", Some(5))) {
            PlatformEvent::Read { content, truncated, .. } => {
                assert_eq!(content, "disp(");
                assert!(truncated);
            }
            other => panic!("esperava Read: {other:?}"),
        }
        assert!(read_file(&root, "bin.dat", None).unwrap_err().contains("binário"));
        assert!(read_file(&root, "nao-existe.m", None).is_err());
    }

    #[test]
    fn write_is_atomic_and_does_not_leave_temporary_files() {
        let (_guard, root) = setup();
        std::fs::create_dir(root.join("sub")).unwrap();
        match event(write_file(&root, "sub/a.m", "disp(2)\n")) {
            PlatformEvent::Written { path, bytes } => {
                assert_eq!(path, "sub/a.m");
                assert_eq!(bytes, 8);
            }
            other => panic!("esperava Written: {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(root.join("sub/a.m")).unwrap(), "disp(2)\n");
        let leftovers: Vec<_> = std::fs::read_dir(root.join("sub"))
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(".matcraft-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn git_only_runs_the_subcommands_the_interface_offers() {
        let (_guard, root) = setup();
        assert!(git_output(&root, "", &["push".into()]).is_err());
        let status: Vec<String> = ["status", "--short", "--branch"].map(String::from).to_vec();
        assert!(git_output(&root, "..", &status).is_err());
        assert!(git_output(&root, "", &["diff".into(), "--output=/tmp/x".into()]).is_err());
        assert!(git_output(&root, "", &["log".into(), "-20".into(), "--oneline".into(), "--output=x".into()]).is_err());
        // Num projeto que não é repositório, o `git status` devolve o erro legível.
        match git_output(&root, "", &status) {
            Ok(PlatformEvent::Git { output }) => assert!(!output.is_empty()),
            other => panic!("esperava a saída do git: {other:?}"),
        }
    }

    #[test]
    fn create_file_and_folder_refuse_to_overwrite() {
        let (_guard, root) = setup();
        assert_eq!(event(create_file(&root, "novo.m")), PlatformEvent::Created { path: "novo.m".into(), dir: false });
        assert!(create_file(&root, "novo.m").unwrap_err().contains("já existe"));
        assert_eq!(event(create_dir(&root, "pasta")), PlatformEvent::Created { path: "pasta".into(), dir: true });
        assert!(create_dir(&root, "pasta").unwrap_err().contains("já existe"));
    }

    #[test]
    fn copy_move_rename_delete_and_stat_work_inside_the_project() {
        let (_guard, root) = setup();
        std::fs::create_dir(root.join("origem")).unwrap();
        std::fs::write(root.join("origem/a.m"), b"disp(1)\n").unwrap();

        event(copy(&root, "origem", "copia"));
        assert_eq!(std::fs::read_to_string(root.join("copia/a.m")).unwrap(), "disp(1)\n");
        assert!(copy(&root, "origem", "copia").unwrap_err().contains("já existe"));

        event(move_entry(&root, "copia", "movida"));
        assert!(root.join("movida/a.m").is_file());
        assert!(!root.join("copia").exists());

        event(rename(&root, "movida/a.m", "b.m"));
        assert!(root.join("movida/b.m").is_file());
        assert!(rename(&root, "movida/b.m", "../fuga.m").unwrap_err().contains("nome"));

        match event(stat(&root, "movida/b.m")) {
            PlatformEvent::Stat { path, entry } => {
                assert_eq!(path, "movida/b.m");
                assert_eq!(entry.name, "b.m");
                assert!(!entry.is_dir);
            }
            other => panic!("esperava Stat: {other:?}"),
        }

        event(delete(&root, "movida"));
        assert!(!root.join("movida").exists());
    }

    #[test]
    fn delete_never_removes_the_project_folder() {
        let (_guard, root) = setup();
        let error = delete(&root, "").unwrap_err();
        assert!(error.contains("pasta do projeto"), "{error}");
        assert!(root.is_dir());
        assert!(delete(&root, ".").is_err());
        assert!(root.is_dir());
    }

    #[test]
    fn parent_absolute_and_symlink_escape_are_refused_everywhere() {
        let (_project, root) = setup();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(root.join("a.m"), b"disp(1)\n").unwrap();
        std::fs::write(outside.path().join("segredo.txt"), b"segredo").unwrap();
        std::os::unix::fs::symlink(outside.path().join("segredo.txt"), root.join("fuga.m")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("fora")).unwrap();
        let absolute = outside.path().join("abs.m").to_string_lossy().into_owned();

        for bad in ["../a.m", "fuga.m", "fora/segredo.txt", &absolute] {
            assert!(list_dir(&root, bad, false).is_err(), "list_dir aceitou {bad}");
            assert!(read_file(&root, bad, None).is_err(), "read aceitou {bad}");
            assert!(write_file(&root, bad, "x").is_err(), "write aceitou {bad}");
            assert!(create_file(&root, bad).is_err(), "create_file aceitou {bad}");
            assert!(create_dir(&root, bad).is_err(), "create_dir aceitou {bad}");
            assert!(stat(&root, bad).is_err(), "stat aceitou {bad}");
            assert!(delete(&root, bad).is_err(), "delete aceitou {bad}");
            assert!(copy(&root, "a.m", bad).is_err(), "copy aceitou destino {bad}");
            assert!(move_entry(&root, "a.m", bad).is_err(), "move aceitou destino {bad}");
            assert!(copy(&root, bad, "novo.m").is_err(), "copy aceitou origem {bad}");
            assert!(move_entry(&root, bad, "novo.m").is_err(), "move aceitou origem {bad}");
            assert!(rename(&root, bad, "novo.m").is_err(), "rename aceitou origem {bad}");
        }
        assert!(root.join("a.m").is_file());
        assert!(root.join("fuga.m").is_symlink());
        assert!(!outside.path().join("novo.m").exists());
        assert!(!outside.path().join("abs.m").exists());
    }

    #[test]
    fn copy_and_move_refuse_to_put_a_folder_inside_itself() {
        let (_guard, root) = setup();
        std::fs::create_dir(root.join("origem")).unwrap();
        let error = copy(&root, "origem", "origem/dentro").unwrap_err();
        assert!(error.contains("dentro da origem"), "{error}");
        let error = move_entry(&root, "origem", "origem/dentro").unwrap_err();
        assert!(error.contains("dentro da origem"), "{error}");
    }

    fn search(root: &Path, query: &str, options: SearchOptions, token: u64, cancelled: &Mutex<HashSet<u64>>) -> (Vec<SearchHit>, bool) {
        let pattern = search_pattern(query, &options).unwrap();
        let mut hits = Vec::new();
        let (_, was_cancelled) = collect_search(root, root, &pattern, &options, token, cancelled, &mut |part| hits.extend(part));
        (hits, was_cancelled)
    }

    #[test]
    fn search_matches_names_and_contents_and_respects_the_limit() {
        let (_guard, root) = setup();
        std::fs::write(root.join("alfa.m"), "primeira\nsegunda alvo\nterceira\n").unwrap();
        std::fs::write(root.join("alvo.txt"), "nada\n").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/alvo2.m"), "alvo\n").unwrap();

        let options = SearchOptions { max_results: 10, ..SearchOptions::default() };
        let (hits, cancelled) = search(&root, "alvo", options.clone(), 1, &Mutex::new(HashSet::new()));
        assert!(!cancelled);
        assert_eq!(hits.len(), 4, "{hits:?}");
        assert!(hits.iter().any(|hit| hit.path == "alfa.m" && hit.line == 2 && hit.text == "segunda alvo"));
        assert!(hits.iter().any(|hit| hit.path == "sub/alvo2.m" && hit.line == 1));
        assert!(hits.iter().any(|hit| hit.path == "alvo.txt" && hit.line == 0 && hit.text == "alvo.txt"));
        assert!(hits.iter().any(|hit| hit.path == "sub/alvo2.m" && hit.line == 0));

        // Só o conteúdo: a interface desmarca "Filename".
        let content_only = SearchOptions { include_names: false, ..SearchOptions::default() };
        let (hits, _) = search(&root, "alvo", content_only, 4, &Mutex::new(HashSet::new()));
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert!(hits.iter().all(|hit| hit.line > 0));

        let name_only = SearchOptions { name_only: true, recursive: false, ..SearchOptions::default() };
        let (hits, _) = search(&root, "alvo", name_only, 2, &Mutex::new(HashSet::new()));
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].path, "alvo.txt");
        assert_eq!(hits[0].line, 0);

        let limited = SearchOptions { max_results: 1, ..SearchOptions::default() };
        let (hits, _) = search(&root, "alvo", limited, 3, &Mutex::new(HashSet::new()));
        assert_eq!(hits.len(), 1, "{hits:?}");
    }

    #[test]
    fn search_stops_when_the_token_is_cancelled() {
        let (_guard, root) = setup();
        std::fs::write(root.join("a.m"), "alvo\n").unwrap();
        let cancelled = Mutex::new(HashSet::from([7u64]));
        let (hits, was_cancelled) = search(&root, "alvo", SearchOptions::default(), 7, &cancelled);
        assert!(was_cancelled);
        assert!(hits.is_empty());
    }

    #[test]
    fn search_emits_each_part_while_it_scans_and_the_cancellation_stops_it() {
        let (_guard, root) = setup();
        let mut text = String::new();
        for _ in 0..120 {
            text.push_str("alvo\n");
        }
        std::fs::write(root.join("grande.m"), text).unwrap();
        let options = SearchOptions { max_results: 120, ..SearchOptions::default() };
        let pattern = search_pattern("alvo", &options).unwrap();
        let cancelled = Mutex::new(HashSet::new());
        let mut parts = Vec::new();
        let (total, was_cancelled) = collect_search(&root, &root, &pattern, &options, 5, &cancelled, &mut |part| {
            parts.push(part.len());
            // cancelado de dentro da primeira parte: só tem efeito se a varredura ainda estiver correndo,
            // ou seja, prova que a parte saiu antes do fim.
            if parts.len() == 1 {
                cancelled.lock().expect("buscas canceladas").insert(5);
            }
        });
        assert!(was_cancelled, "o cancelamento devia interromper a varredura");
        assert_eq!(total, SEARCH_BATCH, "nada depois da parte que pediu o cancelamento");
        assert_eq!(parts, [SEARCH_BATCH], "só a primeira parte devia sair");
    }

    #[tokio::test]
    async fn search_events_come_in_parts_and_end_with_done() {
        let (project, root) = setup();
        let mut text = String::new();
        for _ in 0..120 {
            text.push_str("alvo\n");
        }
        std::fs::write(root.join("grande.m"), text).unwrap();
        let state = project.path().join("estado/state.json");
        let platform = Platform::new(root.clone(), state);
        let (events, mut receiver) = broadcast::channel(64);
        let request = PlatformRequest::Search {
            token: 9,
            path: String::new(),
            query: "alvo".into(),
            options: SearchOptions { max_results: 120, ..SearchOptions::default() },
        };
        assert!(platform.dispatch(request, "req-busca", "sessao", &events).is_empty());
        let mut parts = 0;
        loop {
            let frame = tokio::time::timeout(std::time::Duration::from_secs(5), receiver.recv()).await.unwrap().unwrap();
            let value: Value = serde_json::from_str(&frame).unwrap();
            assert_eq!(value["id"], "req-busca", "{frame}");
            let body = &value["body"];
            if body["done"].as_bool().unwrap_or(false) {
                assert_eq!(body["cancelled"], false, "{frame}");
                break;
            }
            assert!(body["hits"].as_array().is_some_and(|hits| hits.len() <= SEARCH_BATCH), "{frame}");
            parts += 1;
        }
        assert_eq!(parts, 3, "120 resultados em partes de 50");
    }

    #[test]
    fn cancel_search_marks_a_running_search_and_answers_when_none_is_running() {
        let (project, root) = setup();
        let platform = Platform::new(root, project.path().join("estado/state.json"));
        let (events, _receiver) = broadcast::channel(8);
        platform.active.lock().expect("buscas").insert(12);
        assert!(platform.dispatch(PlatformRequest::CancelSearch { token: 12 }, "c", "s", &events).is_empty());
        assert!(platform.cancelled.lock().expect("buscas canceladas").contains(&12));

        let replies = platform.dispatch(PlatformRequest::CancelSearch { token: 99 }, "d", "s", &events);
        let value: Value = serde_json::from_str(&replies[0]).unwrap();
        assert_eq!(value["body"]["cancelled"], true, "{replies:?}");
        assert_eq!(value["body"]["done"], true);
    }

    #[test]
    fn search_refuses_a_path_outside_the_project() {
        let (_guard, root) = setup();
        let platform = Platform::new(root, std::env::temp_dir().join("nao-usado/state.json"));
        let (events, _receiver) = broadcast::channel(8);
        let replies = platform.dispatch(
            PlatformRequest::Search { token: 1, path: "../".into(), query: "x".into(), options: SearchOptions::default() },
            "req",
            "sessao",
            &events,
        );
        assert_eq!(replies.len(), 1);
        let value: Value = serde_json::from_str(&replies[0]).unwrap();
        assert_eq!(value["id"], "req");
        assert_eq!(value["body"]["done"], true);
        assert!(value["body"]["error"].as_str().is_some_and(|error| error.contains("fora da pasta")));
    }

    #[tokio::test]
    async fn app_state_is_kept_by_the_server_and_separate_from_the_desktop() {
        let (project, root) = setup();
        let state = project.path().join("web/state.json");
        let platform = Platform::new(root.clone(), state.clone());
        let (events, _receiver) = broadcast::channel(8);

        let replies = platform.dispatch(PlatformRequest::WriteState { content: r#"{"aba":"a.m"}"#.into() }, "w", "s", &events);
        let value: Value = serde_json::from_str(&replies[0]).unwrap();
        assert_eq!(value["body"]["event"], "state_saved", "{replies:?}");
        assert_eq!(std::fs::read_to_string(&state).unwrap(), r#"{"aba":"a.m"}"#);

        let replies = platform.dispatch(PlatformRequest::ReadState, "r", "s", &events);
        let value: Value = serde_json::from_str(&replies[0]).unwrap();
        assert_eq!(value["body"]["content"], r#"{"aba":"a.m"}"#);

        // o estado do desktop (`<config>/matcraft/state.json`) é outro arquivo
        assert_ne!(state, crate::platform::config_dir().join("state.json"));
        assert!(state.starts_with(project.path()));
    }

    #[test]
    fn missing_state_reads_as_empty_and_disk_errors_are_messages() {
        let (project, root) = setup();
        let platform = Platform::new(root, project.path().join("web/state.json"));
        assert_eq!(event(platform.read_state()).clone(), PlatformEvent::State { content: None });
        let error = read_file(&project.path().canonicalize().unwrap(), "nao-existe.m", None).unwrap_err();
        assert!(!error.is_empty());
        let error = write_file(&project.path().canonicalize().unwrap(), "sem-pai/x.m", "x").unwrap_err();
        assert!(!error.is_empty());
    }

    #[test]
    fn environment_reports_the_project_and_what_the_browser_cannot_do() {
        let (_guard, root) = setup();
        let info = environment(&root);
        assert_eq!(info.project, root.to_string_lossy());
        assert_eq!(info.separator, std::path::MAIN_SEPARATOR.to_string());
        assert!(info.capabilities.files);
        assert!(info.capabilities.search);
        assert!(info.capabilities.state);
        assert!(!info.capabilities.open_external);
        assert!(!info.capabilities.terminal);
        assert!(!info.capabilities.native_dialogs);
        // a linguagem vem dos kernels instalados; o valor exato depende da máquina
        assert!(info.language.is_empty() || kernel_core::discover().iter().any(|spec| spec.language == info.language));
    }

    fn kernel_spec(name: &str, language: &str) -> kernel_core::KernelSpec {
        kernel_core::KernelSpec {
            name: name.into(),
            display_name: name.into(),
            language: language.into(),
            argv: vec!["/bin/sh".into()],
            env: Default::default(),
            interrupt_mode: kernel_core::InterruptMode::default(),
            resource_dir: PathBuf::from("/"),
        }
    }

    #[test]
    fn environment_language_follows_the_desktop_default_kernel_order() {
        let (_guard, root) = setup();
        let (py, jl, ir, oct) = (kernel_spec("py", "python"), kernel_spec("jl", "julia"), kernel_spec("ir", "r"), kernel_spec("oct", "octave"));
        assert_eq!(environment_with(&root, &[py.clone(), jl.clone(), ir.clone(), oct.clone()]).language, "julia");
        assert_eq!(environment_with(&root, &[py.clone(), ir.clone(), oct.clone()]).language, "python");
        assert_eq!(environment_with(&root, &[ir.clone(), oct.clone()]).language, "r");
        assert_eq!(environment_with(&root, &[oct]).language, "octave");
        assert_eq!(environment_with(&root, &[]).language, "");
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        (dir, root)
    }

    #[test]
    fn replace_swaps_the_destination_by_the_source() {
        let (_guard, root) = setup();
        std::fs::write(root.join("origem.m"), "novo\n").unwrap();
        std::fs::write(root.join("destino.m"), "velho\n").unwrap();
        match replace(&root, "origem.m", "destino.m").unwrap() {
            PlatformEvent::Replaced { from, to } => {
                assert_eq!(from, "origem.m");
                assert_eq!(to, "destino.m");
            }
            other => panic!("esperava Replaced: {other:?}"),
        }
        assert_eq!(std::fs::read_to_string(root.join("destino.m")).unwrap(), "novo\n");
        assert!(root.join("origem.m").is_file(), "a substituição não remove a origem");
        let leftovers: Vec<_> = std::fs::read_dir(&root).unwrap().flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with(".matcraft-"))
            .collect();
        assert!(leftovers.is_empty(), "sobrou temporário: {leftovers:?}");
    }

    #[test]
    fn replace_refuses_folders_and_missing_destinations() {
        let (_guard, root) = setup();
        std::fs::write(root.join("a.m"), "a\n").unwrap();
        std::fs::create_dir(root.join("pasta")).unwrap();
        assert!(replace(&root, "a.m", "pasta").is_err());
        assert!(replace(&root, "a.m", "nao-existe.m").is_err());
    }

    #[test]
    fn move_between_the_same_folder_keeps_the_link() {
        let (_guard, root) = setup();
        std::fs::create_dir(root.join("dados")).unwrap();
        std::fs::write(root.join("dados/a.m"), "x\n").unwrap();
        std::os::unix::fs::symlink(root.join("dados"), root.join("link")).unwrap();
        move_entry(&root, "link", "outro").unwrap();
        assert!(root.join("dados/a.m").is_file());
        assert!(root.join("outro").symlink_metadata().unwrap().file_type().is_symlink());
    }
}
