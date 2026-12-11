// SPDX-License-Identifier: AGPL-3.0-or-later
//! Menus suspensos, janelas de diálogo e pequenos auxiliares de desenho.

use super::*;
use super::script_execution::{octave_enable_message, octave_executable_present, OctaveAbsence};

const MENU_W: f32 = 250.0;
const EDITOR_COMMAND_BLUE: Color32 = Color32::from_rgb(0x16, 0x56, 0xa7);

/// Margem interna do quadro do menu suspenso (desenho do componente).
const MENU_FRAME_MARGIN: i8 = 4;
/// Raio do realce de hover nos itens de menu e nos botões de ícone.
const HOVER_RADIUS: f32 = 3.0;
/// Largura da barra vertical de destaque do item de menu em hover.
const ACCENT_BAR_W: f32 = 2.0;
/// Raio da barra vertical de destaque do item de menu.
const ACCENT_BAR_RADIUS: f32 = 1.0;
/// Corpo do título nas linhas de menu detalhadas.
const ROW_TITLE_PT: f32 = 12.5;
/// Corpo do detalhe nas linhas de menu detalhadas.
const ROW_DETAIL_PT: f32 = 10.5;
/// Corpo do atalho nas linhas de menu.
const SHORTCUT_PT: f32 = 11.0;
/// Recuo horizontal do detalhe dentro da linha de menu.
const ROW_DETAIL_INSET: f32 = 8.0;
/// Espaço pequeno entre seções de menu.
const GAP_4: f32 = 4.0;
/// Espaço entre seções de menu e entre os botões grandes da galeria.
const GAP_6: f32 = 6.0;
/// Espaço entre seções de diálogo.
const GAP_8: f32 = 8.0;
/// Espaço entre seções de diálogo e entre colunas de grade.
const GAP_12: f32 = 12.0;
/// Diâmetro do indicador de status do kernel na lista de kernels.
const STATUS_DOT: f32 = 10.0;
/// Corpo do rótulo de painel no menu de layout.
const PANEL_LABEL_PT: f32 = 11.5;
/// Corpo do ponto de interrogação do diálogo de exclusão do workspace.
const DIALOG_QUESTION_PT: f32 = 26.0;
/// Altura da célula das tabelas de diálogo.
const CELL_H: f32 = 22.0;
/// Espessura do traço da grade de células.
const HAIRLINE: f32 = 0.5;
/// Corpo do texto das células de tabela.
const CELL_PT: f32 = 12.0;

pub(super) fn dialog_window(title: impl egui::IntoAtoms<'static>, width: f32) -> egui::Window<'static> {
    egui::Window::new(title).collapsible(false).default_width(width)
}

fn centered_dialog(title: &'static str, width: f32) -> egui::Window<'static> {
    dialog_window(title, width).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
}

pub(super) fn dialog_escape(ui: &egui::Ui) -> bool {
    let ctx = ui.ctx();
    let layer = ui.layer_id();
    ui.is_visible()
        && !egui::Popup::is_any_open(ctx)
        && ctx.memory(|memory| {
            memory.allows_interaction(layer)
                && memory.layer_ids()
                    .filter(|candidate| candidate.order == egui::Order::Middle && memory.areas().is_visible(candidate))
                    .last()
                    .is_none_or(|top| top == layer)
        })
        && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Escape))
}

pub(super) fn initial_focus(response: &egui::Response) {
    let ctx = &response.ctx;
    if !response.enabled() || !ctx.memory(|memory| memory.allows_interaction(response.layer_id)) {
        return;
    }
    let frame = ctx.cumulative_frame_nr_for(ctx.viewport_id());
    let id = response.id.with("initial_focus");
    let first = ctx.data_mut(|data| {
        let previous = data.get_temp::<u64>(id);
        data.insert_temp(id, frame);
        previous.is_none_or(|previous| frame.saturating_sub(previous) > 1)
    });
    if first {
        response.request_focus();
    }
}

pub(super) fn field_entered(response: &egui::Response) -> bool {
    response.lost_focus()
        && response.ctx.memory(|memory| memory.had_focus_last_frame(response.id))
        && !egui::Popup::is_any_open(&response.ctx)
        && response.ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Enter))
}

pub(super) fn dialog_button<'a>(ui: &mut egui::Ui, label: impl egui::IntoAtoms<'a>, reason: Option<&str>) -> egui::Response {
    let response = ui.add_enabled(reason.is_none(), egui::Button::new(label));
    if let Some(reason) = reason {
        response.on_disabled_hover_text(reason)
    } else {
        response
    }
}

pub(super) fn dialog_buttons<'a>(
    ui: &mut egui::Ui, label: impl egui::IntoAtoms<'a>, reason: Option<&str>, enter: bool,
) -> (bool, bool) {
    ui.horizontal(|ui| {
        let confirm = dialog_button(ui, label, reason).clicked() || (reason.is_none() && enter);
        let cancel = dialog_button(ui, "Cancelar", None).clicked();
        (confirm, cancel)
    }).inner
}

pub(super) fn dialog_close_button(ui: &mut egui::Ui) -> bool {
    let button = ui.button("Fechar");
    initial_focus(&button);
    button.clicked()
}

#[derive(Clone, Copy)]
enum SaveChoice {
    Save,
    WithoutSaving,
    Cancel,
}

fn save_choice_buttons(ui: &mut egui::Ui, primary: &str, alternate: &str) -> Option<SaveChoice> {
    ui.horizontal(|ui| {
        let save = ui.button(primary);
        initial_focus(&save);
        let skip = ui.button(alternate);
        let cancel = ui.button("Cancelar");
        if cancel.clicked() {
            Some(SaveChoice::Cancel)
        } else if skip.clicked() {
            Some(SaveChoice::WithoutSaving)
        } else {
            save.clicked().then_some(SaveChoice::Save)
        }
    }).inner
}

pub(super) fn dialog_field(
    ui: &mut egui::Ui, value: &mut String, edit: impl for<'a> FnOnce(&'a mut String) -> egui::TextEdit<'a>,
) -> egui::Response {
    let response = ui.add(edit(value));
    response.context_menu(|ui| {
        copy_menu_item(ui, "Copiar campo", value);
        if dialog_button(ui, "Limpar campo", value.is_empty().then_some("O campo está vazio.")).clicked() {
            value.clear();
            response.request_focus();
            ui.close();
        }
    });
    response
}

pub(super) fn copy_menu_item(ui: &mut egui::Ui, label: &str, text: &str) {
    if dialog_button(ui, label, text.is_empty().then_some("Não há texto para copiar.")).clicked() {
        ui.ctx().copy_text(text.to_owned());
        ui.close();
    }
}

fn copyable_label(ui: &mut egui::Ui, label: impl Into<egui::WidgetText>, text: &str) {
    ui.add(egui::Label::new(label).sense(Sense::click())).context_menu(|ui| {
        copy_menu_item(ui, "Copiar", text);
    });
}

fn file_menu_row(ui: &mut egui::Ui, icon: Icon, title: &str, detail: &str, shortcut: &str, enabled: bool) -> egui::Response {
    let (icon_color, title_color, detail_color) = if enabled { (BLUE, crate::theme::text(), crate::theme::muted()) } else { (crate::theme::disabled(), crate::theme::disabled(), crate::theme::disabled()) };
    detailed_menu_row(ui, Some((icon, icon_color, 18.0)), title, detail, shortcut, enabled, [title_color, detail_color])
}

fn editor_menu_row(
    ui: &mut egui::Ui, icon: Icon, title: &str, detail: &str, shortcut: &str, enabled: bool, color: Color32,
) -> egui::Response {
    let (icon_color, title_color, detail_color) = if enabled { (color, EDITOR_COMMAND_BLUE, crate::theme::text()) } else { (crate::theme::disabled(), crate::theme::disabled(), crate::theme::disabled()) };
    detailed_menu_row(ui, Some((icon, icon_color, 22.0)), title, detail, shortcut, enabled, [title_color, detail_color])
}

