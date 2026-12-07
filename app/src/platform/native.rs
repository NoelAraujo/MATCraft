// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plataforma do desktop: diálogos nativos, disco temporário, kernels e terminal do sistema.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::UNIX_EPOCH;

use wire::platform::{EnvironmentInfo, SearchOptions};

use super::{Connection, DialogKind, DialogRequest, Entry, PlatformResult, Reply, SearchHit, SearchUpdate};

/// Busca em andamento no desktop: a varredura corre numa thread e a interface recolhe as partes.
struct NativeSearch {
    hits: Vec<SearchHit>,
    done: bool,
    cancelled: bool,
    error: Option<String>,
    stop: Arc<AtomicBool>,
}

/// Plataforma do desktop: tudo responde no mesmo quadro, lendo o disco diretamente.
pub struct Platform {
    searches: Arc<Mutex<HashMap<u64, NativeSearch>>>,
    next_search: AtomicU64,
}

impl Platform {
    pub fn new() -> Self {
        Self { searches: Arc::new(Mutex::new(HashMap::new())), next_search: AtomicU64::new(1) }
    }

    pub fn is_web(&self) -> bool {
        false
    }

    /// No desktop o `Host` está no mesmo processo: a ligação nunca cai.
    pub fn connection(&self) -> Connection {
        Connection::Connected
    }

    pub fn root(&self) -> Option<PathBuf> {
        None
    }

    /// O desktop não tem uma raiz de projeto: usa a pasta atual como referência.
    pub fn environment(&self) -> Reply<EnvironmentInfo> {
        let project = std::env::current_dir()
            .or_else(|_| std::env::var_os("HOME").map(PathBuf::from).ok_or(std::io::Error::other("sem pasta")))
            .unwrap_or_else(|_| PathBuf::from("/"));
        Reply::Ready(Ok(EnvironmentInfo {
            project: project.to_string_lossy().into_owned(),
            separator: std::path::MAIN_SEPARATOR.to_string(),
            // o desktop escolhe a linguagem pela própria lista de kernels
            language: String::new(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            capabilities: wire::platform::Capabilities {
                files: true,
                search: true,
                state: true,
                git: true,
                open_external: true,
                terminal: true,
                native_dialogs: true,
            },
        }))
    }

    pub fn entries(&self, dir: &Path, show_hidden: bool) -> Reply<Vec<Entry>> {
        Reply::Ready(read_entries(dir, show_hidden).map_err(|error| error.to_string()))
    }

    pub fn read_text(&self, path: &Path) -> Reply<String> {
        Reply::Ready(std::fs::read(path).map_err(|error| error.to_string()).and_then(|bytes| {
            String::from_utf8(bytes).map_err(|_| "o arquivo não é texto UTF-8".to_string())
        }))
    }

    pub fn write_text(&self, path: &Path, text: &str) -> Reply<()> {
        Reply::Ready(std::fs::write(path, text).map_err(|error| error.to_string()))
    }

    pub fn create_file(&self, path: &Path) -> Reply<()> {
        Reply::Ready(
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map(drop)
                .map_err(|error| error.to_string()),
        )
    }

    pub fn create_dir(&self, path: &Path) -> Reply<()> {
        Reply::Ready(std::fs::create_dir(path).map_err(|error| error.to_string()))
    }

    /// Copia sem substituir o destino, aceitando arquivos comuns e pastas.
    pub fn copy(&self, from: &Path, to: &Path) -> Reply<()> {
        Reply::Ready(copy_new(from, to).map_err(|error| error.to_string()))
    }

    /// Move sem substituir o destino. Entre sistemas de arquivos diferentes, copia e remove.
    pub fn move_entry(&self, from: &Path, to: &Path) -> Reply<()> {
        Reply::Ready(move_new(from, to).map_err(|error| error.to_string()))
    }

    pub fn rename(&self, path: &Path, name: &str) -> Reply<()> {
        Reply::Ready(rename_new(path, &path.with_file_name(name)).map_err(|error| error.to_string()))
    }

    pub fn delete(&self, path: &Path) -> Reply<()> {
        Reply::Ready(remove_entry(path).map_err(|error| error.to_string()))
    }

    /// Troca o destino por uma cópia da origem, primeiro num temporário e depois persistida.
    pub fn replace(&self, from: &Path, to: &Path) -> Reply<()> {
        Reply::Ready((|| {
            if std::fs::symlink_metadata(from)?.is_file() && std::fs::symlink_metadata(to)?.is_file() {
                let parent = to.parent().ok_or_else(|| std::io::Error::other("Destino inválido."))?;
                replace_with_staged_copy(from, to, parent)
            } else {
                Err(std::io::Error::other("A substituição só aceita arquivos comuns."))
            }
        })()
        .map_err(|error| error.to_string()))
    }

    pub fn stat(&self, path: &Path) -> Reply<Entry> {
        Reply::Ready(entry_of(path).map_err(|error| error.to_string()))
    }

    /// Arquivos de fora da pasta só existem no navegador.
    pub fn upload(&self, _dir: &Path) -> Result<(), String> {
        Err("Enviar arquivos de fora da pasta é uma operação do navegador.".into())
    }

    pub fn download(&self, _path: &Path) -> Result<(), String> {
        Err("Baixar arquivos é uma operação do navegador.".into())
    }

    pub fn take_notices(&self) -> Vec<super::PlatformNotice> {
        Vec::new()
    }

    pub fn read_state(&self) -> Reply<Option<String>> {
        Reply::Ready(match std::fs::read(config_dir().join("state.json")) {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.to_string()),
        })
    }

