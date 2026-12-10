// SPDX-License-Identifier: AGPL-3.0-or-later
//! Barra de endereço, barra de status, Files, Workspace e Command History.

use super::menus::*;
use super::*;

impl MATCraft {
    pub(super) fn address_bar(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui) {
        let mut acts = vec![];
        egui::Panel::top("address")
            .exact_size(28.0)
            .frame(egui::Frame::new().fill(crate::theme::panel_head()).inner_margin(egui::Margin::symmetric(6, 3)).stroke(Stroke::new(1.0_f32, crate::theme::border())))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let c = crate::theme::context_blue();
                    let folder_button = |ui: &mut egui::Ui, icon, color, enabled| {
                        sized_icon_button(ui, icon, color, vec2(21.0, 20.0), 16.0, enabled)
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
                    ui.add_space(4.0);
                    let path_width = ui.available_width();
                    let path_frame = egui::Frame::new().fill(Color32::WHITE)
                        .stroke(Stroke::new(1.0_f32, crate::theme::border())).inner_margin(egui::Margin::symmetric(6, 1));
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
            .frame(egui::Frame::new().fill(crate::theme::bg()).inner_margin(egui::Margin::symmetric(8, 3)).stroke(Stroke::new(1.0_f32, crate::theme::border())))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let r = egui::Frame::new()
                        .fill(crate::theme::panel_head())
                        .stroke(Stroke::new(1.0_f32, crate::theme::border()))
                        .corner_radius(4)
                        .inner_margin(egui::Margin::symmetric(8, 1))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(vec2(9.0, 9.0), Sense::hover());
                                ui.painter().circle_filled(r.center(), 4.0, dot);
                                ui.label(RichText::new(&label).color(crate::theme::text()));
                                let (cr, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                                widgets::caret(ui.painter(), cr.center(), crate::theme::muted());
                            });
                        })
                        .response
                        .interact(Sense::click())
                        .on_hover_text("Kernel / linguagem");
                    if r.clicked() {
                        open_kernel = Some(r.clone());
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(status).color(crate::theme::text()));
                    if !self.connection.is_connected() {
                        ui.add_space(10.0);
                        ui.label(RichText::new(self.connection.label()).color(RED));
                    }
                    if let Some((t, _)) = &self.toast {
                        ui.add_space(16.0);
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

    /// Cabeçalho de painel com o ícone, o hábito de arrastar, o menu de encaixe e o × de fechar.
    /// Devolve o retângulo do cabeçalho, para quem quiser escrever algo à direita.
    pub(super) fn dock_header(&mut self, ui: &mut egui::Ui, panel: Panel) -> egui::Rect {
        let pane = ActivePane::Docked(panel);
        self.focus_pane_on_press(ui, ui.available_rect_before_wrap(), pane);
        let accent = self.active_pane == pane;
        let detached = self.dock_floating(panel);
        let controls_width = if detached { 60.0 } else { 22.0 };
        let (rect, resp) = widgets::panel_header_with_icon(ui, panel.icon(), panel.label(), controls_width, self.panel_headers_on_hover && !detached, accent);
        if detached {
            let dock_button = egui::Rect::from_center_size(
                pos2(rect.right() - 30.0, rect.center().y), vec2(54.0, 22.0)
            );
            if ui.put(dock_button, egui::Button::new("Dock")).clicked() {
                self.actions.push(Action::RedockPanel(panel));
            }
            return rect;
        }
        if resp.drag_started() {
        }
        let close = egui::Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(16.0, 16.0));
        let cr = ui.interact(close, ui.id().with(("dock_close", panel)), Sense::click());
        if !self.panel_headers_on_hover || ui.rect_contains_pointer(rect) || resp.context_menu_opened() {
            ui.painter().text(close.center(), Align2::CENTER_CENTER, "×", FontId::proportional(15.0), if accent { Color32::WHITE } else if cr.hovered() { RED } else { crate::theme::muted() });
        }
        if cr.on_hover_text("Ocultar painel (View ▸ Panels traz de volta)").clicked() {
            self.hide_panel(panel);
            if panel == Panel::History { self.sidebar_history = false; }
            if panel == Panel::Figures { self.show_fig_tab = false; }
        }

        resp.context_menu(|ui| {
            if panel == Panel::Files {
                self.folder_context_menu(ui);
                ui.separator();
                self.panel_dock_menu(ui, panel);
            } else {
                self.panel_dock_menu(ui, panel);
            }
        });
        rect
    }

    fn panel_dock_menu(&mut self, ui: &mut egui::Ui, panel: Panel) {
        if ui.button(format!("Undock {}", panel.label())).clicked() {
            self.actions.push(Action::UndockPanel(panel));
            ui.close();
        }
        if ui.button("Close Other Panels").clicked() {
            let others = Panel::ALL.into_iter().filter(|&other| other != panel && self.panel_shown(other)).collect::<Vec<_>>();
            self.actions.extend(others.into_iter().map(Action::TogglePanel));
            ui.close();
        }
        ui.add_enabled(false, egui::Button::new("Maximize Frame"))
            .on_disabled_hover_text("A maximização de grupo precisa ser ativada na configuração do dock.");
        ui.menu_button("Mover painel", |ui| {
            for zone in Zone::ALL {
                if ui.add_enabled(self.zone_of(panel) != Some(zone), egui::Button::new(zone.short())).clicked() {
                    self.actions.push(Action::DockTo(panel, zone));
                    ui.close();
                }
            }
        });
        if ui.button("Ocultar painel").clicked() {
            self.actions.push(Action::TogglePanel(panel));
            ui.close();
        }
    }


