// SPDX-License-Identifier: AGPL-3.0-or-later
//! Barra de endereço, barra de status, Files, Workspace e Command History.

use craft::behavior::dock::{Action as DockAction, DockEdge, DockPlacement, Permissions, Target};

use crate::commands::WorkspaceShortcut;
use super::menus::*;
use super::*;

/// Espessura de um traço de 1 px: contorno das barras, do campo de caminho e do cabeçalho do Files.
const HAIRLINE: f32 = 1.0;
/// Margem interna da barra de endereço (desenho do componente).
const ADDRESS_BAR_MARGIN: egui::Margin = egui::Margin::symmetric(6, 3);
/// Margem interna do campo de caminho da barra de endereço (desenho do componente).
const PATH_FIELD_MARGIN: egui::Margin = egui::Margin::symmetric(6, 1);
/// Margem interna da barra de status (desenho do componente).
const STATUS_BAR_MARGIN: egui::Margin = egui::Margin::symmetric(8, 3);
/// Margem interna da pastilha de kernel da barra de status (desenho do componente).
const STATUS_CHIP_MARGIN: egui::Margin = egui::Margin::symmetric(8, 1);
/// Raio dos cantos da pastilha de kernel da barra de status (desenho do componente).
const STATUS_CHIP_RADIUS: u8 = 4;
/// Caixa de um botão de pasta da barra de endereço (desenho do componente).
const FOLDER_BUTTON_SIZE: egui::Vec2 = egui::Vec2::new(21.0, 20.0);
/// Caixa do ponto de status do kernel na barra de status (desenho do componente).
const STATUS_DOT_SIZE: egui::Vec2 = egui::Vec2::new(9.0, 9.0);
/// Caixa da seta do seletor de kernel na barra de status (desenho do componente).
const STATUS_CARET_SIZE: egui::Vec2 = egui::Vec2::new(10.0, 10.0);
/// Espaço entre os botões e o campo de caminho da barra de endereço.
const ADDRESS_PATH_GAP: f32 = 4.0;
/// Espaço entre a pastilha de kernel e o estado do kernel na barra de status.
const STATUS_GAP_S: f32 = 6.0;
/// Espaço antes do aviso de conexão na barra de status.
const STATUS_GAP_M: f32 = 10.0;
/// Espaço antes do toast na barra de status.
const STATUS_GAP_L: f32 = 16.0;
/// Altura do cabeçalho de colunas do painel Files (desenho do componente).
const FILES_HEADER_H: f32 = 20.0;
/// Altura de uma linha da árvore de arquivos (desenho do componente).
const FILE_ROW_H: f32 = 21.0;
/// Largura da seta de expandir de uma linha da árvore de arquivos (desenho do componente).
const FILE_ARROW_W: f32 = 16.0;
/// Caixa do ícone de arquivo ou pasta na árvore de arquivos (desenho do componente).
const FILE_ICON_SIZE: egui::Vec2 = egui::Vec2::new(16.0, 16.0);
/// Corpo do rótulo das colunas do Files e do tamanho dos arquivos.
const FILES_LABEL_PT: f32 = 11.5;
/// Corpo do nome do arquivo na lista do Files.
const FILES_NAME_PT: f32 = 12.5;
/// Espessura da seta de ordenação do cabeçalho do Files (desenho do componente).
const SORT_ARROW_STROKE_W: f32 = 1.2;
/// Meia-largura das hastes da seta de ordenação do Files (desenho do componente).
const SORT_ARROW_HALF_W: f32 = 3.0;
/// Altura das hastes da seta de ordenação do Files (desenho do componente).
const SORT_ARROW_HALF_H: f32 = 3.5;
/// Espaço antes de "(pasta vazia)" na lista de arquivos.
const FILES_EMPTY_GAP: f32 = 8.0;
/// Triângulo da pasta aberta na árvore de arquivos (desenho do componente).
const FOLDER_OPEN_TRIANGLE: [egui::Vec2; 3] = [vec2(-4.0, -2.0), vec2(4.0, -2.0), vec2(0.0, 3.0)];
/// Triângulo da pasta fechada na árvore de arquivos (desenho do componente).
const FOLDER_CLOSED_TRIANGLE: [egui::Vec2; 3] = [vec2(-2.0, -4.0), vec2(3.0, 0.0), vec2(-2.0, 4.0)];
/// Margem interna do campo de busca do painel Command History (desenho do componente).
const HISTORY_SEARCH_MARGIN: egui::Vec2 = egui::Vec2::new(4.0, 2.0);

fn workspace_menu_row(
    ui: &mut egui::Ui,
    label: &str,
    shortcut: Option<WorkspaceShortcut>,
    disabled: Option<&str>,
) -> egui::Response {
    let mut button = egui::Button::new(label).frame_when_inactive(false);
    if let Some(shortcut) = shortcut {
        button = button.shortcut_text(shortcut.binding().1);
    }
    let response = ui.add_enabled(disabled.is_none(), button);
    if let Some(reason) = disabled {
        response.on_disabled_hover_text(reason)
    } else {
        response
    }
}