    pub fn write_state(&self, text: &str) -> Reply<()> {
        let dir = config_dir();
        Reply::Ready((|| {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("state.json"), text.as_bytes())
        })()
        .map_err(|error| error.to_string()))
    }

    /// Área de transferência do sistema, pelo próprio egui. No desktop não há recusa assíncrona.
    pub fn copy_text(&self, ctx: &egui::Context, text: &str) {
        ctx.copy_text(text.to_owned());
    }

    pub fn copy_image(&self, ctx: &egui::Context, image: egui::ColorImage) {
        ctx.copy_image(image);
    }

    /// Título da janela do desktop. A web muda o título da aba pelo mesmo método.
    pub fn set_title(&self, ctx: &egui::Context, title: &str) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.to_string()));
    }

    /// O aviso ao fechar a página e o acerto do canvas só existem no navegador.
    pub fn set_unsaved(&self, _unsaved: bool) {}

    pub fn sync_display(&self) {}

    /// Executa `git` na pasta indicada, como a interface já fazia no desktop.
    pub fn git(&self, dir: &Path, args: &[String]) -> Reply<String> {
        Reply::Ready(run_git(dir, args))
    }

    /// Diálogo nativo. No desktop responde no mesmo quadro; `None` quando o usuário cancela.
    pub fn native_dialog(&self, request: &DialogRequest) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new();
        if let Some(directory) = &request.directory {
            dialog = dialog.set_directory(directory);
        }
        if !request.file_name.is_empty() {
            dialog = dialog.set_file_name(&request.file_name);
        }
        for (name, extensions) in &request.filters {
            dialog = dialog.add_filter(name, extensions);
        }
        match request.kind {
            DialogKind::Open => dialog.pick_file(),
            DialogKind::Save => dialog.save_file(),
            DialogKind::Folder => dialog.pick_folder(),
        }
    }

    /// Começa uma busca numa thread. As partes chegam por [`Platform::search_poll`].
    pub fn search_start(&self, dir: &Path, query: &str, options: &SearchOptions) -> u64 {
        let token = self.next_search.fetch_add(1, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        self.searches.lock().expect("buscas").insert(
            token,
            NativeSearch { hits: Vec::new(), done: false, cancelled: false, error: None, stop: stop.clone() },
        );
        let root = dir.to_path_buf();
        let query = query.to_string();
        let options = options.clone();
        let searches = self.searches.clone();
        std::thread::spawn(move || {
            let limit = options.max_results.clamp(1, 10_000) as usize;
            let hits = run_search(&root, &query, &options, limit, &stop);
            if let Some(search) = searches.lock().expect("buscas").get_mut(&token) {
                search.hits = hits;
                search.cancelled = stop.load(Ordering::Relaxed);
                search.done = true;
            }
        });
        token
    }

    pub fn search_poll(&self, token: u64) -> Option<SearchUpdate> {
        let mut searches = self.searches.lock().expect("buscas");
        let search = searches.get_mut(&token)?;
        let hits = std::mem::take(&mut search.hits);
        let update = SearchUpdate {
            hits,
            done: search.done,
            cancelled: search.cancelled,
            error: search.error.clone(),
        };
        if update.done {
            searches.remove(&token);
        }
        Some(update)
    }

    pub fn search_cancel(&self, token: u64) {
        if let Some(search) = self.searches.lock().expect("buscas").get(&token) {
            search.stop.store(true, Ordering::Relaxed);
        }
    }

    /// No desktop não há respostas pendentes.
    pub fn poll(&self) -> Vec<(u64, PlatformResult)> {
        Vec::new()
    }
}