fn detailed_menu_row(
    ui: &mut egui::Ui, icon: Option<(Icon, Color32, f32)>, title: &str, detail: &str, shortcut: &str,
    enabled: bool, [title_color, detail_color]: [Color32; 2],
) -> egui::Response {
    let height = if detail.is_empty() { 26.0 } else { 44.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height),
        if enabled { Sense::click() } else { Sense::hover() });
    let painter = ui.painter();
    if enabled && response.hovered() {
        painter.rect_filled(rect, HOVER_RADIUS, crate::theme::hover());
        painter.rect_filled(egui::Rect::from_min_size(rect.min, vec2(ACCENT_BAR_W, height)), ACCENT_BAR_RADIUS, BLUE);
    }
    if let Some((icon, color, size)) = icon {
        let center = pos2(rect.left() + 16.0, rect.center().y);
        icons::paint(painter, egui::Rect::from_center_size(center, vec2(size, size)), icon, color);
    }
    let x = rect.left() + 32.0;
    let y = rect.center().y - if detail.is_empty() { 0.0 } else { 8.0 };
    let shortcut_font = FontId::proportional(SHORTCUT_PT);
    let shortcut_width = painter.layout_no_wrap(shortcut.into(), shortcut_font.clone(), crate::theme::muted()).size().x;
    painter.with_clip_rect(rect.with_max_x(rect.right() - shortcut_width - 12.0))
        .text(pos2(x, y), Align2::LEFT_CENTER, title, FontId::proportional(ROW_TITLE_PT), title_color);
    painter.text(pos2(rect.right() - 8.0, y), Align2::RIGHT_CENTER, shortcut, shortcut_font, crate::theme::muted());
    if !detail.is_empty() {
        painter.with_clip_rect(rect.shrink2(vec2(ROW_DETAIL_INSET, 0.0))).text(pos2(x, y + 16.0),
            Align2::LEFT_CENTER, detail, FontId::proportional(ROW_DETAIL_PT), detail_color);
    }
    response
}

