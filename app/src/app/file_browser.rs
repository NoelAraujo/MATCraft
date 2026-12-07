// SPDX-License-Identifier: AGPL-3.0-or-later
//! Navegação e listagem de arquivos da pasta atual.
//!
//! No desktop a lista vem do disco no mesmo quadro. No navegador é um pedido ao servidor local
//! (`PlatformRequest::ListDir`) e a resposta chega em `pump_platform`.

use super::*;

impl MATCraft {
    pub(super) fn refresh_files(&mut self) {
        self.request_files(None);
    }

    /// Pede a lista da pasta atual. `revert` devolve a pasta anterior se o servidor recusar.
    fn request_files(&mut self, revert: Option<PathBuf>) {
        let dir = self.cwd.clone();
        match self.platform.entries(&dir, self.file_view.hidden) {
            crate::platform::Reply::Ready(Ok(entries)) => self.apply_file_listing(entries),
            crate::platform::Reply::Ready(Err(error)) => {
                if let Some(previous) = revert {
                    self.cwd = previous;
                    self.refresh_files();
                } else if self.platform.is_web() {
                    self.toast(error);
                } else {
                    self.files.clear();
                }
            }
            crate::platform::Reply::Pending(id) => {
                self.platform_wait.insert(id, PlatformWait::ListDir { path: dir, revert });
            }
        }
    }

    pub(super) fn refresh_files_if_changed(&mut self) {
        // No navegador não há disco para reler: a lista muda só depois de uma ação (salvar,
        // criar, apagar) ou de um pedido explícito.
        #[cfg(target_arch = "wasm32")]
        return;
        #[cfg(not(target_arch = "wasm32"))]
        {
            let now = web_time::Instant::now();
            if self.file_view.last_refresh.is_some_and(|last| now.duration_since(last) < std::time::Duration::from_secs(1)) {
                return;
            }
            self.file_view.last_refresh = Some(now);
            let Ok(entries) = Self::read_file_entries(&self.cwd, self.file_view.hidden) else { return };
            let changed = entries.len() != self.files.len() || entries.iter().zip(&self.files).any(|(new, old)| {
                new.path != old.path || new.name != old.name || new.is_dir != old.is_dir
                    || new.size != old.size || new.modified != old.modified
            });
            if changed {
                self.files = entries;
                self.file_view.children.clear();
                self.file_selection.retain(|path| path.symlink_metadata().is_ok());
            }
        }
    }

    /// Lista os filhos de uma pasta da árvore do painel Files.
    pub(super) fn request_file_children(&mut self, path: PathBuf) {
        match self.platform.entries(&path, self.file_view.hidden) {
            crate::platform::Reply::Ready(Ok(entries)) => {
                self.file_view.children.insert(path, Ok(convert_entries(entries)));
            }
            crate::platform::Reply::Ready(Err(error)) => {
                self.file_view.children.insert(path, Err(error));
            }
            crate::platform::Reply::Pending(id) => {
                self.file_view.children.insert(path.clone(), Err("Carregando…".to_string()));
                self.platform_wait.insert(id, PlatformWait::Children { path });
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn read_file_entries(path: &std::path::Path, show_hidden: bool) -> std::io::Result<Vec<FileEntry>> {
        let mut entries = vec![];
        for entry in std::fs::read_dir(path)?.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let metadata = std::fs::metadata(entry.path()).ok();
            let modified = metadata
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs());
            entries.push(FileEntry {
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

    pub(super) fn change_dir(&mut self, p: PathBuf, record: bool) {
        if p == self.cwd {
            return;
        }
        // no navegador a pasta é confirmada pelo servidor ao listá-la, não pelo disco local
        if !self.platform.is_web() && !p.is_dir() {
            return;
        }
        if record {
            self.back.push(self.cwd.clone());
            self.fwd.clear();
        }
        let previous = std::mem::replace(&mut self.cwd, p);
        self.file_sel = None;
        self.file_selection.clear();
        self.inline_folder_name = None;
        self.file_view.expanded.clear();
        self.file_view.search_paths = None;
        self.file_view.paths_requested = false;
        self.request_files(Some(previous));
        let running: Vec<String> = self.kstate.iter().filter(|(_, s)| **s == KStatus::Idle).map(|(k, _)| k.clone()).collect();
        for k in running {
            if let Some(cd) = self.kernel_cd_command(&k) {
                self.run_counter += 1;
                self.bridge.execute(&k, &cd, format!("matcraft-cd-{}", self.run_counter));
            }
        }
    }
}