/// Saída de `git` na pasta do projeto: o stdout quando o comando corre, senão o stderr.
fn run_git(dir: &Path, args: &[String]) -> Result<String, String> {
    let output = std::process::Command::new("git")
        .arg("--no-optional-locks")
        .args(args)
        .current_dir(dir)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Ok(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

fn entry_of(path: &Path) -> std::io::Result<Entry> {
    let metadata = std::fs::metadata(path)?;
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs());
    Ok(Entry {
        path: path.to_path_buf(),
        name: path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
        is_dir: metadata.is_dir(),
        expandable: metadata.is_dir(),
        size: metadata.len(),
        modified,
    })
}

fn read_entries(dir: &Path, show_hidden: bool) -> std::io::Result<Vec<Entry>> {
    let mut entries = vec![];
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let metadata = std::fs::metadata(entry.path()).ok();
        let modified = metadata
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs());
        entries.push(Entry {
            path: entry.path(),
            is_dir: metadata.as_ref().is_some_and(|m| m.is_dir()),
            expandable: entry.file_type().is_ok_and(|kind| kind.is_dir()),
            size: metadata.as_ref().map_or(0, |m| m.len()),
            modified,
            name,
        });
    }
    entries.sort_by_cached_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    Ok(entries)
}

/// Onde ficam as preferências e o estado guardado do app.
pub fn config_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("matcraft")
}

pub(crate) fn migrate_config() -> std::io::Result<()> {
    use std::io::ErrorKind;

    let current = config_dir();
    let legacy = current.with_file_name("mathcraft");
    for name in ["state.json", "settings.json", "web/state.json"] {
        let target = current.join(name);
        if target.try_exists()? {
            continue;
        }
        let mut source = match std::fs::File::open(legacy.join(name)) {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        let parent = target.parent().unwrap_or(&current);
        std::fs::create_dir_all(parent)?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        std::io::copy(&mut source, temporary.as_file_mut())?;
        match temporary.persist_noclobber(target) {
            Ok(_) => {}
            Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.error),
        }
    }
    Ok(())
}

/// Sessão do desktop: o `Host` local atrás da mesma interface de eventos da web.
pub fn desktop_session(ctx: egui::Context) -> crate::session::Session {
    crate::session::Session::desktop(ctx)
}

/// No desktop os arquivos saem pelo diálogo nativo; o download da página só existe no navegador.
pub fn download(_name: &str, _mime: &str, _bytes: &[u8]) -> Result<(), String> {
    Err("o download pelo navegador não existe no desktop".to_string())
}

/// Troca `destination` por uma cópia de `source`, escrita primeiro num temporário e depois persistida.
pub fn replace_with_staged_copy(source: &Path, destination: &Path, parent: &Path) -> std::io::Result<()> {
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    let mut input = std::fs::File::open(source)?;
    staged.as_file().set_permissions(input.metadata()?.permissions())?;
    std::io::copy(&mut input, &mut staged)?;
    staged.as_file().sync_all()?;
    staged.persist(destination).map_err(|error| error.error)?;
    Ok(())
}

pub use kernel_core::{sandbox_host_argv, sandbox_in_flatpak, sandbox_runtime_dir};

/// Terminal do sistema e console do kernel: PTY e `alacritty_terminal` só existem no desktop.
pub mod terminal {
    pub use crate::terminal::{Command, Terminal};
}