impl MATCraft {
    pub(super) fn draw_menu(&mut self, ctx: &egui::Context) {
        let Some((key, pos, opened)) = self.menu else { return };
        let mut acts: Vec<Action> = vec![];
        let mut new_script: Option<Lang> = None;
        let mut new_template: Option<&'static str> = None;
        let mut close = false;
        let above = key == "kernel";
        let kernels = self.kernels.clone();
        let active = self.active.clone();
        let st = active.as_ref().map(|k| self.status(k)).unwrap_or(KStatus::Off);
        let busy = active.as_ref().is_some_and(|k| self.busy(k));
        let kstates: Vec<KStatus> = kernels.iter().map(|k| self.status(&k.name)).collect();
        let area = egui::Area::new(egui::Id::new(("menu_area", key)))
            .order(egui::Order::Foreground)
            .pivot(if above { Align2::LEFT_BOTTOM } else { Align2::LEFT_TOP })
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).fill(crate::theme::panel_head()).inner_margin(MENU_FRAME_MARGIN).show(ui, |ui| {
                    if key == "run_menu" {
                        ui.set_width(294.0);
                    } else if key.starts_with("home_") {
                        ui.set_width(280.0);
                    } else {
                        ui.set_width(MENU_W);
                    }
                    // design: allow[style-mutation](as linhas do menu têm de ficar coladas; o tema espaça os itens)
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let mut item = |ui: &mut egui::Ui, label: &str, sc: &str, check: bool, on: bool, dot: Option<Color32>, a: Option<Action>| {
                        let response = widgets::menu_item(ui, label, sc, check, on && a.is_some(), dot);
                        let response = if a.is_none() {
                            response.on_hover_text("Esta ação ainda não está disponível no MATCraft.")
                        } else if !on {
                            response.on_hover_text("O contexto atual não permite esta ação.")
                        } else {
                            response
                        };
                        if response.clicked() {
                            if let Some(a) = a {
                                acts.push(a);
                            }
                            close = true;
                        }
                    };
                    match key {
                        "new" => {
                            item(ui, "Script", "Ctrl+N", false, true, None, Some(Action::NewScript));
                            widgets::menu_header(ui, "Script na linguagem");
                            for l in [Lang::Julia, Lang::Python, Lang::R, Lang::Matlab] {
                                if widgets::menu_item(ui, &format!("{} (.{})", l.name(), l.ext()), "", false, true, Some(l.color())).clicked() {
                                    new_script = Some(l);
                                    close = true;
                                }
                            }
                        }
                        "home_new" => {
                            item(ui, "Script", "Ctrl+N", false, true, Some(BLUE), Some(Action::NewScript));
                            for label in ["Live Script", "Function", "Live Function", "Class", "Test Class"] {
                                let supported = self.active_lang().template(label).is_some();
                                let response = widgets::menu_item(ui, label, "", false, supported, None);
                                if response.clicked() && supported {
                                    new_template = Some(label);
                                } else if !supported {
                                    response.on_hover_text(format!(
                                        "{} não está disponível para {}; este kernel não tem esse template.",
                                        label,
                                        self.active_lang().name(),
                                    ));
                                }
                            }
                            dialog_button(ui, "System Object", Some("Templates System Object ainda não são suportados."));
                            ui.separator();
                            item(ui, "Text File", "", false, true, None, Some(Action::NewTextFile));
                            item(ui, "Figure", "", false, true, None, Some(Action::ShowTab(Tab::Plots)));
                            item(ui, "App", "", false, true, None, Some(Action::ShowTab(Tab::Apps)));
                            ui.separator();
                            item(ui, "Folder", "", false, true, Some(AMBER), Some(Action::NewFolderInline));
                            if widgets::menu_item(ui, "MATLAB/Octave Script (.m)", "", false, true, Some(Lang::Matlab.color())).clicked() {
                                new_script = Some(Lang::Matlab);
                                close = true;
                            }
                        }
                        "open" => {
                            let recent = self.closed_files.last();
                            let reopen = recent.and_then(|path| path.file_name())
                                .map(|name| format!("Reopen {}", name.to_string_lossy()));
                            let dialogs = self.dialogs_ok();
                            for (label, shortcut, icon, enabled, action) in [
                                ("Open…", "Ctrl+O", Icon::FolderOpen, dialogs, Action::OpenDialog),
                                ("Open as Text…", "", Icon::Script, dialogs, Action::OpenAsText),
                                (reopen.as_deref().unwrap_or("Reopen"), "Ctrl+Shift+T",
                                    Icon::Script, recent.is_some(), Action::ReopenClosed),
                            ] {
                                let detail = if enabled { "" } else { "Use o painel Files no navegador" };
                                let row = file_menu_row(ui, icon, label, detail, shortcut, enabled);
                                let clicked = row.clicked();
                                if !enabled {
                                    row.on_hover_text("O navegador não abre os diálogos do sistema.");
                                }
                                if clicked {
                                    acts.push(action);
                                    close = true;
                                }
                            }
                            if !self.recent_files.is_empty() {
                                widgets::menu_header(ui, "Recent Files");
                            }
                            for path in &self.recent_files {
                                let name = path.file_name().unwrap_or_default().to_string_lossy();
                                let location = path.display().to_string();
                                if file_menu_row(ui, Icon::Script, &name, &location, "", true)
                                    .on_hover_text(&location).clicked()
                                {
                                    acts.push(Action::OpenFile(path.clone()));
                                    close = true;
                                }
                            }
                        }
                        "home_open_variable" => {
                            if self.vars.is_empty() {
                                item(ui, "There are no variables in the workspace", "", false, false, None, None);
                            }
                            for variable in &self.vars {
                                item(ui, &variable.name, "", false, true, Some(BLUE), Some(Action::OpenVariable(variable.name.clone())));
                            }
                        }
                        "home_clear_workspace" => {
                            let supported = self.active_lang() != Lang::Other && st == KStatus::Idle && !busy;
                            item(ui, "Variables", "", false, supported && !self.vars.is_empty(), Some(BLUE), Some(Action::RequestWorkspaceClear(false)));
                            item(ui, "All Functions and Variables", "", false, supported, None, Some(Action::RequestWorkspaceClear(true)));
                        }
                        "home_clear_commands" => {
                            item(ui, "Command Window", "", false, true, Some(BLUE), Some(Action::RequestClearCommands));
                            item(ui, "Command History", "", false, true, Some(BLUE), Some(Action::ClearHistory));
                        }
                        "home_favorites" => {
                            ui.add(egui::TextEdit::singleline(&mut self.favorite_filter).desired_width(250.0).hint_text("Search"));
                            widgets::menu_header(ui, "Favorite Commands");
                            let query = self.favorite_filter.to_lowercase();
                            for (category, favorites) in &self.favorites {
                                widgets::menu_header(ui, category);
                                for favorite in favorites.iter().filter(|favorite| favorite.label.to_lowercase().contains(&query)) {
                                    item(ui, &favorite.label, "", false, st == KStatus::Idle && !busy, Some(AMBER),
                                        Some(Action::RunCommand(favorite.command.clone())));
                                }
                            }
                            if self.favorites.is_empty() {
                                item(ui, "This category is empty", "", false, false, None, None);
                            }
                            widgets::menu_header(ui, "Examples");
                            for label in ["About Favorite Commands", "Clear Variables & Commands", "Go to User Folder", "MATLAB Logo"] {
                                if label.to_lowercase().contains(&query) {
                                    item(ui, label, "", false, false, None, None);
                                }
                            }
                            ui.separator();
                            if widgets::menu_item(ui, "Manage Favorites…", "", false, true, Some(AMBER)).clicked() {
                                self.favorite_editor = true;
                                close = true;
                            }
                        }
                        "home_layout" => {
                            widgets::menu_header(ui, "Select Layout");
                            for (label, preset) in [
                                ("Two Column (Default)", Preset::TwoColumn),
                                ("Three Column", Preset::ThreeColumn),
                                ("Command Window Only", Preset::CommandOnly),
                            ] {
                                item(ui, label, "", self.preset == preset, true, Some(BLUE), Some(Action::Layout(preset)));
                            }
                            for name in self.named_layouts.keys() {
                                item(ui, name, "", false, true, None, Some(Action::ApplyNamedLayout(name.clone())));
                            }
                            item(ui, "Save Current Layout", "", false, true, None, Some(Action::SaveCurrentLayout));
                            widgets::menu_header(ui, "Layout Options");
                            item(ui, "Toolstrip", "", self.show_ribbon, true, None, Some(Action::ToggleRibbon));
                            for (label, panel) in [("Files", Panel::Files), ("Workspace", Panel::Workspace)] {
                                item(ui, label, "", self.panel_shown(panel), true, None, Some(Action::TogglePanel(panel)));
                            }
                            ui.menu_button("Command History", |ui| {
                                if ui.selectable_label(self.panel_shown(Panel::History), "Show").clicked() {
                                    self.actions.push(Action::TogglePanel(Panel::History));
                                    ui.close();
                                }
                                if ui.button("Popup").clicked() {
                                    if !self.panel_shown(Panel::History) {
                                        self.actions.push(Action::TogglePanel(Panel::History));
                                    }
                                    self.actions.push(Action::UndockPanel(Panel::History));
                                    ui.close();
                                }
                            });
                            ui.menu_button("Panel Headers", |ui| {
                                for (label, on_hover) in [("Always Show", false), ("Show on Hover", true)] {
                                    if ui.selectable_label(self.panel_headers_on_hover == on_hover, label).clicked() {
                                        self.actions.push(Action::PanelHeadersOnHover(on_hover));
                                        ui.close();
                                    }
                                }
                            });
                            ui.menu_button("Open More Panels…", |ui| {
                                for panel in Panel::ALL {
                                    if ui.selectable_label(self.panel_shown(panel), panel.label()).clicked() {
                                        self.actions.push(Action::TogglePanel(panel));
                                        ui.close();
                                    }
                                }
                            });
                        }
                        "home_addons" => {
                            for label in ["Explore Add-Ons", "Manage Add-Ons", "Build Package", "Get Hardware Support Packages"] {
                                let managed = matches!(label, "Manage Add-Ons" | "Explore Add-Ons");
                                item(ui, label, "", false, managed, Some(TEAL), managed.then_some(Action::AddOns));
                            }
                        }
                        "home_parallel" => {
                            for label in ["Select Parallel Environment", "Select GPU Environment"] {
                                dialog_button(ui, label, Some("Nenhum ambiente paralelo disponível."));
                            }
                            for label in ["Discover Clusters…", "Create and Manage Clusters…", "Monitor Jobs", "Open Pool Dashboard", "Parallel Settings", "GPU Monitor"] {
                                item(ui, label, "", false, false, None, None);
                            }
                        }
                        "home_help" => {
                            for label in ["Documentation", "Examples", "Community", "Keyboard Shortcuts", "Accessibility"] {
                                let shortcut_list = label == "Keyboard Shortcuts";
                                item(ui, label, "", false, shortcut_list, None, shortcut_list.then_some(Action::ShowShortcuts));
                            }
                            dialog_button(ui, "Licensing", Some("Consulte a licença em Sobre o MATCraft."));
                            for label in ["Check for Updates", "Patents", "About MATLAB"] {
                                item(ui, label, "", false, false, None, None);
                            }
                            ui.separator();
                            item(ui, "Sobre o MATCraft", "", false, true, Some(BLUE), Some(Action::About));
                        }
                        "save" => {
                            let has_file = self.cur_script().is_some();
                            let has_edits = self.scripts.iter().any(|script| script.dirty);
                            let dialogs = self.dialogs_ok();
                            let sem_dialogo = "Salvar com nome novo usa o seletor do navegador (fase 6)";
                            for (label, detail, shortcut, enabled, action) in [
                                ("Save", "Write changes to the current file", "Ctrl+S", has_file, Action::Save),
                                ("Save As…", if dialogs { "Save and continue in a new file" } else { sem_dialogo }, "", has_file && dialogs, Action::SaveAs),
                                ("Save All", "Save all modified documents", "", has_edits, Action::SaveAll),
                                ("Save Copy As…", if dialogs { "Write a copy of the current document" } else { sem_dialogo }, "", has_file && dialogs, Action::SaveCopy),
                            ] {
                                let row = file_menu_row(ui, Icon::Save, label, detail, shortcut, enabled);
                                let clicked = row.clicked();
                                if !enabled {
                                    row.on_hover_text("No navegador, abra o arquivo pelo painel Files e use Save.");
                                }
                                if clicked {
                                    acts.push(action);
                                    close = true;
                                }
                            }
                        }
                        "compare" => {
                            item(ui, "Compare To...", "", false, false, None, None);
                            item(ui, "Compare to Version on Disk", "", false, false, None, None);
                            item(ui, "Compare to Backup", "", false, false, None, None);
                        }
                        "goto" => {
                            widgets::menu_header(ui, "LOCATION");
                            item(ui, "Line...", "Ctrl+G", false, self.cur_script().is_some(), None, Some(Action::GoToLine));
                            item(ui, "Previous Section", "Ctrl+Up", false, false, None, None);
                            item(ui, "Next Section", "Ctrl+Down", false, false, None, None);
                        }
                        "find" => {
                            let has_script = self.cur_script().is_some();
                            let has_query = has_script && self.editor_find.has_query();
                            let has_selection = self.cur_script().is_some_and(|i| self.scripts[i].sel.0 != self.scripts[i].sel.1);
                            for (label, shortcut, enabled, action) in [
                                ("Find...", "Ctrl+F", has_script, Action::EditorFind(false)),
                                ("Replace...", "Ctrl+H", has_script, Action::EditorFind(true)),
                                ("Find Next", "F3", has_query, Action::EditorFindStep(true)),
                                ("Find Previous", "Shift+F3", has_query, Action::EditorFindStep(false)),
                                ("Find Selection", "Ctrl+F3", has_selection, Action::EditorFindSelection),
                            ] {
                                item(ui, label, shortcut, false, enabled, None, Some(action));
                            }
                        }
                        "bookmark" => {
                            let has_marks = self.cur_script().is_some_and(|i| {
                                self.bookmarks.get(&self.scripts[i].uid).is_some_and(|marks| !marks.is_empty())
                            });
                            for (icon, title, detail, shortcut, enabled, action) in [
                                (Icon::Bookmark, "Toggle Bookmark", "Mark or unmark the current line", "Ctrl+F2",
                                    self.cur_script().is_some(), Action::ToggleBookmark),
                                (Icon::ArrowLeft, "Previous Bookmark", "Jump to the preceding marked line", "Shift+F2",
                                    has_marks, Action::JumpBookmark(false)),
                                (Icon::ArrowRight, "Next Bookmark", "Jump to the next marked line", "F2",
                                    has_marks, Action::JumpBookmark(true)),
                            ] {
                                if editor_menu_row(ui, icon, title, detail, shortcut, enabled, BLUE).clicked() {
                                    acts.push(action);
                                    close = true;
                                }
                            }
                        }
                        "copilot" => {
                            item(ui, "Ask Copilot", "Ctrl+Shift+P", false, false, None, None);
                            item(ui, "Explain Code", "", false, false, None, None);
                            item(ui, "Generate Comments", "", false, false, None, None);
                            ui.separator();
                            item(ui, "Copilot Settings", "", false, false, None, None);
                        }
                        "refactor" => {
                            item(ui, "Convert to Function", "", false, false, None, None);
                            item(ui, "Convert to Local Function", "", false, false, None, None);
                        }
                        "fi_menu" => {
                            item(ui, "Insert fi constructor...", "", false, false, None, None);
                            item(ui, "Insert numerictype constructor...", "", false, false, None, None);
                            item(ui, "Insert fimath constructor...", "", false, false, None, None);
                        }
                        "apps_gallery" => {
                            ui.set_width(580.0);
                            widgets::menu_header(ui, "MATLAB");
                            ui.horizontal_wrapped(|ui| {
                                // design: allow[style-mutation](os botões grandes da galeria precisam de 6pt entre si; o tema espaça diferente)
                                ui.spacing_mut().item_spacing = vec2(GAP_6, GAP_6);
                                for (l, ic, c) in [
                                    ("Class Diagram\nViewer", Icon::PathTree, GRAY),
                                    ("Code Analyzer", Icon::Help, GREEN),
                                    ("Code\nCompatibilit...", Icon::Help, GREEN),
                                    ("Data Cleaner", Icon::LineChart, ORANGE),
                                    ("Dependency\nAnalyzer", Icon::PathTree, AMBER),
                                    ("Experiment\nManager", Icon::Cpu, RED),
                                    ("Hardware\nManager", Icon::Cpu, GREEN),
                                    ("Profiler", Icon::Clock, BLUE),
                                    ("Test Browser", Icon::Script, GREEN),
                                ] {
                                    widgets::large_button(ui, l, ic, c, false, false, false)
                                        .on_hover_text("Esta ferramenta ainda não está disponível no MATCraft.");
                                }
                            });
                            ui.add_space(GAP_4);
                            widgets::menu_header(ui, "TEST AND MEASUREMENT");
                            ui.horizontal_wrapped(|ui| {
                                // design: allow[style-mutation](os botões grandes da galeria precisam de 6pt entre si; o tema espaça diferente)
                                ui.spacing_mut().item_spacing = vec2(GAP_6, GAP_6);
                                for (l, ic, c) in [
                                    ("Arduino\nExplorer", Icon::Cpu, TEAL),
                                    ("Hardware\nManager", Icon::Cpu, GREEN),
                                    ("Raspberry Pi\nResource...", Icon::Cpu, GREEN),
                                    ("Serial Explorer", Icon::Database, TEAL),
                                    ("TCP/IP\nExplorer", Icon::Database, TEAL),
                                ] {
                                    widgets::large_button(ui, l, ic, c, false, false, false)
                                        .on_hover_text("Esta ferramenta ainda não está disponível no MATCraft.");
                                }
                            });
                        }
                        "run_menu" => {
                            let height = (ctx.content_rect().bottom() - pos.y - 10.0).max(96.0);
                            ui.set_max_height(height);
                            egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                                if let Some(i) = self.cur_script() {
                                    widgets::menu_header(ui, &self.scripts[i].name);
                                }
                                for (icon, title, detail, shortcut, enabled, action) in [
                                    (Icon::Play, "Run", "Run the active script", "F5", self.cur_script().is_some(), Action::RunScript),
                                    (Icon::RunTime, "Run and Time", "Run the script and measure execution time", "",
                                        self.can_run_timed(), Action::RunTimed),
                                ] {
                                    if editor_menu_row(ui, icon, title, detail, shortcut, enabled, GREEN).clicked() {
                                        acts.push(action);
                                        close = true;
                                    }
                                }
                                widgets::menu_header(ui, "Breakpoints");
                                for (icon, title, detail) in [
                                    (Icon::ClearBreakpoints, "Clear All Breakpoints", "Remove breakpoints from all open files"),
                                    (Icon::ToggleBreakpoint, "Set or Clear Breakpoint", "Toggle a breakpoint on the current line"),
                                    (Icon::EnableBreakpoint, "Enable or Disable Breakpoint", "Change the current breakpoint's state"),
                                ] {
                                    detailed_menu_row(ui, Some((icon, BLUE, 24.0)), title, detail, "", false,
                                        [EDITOR_COMMAND_BLUE, crate::theme::text()])
                                        .on_hover_text("Depuração por breakpoints ainda indisponível");
                                }
                                widgets::menu_header(ui, "Error Handling");
                                for (title, detail) in [
                                    ("Pause on Errors", "Pause execution when an error occurs"),
                                    ("Pause on Warnings", "Pause execution when a warning occurs"),
                                    ("Pause on NaN or Inf", "Pause when a calculation returns NaN or Inf"),
                                    ("Pause on Unsuppressed Output", "Pause when output is displayed"),
                                ] {
                                    detailed_menu_row(ui, None, title, detail, "", false, [EDITOR_COMMAND_BLUE, crate::theme::text()])
                                        .on_hover_text("Pausa automática ainda indisponível");
                                }
                            });
                        }
                        "clear" => {
                            item(ui, "Clear Workspace", "", false, st == KStatus::Idle, None, Some(Action::ClearWorkspace));
                            item(ui, "Clear Command Window", "", false, true, None, Some(Action::ClearCommands));
                            item(ui, "Clear Command History", "", false, true, None, Some(Action::ClearHistory));
                        }
                        "layout" => {
                            widgets::menu_header(ui, "Select Layout");
                            item(ui, "Two Column (Default)", "", self.preset == Preset::TwoColumn, true, None, Some(Action::Layout(Preset::TwoColumn)));
                            item(ui, "Three Column", "", self.preset == Preset::ThreeColumn, true, None, Some(Action::Layout(Preset::ThreeColumn)));
                            item(ui, "Command Window Only", "", self.preset == Preset::CommandOnly, true, None, Some(Action::Layout(Preset::CommandOnly)));
                            widgets::menu_header(ui, "Show");
                            item(ui, "Toolstrip", "", self.show_ribbon, true, None, Some(Action::ToggleRibbon));
                            for p in Panel::ALL {
                                let a = Action::TogglePanel(p);
                                item(ui, p.label(), "", self.panel_shown(p), true, None, Some(a));
                            }
                            widgets::menu_header(ui, "Mover painel");
                            for p in Panel::ALL {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{}:", p.label())).color(crate::theme::muted()).size(PANEL_LABEL_PT));
                                    for z in Zone::ALL {
                                        if ui.selectable_label(self.zone_of(p) == Some(z), z.short()).clicked() {
                                            self.actions.push(Action::DockTo(p, z));
                                        }
                                    }
                                });
                            }
                        }
                        "help" => {
                            item(ui, "Sobre o MATCraft", "", false, true, None, Some(Action::About));
                            item(ui, "Diagnóstico de kernels", "", false, true, None, Some(Action::Diagnose));
                        }
                        "kernel" | "kernel_top" => {
                            widgets::menu_header(ui, "Kernels Jupyter");
                            if kernels.is_empty() {
                                item(ui, "(nenhum kernel encontrado)", "", false, false, None, None);
                            }
                            for (k, kst) in kernels.iter().zip(&kstates) {
                                let dot = match kst {
                                    KStatus::Idle => GREEN,
                                    KStatus::Starting => Color32::from_rgb(0xd9, 0x77, 0x06),
                                    KStatus::Off => Color32::from_rgb(0x9c, 0xa3, 0xaf),
                                };
                                let label = format!("{}{}", k.display_name, if !k.available { "  (indisponível)" } else if *kst == KStatus::Off { "  (parado)" } else { "" });
                                item(ui, &label, "", active.as_deref() == Some(k.name.as_str()), k.available, Some(dot), Some(Action::SelectKernel(k.name.clone())));
                            }
                            if !kernels.iter().any(|k| k.available && k.language.eq_ignore_ascii_case("octave")) {
                                item(ui, "Como habilitar o Octave…", "", false, true, None, Some(Action::ShowOctaveHelp));
                            }
                            if !kernels.iter().any(|k| k.language.eq_ignore_ascii_case("matlab")) {
                                item(ui, "MATLAB: kernel Jupyter não encontrado", "", false, false, None, None);
                            }
                            ui.separator();
                            item(ui, "Start Kernel", "", false, st == KStatus::Off, None, Some(Action::StartKernel));
                            item(ui, "Interrupt Kernel", "Ctrl+C", false, busy, None, Some(Action::Interrupt));
                            item(ui, "Restart Kernel", "", false, st == KStatus::Idle, None, Some(Action::RestartKernel));
                            item(ui, "Shut Down Kernel", "", false, st == KStatus::Idle, None, Some(Action::ShutdownKernel));
                            ui.separator();
                            item(ui, "Diagnóstico de kernels...", "", false, true, None, Some(Action::Diagnose));
                        }
                        "search" => {
                            let q = self.search.to_lowercase();
                            let mut n = 0;
                            for (label, a) in command_list() {
                                if label.to_lowercase().contains(&q) {
                                    n += 1;
                                    item(ui, label, "", false, true, None, Some(a));
                                    if n >= 12 {
                                        break;
                                    }
                                }
                            }
                            if n == 0 {
                                item(ui, "(nada encontrado)", "", false, false, None, None);
                            }
                        }
                        _ => {}
                    }
                });
            });
        if let Some(kind) = new_template {
            acts.push(Action::NewTemplate(kind));
            close = true;
        }
        if let Some(l) = new_script {
            self.new_script(l, false);
        }
        if close {
            self.menu = None;
            if key == "search" {
                self.search.clear();
            }
        } else if self.frame > opened + 1 && !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.pointer.any_released()) {
            let inside = ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p));
            if !inside {
                self.menu = None;
            }
        }
        if key == "search" && self.search.is_empty() {
            self.menu = None;
        }
        self.actions.extend(acts);
    }

    fn favorite_window(&mut self, ctx: &egui::Context) {
        if !self.favorite_editor { return }
        let mut changed = false;
        let mut open = true;
        let mut escape = false;
        dialog_window("Favorites", 380.0).open(&mut open).show(ctx, |ui| {
            escape = dialog_escape(ui);
            let category_field = dialog_field(ui, &mut self.favorite_edit_category, |value| egui::TextEdit::singleline(value).hint_text("Categoria"));
            initial_focus(&category_field);
            let new_category = field_entered(&category_field);
            if new_category { category_field.request_focus(); }
            let category = self.favorite_edit_category.trim();
            let category_reason = if category.is_empty() { Some("Informe o nome da categoria.") }
                else if self.favorites.contains_key(category) { Some("Essa categoria já existe.") }
                else { None };
            if dialog_button(ui, "New Category", category_reason).clicked() || (new_category && category_reason.is_none()) {
                self.favorites.insert(category.to_owned(), Vec::new());
                changed = true;
            }
            let name = dialog_field(ui, &mut self.favorite_draft.label, |value| egui::TextEdit::singleline(value).hint_text("Nome"));
            let command = dialog_field(ui, &mut self.favorite_draft.command, |value| egui::TextEdit::multiline(value).desired_rows(3).hint_text("Comando do kernel"));
            if field_entered(&name) {
                command.request_focus();
            }
            let ready = !self.favorite_draft.command.trim().is_empty() && !self.favorite_draft.label.trim().is_empty();
            let submit = ready && command.has_focus() && !egui::Popup::is_any_open(ui.ctx())
                && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, Key::Enter));
            if dialog_button(ui, "New Favorite", (!ready).then_some("Informe o nome e o comando."))
                .on_hover_text("Ctrl+Enter no campo de comando").clicked() || submit
            {
                let category = if category.is_empty() { "Favorite Commands" } else { category };
                self.favorites.entry(category.to_owned()).or_default().push(std::mem::take(&mut self.favorite_draft));
                changed = true;
            }
            for (category, items) in &mut self.favorites {
                let group = ui.collapsing(category, |ui| {
                    let mut remove = None;
                    for (index, favorite) in items.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(&favorite.label).sense(Sense::click())).context_menu(|ui| {
                                copy_menu_item(ui, "Copiar comando", &favorite.command);
                                if ui.button("Remover favorito").clicked() {
                                    remove = Some(index);
                                    ui.close();
                                }
                            });
                            if ui.small_button("Remover").clicked() { remove = Some(index); }
                        });
                    }
                    if let Some(index) = remove {
                        items.remove(index);
                        changed = true;
                    }
                });
                group.header_response.context_menu(|ui| copy_menu_item(ui, "Copiar categoria", category));
            }
        });
        self.favorite_editor = open && !escape;
        if changed { self.save_state(); }
    }

    pub(super) fn windows(&mut self, ctx: &egui::Context) {
        let picker = egui::Id::unique("workspace panel picker");
        if ctx.data(|data| data.get_temp::<bool>(picker).unwrap_or(false)) {
            let response = egui::Modal::new(picker).show(ctx, |ui| {
                ui.heading("Open more panels");
                for panel in Panel::ALL.into_iter().filter(|&panel| panel != Panel::Workspace) {
                    let mut shown = self.panel_shown(panel);
                    if ui.checkbox(&mut shown, panel.label()).changed() {
                        self.actions.push(if shown { Action::FocusPanel(panel) } else { Action::TogglePanel(panel) });
                    }
                }
                ui.button("Done").clicked()
            });
            if response.inner || response.should_close() {
                ctx.data_mut(|data| data.remove::<bool>(picker));
            }
        }
        if let Some((kernel, mut skip)) = self.confirm_delete_workspace.take() {
            let ready = self.workspace_kernel_ready(&kernel);
            let julia = self.lang_of(&kernel) == Lang::Julia;
            let mut cancel = false;
            let mut delete = false;
            let response = egui::Modal::new(egui::Id::new("delete_workspace")).show(ctx, |ui| {
                ui.set_width(406.0);
                ui.horizontal(|ui| {
                    ui.strong("Delete All Variables");
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        cancel = ui.button("×").on_hover_text("Cancel").clicked();
                    });
                });
                ui.separator();
                ui.add_space(GAP_8);
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new("?").color(BLUE).size(DIALOG_QUESTION_PT).strong());
                    ui.vertical(|ui| {
                        ui.label("Are you sure you want to delete all variables in the workspace?");
                        if julia {
                            ui.label("This restarts the Julia kernel and clears its session.");
                        }
                        ui.checkbox(&mut skip, "Do not show this prompt again.");
                    });
                });
                ui.add_space(GAP_12);
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    let button = ui.button("Cancel");
                    initial_focus(&button);
                    cancel |= button.clicked();
                    delete = dialog_button(ui, "Delete All", (!ready).then_some("Aguarde o kernel ficar disponível.")).clicked();
                });
            });
            if delete {
                self.skip_delete_workspace_prompt = skip;
                self.actions.push(Action::DeleteWorkspace(kernel));
            } else if !cancel && !response.should_close() {
                self.confirm_delete_workspace = Some((kernel, skip));
            }
        }
        if let Some((kernel, all)) = self.confirm_workspace_clear.take() {
            let lang = self.lang_of(&kernel);
            let mut keep = true;
            let response = egui::Modal::new(egui::Id::new("clear_workspace_confirm")).show(ctx, |ui| {
                ui.heading(if all { "Limpar funções e variáveis?" } else { "Limpar variáveis?" });
                if all && lang == Lang::Julia {
                    ui.label("Essa opção reinicia o kernel Julia e descarta seu estado.");
                } else if lang == Lang::Julia {
                    ui.label("Variáveis mutáveis passarão a valer nothing.");
                }
                ui.horizontal(|ui| {
                    let cancel = ui.button("Cancelar");
                    initial_focus(&cancel);
                    if cancel.clicked() { keep = false; }
                    let ready = self.active.as_deref() == Some(&kernel) && self.status(&kernel) == KStatus::Idle && !self.busy(&kernel);
                    if dialog_button(ui, "Limpar", (!ready).then_some("Aguarde o kernel ficar disponível.")).clicked() {
                        self.actions.push(match (all, lang) {
                            (true, Lang::Julia) => Action::RestartKernel,
                            (true, _) => Action::ClearWorkspace,
                            (false, _) => Action::ClearWorkspaceVariables,
                        });
                        keep = false;
                    }
                });
            });
            if keep && !response.should_close() { self.confirm_workspace_clear = Some((kernel, all)); }
        }
        if self.confirm_clear_console {
            let response = egui::Modal::new(egui::Id::new("clear_console")).show(ctx, |ui| {
                ui.heading("Limpar Command Window?");
                ui.checkbox(&mut self.skip_clear_console_prompt, "Não perguntar novamente");
                ui.horizontal(|ui| {
                    if ui.button("Limpar").clicked() {
                        self.clear_command_window();
                        self.confirm_clear_console = false;
                    }
                    let cancel = ui.button("Cancelar");
                    initial_focus(&cancel);
                    if cancel.clicked() {
                        self.skip_clear_console_prompt = false;
                        self.confirm_clear_console = false;
                    }
                });
            });
            if response.should_close() && self.confirm_clear_console {
                self.skip_clear_console_prompt = false;
                self.confirm_clear_console = false;
            }
        }
        if self.shortcut_window {
            let mut open = true;
            let mut close = false;
            dialog_window("Keyboard Shortcuts", 380.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                for (key, action) in [
                    ("Ctrl+`", "Terminal ↔ Command Window"), ("Shift+F9", "Enviar seleção ao terminal"), ("Ctrl+1", "Command Window"), ("Ctrl+2", "Command History"),
                    ("Ctrl+3", "Current Folder"), ("Ctrl+4", "Workspace"),
                    ("Ctrl+Shift+T", "Reopen Closed File"), ("Ctrl+O", "Open"),
                    ("Ctrl+S", "Save"), ("F5", "Run"), ("F9", "Run Selection"),
                ] {
                    ui.horizontal(|ui| {
                        copyable_label(ui, RichText::new(key).monospace(), key);
                        copyable_label(ui, action, action);
                    });
                }
                if self.platform.is_web() {
                    ui.separator();
                    ui.label(RichText::new("No navegador, Ctrl+N/Ctrl+T/Ctrl+W são do próprio navegador:").color(crate::theme::muted()));
                    for (key, action) in [
                        ("Ctrl+Alt+N", "Novo script"), ("Ctrl+Alt+T", "Terminal ↔ Command Window"),
                        ("Ctrl+Alt+W", "Fechar o arquivo atual"), ("Ctrl+Alt+R", "Executar"),
                    ] {
                        ui.horizontal(|ui| {
                            copyable_label(ui, RichText::new(key).monospace(), key);
                            copyable_label(ui, action, action);
                        });
                    }
                }
                close = dialog_close_button(ui) || escape;
            });
            self.shortcut_window = open && !close;
        }
        self.favorite_window(ctx);
        if let Some(mut name) = self.layout_name.take() {
            let mut open = true;
            let mut save = false;
            let mut cancel = false;
            centered_dialog("Save Current Layout", 340.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                let input = dialog_field(ui, &mut name, |value| egui::TextEdit::singleline(value).hint_text("Nome do layout"));
                initial_focus(&input);
                let reason = if name.trim().is_empty() { Some("Informe o nome do layout.") }
                    else if self.named_layouts.contains_key(name.trim()) { Some("Já existe um layout com esse nome.") }
                    else { None };
                let enter = field_entered(&input);
                (save, cancel) = dialog_buttons(ui, "Save", reason, enter);
                if enter && reason.is_some() { input.request_focus(); }
                cancel |= escape;
            });
            if save {
                self.named_layouts.insert(name.trim().to_owned(), self.saved_workspace());
                self.save_state();
            } else if open && !cancel {
                self.layout_name = Some(name);
            }
        }
        if let Some(mut line) = self.go_to_line.take() {
            let mut open = true;
            let mut jump = false;
            let mut cancel = false;
            centered_dialog("Go To Line", 340.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                let input = dialog_field(ui, &mut line, |value| egui::TextEdit::singleline(value).hint_text("Número da linha"));
                initial_focus(&input);
                let reason = if self.cur_script().is_none() { Some("Abra um script para ir a uma linha.") }
                    else if !line.trim().parse::<usize>().is_ok_and(|line| line > 0) { Some("Informe um número de linha maior que zero.") }
                    else { None };
                let enter = field_entered(&input);
                (jump, cancel) = dialog_buttons(ui, "Go", reason, enter);
                if enter && reason.is_some() { input.request_focus(); }
                cancel |= escape;
            });
            if let (true, Ok(line), Some(i)) = (jump, line.trim().parse::<usize>(), self.cur_script()) {
                let script = &mut self.scripts[i];
                let pos = editor::line_start_char(&script.text, line.saturating_sub(1));
                script.sel = (pos, pos);
                set_cursor(ctx, script.uid, pos, pos);
                ctx.memory_mut(|memory| memory.request_focus(egui::Id::new(("script", script.uid))));
            } else if open && !cancel {
                self.go_to_line = Some(line);
            }
        }
        self.file_prompt_window(ctx);
        self.file_dialog_window(ctx);
        self.poll_find_files(ctx);
        self.quick_file_window(ctx);
        self.replacement_window(ctx);
        self.package_confirmation(ctx);
        self.undocked_editors(ctx);
        self.git_output_window(ctx);
        if let Some((mut name, mut value)) = self.new_variable.take() {
            let lang = self.active_lang();
            let supported = lang == Lang::Julia || self.active.as_deref().is_some_and(|kernel| self.kernel_is_octave(kernel));
            let ready = self.active.as_ref().is_some_and(|k| self.status(k) == KStatus::Idle && !self.busy(k));
            let mut open = true;
            let mut create = false;
            let mut cancel = false;
            centered_dialog("Nova variável", 380.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                ui.label("Nome");
                let name_field = dialog_field(ui, &mut name, |value| egui::TextEdit::singleline(value));
                initial_focus(&name_field);
                ui.label(format!("Expressão em {}", lang.name()));
                let value_field = dialog_field(ui, &mut value, |value| egui::TextEdit::singleline(value));
                let name = name.trim();
                let valid = name.starts_with(|c: char| c.is_ascii_alphabetic())
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                let reason = if !supported { Some("Selecione um kernel Julia ou Octave.") }
                    else if !ready { Some("Aguarde o kernel ficar disponível.") }
                    else if !valid { Some("Informe um identificador válido.") }
                    else if self.vars.iter().any(|v| v.name == name) { Some("Já existe uma variável com esse nome.") }
                    else if value.trim().is_empty() { Some("Informe uma expressão.") }
                    else { None };
                if field_entered(&name_field) {
                    value_field.request_focus();
                }
                let enter = field_entered(&value_field);
                (create, cancel) = dialog_buttons(ui, "Criar", reason, enter);
                if enter && reason.is_some() { value_field.request_focus(); }
                cancel |= escape;
            });
            if create {
                let code = format!("{} = ({})", name.trim(), value.trim());
                self.run_active(&code, Some(code.clone()));
            } else if open && !cancel {
                self.new_variable = Some((name, value));
            }
        }
        if self.about {
            let mut open = true;
            let mut close = false;
            centered_dialog("Sobre o MATCraft", 400.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                ui.set_width(400.0);
                ui.heading("MATCraft");
                let version = concat!("versão ", env!("CARGO_PKG_VERSION"));
                copyable_label(ui, version, version);
                ui.add_space(GAP_6);
                ui.label("O MATCraft é uma interface inspirada no MATLAB que usa kernels Jupyter para executar código. O MATLAB é um programa independente e não depende do Jupyter.");
                ui.add_space(GAP_6);
                ui.label(
                    RichText::new("Atalhos: F5 executa o script · F9 executa a seleção · Ctrl+Enter executa a seção · Ctrl+Shift+Enter executa e avança · Ctrl+R comenta · Ctrl+C (Command Window) interrompe · clc limpa o console.")
                        .small(),
                );
                ui.add_space(GAP_6);
                ui.label(RichText::new("Licença: GNU AGPL v3 ou posterior.").small().color(crate::theme::muted()));
                close = dialog_close_button(ui) || escape;
            });
            self.about = open && !close;
        }
        if self.octave_help.is_some() {
            let mut open = true;
            let mut diagnose = false;
            let mut close = false;
            dialog_window("Habilitar o Octave", 520.0)
                .open(&mut open)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    let escape = dialog_escape(ui);
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        ui.set_min_width(460.0);
                        if let Some(text) = &self.octave_help {
                            copyable_label(ui, RichText::new(text).monospace(), text);
                        }
                    });
                    ui.add_space(GAP_8);
                    ui.horizontal(|ui| {
                        if ui.button("Diagnóstico de kernels").clicked() {
                            diagnose = true;
                        }
                        close = dialog_close_button(ui);
                    });
                    close |= escape;
                });
            if diagnose {
                self.actions.push(Action::Diagnose);
            }
            if !open || close {
                self.octave_help = None;
            }
        }
        if self.prefs {
            let mut open = true;
            let names: Vec<(String, String)> = self.kernels.iter().filter(|k| k.available).map(|k| (k.name.clone(), k.display_name.clone())).collect();
            let cur = self.active.as_ref().map(|a| self.display_name(a)).unwrap_or_else(|| "(nenhum)".into());
            let active = self.active.clone();
            let mut pick = None;
            let mut close = false;
            centered_dialog("Preferences", 380.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                ui.set_width(380.0);
                egui::Grid::new("prefs").num_columns(2).spacing(vec2(GAP_12, GAP_8)).show(ui, |ui| {
                    ui.label("Tamanho da fonte do código");
                    let font = ui.add(egui::Slider::new(&mut self.font_size, 6.5..=39.0).step_by(1.0));
                    initial_focus(&font);
                    font.context_menu(|ui| copy_menu_item(ui, "Copiar tamanho da fonte", &self.font_size.to_string()));
                    ui.end_row();
                    ui.label("Números de linha");
                    ui.checkbox(&mut self.line_numbers, "").context_menu(|ui| {
                        let label = if self.line_numbers { "Ocultar números de linha" } else { "Mostrar números de linha" };
                        if ui.button(label).clicked() {
                            self.line_numbers = !self.line_numbers;
                            ui.close();
                        }
                    });
                    ui.end_row();
                    ui.label("Kernel ativo");
                    egui::ComboBox::from_id_salt("defk").selected_text(cur).show_ui(ui, |ui| {
                        for (n, d) in &names {
                            let row = ui.selectable_label(active.as_deref() == Some(n.as_str()), d);
                            if row.clicked() {
                                pick = Some(n.clone());
                            }
                            row.context_menu(|ui| copy_menu_item(ui, "Copiar nome do kernel", n));
                        }
                    });
                    ui.end_row();
                });
                close = ui.button("Fechar").clicked() || escape;
            });
            if let Some(n) = pick {
                self.actions.push(Action::SelectKernel(n));
            }
            self.prefs = open && !close;
        }
        if self.diag.is_some() {
            let mut open = true;
            let mut close = false;
            dialog_window("Kernel Manager — diagnóstico", 560.0).open(&mut open).default_height(420.0).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                match &self.diag {
                    Some(None) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Verificando os kernels instalados...");
                        });
                    }
                    Some(Some(d)) => {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            if !d.kernels.iter().any(|k| k.language.eq_ignore_ascii_case("matlab")) {
                                ui.label(RichText::new("MATLAB: kernel Jupyter não encontrado").strong());
                                ui.label("O MATLAB funciona de forma independente e não precisa do Jupyter. O MATCraft, porém, usa kernels Jupyter para executar código; para executar MATLAB aqui, é necessário instalar e registrar um kernel MATLAB compatível.");
                                ui.add_space(GAP_8);
                            }
                            let octave_ready = d.kernels.iter().any(|k| k.ok && k.language.eq_ignore_ascii_case("octave"));
                            if !octave_ready {
                                let kind = if d.kernels.iter().any(|k| k.language.eq_ignore_ascii_case("octave")) {
                                    OctaveAbsence::ExecutableMissing
                                } else {
                                    OctaveAbsence::NotRegistered
                                };
                                ui.label(RichText::new(octave_enable_message(kind, octave_executable_present())).color(RED));
                                ui.add_space(GAP_8);
                            }
                            for p in &d.global {
                                copyable_label(ui, RichText::new(format!("! {}", p.message)).color(RED), &p.message);
                                if let Some(f) = &p.fix {
                                    copyable_label(ui, RichText::new(format!("   -> {f}")).small(), f);
                                }
                            }
                            for k in &d.kernels {
                                ui.add_space(GAP_6);
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(STATUS_DOT, STATUS_DOT), Sense::hover());
                                    ui.painter().circle_filled(r.center(), 4.5, if k.ok { GREEN } else { RED });
                                    copyable_label(ui, RichText::new(&k.display_name).strong(), &k.display_name);
                                    ui.label(RichText::new(format!("({}, {})", k.name, k.language)).color(crate::theme::muted()));
                                });
                                if k.ok {
                                    ui.label(RichText::new("   OK").color(GREEN));
                                }
                                for p in &k.problems {
                                    copyable_label(ui, RichText::new(format!("   {}", p.message)).color(Color32::from_rgb(0xb4, 0x53, 0x09)), &p.message);
                                    if let Some(f) = &p.fix {
                                        copyable_label(ui, RichText::new(format!("     -> {f}")).small(), f);
                                    }
                                }
                            }
                            ui.add_space(GAP_8);
                            let paths = d.search_dirs.join(", ");
                            copyable_label(ui, RichText::new(format!("Pastas de kernelspecs: {paths}")).small().color(crate::theme::muted()), &paths);
                        });
                    }
                    None => {}
                }
                close = dialog_close_button(ui) || escape;
            });
            if !open || close {
                self.diag = None;
            }
        }
        if self.paths.is_some() {
            let mut open = true;
            let lang = self.active_lang();
            let mut close = false;
            dialog_window(format!("Set Path — caminho de busca ({})", lang.name()), 520.0).open(&mut open).default_height(360.0).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                match &self.paths {
                    Some(None) => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Perguntando ao kernel...");
                        });
                    }
                    Some(Some(Ok(v))) => {
                        ui.label(RichText::new("Pastas onde o kernel procura módulos e pacotes, em ordem:").color(crate::theme::muted()));
                        ui.separator();
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for p in v {
                                ui.horizontal(|ui| {
                                    icons::icon_widget(ui, Icon::Folder, AMBER, 15.0);
                                    let path = if p.is_empty() { "." } else { p.as_str() };
                                    copyable_label(ui, RichText::new(if p.is_empty() { "(pasta atual)" } else { path }).monospace(), path);
                                });
                            }
                        });
                    }
                    Some(Some(Err(e))) => {
                        copyable_label(ui, RichText::new(e).color(RED), e);
                    }
                    None => {}
                }
                close = dialog_close_button(ui) || escape;
            });
            if !open || close {
                self.paths = None;
            }
        }
        self.show_octave_mat_prompt(ctx);
        if self.confirm_octave_run.is_some_and(|i| i >= self.scripts.len()) {
            self.confirm_octave_run = None;
        }
        if let Some(i) = self.confirm_octave_run {
            let (name, unsaved) = self.scripts.get(i).map(|script| (script.name.clone(), script.path.is_none())).unwrap_or_default();
            let mut choice = None;
            let mut open = true;
            centered_dialog("Executar arquivo Octave", 460.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                ui.set_max_width(460.0);
                if unsaved {
                    ui.label(format!("{name} ainda não foi salvo. Salvar executa o arquivo com source, no caminho dele, e permite achar funções auxiliares na mesma pasta."));
                } else {
                    ui.label(format!("{name} tem alterações não salvas. Salvar executa o arquivo. Sem salvar, o texto do editor é enviado e o arquivo em disco permanece como está."));
                }
                ui.add_space(GAP_8);
                choice = if escape {
                    Some(SaveChoice::Cancel)
                } else {
                    save_choice_buttons(ui, "Salvar e executar", if unsaved { "Executar o texto" } else { "Executar sem salvar" })
                };
            });
            if !open { choice = Some(SaveChoice::Cancel); }
            match choice {
                Some(SaveChoice::Save) => {
                    self.confirm_octave_run = None;
                    if self.save(i, false) && self.scripts.get(i).is_some_and(|script| script.path.is_some() && !script.dirty) {
                        if self.wants_octave(i) {
                            self.run_saved_octave(i);
                        } else {
                            self.run_script();
                        }
                    }
                }
                Some(SaveChoice::WithoutSaving) => {
                    self.confirm_octave_run = None;
                    self.run_octave_buffer(i);
                }
                Some(SaveChoice::Cancel) => self.confirm_octave_run = None,
                None => {}
            }
        }
        if let Some(i) = self.confirm_close {
            let name = self.scripts.get(i).map(|s| s.name.clone()).unwrap_or_default();
            let mut choice = None;
            let mut open = true;
            centered_dialog("Salvar alterações?", 400.0).open(&mut open).show(ctx, |ui| {
                let escape = dialog_escape(ui);
                ui.label(format!("{name} tem alterações não salvas."));
                ui.add_space(GAP_8);
                choice = if escape {
                    Some(SaveChoice::Cancel)
                } else {
                    save_choice_buttons(ui, "Salvar", "Não salvar")
                };
            });
            if !open { choice = Some(SaveChoice::Cancel); }
            match choice {
                Some(SaveChoice::Save) => {
                    self.confirm_close = None;
                    if self.save(i, false) {
                        self.close_script(i);
                        self.continue_close_scripts();
                    } else {
                        self.close_queue.clear();
                    }
                }
                Some(SaveChoice::WithoutSaving) => {
                    self.confirm_close = None;
                    self.close_script(i);
                    self.continue_close_scripts();
                }
                Some(SaveChoice::Cancel) => {
                    self.confirm_close = None;
                    self.close_queue.clear();
                }
                None => {}
            }
        }
        self.finish_workspace_menu(ctx);
    }
}