impl MATCraft {
    pub(super) fn address_bar(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        // A barra de endereço e dock_area recebem o mesmo Ui raiz.
        let maximize_id = ui.scope_id().with("matcraft dock maximized");
        let shortcuts = ctx.data_mut(|data| {
            data.insert_temp(egui::Id::unique("workspace maximize id"), maximize_id);
            data.remove_temp::<Vec<WorkspaceShortcut>>(egui::Id::unique("workspace shortcuts"))
        });
        for shortcut in shortcuts.into_iter().flatten() {
            if self.workspace_shortcut_disabled(shortcut).is_none() {
                self.run_workspace_shortcut(ctx, shortcut);
                egui::Popup::close_all(ctx);
            }
        }

        let mut acts = vec![];
        egui::Panel::top("address")
            .exact_size(28.0)
            .frame(egui::Frame::new().fill(crate::theme::panel_head()).inner_margin(ADDRESS_BAR_MARGIN).stroke(Stroke::new(HAIRLINE, crate::theme::border())))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let c = crate::theme::context_blue();
                    let folder_button = |ui: &mut egui::Ui, icon, color, enabled| {
                        sized_icon_button(ui, icon, color, FOLDER_BUTTON_SIZE, 16.0, enabled)
                    };
                    if folder_button(ui, Icon::ArrowLeft, c, !self.back.is_empty()).on_hover_text("Voltar à pasta anterior").clicked() {
                        acts.push(Action::FolderBack);
                    }
                    if folder_button(ui, Icon::ArrowRight, c, !self.fwd.is_empty()).on_hover_text("Avançar no histórico de pastas").clicked() {
                        acts.push(Action::FolderForward);
                    }
                    if folder_button(ui, Icon::FolderUp, c, self.cwd.parent().is_some())
                        .on_hover_text("Subir um nível").clicked()
                    {
                        acts.push(Action::FolderUp);
                    }
                    if folder_button(ui, Icon::FolderBrowse, GREEN, self.dialogs_ok())
                        .on_hover_text(if self.dialogs_ok() { "Procurar pasta" } else { "No navegador, navegue pelas pastas no painel Files" })
                        .clicked()
                    {
                        acts.push(Action::BrowseFolder);
                    }
                    if !self.platform.is_web() {
                        let drive = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
                            .map(|home| PathBuf::from(home).join("MATLAB Drive"))
                            .filter(|path| path.is_dir());
                        let button = folder_button(ui, Icon::FolderCloud, c, drive.is_some())
                            .on_hover_text(if drive.is_some() { "Abrir MATLAB Drive" } else { "Pasta local MATLAB Drive indisponível" });
                        if let Some(path) = drive.filter(|_| button.clicked()) {
                            acts.push(Action::ChangeDir(path));
                        }
                    }
                    if self.platform.is_web() {
                        if icon_button(ui, Icon::ImportData, c, 18.0)
                            .on_hover_text("Enviar arquivo de fora da pasta")
                            .clicked()
                        {
                            self.upload_files();
                        }
                        let selected = self.file_sel.as_ref().and_then(|path| {
                            self.files.iter().find(|entry| !entry.is_dir && &entry.path == path).map(|_| path.clone())
                        }).or_else(|| self.cur_script().and_then(|index| self.scripts[index].path.clone()));
                        if icon_button_enabled(ui, Icon::Download, c, 18.0, selected.is_some())
                            .on_hover_text("Baixar o arquivo selecionado ou o documento atual")
                            .clicked()
                        {
                            if let Some(path) = selected {
                                self.download_file(path);
                            }
                        }
                    }
                    ui.add_space(ADDRESS_PATH_GAP);
                    let path_width = ui.available_width();
                    let path_frame = egui::Frame::new().fill(crate::theme::sunken())
                        .stroke(Stroke::new(HAIRLINE, crate::theme::border())).inner_margin(PATH_FIELD_MARGIN);
                    path_frame.show(ui, |ui| {
                        ui.set_width((path_width - path_frame.total_margin().sum().x).max(0.0));
                        egui::ScrollArea::horizontal()
                            .id_salt("current_folder_path")
                            .auto_shrink([false, true])
                            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    icons::icon_widget(ui, Icon::FolderOpen, AMBER, 15.0);
                                    let mut acc = PathBuf::new();
                                    let comps: Vec<_> = self.cwd.components().collect();
                                    for (i, comp) in comps.iter().enumerate() {
                                        acc.push(comp.as_os_str());
                                        let label = if i == 0 { "/".to_string() } else { comp.as_os_str().to_string_lossy().to_string() };
                                        if i > 1 {
                                            ui.label(RichText::new("›").color(crate::theme::muted()));
                                        }
                                        let r = ui.add(egui::Label::new(RichText::new(label).color(crate::theme::text())).sense(Sense::click()));
                                        if r.hovered() {
                                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if r.clicked() {
                                            acts.push(Action::ChangeDir(acc.clone()));
                                        }
                                    }
                                });
                            });
                    });
                });
            });
        self.actions.extend(acts);
    }

    pub(super) fn status_bar(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui) {
        let amber = Color32::from_rgb(0xd9, 0x77, 0x06);
        let gray = Color32::from_rgb(0x9c, 0xa3, 0xaf);
        let (dot, label, status) = match &self.active {
            Some(k) => {
                let st = self.status(k);
                let busy = self.busy(k);
                let dot = match (st, busy) {
                    (KStatus::Off, _) => gray,
                    (KStatus::Starting, _) | (_, true) => amber,
                    _ => GREEN,
                };
                let status = match (st, busy) {
                    (KStatus::Off, _) => "Kernel parado",
                    (KStatus::Starting, _) => "Iniciando kernel...",
                    (_, true) => "Busy",
                    _ => "Ready",
                };
                (dot, self.display_name(k), status)
            }
            None => (gray, "Sem kernel".to_string(), if self.kernels.is_empty() { "Procurando kernels..." } else { "Escolha um kernel" }),
        };
        let mut open_kernel = None;
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .frame(egui::Frame::new().fill(crate::theme::bg()).inner_margin(STATUS_BAR_MARGIN).stroke(Stroke::new(HAIRLINE, crate::theme::border())))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let r = egui::Frame::new()
                        .fill(crate::theme::panel_head())
                        .stroke(Stroke::new(HAIRLINE, crate::theme::border()))
                        .corner_radius(STATUS_CHIP_RADIUS)
                        .inner_margin(STATUS_CHIP_MARGIN)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(STATUS_DOT_SIZE, Sense::hover());
                                ui.painter().circle_filled(r.center(), 4.0, dot);
                                ui.label(RichText::new(&label).color(crate::theme::text()));
                                let (cr, _) = ui.allocate_exact_size(STATUS_CARET_SIZE, Sense::hover());
                                widgets::caret(ui.painter(), cr.center(), crate::theme::muted());
                            });
                        })
                        .response
                        .interact(Sense::click())
                        .on_hover_text("Kernel / linguagem");
                    if r.clicked() {
                        open_kernel = Some(r.clone());
                    }
                    ui.add_space(STATUS_GAP_S);
                    ui.label(RichText::new(status).color(crate::theme::text()));
                    if !self.connection.is_connected() {
                        ui.add_space(STATUS_GAP_M);
                        ui.label(RichText::new(self.connection.label()).color(RED));
                    }
                    if let Some((t, _)) = &self.toast {
                        ui.add_space(STATUS_GAP_L);
                        ui.label(RichText::new(t).color(RED));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        if let Some(i) = self.cur_script() {
                            let s = &self.scripts[i];
                            let line = editor::line_of(&s.text, s.sel.1);
                            let col = s.sel.1.saturating_sub(editor::line_start_char(&s.text, line)) + 1;
                            ui.label(RichText::new(format!("Ln {}  Col {}", line + 1, col)).color(crate::theme::text()));
                            ui.label(RichText::new(s.lang.file_label()).color(crate::theme::text()));
                        }
                        ui.label(RichText::new("LF").color(crate::theme::text()));
                        ui.label(RichText::new("UTF-8").color(crate::theme::text()));
                        ui.label(RichText::new(format!("Editor: {:.0}%", self.font_size / editor::BASE_FONT_SIZE * 100.0)).color(crate::theme::text()));
                    });
                });
            });
        if let Some(r) = open_kernel {
            self.open_menu("kernel", &r, true);
        }
    }

    /// O conteúdo de um painel encaixável.
    pub(super) fn panel_body(&mut self, ui: &mut egui::Ui, panel: Panel) {
        if matches!(panel, Panel::Files | Panel::History | Panel::Console | Panel::Terminal) {
            self.dock_header(ui, panel);
        }
        match panel {
            Panel::Files => self.files_panel(ui),
            Panel::Workspace => self.workspace_panel(ui),
            Panel::History => self.history_panel(ui),
            Panel::Console => self.command_window(ui),
            Panel::Terminal => self.terminal_panel(ui),
            Panel::Figures => self.figures_view(ui),
            Panel::Documents => self.documents(ui),
            // As ferramentas desenham o corpo inline, como antes na lateral (D30).
            Panel::Tools => {
                if self.tool_panels.find_open {
                    self.sidebar_item_body(ui, super::tools_panel::SidebarItem::FindFiles);
                }
                if self.tool_panels.addons_open {
                    self.sidebar_item_body(ui, super::tools_panel::SidebarItem::AddOns);
                }
            }
        }
    }

    pub(super) fn focus_pane_on_press(&mut self, ui: &egui::Ui, rect: egui::Rect, pane: ActivePane) {
        if self.active_pane != pane && ui.rect_contains_pointer(rect)
            && ui.input(|input| input.pointer.any_pressed())
        {
            self.active_pane = pane;
            ui.ctx().request_repaint();
        }
    }

    fn dock_header(&mut self, ui: &mut egui::Ui, panel: Panel) {
        let pane = ActivePane::Docked(panel);
        self.focus_pane_on_press(ui, ui.available_rect_before_wrap(), pane);
        let detached = self.dock_floating(panel);
        let close = (!detached).then_some("Ocultar painel (View ▸ Panels traz de volta)");
        let (title, more, closed) =
            widgets::panel_header(ui, panel.icon(), panel.label(), self.active_pane == pane, close);
        if panel == Panel::Workspace {
            egui::Popup::menu(&more).show(|ui| self.workspace_menu(ui));
            title.union(more).context_menu(|ui| self.workspace_menu(ui));
        } else if more.clicked() || title.secondary_clicked() {
            let at = if more.clicked() {
                more.rect.left_bottom()
            } else {
                title.interact_pointer_pos().unwrap_or(title.rect.left_bottom())
            };
            Self::open_dock_menu(ui, panel, at);
        }
        if closed {
            if panel == Panel::Workspace {
                self.workspace_collapsed = false;
            }
            self.actions.push(Action::TogglePanel(panel));
        }
        ui.add_space(-ui.spacing().item_spacing.y);
    }

    pub(super) fn open_dock_menu(ui: &egui::Ui, panel: Panel, at: egui::Pos2) {
        craft::ui::docking::open_panel_menu(ui.ctx(), panel, at);
        ui.ctx().request_repaint();
    }


    fn files_panel(&mut self, ui: &mut egui::Ui) {
        self.refresh_files_if_changed();
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let (r, header) = ui.allocate_exact_size(vec2(ui.available_width(), FILES_HEADER_H), Sense::click());
        header.context_menu(|ui| self.folder_context_menu(ui));
        if self.file_view.mark_off_path && !self.file_view.paths_requested
            && matches!(self.active_lang(), Lang::Python | Lang::Julia)
        {
            if let Some(kernel) = self.active.as_ref().filter(|k| self.status(k) == KStatus::Idle && !self.busy(k)) {
                self.file_view.paths_requested = true;
                self.bridge.paths(kernel);
            }
        }
        let off_path = self.file_view.mark_off_path && self.file_view.search_paths.as_ref().is_some_and(|paths| {
            !paths.iter().any(|path| std::path::Path::new(path) == self.cwd)
        });
        ui.painter().rect_filled(r, 0.0, crate::theme::bg());
        // Cabeçalho como no MATLAB: um clique ordena pela coluna, outro inverte a ordem.
        let split = if self.file_view.hide_size { r.right() } else { (r.right() - 64.0).max(r.left()) };
        for (by_size, label, column) in [(false, "Name", r.with_max_x(split)), (true, "Size", r.with_min_x(split))] {
            if by_size && self.file_view.hide_size {
                continue;
            }
            let response = ui.interact(column, ui.id().with(("files_column", label)), Sense::click());
            response.context_menu(|ui| self.folder_context_menu(ui));
            if response.hovered() {
                ui.painter().rect_filled(column, 0.0, crate::theme::hover());
            }
            if response.clicked() {
                self.file_view.sort_by(by_size);
            }
            let (x, align) = if by_size { (r.right() - 10.0, Align2::RIGHT_CENTER) } else { (r.left() + 26.0, Align2::LEFT_CENTER) };
            let text = ui.painter().text(pos2(x, r.center().y), align, label, FontId::proportional(FILES_LABEL_PT), crate::theme::muted());
            if self.file_view.sort_by_size == by_size {
                // seta da ordem: no fim da coluna Name, e à esquerda do texto Size
                let center = pos2(if by_size { text.left() - 7.0 } else { column.right() - 12.0 }, r.center().y);
                let up = if self.file_view.descending { -1.0 } else { 1.0 };
                let stroke = Stroke::new(SORT_ARROW_STROKE_W, crate::theme::text());
                let tip = center - vec2(0.0, 4.5 * up);
                ui.painter().line_segment([center + vec2(0.0, 4.5 * up), tip], stroke);
                ui.painter().line_segment([tip, tip + vec2(-SORT_ARROW_HALF_W, SORT_ARROW_HALF_H * up)], stroke);
                ui.painter().line_segment([tip, tip + vec2(SORT_ARROW_HALF_W, SORT_ARROW_HALF_H * up)], stroke);
            }
        }
        ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
        let mut acts = vec![];

        egui::ScrollArea::vertical().id_salt("files").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.files.is_empty() {
                ui.add_space(FILES_EMPTY_GAP);
                ui.label(RichText::new("   (pasta vazia)").color(crate::theme::muted()));
            }
            self.file_tree_rows(ui, self.files.clone(), 0, off_path, &mut acts);
            let top = ui.next_widget_position().y;
            let height = (ui.clip_rect().bottom() - top).max(0.0);
            let (_, background) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
            background.context_menu(|ui| self.folder_context_menu(ui));
        });
        self.actions.extend(acts);
    }

    fn file_tree_rows(
        &mut self,
        ui: &mut egui::Ui,
        mut entries: Vec<FileEntry>,
        depth: usize,
        off_path: bool,
        acts: &mut Vec<Action>,
    ) {
        self.file_view.sort(&mut entries);
        let mut previous_type = None;
        for f in entries {
            if self.file_view.group_by_type && previous_type != Some(f.is_dir) {
                ui.label(if f.is_dir { "Pastas" } else { "Arquivos" });
                previous_type = Some(f.is_dir);
            }
            let path = f.path.clone();
            let indent = depth as f32 * 16.0;
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), FILE_ROW_H), Sense::hover());
            let arrow_x = (r.left() + indent).min(r.right() - 16.0).max(r.left());
            let arrow = egui::Rect::from_min_size(pos2(arrow_x, r.top()), vec2(FILE_ARROW_W, r.height()));
            let mut expanded = self.file_view.expanded.contains(&path);
            if f.expandable {
                let toggle = ui.interact(arrow, ui.id().with((&path, "expand")), Sense::click());
                if toggle.clicked() {
                    if expanded {
                        self.file_view.expanded.remove(&path);
                    } else {
                        self.file_view.expanded.insert(path.clone());
                    }
                    expanded = !expanded;
                }
            }
            let click_rect = if f.expandable { r.with_min_x(arrow.right().min(r.right())) } else { r };
            let resp = ui.interact(click_rect, ui.id().with((&path, "row")), Sense::click());
            if self.file_selection.contains(&path) || (self.file_selection.is_empty() && self.file_sel.as_deref() == Some(path.as_path())) {
                ui.painter().rect_filled(r, 0.0, crate::theme::select());
            } else if resp.hovered() {
                ui.painter().rect_filled(r, 0.0, crate::theme::hover());
            }
            if f.expandable {
                let center = arrow.center();
                let offsets = if expanded {
                    FOLDER_OPEN_TRIANGLE
                } else {
                    FOLDER_CLOSED_TRIANGLE
                };
                ui.painter().add(egui::Shape::convex_polygon(
                    offsets.into_iter().map(|offset| center + offset).collect(),
                    crate::theme::text(),
                    Stroke::NONE,
                ));
            }
            let lang = Lang::from_path(&f.name);
            let icon_rect = egui::Rect::from_min_size(pos2(arrow.right() + 2.0, r.center().y - 8.0), FILE_ICON_SIZE);
            if f.is_dir {
                icons::paint(ui.painter(), icon_rect, Icon::Folder, AMBER);
            } else {
                icons::file(ui.painter(), icon_rect, &f.name);
            }
            let name_start = arrow.right() + 22.0;
            let name_end = r.right() - if !f.is_dir && !self.file_view.hide_size { 64.0 } else { 6.0 };
            if self.inline_folder_name.as_ref().is_some_and(|edit| edit.path == path) {
                self.inline_folder_name_row(ui, r, name_start, name_end);
                continue;
            }
            ui.painter().with_clip_rect(r.with_max_x(name_end)).text(
                pos2(name_start, r.center().y), Align2::LEFT_CENTER, &f.name,
                FontId::proportional(FILES_NAME_PT), if off_path && !f.is_dir { crate::theme::muted() } else { crate::theme::text() },
            );
            if !f.is_dir && !self.file_view.hide_size {
                ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, human_size(f.size), FontId::proportional(FILES_LABEL_PT), crate::theme::muted());
            }
            if resp.clicked() {
                if ui.input(|input| input.modifiers.command) {
                    if !self.file_selection.remove(&path) {
                        self.file_selection.insert(path.clone());
                    }
                } else {
                    self.file_selection.clear();
                    self.file_selection.insert(path.clone());
                    if !f.is_dir {
                        acts.push(Action::OpenFile(path.clone()));
                    }
                }
                self.file_sel = Some(path.clone());
            }
            if f.is_dir && resp.double_clicked() {
                acts.push(Action::ChangeDir(path.clone()));
            }
            resp.context_menu(|ui| {
                self.folder_context_menu(ui);
                ui.separator();
                ui.menu_button(if f.is_dir { "Folder Actions" } else { "File Actions" }, |ui| {
                    if f.is_dir {
                        if ui.button("Abrir pasta").clicked() {
                            acts.push(Action::ChangeDir(path.clone()));
                            ui.close();
                        }
                    } else {
                        if ui.button("Abrir no editor").clicked() {
                            acts.push(Action::OpenFile(path.clone()));
                            ui.close();
                        }
                        if lang.is_some() && ui.button("Executar").clicked() {
                            acts.push(Action::RunFile(path.clone()));
                            ui.close();
                        }
                    }
                    if f.is_dir {
                        let pinned = self.pinned_folders.contains(&path);
                        if ui.button(if pinned { "Unpin Folder" } else { "Pin Folder" }).clicked() {
                            self.toggle_pinned_folder(path.clone());
                            ui.close();
                        }
                    }
                    if f.is_dir && self.active_lang() == Lang::Julia {
                        ui.menu_button("Search Path", |ui| {
                            for (label, add, recursive) in [
                                ("Add Folder", true, false), ("Add with Subfolders", true, true),
                                ("Remove Folder", false, false), ("Remove with Subfolders", false, true),
                            ] {
                                if ui.button(label).clicked() {
                                    acts.push(Action::ChangeSearchPath { folder: path.clone(), add, recursive });
                                    ui.close();
                                }
                            }
                        });
                    }
                    if ui.add_enabled(self.open_external_ok(), egui::Button::new("Abrir externamente"))
                        .on_disabled_hover_text("Abrir no sistema não existe no navegador.")
                        .clicked()
                    {
                        acts.push(Action::OpenExternal(path.clone(), false));
                        ui.close();
                    }
                    if ui.add_enabled(self.open_external_ok(), egui::Button::new("Mostrar no gerenciador de arquivos"))
                        .on_disabled_hover_text("Abrir no sistema não existe no navegador.")
                        .clicked()
                    {
                        acts.push(Action::OpenExternal(path.clone(), true));
                        ui.close();
                    }
                    if ui.button("Renomear…").clicked() {
                        self.file_prompt = Some(file_ops::FilePrompt::rename(path.clone(), f.name.clone()));
                        ui.close();
                    }
                    for (label, cut) in [("Copiar", false), ("Recortar", true)] {
                        if ui.button(label).clicked() {
                            self.file_clipboard = Some((self.file_action_targets(&path), cut));
                            ui.close();
                        }
                    }
                    if ui.button("Excluir…").clicked() {
                        self.file_prompt = Some(file_ops::FilePrompt::delete(self.file_action_targets(&path)));
                        ui.close();
                    }
                    if ui.button("Copiar caminho").clicked() {
                        self.platform.copy_text(ui.ctx(), &path.to_string_lossy());
                        ui.close();
                    }
                    if self.platform.is_web() && !f.is_dir && ui.button("Baixar").clicked() {
                        self.download_file(path.clone());
                        ui.close();
                    }
                    if ui.button("Atualizar").clicked() {
                        acts.push(Action::RefreshFiles);
                        ui.close();
                    }
                });
            });
            if f.expandable && expanded {
                if !self.file_view.children.contains_key(&path) {
                    self.request_file_children(path.clone());
                }
                let children = self.file_view.children.get(&path).cloned().unwrap_or(Err("Carregando…".to_string()));
                match children {
                    Ok(children) => {
                        let child_off_path = self.file_view.mark_off_path && self.file_view.search_paths.as_ref().is_some_and(|paths| {
                            !paths.iter().any(|entry| std::path::Path::new(entry) == path)
                        });
                        self.file_tree_rows(ui, children, depth + 1, child_off_path, acts);
                    },
                    Err(error) => {
                        ui.label(RichText::new(format!("Não foi possível abrir a pasta: {error}")).color(crate::theme::muted()));
                    }
                }
            }
        }
    }

    fn inline_folder_name_row(&mut self, ui: &mut egui::Ui, row: egui::Rect, start: f32, end: f32) {
        let Some(mut edit) = self.inline_folder_name.take() else { return };
        let bounds = egui::Rect::from_min_max(pos2(start, row.top()), pos2(end.max(start + 12.0), row.bottom()));
        let id = ui.id().with(("new_folder_name", &edit.path));
        let response = ui.put(bounds, egui::TextEdit::singleline(&mut edit.name).id(id).desired_width(bounds.width()));
        let was_initial = edit.focus;
        if was_initial {
            response.scroll_to_me(Some(Align::Center));
            response.request_focus();
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(edit.name.chars().count()))));
                state.store(ui.ctx(), id);
            }
            edit.focus = false;
        }
        let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
        let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
        if !was_initial && escape && (response.has_focus() || response.lost_focus()) {
            response.surrender_focus();
        } else if !was_initial && (response.lost_focus() || (response.has_focus() && enter)) {
            self.confirm_inline_folder(edit);
        } else {
            self.inline_folder_name = Some(edit);
        }
    }

    pub(super) fn new_file_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("New", |ui| {
            if ui.button("Folder").clicked() {
                self.new_folder_inline();
                ui.close();
            }
            if ui.button("Script").clicked() {
                self.actions.push(Action::NewScript);
                ui.close();
            }
            if ui.button("File").clicked() {
                self.file_prompt = Some(file_ops::FilePrompt::new(self.cwd.clone(), false));
                ui.close();
            }
        });
    }

    pub(super) fn workspace_panel(&mut self, ui: &mut egui::Ui) {
        if self.workspace_collapsed {
            ui.add_space((ui.available_height() - widgets::PANEL_HEADER_HEIGHT).max(0.0));
        }
        self.dock_header(ui, Panel::Workspace);
        if !self.workspace_collapsed && ui.available_height() > 0.0 {
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.workspace_table(ui);
            });
        }
    }

    fn workspace_command_kernel_ready(&self) -> bool {
        self.active.as_ref().is_some_and(|kernel| {
            self.workspace_kernel_ready(kernel)
                && (self.kernel_is_octave(kernel) || matches!(self.lang_of(kernel), Lang::Julia | Lang::Python | Lang::R))
        })
    }

    fn workspace_shortcut_disabled(&self, shortcut: WorkspaceShortcut) -> Option<&'static str> {
        use WorkspaceShortcut::*;

        const EMPTY: &str = "O Workspace está vazio.";
        const KERNEL: &str = "Requer um kernel compatível pronto.";
        match shortcut {
            New | Save if !self.workspace_command_kernel_ready() => Some(KERNEL),
            Save | SelectAll if self.vars.is_empty() => Some(EMPTY),
            Refresh if !self.active.as_ref().is_some_and(|k| self.status(k) == KStatus::Idle && !self.busy(k)) => {
                Some("Requer um kernel pronto.")
            }
            Print => Some("Impressão do Workspace não está implementada."),
            Maximize if self.dock_floating(Panel::Workspace) => Some("Encaixe o Workspace para maximizar o painel."),
            _ => None,
        }
    }

    fn run_workspace_shortcut(&mut self, ctx: &egui::Context, shortcut: WorkspaceShortcut) {
        match shortcut {
            WorkspaceShortcut::New => self.actions.push(Cmd::NewVariable.action()),
            WorkspaceShortcut::Save => self.actions.push(Cmd::SaveWorkspace.action()),
            WorkspaceShortcut::Refresh => self.actions.push(Cmd::RefreshWorkspace.action()),
            WorkspaceShortcut::SelectAll => {
                self.var_selection = self.vars.iter().map(|var| var.name.clone()).collect();
                self.var_sel = self.var_selection.iter().next().cloned();
            }
            WorkspaceShortcut::Print => {}
            WorkspaceShortcut::Maximize => {
                ctx.data_mut(|data| {
                    if let Some(id) = data.get_temp::<egui::Id>(egui::Id::unique("workspace maximize id")) {
                        if data.get_temp::<Panel>(id) == Some(Panel::Workspace) {
                            data.remove::<Panel>(id);
                        } else {
                            data.insert_temp(id, Panel::Workspace);
                            self.workspace_collapsed = false;
                        }
                    }
                });
                ctx.request_repaint();
            }
        }
    }

    fn workspace_menu(&mut self, ui: &mut egui::Ui) {
        use WorkspaceShortcut::*;

        const PANEL: Panel = Panel::Workspace;
        ui.set_min_width(155.0);
        let shortcut_row = |app: &mut Self, ui: &mut egui::Ui, label, shortcut| {
            let disabled = app.workspace_shortcut_disabled(shortcut);
            if workspace_menu_row(ui, label, Some(shortcut), disabled).clicked() {
                app.run_workspace_shortcut(ui.ctx(), shortcut);
                ui.close();
            }
        };

        shortcut_row(self, ui, "New", New);
        shortcut_row(self, ui, "Save Workspace", Save);
        let clear_disabled = if !self.workspace_command_kernel_ready() {
            Some("Requer um kernel compatível pronto.")
        } else {
            self.vars.is_empty().then_some("O Workspace está vazio.")
        };
        if workspace_menu_row(ui, "Clear Workspace", None, clear_disabled).clicked() {
            self.actions.push(Action::RequestWorkspaceClear(false));
            ui.close();
        }
        shortcut_row(self, ui, "Refresh", Refresh);
        ui.separator();

        shortcut_row(self, ui, "Select All", SelectAll);
        shortcut_row(self, ui, "Print...", Print);
        ui.separator();

        if workspace_menu_row(ui, "Open more panels...", None, None).clicked() {
            ui.data_mut(|data| data.insert_temp(egui::Id::unique("workspace panel picker"), true));
            ui.close();
        }
        ui.separator();

        let floating = self.dock_floating(PANEL);
        let layout = self.workspace.layout();
        let column = layout.place(&PANEL).and_then(|place| layout.column(&place));
        let minimize_disabled = match column {
            Some(column) if column.iconic => Some("A barra lateral já está minimizada."),
            Some(_) if !floating => None,
            _ => Some("O Workspace precisa estar em uma barra lateral."),
        };
        ui.menu_button("Move Workspace", |ui| {
            let edge_of = |panel| layout.location(&panel).ok()
                .and_then(|location| location.group?.column?.side);
            for (label, edge) in [("Left Sidebar", DockEdge::Start), ("Right Sidebar", DockEdge::End)] {
                let disabled = (edge_of(PANEL) == Some(edge)).then_some("O Workspace já está nesta barra lateral.");
                if workspace_menu_row(ui, label, None, disabled).clicked() {
                    let target = crate::dockmodel::PANELS.into_iter()
                        .find(|&panel| panel != PANEL && edge_of(panel) == Some(edge))
                        .map_or_else(|| Target::new_dock(edge), |anchor| Target::at(anchor, DockPlacement::column(true)));
                    Self::queue_workspace_dock_action(ui, DockAction::move_panel(PANEL, target));
                    ui.close();
                }
            }
            let disabled = floating.then_some("O Workspace já está em uma janela flutuante.");
            if workspace_menu_row(ui, "Floating Window", None, disabled).clicked() {
                self.actions.push(Action::UndockPanel(PANEL));
                ui.close();
            }
        });
        ui.separator();

        shortcut_row(self, ui, "Maximize", Maximize);
        let collapse = workspace_menu_row(ui, "Collapse Panel", None, None);
        let collapse = if self.workspace_collapsed {
            collapse.on_hover_text("Expandir o painel recolhido.")
        } else {
            collapse
        };
        if collapse.clicked() {
            self.workspace_collapsed = !self.workspace_collapsed;
            ui.close();
        }
        if workspace_menu_row(ui, "Minimize Sidebar", None, minimize_disabled).clicked() {
            Self::queue_workspace_dock_action(ui, DockAction::set_iconic(PANEL, true));
            ui.close();
        }
        if workspace_menu_row(ui, "Close", None, None).clicked() {
            self.workspace_collapsed = false;
            Self::queue_workspace_dock_action(ui, DockAction::close(PANEL));
            ui.close();
        }
    }

    fn queue_workspace_dock_action(ui: &egui::Ui, action: DockAction<Panel>) {
        ui.data_mut(|data| data.insert_temp(egui::Id::unique("workspace dock action"), Some(action)));
    }

    pub(super) fn finish_workspace_menu(&mut self, ctx: &egui::Context) {
        if let Some(action) = ctx.data_mut(|data| {
            data.remove_temp::<Option<DockAction<Panel>>>(egui::Id::unique("workspace dock action")).flatten()
        }) {
            // O DockArea já terminou de aplicar as interações do quadro.
            if std::sync::Arc::make_mut(&mut self.workspace).apply(action, false, |_| Permissions::ALL).is_ok() {
                self.state_dirty = true;
                ctx.request_repaint();
            }
        }

        let registration = egui::Id::unique("workspace shortcut handler registered");
        if !ctx.data(|data| data.get_temp::<bool>(registration).unwrap_or(false)) {
            ctx.data_mut(|data| data.insert_temp(registration, true));
            ctx.on_begin_pass("Workspace shortcuts", std::sync::Arc::new(|ui| {
                let ctx = ui.ctx();
                if ctx.data(|data| data.get_temp::<bool>(egui::Id::unique("workspace shortcuts active")).unwrap_or(false)) {
                    let shortcuts = WorkspaceShortcut::consume(ctx);
                    if !shortcuts.is_empty() {
                        ctx.data_mut(|data| data.insert_temp(egui::Id::unique("workspace shortcuts"), shortcuts));
                    }
                }
            }));
        }
        let active = self.active_pane == ActivePane::Docked(Panel::Workspace)
            && self.panel_shown(Panel::Workspace)
            && !self.editor_maximized
            && !self.terminal_focused(ctx)
            && ctx.memory(|memory| memory.top_modal_layer().is_none());
        ctx.data_mut(|data| data.insert_temp(egui::Id::unique("workspace shortcuts active"), active));
    }

    fn workspace_table(&mut self, ui: &mut egui::Ui) {
        use craft::behavior::item_source::keyed;
        use craft::behavior::selection::Selection;
        use craft::ui::contract::{Bind, CollectionEvent, ColumnKey, ColumnSpec, SelectMode, ShowCollection as _};
        use craft::ui::contract::ShowContainer as _;
        use craft::behavior::columns::ColumnWidth;
        use craft::ui::list::ListRow;
        use craft::ui::table::Table;

        let ready = self.active.as_ref().is_some_and(|kernel| self.status(kernel) == KStatus::Idle && !self.busy(kernel));
        let msg = match &self.active {
            Some(k) if self.status(k) == KStatus::Idle => "Nenhuma variável ainda.",
            Some(_) => "O Workspace aparece quando o kernel estiver pronto.",
            None => "Sem kernel ativo.",
        };
        // Colunas e linhas: a chave é o id estável da variável (não o nome, que muda ao renomear).
        let (name, value, size, class) =
            (ColumnKey::new("name"), ColumnKey::new("value"), ColumnKey::new("size"), ColumnKey::new("class"));
        let columns = vec![
            ColumnSpec::new(name, "Name", ColumnWidth::fill(1.4)),
            ColumnSpec::new(value.clone(), "Value", ColumnWidth::fill(1.2)),
            ColumnSpec::new(size.clone(), "Size", ColumnWidth::fill(0.6)),
            ColumnSpec::new(class.clone(), "Class", ColumnWidth::fill(0.8)),
        ];
        let rows: Vec<(u64, wire::Variable)> = self
            .vars
            .iter()
            .map(|variable| (self.var_id(&variable.name).unwrap_or(0), variable.clone()))
            .collect();
        let source = keyed(&rows, |row| row.0).with_text(|row| std::borrow::Cow::Owned(row.1.name.clone()));
        let chosen: Vec<u64> = rows
            .iter()
            .filter(|row| self.var_selection.contains(&row.1.name))
            .map(|row| row.0)
            .collect();
        let selection: Selection<u64> = Selection::new(chosen, None, None);

        // O Table desenha os rótulos diretamente sobre a superfície do painel.
        let column_header_height = craft::ui::style::StyleCx::with_root(ui.ctx(), |style| {
            style.control().height.max(style.tokens.typography.get(craft::ui::style::TypeRole::Label).line_height)
        });
        let bounds = ui.available_rect_before_wrap();
        let column_header = bounds.with_max_y((bounds.top() + column_header_height).min(bounds.bottom()));
        ui.painter().rect_filled(column_header, 0.0, crate::theme::panel_head());

        let output = Table::<u64>::new("Workspace", columns)
            .plain_header_menu(true)
            .empty(msg)
            .select(SelectMode::Multi)
            .selection(Bind::given(selection))
            .show_items(ui, &source, &mut |key, icx| {
                let Some(row) = rows.iter().find(|row| row.0 == *key) else {
                    return ListRow::new(String::new()).cells(icx.cells());
                };
                let variable = &row.1;
                ListRow::new(variable.name.clone())
                    .row_menu()
                    .cells(icx.cells())
                    .cell(value.clone(), variable.summary.clone())
                    .cell(size.clone(), shape_text(variable))
                    .cell(class.clone(), variable.type_name.clone())
            });

        if rows.is_empty() {
            return;
        }

        let menu_target = output.menu.as_ref().map(|request| request.key);
        if let Some(id) = menu_target {
            if let Some((_, variable)) = rows.iter().find(|row| row.0 == id) {
                if !self.var_selection.contains(&variable.name) {
                    self.var_selection.clear();
                    self.var_selection.insert(variable.name.clone());
                }
            }
        }

        for event in output.events {
            match event {
                CollectionEvent::Selection { change, .. } => {
                    use craft::behavior::selection::SelectionChange;
                    match change {
                        SelectionChange::Set(keys) => {
                            self.var_selection = keys.iter().filter_map(|id| rows.iter().find(|r| r.0 == *id)).map(|r| r.1.name.clone()).collect();
                        }
                        SelectionChange::Toggle(id) => {
                            if let Some(row) = rows.iter().find(|r| r.0 == id) {
                                if !self.var_selection.remove(&row.1.name) {
                                    self.var_selection.insert(row.1.name.clone());
                                }
                            }
                        }
                        SelectionChange::Clear => self.var_selection.clear(),
                        _ => {}
                    }
                }
                CollectionEvent::Picked { key, .. } => {
                    if let Some(row) = rows.iter().find(|r| r.0 == key) {
                        if !matches!(row.1.kind, wire::Kind::Other | wire::Kind::Scalar) {
                            self.actions.push(Action::OpenVariable(row.1.name.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
        self.var_sel = self.var_selection.iter().next().cloned();
        if let Some(id) = menu_target {
            if let Some((_, variable)) = rows.iter().find(|row| row.0 == id) {
                let name = variable.name.clone();
                let names = if self.var_selection.contains(&name) {
                    self.var_selection.iter().cloned().collect::<Vec<_>>()
                } else {
                    vec![name.clone()]
                };
                let selected_vars = rows.iter().filter(|row| names.contains(&row.1.name)).collect::<Vec<_>>();
                let plot_name = selected_vars.iter().find(|row| crate::figure::plottable(&row.1)).map(|row| row.1.name.clone());
                let ready = self.active.as_ref().is_some_and(|kernel| {
                    self.workspace_kernel_ready(kernel) && (self.kernel_is_octave(kernel) || self.lang_of(kernel) == Lang::Julia)
                });
                let response = output.response.clone();
                craft::ui::menu::Menu::context("Workspace variable", &response).show(ui, |ui, _| {
                    if ui.add_enabled(ready, egui::Button::new("Open / Edit"))
                        .on_disabled_hover_text("Disponível com um kernel Julia ou Octave pronto.").clicked()
                    {
                        for name in &names { self.actions.push(Action::OpenVariable(name.clone())); }
                        ui.close();
                    }
                    if ui.add_enabled(ready, egui::Button::new("Save Selection"))
                        .on_disabled_hover_text("Disponível com um kernel Julia ou Octave pronto.").clicked()
                    {
                        self.actions.push(Action::SaveSelectedVariables(names.clone()));
                        ui.close();
                    }
                    if ui.add_enabled(ready, egui::Button::new("Delete Selection"))
                        .on_disabled_hover_text("Disponível com um kernel Julia ou Octave pronto.").clicked()
                    {
                        if let Some(kernel) = self.active.clone() {
                            self.actions.push(Action::DeleteWorkspaceSelection { kernel, names: names.clone() });
                        }
                        ui.close();
                    }
                    if ui.button("Copy Name").clicked() {
                        self.platform.copy_text(ui.ctx(), &names.join("\n"));
                        ui.close();
                    }
                    if ui.add_enabled(ready, egui::Button::new("Duplicate Selection"))
                        .on_disabled_hover_text("Disponível com um kernel Julia ou Octave pronto.").clicked()
                    {
                        self.duplicate_workspace_variables(&names);
                        ui.close();
                    }
                    if ui.add_enabled(ready && plot_name.is_some(), egui::Button::new("Plot Selection"))
                        .on_disabled_hover_text("Selecione vetor ou matriz numérica e use um kernel pronto.").clicked()
                    {
                        if let Some(name) = plot_name.clone() {
                            self.var_sel = Some(name);
                            self.actions.push(Action::PlotKernelFig(crate::figure::FigKind::Plot));
                        }
                        ui.close();
                    }
                });
            }
        }
        // O Delete só apaga quando o foco está no painel: sem esta guarda, apagar no editor
        // apagava as variáveis selecionadas do Workspace (achado da revisão da B1–B6).
        let focused = self.active_pane == ActivePane::Docked(Panel::Workspace);
        if focused && ready && !self.var_selection.is_empty() && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Delete))
        {
            if let Some(kernel) = self.active.clone().filter(|kernel| self.workspace_kernel_ready(kernel)) {
                self.actions.push(Action::DeleteWorkspaceSelection {
                    kernel,
                    names: self.var_selection.iter().cloned().collect(),
                });
            }
        }
    }

    fn duplicate_workspace_variables(&mut self, names: &[String]) {
        let Some(kernel) = self.active.clone().filter(|kernel| {
            self.workspace_kernel_ready(kernel) && (self.kernel_is_octave(kernel) || self.lang_of(kernel) == Lang::Julia)
        }) else { return };
        let lang = self.lang_of(&kernel);
        let mut occupied = self.vars.iter().map(|variable| variable.name.clone()).collect::<std::collections::HashSet<_>>();
        let mut statements = Vec::new();
        for name in names {
            let stem = format!("{name}_copy");
            let mut duplicate = stem.clone();
            let mut suffix = 2;
            while occupied.contains(&duplicate) {
                duplicate = format!("{stem}{suffix}");
                suffix += 1;
            }
            occupied.insert(duplicate.clone());
            match lang {
                Lang::Julia => statements.push(format!("{duplicate} = deepcopy({name})")),
                _ if self.kernel_is_octave(&kernel) => statements.push(format!("{duplicate} = {name}")),
                _ => {}
            }
        }
        if !statements.is_empty() {
            self.run_in(&kernel, &statements.join("\n"), Some("% duplicar variáveis selecionadas".into()));
        }
    }

    pub(super) fn history_panel(&mut self, ui: &mut egui::Ui) {
        self.history_list(ui);
    }

    pub(super) fn insert_history_stamp(&mut self, label: &str) {
        let date = std::process::Command::new("date").arg("+%Y-%m-%d %H:%M:%S").output().ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
            .unwrap_or_else(|| {
                let seconds = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default().as_secs();
                format!("Unix {seconds}")
            });
        self.history_marks.insert(self.history.len(), format!("{label} · {date}"));
    }

    fn history_list(&mut self, ui: &mut egui::Ui) {
        use craft::behavior::item_source::keyed;
        use craft::behavior::selection::Selection;
        use craft::ui::contract::{Bind, CollectionEvent, SelectMode, ShowCollection as _};
        use craft::ui::list::{List, ListRow};
        let mut changed = false;
        let mut direction = 0_i32;
        let mut stamp = false;
        let width = ui.available_width();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let toolbar_width = if width >= 200.0 { 112.0 } else { 0.0 };
            let search = ui.add_sized(
                [(width - toolbar_width).max(0.0), 22.0],
                egui::TextEdit::singleline(&mut self.history_filter).hint_text("Search")
                    .desired_width(0.0).margin(HISTORY_SEARCH_MARGIN),
            );
            if std::mem::take(&mut self.history_focus) { search.request_focus(); }
            changed = search.changed();
            if toolbar_width > 0.0 {
                if ui.add_sized([32.0, 22.0], egui::Button::new("Prev")).clicked() { direction = -1; }
                if ui.add_sized([32.0, 22.0], egui::Button::new("Next")).clicked() { direction = 1; }
                if ui.add_sized([22.0, 22.0], egui::Button::new("+")).on_hover_text("Insert Time Stamp").clicked() { stamp = true; }
            }
        });
        if stamp { self.insert_history_stamp("Marcação"); }
        if changed { self.history_result = None; }
        let query = self.history_filter.trim().to_lowercase();
        let matches: Vec<_> = self.history.iter().enumerate().filter_map(|(index, command)| {
            (query.is_empty() || command.to_lowercase().contains(&query)).then_some(index)
        }).collect();
        if direction != 0 && !matches.is_empty() {
            let position = self.history_result.and_then(|index| matches.iter().position(|&item| item == index));
            let next = match (position, direction) {
                (Some(index), -1) => (index + matches.len() - 1) % matches.len(),
                (Some(index), _) => (index + 1) % matches.len(),
                (None, -1) => matches.len() - 1,
                (None, _) => 0,
            };
            self.history_result = Some(matches[next]);
        }
        // As linhas são a `List` do framework; a chave é o índice (o histórico é append-only, e
        // não há remoção por linha, por isso o índice não muda por baixo de uma linha).
        let mut chosen = Vec::new();
        if let Some(selected) = self.history_result {
            chosen.push(selected);
        }
        let selection: Selection<usize> = Selection::new(chosen, None, None);
        let rows: Vec<(usize, String)> = matches.iter().map(|index| (*index, self.history[*index].clone())).collect();
        let source = keyed(&rows, |row| row.0).with_text(|row| std::borrow::Cow::Owned(row.1.clone()));
        let events = List::<usize>::new("Command History")
            .select(SelectMode::Single)
            .selection(Bind::given(selection))
            .show_items(ui, &source, &mut |key, icx| {
                let text = rows.iter().find(|row| row.0 == *key).map_or_else(String::new, |row| row.1.clone());
                ListRow::new(text).cells(icx.cells())
            })
            .events;
        for event in events {
            match event {
                CollectionEvent::Selection { change, .. } => {
                    use craft::behavior::selection::SelectionChange;
                    if let SelectionChange::Set(keys) = change {
                        self.history_result = keys.first().copied();
                    }
                }
                CollectionEvent::Picked { key, .. } => {
                    if let Some(command) = self.history.get(key).cloned() {
                        self.actions.push(Action::RunCommand(command));
                    }
                }
                _ => {}
            }
        }
        if let Some(mark) = self.history_marks.get(&self.history.len()) {
            ui.label(RichText::new(mark).small().color(crate::theme::muted()));
        }
    }
}
