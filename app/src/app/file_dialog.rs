// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seletor de arquivos do navegador, desenhado dentro do egui sobre a API de arquivos.
//!
//! No desktop esta janela não aparece: quem responde é o diálogo nativo do sistema, no mesmo
//! quadro. No navegador a lista vem do servidor e a escolha é aplicada quando o usuário confirma.

use super::*;
use crate::platform::{DialogKind, DialogRequest, Entry, Reply};

/// Ação a executar com o caminho escolhido.
pub(super) type DialogAction = Box<dyn FnOnce(&mut MATCraft, PathBuf)>;

pub(super) struct DialogState {
    pub request: DialogRequest,
    pub dir: PathBuf,
    pub name: String,
    pub entries: Vec<Entry>,
    pub selected: Option<PathBuf>,
    pub error: Option<String>,
    pub loading: bool,
    /// no primeiro quadro, tira o foco do editor
    pub clear_focus: bool,
    /// no Salvar como, foca e seleciona o nome no primeiro quadro
    pub name_focus: bool,
}

impl DialogState {
    fn title(&self) -> &'static str {
        match self.request.kind {
            DialogKind::Open => "Abrir",
            DialogKind::Save => "Salvar como",
            DialogKind::Folder => "Escolher pasta",
        }
    }
}

pub(super) struct FileDialogState {
    pub state: DialogState,
    action: DialogAction,
}

impl MATCraft {
    /// Abre um diálogo de arquivo. No desktop é o nativo; no navegador, a janela desenhada aqui.
    pub(super) fn file_dialog(&mut self, request: DialogRequest, action: impl FnOnce(&mut MATCraft, PathBuf) + 'static) {
        if !self.platform.is_web() {
            if let Some(path) = self.platform.native_dialog(&request) {
                action(self, path);
            }
            return;
        }
        let dir = request.directory.clone().unwrap_or_else(|| self.cwd.clone());
        let name = request.file_name.clone();
        let save = matches!(request.kind, DialogKind::Save);
        self.dialog = Some(FileDialogState {
            state: DialogState {
                request,
                dir: dir.clone(),
                name,
                entries: Vec::new(),
                selected: None,
                error: None,
                loading: true,
                clear_focus: true,
                name_focus: save,
            },
            action: Box::new(action),
        });
        self.dialog_load(dir);
    }

    /// Pede a lista da pasta mostrada no seletor.
    pub(super) fn dialog_load(&mut self, dir: PathBuf) {
        let Some(dialog) = self.dialog.as_mut() else { return };
        dialog.state.dir = dir.clone();
        dialog.state.loading = true;
        dialog.state.error = None;
        dialog.state.selected = None;
        match self.platform.entries(&dir, false) {
            Reply::Ready(Ok(entries)) => {
                dialog.state.entries = entries;
                dialog.state.loading = false;
            }
            Reply::Ready(Err(error)) => {
                dialog.state.error = Some(error);
                dialog.state.loading = false;
            }
            Reply::Pending(id) => {
                self.platform_wait.insert(id, PlatformWait::Dialog);
            }
        }
    }