fn command_list() -> Vec<(&'static str, Action)> {
    vec![
        ("New Script", Action::NewScript),
        ("Open File...", Action::OpenDialog),
        ("Save", Action::Save),
        ("Save As...", Action::SaveAs),
        ("Run Script (F5)", Action::RunScript),
        ("Run Selection (F9)", Action::RunSelection),
        ("Enviar seleção ao terminal (Shift+F9)", Action::SendToTerminal),
        ("Terminal (Ctrl+`)", Action::ToggleTerminal),
        ("Run Section", Action::RunSection),
        ("Run and Advance", Action::RunAndAdvance),
        ("Run to End", Action::RunToEnd),
        ("Stop / Interrupt Kernel", Action::Interrupt),
        ("Restart Kernel", Action::RestartKernel),
        ("Shut Down Kernel", Action::ShutdownKernel),
        ("Start Kernel", Action::StartKernel),
        ("Import Data...", Action::ImportData),
        ("Clear Workspace", Action::ClearWorkspace),
        ("Clear Command Window", Action::ClearCommands),
        ("Clear Command History", Action::ClearHistory),
        ("Set Path", Action::SetPath),
        ("Preferences", Action::Preferences),
        ("Kernel Diagnostics", Action::Diagnose),
        ("Layout: Two Column", Action::Layout(Preset::TwoColumn)),
        ("Layout: Three Column", Action::Layout(Preset::ThreeColumn)),
        ("Layout: Command Window Only", Action::Layout(Preset::CommandOnly)),
        ("Toggle Toolstrip", Action::ToggleRibbon),
        ("Painel: Current Folder", Action::TogglePanel(Panel::Files)),
        ("Painel: Workspace", Action::TogglePanel(Panel::Workspace)),
        ("Painel: Command History", Action::TogglePanel(Panel::History)),
        ("Painel: Command Window", Action::TogglePanel(Panel::Console)),
        ("Painel: Terminal", Action::TogglePanel(Panel::Terminal)),
        ("Toggle Line Numbers", Action::ToggleLineNumbers),
        ("Comment / Uncomment", Action::Comment),
        ("Insert Section Break", Action::SectionBreak),
        ("Zoom In", Action::Zoom(1.0)),
        ("Zoom Out", Action::Zoom(-1.0)),
        ("Browse for Folder...", Action::BrowseFolder),
        ("About", Action::About),
    ]
}