fn files_panel(&mut self, ui: &mut egui::Ui) {
        self.refresh_files_if_changed();
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let (r, header) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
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
            let text = ui.painter().text(pos2(x, r.center().y), align, label, FontId::proportional(11.5), crate::theme::muted());
            if self.file_view.sort_by_size == by_size {
                // seta da ordem: no fim da coluna Name, e à esquerda do texto Size
                let center = pos2(if by_size { text.left() - 7.0 } else { column.right() - 12.0 }, r.center().y);
                let up = if self.file_view.descending { -1.0 } else { 1.0 };
                let stroke = Stroke::new(1.2_f32, crate::theme::text());
                let tip = center - vec2(0.0, 4.5 * up);
                ui.painter().line_segment([center + vec2(0.0, 4.5 * up), tip], stroke);
                ui.painter().line_segment([tip, tip + vec2(-3.0, 3.5 * up)], stroke);
                ui.painter().line_segment([tip, tip + vec2(3.0, 3.5 * up)], stroke);
            }
        }
        ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0_f32, crate::theme::border()));
        let mut acts = vec![];

        egui::ScrollArea::vertical().id_salt("files").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.files.is_empty() {
                ui.add_space(8.0);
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
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::hover());
            let arrow_x = (r.left() + indent).min(r.right() - 16.0).max(r.left());
            let arrow = egui::Rect::from_min_size(pos2(arrow_x, r.top()), vec2(16.0, r.height()));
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
                    [vec2(-4.0, -2.0), vec2(4.0, -2.0), vec2(0.0, 3.0)]
                } else {
                    [vec2(-2.0, -4.0), vec2(3.0, 0.0), vec2(-2.0, 4.0)]
                };
                ui.painter().add(egui::Shape::convex_polygon(
                    offsets.into_iter().map(|offset| center + offset).collect(),
                    crate::theme::text(),
                    Stroke::NONE,
                ));
            }
            let lang = Lang::from_path(&f.name);
            let icon_rect = egui::Rect::from_min_size(pos2(arrow.right() + 2.0, r.center().y - 8.0), vec2(16.0, 16.0));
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
                FontId::proportional(12.5), if off_path && !f.is_dir { crate::theme::muted() } else { crate::theme::text() },
            );
            if !f.is_dir && !self.file_view.hide_size {
                ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, human_size(f.size), FontId::proportional(11.5), crate::theme::muted());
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
        let body = ui.available_rect_before_wrap();
        if self.workspace_collapsed {
            ui.add_space((ui.available_height() - 22.0).max(0.0));
        }
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        let title_rect = header.with_max_x(header.right() - 24.0);
        let header_response = ui.interact(title_rect, ui.id().with("workspace_header_context"), Sense::click());
        header_response.context_menu(|ui| self.workspace_menu(ui));
        let pane = ActivePane::Docked(Panel::Workspace);
        self.focus_pane_on_press(ui, if self.workspace_collapsed { header } else { body }, pane);
        let painter = ui.painter();

        // O grupo do dock já desenha o cabeçalho (título e recolher): aqui fica só o menu ⋮,
        // que é o do painel e não do grupo (B2 vai levá-lo para `DockPanels::panel_rows`).
        let menu = egui::Rect::from_min_max(pos2(header.right() - 24.0, header.top()), header.max);
        let menu = ui.interact(menu, ui.id().with("workspace_menu"), Sense::click())
            .on_hover_text("Workspace menu");
        let painter = ui.painter();
        let foreground = if self.active_pane == pane { Color32::WHITE } else { crate::theme::text() };
        if menu.hovered() {
            painter.rect_filled(menu.rect, 0.0, if self.active_pane == pane { crate::theme::context_blue() } else { crate::theme::hover() });
        }
        for offset in [-3.0, 0.0, 3.0] {
            painter.circle_filled(menu.rect.center() + vec2(0.0, offset), 0.9, foreground);
        }
        let popup = egui::Popup::menu(&menu);

        popup.show(|ui| self.workspace_menu(ui));
        if !self.workspace_collapsed && ui.available_height() > 0.0 {
            ui.add_space(-ui.spacing().item_spacing.y);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.workspace_table(ui);
            });
        }
    }

    fn workspace_menu(&mut self, ui: &mut egui::Ui) {
        let panel = Panel::Workspace;
        let detached = self.dock_floating(panel);
        let ready = self.active.as_ref().is_some_and(|kernel| {
            self.workspace_kernel_ready(kernel) && (self.kernel_is_octave(kernel) || self.lang_of(kernel) == Lang::Julia)
        });
        let has_variables = !self.vars.is_empty();
        ui.set_min_width(155.0);
        let item = |ui: &mut egui::Ui, label: &str, enabled| {
            ui.add_enabled(enabled, egui::Button::new(label).frame_when_inactive(false))
        };
        // Os itens vêm da tabela de comandos (`commands.rs`), não de uma segunda lista.
        for (cmd, enabled, reason) in [
            (Cmd::NewVariable, ready, "Requer um kernel Julia ou Octave pronto."),
            (Cmd::SaveWorkspace, ready && has_variables, if has_variables { "Requer um kernel Julia ou Octave pronto." } else { "O Workspace está vazio." }),
            (Cmd::ImportMat, ready && self.active.as_ref().is_some_and(|kernel| self.kernel_is_octave(kernel)), "Importar MAT pelo Workspace requer um kernel Octave pronto."),
            (Cmd::DeleteWorkspace, ready && has_variables, if has_variables { "Requer um kernel Julia ou Octave pronto." } else { "O Workspace está vazio." }),
            (Cmd::RefreshWorkspace, ready, "Requer um kernel Julia ou Octave pronto."),
        ] {
            if item(ui, &cmd.label(), enabled).on_disabled_hover_text(reason).clicked() {
                self.actions.push(cmd.action());
                ui.close();
            }
        }
        ui.separator();
        if item(ui, "Select All", has_variables).on_disabled_hover_text("O Workspace está vazio.").clicked() {
            self.var_selection = self.vars.iter().map(|v| v.name.clone()).collect();
            ui.close();
        }
        if item(ui, "Save Selected Variables", ready && !self.var_selection.is_empty())
            .on_disabled_hover_text(if !ready { "Requer um kernel Julia ou Octave pronto." } else { "Selecione uma ou mais variáveis." }).clicked()
        {
            self.actions.push(Action::SaveSelectedVariables(self.var_selection.iter().cloned().collect()));
            ui.close();
        }
        ui.separator();
        item(ui, "Print…", false).on_disabled_hover_text("Impressão do Workspace não está implementada.");
        ui.separator();
        ui.menu_button("Open more panels…", |ui| {
            for other in Panel::ALL.into_iter().filter(|&other| other != panel) {
                let shown = self.panel_shown(other);
                if ui.selectable_label(shown, other.label()).clicked() {
                    self.actions.push(Action::TogglePanel(other));
                    ui.close();
                }
            }
        });
        ui.menu_button("Move Workspace", |ui| {
            let current = self.zone_of(panel);
            for (zone, label) in [
                (Zone::Center, "Center"), (Zone::Bottom, "Bottom"),
                (Zone::Right, "Right"), (Zone::Left, "Left"),
            ] {
                if current != Some(zone) && ui.button(label).clicked() {
                    self.actions.push(Action::DockTo(panel, zone));
                    ui.close();
                }
            }
        });
        ui.separator();
        item(ui, "Maximize", false).on_disabled_hover_text("O dock ainda não habilita maximização de grupo neste layout.");
        let collapse = if self.workspace_collapsed { "Expand Panel" } else { "Collapse Panel" };
        if item(ui, collapse, true).clicked() {
            self.workspace_collapsed = !self.workspace_collapsed;
            ui.close();
        }
        item(ui, "Minimize Sidebar", false).on_disabled_hover_text("Este layout não usa uma sidebar minimizável.");
        if detached && item(ui, "Dock", true).clicked() {
            self.actions.push(Action::RedockPanel(panel));
            ui.close();
        }
        if item(ui, "Close", !detached).clicked() {
            self.workspace_collapsed = false;
            self.actions.push(Action::TogglePanel(panel));
            ui.close();
        }
    }

    fn workspace_table(&mut self, ui: &mut egui::Ui) {
        use craft::behavior::item_source::keyed;
        use craft::behavior::selection::Selection;
        use craft::ui::contract::{Bind, CollectionEvent, ColumnKey, ColumnLayout, ColumnSpec, SelectMode, ShowCollection as _};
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
        let statistics = ["Min", "Max", "Range", "Mean", "Median", "Mode", "Var", "Std"];
        let bytes = ColumnKey::new("Bytes");
        let optional_columns = statistics.into_iter().chain(["Bytes"]);
        let default_layout = ColumnLayout {
            hidden: optional_columns.clone().map(ColumnKey::new).collect(),
            ..Default::default()
        };
        let mut columns = vec![
            ColumnSpec::new(name, "Name", ColumnWidth::fill(1.4)),
            ColumnSpec::new(value.clone(), "Value", ColumnWidth::fill(1.2)),
            ColumnSpec::new(size.clone(), "Size", ColumnWidth::fill(0.6)),
            ColumnSpec::new(class.clone(), "Class", ColumnWidth::fill(0.8)),
        ];
        columns.extend(optional_columns.map(|label| {
            ColumnSpec::new(ColumnKey::new(label), label, ColumnWidth::Content).hideable()
        }));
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

        let output = Table::<u64>::new("Workspace", columns)
            .column_layout(Bind::kept().reset(default_layout))
            .plain_header_menu(true)
            .empty(msg)
            .select(SelectMode::Multi)
            .selection(Bind::given(selection))
            .show_items(ui, &source, &mut |key, icx| {
                let Some(row) = rows.iter().find(|row| row.0 == *key) else {
                    return ListRow::new(String::new()).cells(icx.cells());
                };
                let variable = &row.1;
                let row = ListRow::new(variable.name.clone())
                    .row_menu()
                    .cells(icx.cells())
                    .cell(value.clone(), variable.summary.clone())
                    .cell(size.clone(), shape_text(variable))
                    .cell(class.clone(), variable.type_name.clone())
                    .cell(bytes.clone(), variable.size_bytes.to_string());
                statistics.into_iter().fold(row, |row, label| row.cell(ColumnKey::new(label), "—"))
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
                    .desired_width(0.0).margin(vec2(4.0, 2.0)),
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