    pub(super) fn dialog_listed(&mut self, dir: PathBuf, entries: Vec<Entry>) {
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.state.dir = dir;
            dialog.state.entries = entries;
            dialog.state.loading = false;
            dialog.state.error = None;
        }
    }

    pub(super) fn dialog_failed(&mut self, message: String) {
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.state.loading = false;
            dialog.state.error = Some(message);
        }
    }

    pub(super) fn file_dialog_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let root = self.platform.root().unwrap_or_else(|| dialog.state.dir.clone());
        // O teclado vai para o seletor; sem isso o editor continuaria a receber setas e Enter.
        if dialog.state.clear_focus {
            if let Some(focused) = ctx.memory(|memory| memory.focused()) {
                ctx.memory_mut(|memory| memory.surrender_focus(focused));
            }
            dialog.state.clear_focus = false;
        }
        let save = matches!(dialog.state.request.kind, DialogKind::Save);
        let (enter, down, up, escape) = ctx.input(|input| {
            (
                input.key_pressed(egui::Key::Enter),
                input.key_pressed(egui::Key::ArrowDown),
                input.key_pressed(egui::Key::ArrowUp),
                input.key_pressed(egui::Key::Escape),
            )
        });
        let mut cancel = false;
        let mut confirm = false;
        let mut navigate = None;
        let mut name_entered = false;

        let response = egui::Modal::new(egui::Id::new("matcraft_file_dialog")).show(ctx, |ui| {
            ui.set_width(560.0);
            ui.heading(dialog.state.title());
            ui.horizontal(|ui| {
                if ui.add_enabled(dialog.state.dir != root, egui::Button::new("⬆")).on_hover_text("Pasta acima").clicked() {
                    if let Some(parent) = dialog.state.dir.parent() {
                        navigate = Some(parent.to_path_buf());
                    }
                }
                let relative = dialog.state.dir.strip_prefix(&root).unwrap_or(&dialog.state.dir);
                let label = if relative.as_os_str().is_empty() { "/".to_string() } else { relative.display().to_string() };
                ui.label(RichText::new(label).monospace());
            });
            if let Some(error) = &dialog.state.error {
                ui.label(RichText::new(error).color(RED));
            }
            ui.separator();
            if save {
                ui.horizontal(|ui| {
                    ui.label("Nome");
                    let response = ui.add(egui::TextEdit::singleline(&mut dialog.state.name).desired_width(400.0));
                    if dialog.state.name_focus {
                        response.request_focus();
                        let id = response.id;
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                            let end = dialog.state.name.chars().count();
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(end),
                            )));
                            state.store(ui.ctx(), id);
                        }
                        dialog.state.name_focus = false;
                    }
                    name_entered |= response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                });
            }
            if down || up {
                let current = dialog
                    .state
                    .entries
                    .iter()
                    .position(|entry| dialog.state.selected.as_ref() == Some(&entry.path));
                let next = match (current, down) {
                    (Some(index), true) => (index + 1).min(dialog.state.entries.len().saturating_sub(1)),
                    (Some(index), false) => index.saturating_sub(1),
                    (None, true) => 0,
                    (None, false) => dialog.state.entries.len().saturating_sub(1),
                };
                if let Some(entry) = dialog.state.entries.get(next) {
                    dialog.state.selected = Some(entry.path.clone());
                }
            }
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for entry in &dialog.state.entries {
                    let selected = dialog.state.selected.as_ref() == Some(&entry.path);
                    let label = if entry.is_dir { format!("{}/", entry.name) } else { entry.name.clone() };
                    let response = ui.add(egui::Button::selectable(selected, label).truncate());
                    if response.clicked() {
                        if entry.is_dir {
                            navigate = Some(entry.path.clone());
                        } else {
                            dialog.state.selected = Some(entry.path.clone());
                        }
                    }
                    if response.double_clicked() {
                        if entry.is_dir {
                            navigate = Some(entry.path.clone());
                        } else {
                            dialog.state.selected = Some(entry.path.clone());
                            confirm = true;
                        }
                    }
                }
                if dialog.state.entries.is_empty() && !dialog.state.loading {
                    ui.label(RichText::new("Pasta vazia").color(crate::theme::muted()));
                }
            });
            if dialog.state.loading {
                ui.horizontal(|ui| { ui.spinner(); ui.label("Carregando…"); });
            }
            ui.separator();
            ui.horizontal(|ui| {
                cancel = ui.button("Cancelar").clicked();
                let enabled = match dialog.state.request.kind {
                    DialogKind::Folder => true,
                    DialogKind::Open => dialog.state.selected.is_some(),
                    DialogKind::Save => !dialog.state.name.trim().is_empty(),
                };
                let label = match dialog.state.request.kind {
                    DialogKind::Open => "Abrir",
                    DialogKind::Save => "Salvar",
                    DialogKind::Folder => "Escolher",
                };
                confirm |= ui.add_enabled(enabled, egui::Button::new(label)).clicked();
            });
        });

        if escape || cancel {
            return;
        }
        if enter {
            if save {
                confirm |= name_entered;
            } else {
                let selected_dir = dialog.state.selected.as_ref().is_some_and(|path| {
                    dialog.state.entries.iter().any(|entry| entry.is_dir && &entry.path == path)
                });
                if dialog.state.request.kind == DialogKind::Open && selected_dir {
                    if let Some(path) = dialog.state.selected.clone() {
                        navigate = Some(path);
                    }
                } else {
                    confirm = true;
                }
            }
        }
        if let Some(dir) = navigate {
            self.dialog = Some(dialog);
            self.dialog_load(dir);
            return;
        }
        if confirm {
            match self.dialog_choice(&dialog) {
                Ok(path) => {
                    let action = dialog.action;
                    action(self, path);
                    return;
                }
                Err(error) => {
                    dialog.state.error = Some(error);
                    self.dialog = Some(dialog);
                    return;
                }
            }
        }
        if !response.should_close() {
            self.dialog = Some(dialog);
        }
    }

    fn dialog_choice(&self, dialog: &FileDialogState) -> Result<PathBuf, String> {
        match dialog.state.request.kind {
            DialogKind::Folder => Ok(dialog.state.selected.clone().unwrap_or_else(|| dialog.state.dir.clone())),
            DialogKind::Open => dialog
                .state
                .selected
                .clone()
                .ok_or_else(|| "Escolha um arquivo.".to_string()),
            DialogKind::Save => {
                let name = dialog.state.name.trim();
                if name.is_empty() {
                    return Err("Informe um nome.".into());
                }
                if name.contains(['/', '\\']) {
                    return Err("Informe apenas o nome do arquivo.".into());
                }
                Ok(dialog.state.dir.join(name))
            }
        }
    }
}