/// Remove um item sem seguir links: um link simbólico é apagado como link.
fn remove_entry(path: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// Renomeia sem substituir o destino. No Linux usa `renameat2(RENAME_NOREPLACE)`.
#[cfg(target_os = "linux")]
fn rename_new(source: &Path, destination: &Path) -> std::io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let source = CString::new(source.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
    let destination = CString::new(destination.as_os_str().as_bytes()).map_err(std::io::Error::other)?;
    // Os dois caminhos são válidos e terminados em NUL durante a chamada.
    let result = unsafe {
        libc::renameat2(libc::AT_FDCWD, source.as_ptr(), libc::AT_FDCWD, destination.as_ptr(), libc::RENAME_NOREPLACE)
    };
    if result == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

#[cfg(not(target_os = "linux"))]
fn rename_new(source: &Path, destination: &Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(destination) {
        Ok(_) => return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "Já existe um item com esse nome.")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    std::fs::rename(source, destination)
}

/// Move sem substituir. Se a origem e o destino estão em sistemas de arquivos diferentes,
/// copia e remove a origem, como o Recortar fazia na interface.
fn move_new(source: &Path, destination: &Path) -> std::io::Result<()> {
    match rename_new(source, destination) {
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_new(source, destination)?;
            remove_entry(source).map_err(|error| {
                std::io::Error::other(format!("Cópia completa, mas não foi possível remover toda a origem: {error}"))
            })
        }
        result => result,
    }
}

/// Copia sem substituir, aceitando arquivos comuns e pastas.
fn copy_new(source: &Path, destination: &Path) -> std::io::Result<()> {
    let metadata = std::fs::symlink_metadata(source)?;
    if metadata.is_dir() {
        std::fs::create_dir(destination)?;
    } else if !metadata.is_file() {
        return Err(std::io::Error::other("A cópia aceita apenas arquivos comuns e pastas."));
    }

    let result = if metadata.is_dir() {
        (|| {
            for entry in std::fs::read_dir(source)? {
                let entry = entry?;
                copy_new(&entry.path(), &destination.join(entry.file_name()))?;
            }
            Ok(())
        })()
    } else {
        let mut input = std::fs::File::open(source)?;
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(destination)?;
        std::io::copy(&mut input, &mut output).map(drop)
    };

    if result.is_err() {
        let _ = remove_entry(destination);
    }
    result
}

/// Pastas que a busca em arquivos não percorre, como antes na interface.
const SEARCH_SKIP_DIRS: [&str; 4] = [".git", "target", "node_modules", ".venv"];

fn search_pattern(query: &str, options: &SearchOptions) -> Result<regex::Regex, regex::Error> {
    let literal = regex::escape(query);
    let pattern = if options.whole_word { format!(r"\b{literal}\b") } else { literal };
    regex::RegexBuilder::new(&pattern).case_insensitive(!options.case_sensitive).build()
}

fn extension_matches(path: &Path, extensions: &[String]) -> bool {
    if extensions.is_empty() {
        return true;
    }
    path.extension()
        .is_some_and(|extension| extensions.iter().any(|wanted| wanted.eq_ignore_ascii_case(&extension.to_string_lossy())))
}

/// Varre a pasta em ordem determinística. Devolve ocorrências, com `line` 0 para o nome.
/// Para no limite de arquivos com ocorrência, como a busca da interface fazia.
fn run_search(root: &Path, query: &str, options: &SearchOptions, limit: usize, stop: &AtomicBool) -> Vec<SearchHit> {
    let Ok(pattern) = search_pattern(query, options) else { return Vec::new() };
    let mut dirs = vec![root.to_path_buf()];
    let mut hits = Vec::new();
    let mut files: HashSet<PathBuf> = HashSet::new();
    'scan: while let Some(dir) = dirs.pop() {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if stop.load(Ordering::Relaxed) {
                break 'scan;
            }
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            if kind.is_dir() && options.recursive && !SEARCH_SKIP_DIRS.contains(&name.as_str()) {
                dirs.push(path);
                continue;
            }
            if !kind.is_file() || !extension_matches(&path, &options.extensions) {
                continue;
            }
            let mut found = Vec::new();
            if options.include_names && pattern.is_match(&name) {
                found.push(SearchHit { path: path.clone(), line: 0, text: name.clone() });
            }
            if !options.name_only {
                let small = entry.metadata().is_ok_and(|metadata| metadata.len() <= 2 * 1024 * 1024);
                if small {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        for (index, line) in text.lines().enumerate() {
                            if stop.load(Ordering::Relaxed) {
                                break 'scan;
                            }
                            if found.len() >= 50 {
                                break;
                            }
                            if pattern.is_match(line) {
                                found.push(SearchHit {
                                    path: path.clone(),
                                    line: index as u64 + 1,
                                    text: line.trim().chars().take(240).collect(),
                                });
                            }
                        }
                    }
                }
            }
            if found.is_empty() {
                continue;
            }
            if !files.contains(&path) {
                if files.len() >= limit {
                    break 'scan;
                }
                files.insert(path);
            }
            hits.extend(found);
        }
    }
    hits.sort_by(|a, b| a.path.cmp(&b.path).then(a.line.cmp(&b.line)));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use wire::platform::SearchOptions;

    fn root() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        (dir, root)
    }

    #[test]
    fn delete_move_and_rename_act_on_the_link_and_not_on_its_target() {
        let (_guard, root) = root();
        std::fs::create_dir(root.join("dados")).unwrap();
        std::fs::write(root.join("dados/a.m"), "disp(1)\n").unwrap();
        for link in ["um", "dois", "tres"] {
            std::os::unix::fs::symlink(root.join("dados"), root.join(link)).unwrap();
        }
        let platform = Platform::new();
        assert!(matches!(platform.delete(&root.join("um")), Reply::Ready(Ok(()))));
        assert!(matches!(platform.rename(&root.join("dois"), "outro"), Reply::Ready(Ok(()))));
        assert!(matches!(platform.move_entry(&root.join("tres"), &root.join("movido")), Reply::Ready(Ok(()))));
        assert!(root.join("dados/a.m").is_file(), "o destino do link tem de continuar no lugar");
        assert!(root.join("um").symlink_metadata().is_err());
        for link in ["outro", "movido"] {
            assert!(root.join(link).symlink_metadata().unwrap().file_type().is_symlink(), "{link}");
        }
    }

    #[test]
    fn create_copy_and_move_do_not_replace_existing_items() {
        let (_guard, root) = root();
        let platform = Platform::new();
        assert!(matches!(platform.create_dir(&root.join("pasta")), Reply::Ready(Ok(()))));
        assert!(platform.create_dir(&root.join("pasta")).is_err_reply());
        let dir = platform.create_file(&root.join("pasta/a.m"));
        assert!(matches!(dir, Reply::Ready(Ok(()))));
        assert!(platform.create_file(&root.join("pasta/a.m")).is_err_reply());
        std::fs::write(root.join("pasta/a.m"), "um\n").unwrap();
        assert!(matches!(platform.copy(&root.join("pasta/a.m"), &root.join("b.m")), Reply::Ready(Ok(()))));
        assert_eq!(std::fs::read_to_string(root.join("b.m")).unwrap(), "um\n");
        assert!(platform.copy(&root.join("pasta/a.m"), &root.join("b.m")).is_err_reply());
        assert!(matches!(platform.move_entry(&root.join("pasta/a.m"), &root.join("c.m")), Reply::Ready(Ok(()))));
        assert!(root.join("pasta/a.m").symlink_metadata().is_err());
        assert!(matches!(platform.delete(&root.join("c.m")), Reply::Ready(Ok(()))));
    }

    trait ErrReply {
        fn is_err_reply(&self) -> bool;
    }

    impl<T> ErrReply for Reply<T> {
        fn is_err_reply(&self) -> bool {
            matches!(self, Reply::Ready(Err(_)))
        }
    }

    fn search(platform: &Platform, root: &Path, query: &str, options: &SearchOptions) -> Vec<SearchHit> {
        let token = platform.search_start(root, query, options);
        loop {
            let update = platform.search_poll(token).expect("parte da busca");
            if update.done {
                let mut hits = update.hits;
                // uma busca no desktop entrega tudo de uma vez
                hits.shrink_to_fit();
                return hits;
            }
        }
    }

    #[test]
    fn search_matches_names_and_contents_independently() {
        let (_guard, root) = root();
        std::fs::write(root.join("match.txt"), "different").unwrap();
        std::fs::write(root.join("different.txt"), "match").unwrap();
        let platform = Platform::new();
        let content_only = SearchOptions { include_names: false, extensions: vec!["txt".into()], ..SearchOptions::default() };
        let hits = search(&platform, &root, "match", &content_only);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0].path.ends_with("different.txt") && hits[0].line == 1);

        let name_only = SearchOptions { name_only: true, recursive: true, extensions: vec!["txt".into()], ..SearchOptions::default() };
        let hits = search(&platform, &root, "match", &name_only);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(hits[0].path.ends_with("match.txt") && hits[0].line == 0);
    }

}
