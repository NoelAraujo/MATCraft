// SPDX-License-Identifier: AGPL-3.0-or-later
//! Abertura, criação e salvamento de documentos do editor.
//!
//! A leitura e a gravação passam pela plataforma: no desktop respondem no mesmo quadro, no
//! navegador são pedidos ao servidor local. Um erro de disco nunca descarta o texto do editor.

use super::*;

impl MATCraft {
    pub(super) fn new_script(&mut self, lang: Lang, sample: bool) {
        self.uid += 1;
        let n = self.scripts.iter().filter(|s| s.path.is_none()).count();
        let name = if n == 0 { format!("untitled.{}", lang.ext()) } else { format!("untitled{}.{}", n + 1, lang.ext()) };
        self.scripts.push(Script {
            uid: self.uid,
            path: None,
            name,
            text: if sample { lang.sample_script().to_string() } else { String::new() },
            lang,
            dirty: false,
            sel: (0, 0),
        });
        self.doc = Doc::Script(self.scripts.len() - 1);
        self.state_dirty = true;
    }

    fn remember_file(&mut self, path: PathBuf) {
        self.recent_files.retain(|entry| *entry != path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(10);
    }

    pub(super) fn open_file(&mut self, p: PathBuf) {
        if let Some(i) = self.scripts.iter().position(|s| s.path.as_ref() == Some(&p)) {
            self.doc = Doc::Script(i);
            self.tab = Tab::Editor;
            self.remember_file(p);
            return;
        }
        match self.platform.read_text(&p) {
            crate::platform::Reply::Ready(Ok(text)) => self.apply_opened_text(p, text),
            crate::platform::Reply::Ready(Err(error)) => self.toast(format!("Não foi possível abrir {}: {error}", p.display())),
            crate::platform::Reply::Pending(id) => {
                self.platform_wait.insert(id, PlatformWait::ReadFile { path: p });
            }
        }
    }

    /// Abre o texto que a plataforma devolveu. Só depois de o texto chegar é que uma aba
    /// é criada: enquanto o pedido está pendente, o que está no editor não é tocado.
    pub(super) fn apply_opened_text(&mut self, p: PathBuf, text: String) {
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("fig")) {
            let fig = serde_json::from_str::<serde_json::Value>(&text)
                .ok()
                .and_then(|v| crate::figure::from_json(&v, self.figwin.next_number));
            if let Some(f) = fig {
                self.figwin.next_number += 1;
                self.figwin.figs.push(f);
                self.figwin.cur = self.figwin.figs.len() - 1;
                self.figwin.open = true;
                self.remember_file(p);
                return;
            }
        }
        self.uid += 1;
        let lang = Lang::from_path(&p.to_string_lossy()).unwrap_or(Lang::Other);
        let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        // um "untitled" vazio e intocado dá lugar ao arquivo aberto
        if self.confirm_close.is_none() {
            if let Some(i) = self.scripts.iter().position(|s| !self.undocked.contains(&s.uid) && s.path.is_none() && !s.dirty && (s.text.is_empty() || s.text == s.lang.sample_script())) {
                self.scripts.remove(i);
            }
        }
        self.remember_file(p.clone());
        self.scripts.push(Script { uid: self.uid, path: Some(p), name, text: text.replace("\r\n", "\n"), lang, dirty: false, sel: (0, 0) });
        self.doc = Doc::Script(self.scripts.len() - 1);
        self.editor_focus = Some(self.uid);
        self.tab = Tab::Editor;
        self.state_dirty = true;
    }

    pub(super) fn cur_script(&self) -> Option<usize> {
        match &self.doc {
            Doc::Script(i) if *i < self.scripts.len() => Some(*i),
            _ => None,
        }
    }

    fn note_saved_path(&mut self, i: usize, path: PathBuf) {
        let s = &mut self.scripts[i];
        s.name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if let Some(l) = Lang::from_path(&s.name) {
            s.lang = l;
        }
        s.path = Some(path);
    }

    pub(super) fn save(&mut self, i: usize, ask: bool) -> bool {
        let path = match (&self.scripts[i].path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                if self.screenshot.is_some() {
                    return false;
                }
                let s = &self.scripts[i];
                let request = DialogRequest::save().directory(self.cwd.clone()).file_name(&s.name);
                let request = if s.lang == Lang::Matlab {
                    request.filter(s.lang.file_label(), &[s.lang.ext()])
                } else {
                    request
                };
                let uid = s.uid;
                self.file_dialog(request, move |app, path| app.save_script_as(uid, path));
                // No desktop o diálogo já respondeu; no navegador a gravação chega depois.
                return !self.platform.is_web()
                    && self.scripts.get(i).is_some_and(|script| script.path.is_some() && !script.dirty);
            }
        };
        let text = self.scripts[i].text.clone();
        match self.platform.write_text(&path, &text) {
            crate::platform::Reply::Ready(Ok(())) => {
                self.note_saved_path(i, path);
                self.scripts[i].dirty = false;
                self.state_dirty = true;
                self.refresh_files();
                true
            }
            crate::platform::Reply::Ready(Err(error)) => {
                self.toast(format!("Erro ao salvar: {error}"));
                false
            }
            crate::platform::Reply::Pending(id) => {
                self.note_saved_path(i, path);
                self.state_dirty = true;
                let uid = self.scripts[i].uid;
                self.platform_wait.insert(id, PlatformWait::WriteFile { uid, sent: text });
                true
            }
        }
    }
}

impl MATCraft {
    /// Grava o documento no caminho escolhido no seletor. O texto nunca é descartado por erro.
    fn save_script_as(&mut self, uid: u64, path: PathBuf) {
        let Some(i) = self.scripts.iter().position(|script| script.uid == uid) else { return };
        let text = self.scripts[i].text.clone();
        match self.platform.write_text(&path, &text) {
            crate::platform::Reply::Ready(Ok(())) => {
                self.note_saved_path(i, path);
                self.scripts[i].dirty = false;
                self.refresh_files();
            }
            crate::platform::Reply::Ready(Err(error)) => self.toast(format!("Erro ao salvar: {error}")),
            crate::platform::Reply::Pending(id) => {
                self.note_saved_path(i, path);
                self.platform_wait.insert(id, PlatformWait::WriteFile { uid, sent: text });
            }
        }
    }
}