pub(super) fn icon_button(ui: &mut egui::Ui, icon: Icon, c: Color32, size: f32) -> egui::Response {
    icon_button_enabled(ui, icon, c, size, true)
}

pub(super) fn icon_button_enabled(ui: &mut egui::Ui, icon: Icon, c: Color32, size: f32, on: bool) -> egui::Response {
    sized_icon_button(ui, icon, c, vec2(size + 6.0, size + 4.0), size - 4.0, on)
}

pub(super) fn sized_icon_button(
    ui: &mut egui::Ui, icon: Icon, c: Color32, hit_size: egui::Vec2, icon_size: f32, on: bool,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(hit_size, if on { Sense::click() } else { Sense::hover() });
    if on && resp.hovered() {
        ui.painter().rect_filled(r, HOVER_RADIUS, Color32::from_black_alpha(20));
    }
    icons::paint(ui.painter(), egui::Rect::from_center_size(r.center(), vec2(icon_size, icon_size)), icon, if on { c } else { c.gamma_multiply(0.35) });
    resp
}

pub(super) fn cell(ui: &mut egui::Ui, text: &str, head: bool, w: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, CELL_H), Sense::hover());
    if head {
        ui.painter().rect_filled(r, 0.0, Color32::from_rgb(0xee, 0xf2, 0xf6));
    }
    ui.painter().rect_stroke(r, 0.0, Stroke::new(HAIRLINE, Color32::from_rgb(0xdd, 0xe3, 0xea)), egui::StrokeKind::Inside);
    ui.painter().with_clip_rect(r.shrink(2.0)).text(
        pos2(if head { r.center().x } else { r.right() - 6.0 }, r.center().y),
        if head { Align2::CENTER_CENTER } else { Align2::RIGHT_CENTER },
        text,
        FontId::proportional(CELL_PT),
        if head { crate::theme::muted() } else { crate::theme::text() },
    );
}

pub(super) fn fmt_val(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "".into(),
        serde_json::Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => {
                if f == 0.0 || (f.abs() >= 1e-4 && f.abs() < 1e6) {
                    format!("{f:.4}")
                } else {
                    format!("{f:.4e}")
                }
            }
            _ => n.to_string(),
        },
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub(super) fn shape_text(v: &Variable) -> String {
    match &v.shape {
        Some(s) if s.len() == 1 => format!("1×{}", s[0]),
        Some(s) => s.iter().map(|x| x.to_string()).collect::<Vec<_>>().join("×"),
        None => "1×1".into(),
    }
}
