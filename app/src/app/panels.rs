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

    /// Desenha os painéis encaixados numa coluna lateral, empilhados com divisórias arrastáveis.
    pub(super) fn zone_column(&mut self, ui: &mut egui::Ui, zone: Zone, panels: Vec<super::tools_panel::SidebarItem>) {
        let workspace = super::tools_panel::SidebarItem::Panel(Panel::Workspace);
        let mut panels = panels;
        if self.workspace_collapsed && panels.contains(&workspace) {
            panels.retain(|panel| *panel != workspace);
            egui::Panel::bottom(egui::Id::new(("collapsed_workspace", zone)))
                .exact_size(22.0).frame(egui::Frame::new().fill(crate::theme::bg()))
                .show_inside(ui, |ui| self.workspace_panel(ui));
        }
        let h = ui.available_height();
        let n = panels.len();
        for (i, p) in panels.iter().copied().enumerate() {
            if i + 1 == n {
                widgets::panel_frame().show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.sidebar_item_body(ui, p);
                });
            } else {
                let rest = (n - i - 1) as f32;
                let available = ui.available_rect_before_wrap();
                let available_height = available.height().max(0.0);
                let max_height = (available_height - rest * 70.0).max(80.0).min(available_height);
                let min_height = 70.0_f32.min(max_height);
                let key = format!("split/{zone:?}/{p:?}");
                let fraction_key = format!("fraction/{key}");
                let id = egui::Id::new(&key);
                let divider_id = id.with("divider");
                let legacy_height = self.dock_sizes.get(&key).copied();
                let mut height = self.dock_sizes.get(&fraction_key)
                    .filter(|&&fraction| fraction.is_finite() && (0.0..=1.0).contains(&fraction))
                    .map(|fraction| fraction * available_height)
                    .or(legacy_height)
                    .unwrap_or(h / n as f32);
                if let Some(pointer) = ui.ctx().read_response(divider_id)
                    .filter(|response| response.dragged())
                    .and_then(|response| response.interact_pointer_pos())
                {
                    height = (pointer.y - available.top()).clamp(min_height, max_height);
                    if available_height > 0.0 {
                        self.remember_dock_size(&fraction_key, height / available_height);
                        self.dock_sizes.remove(&key);
                    }
                } else if legacy_height.is_some() && available_height > 0.0 {
                    self.remember_dock_size(&fraction_key, height.clamp(min_height, max_height) / available_height);
                    self.dock_sizes.remove(&key);
                }
                let response = egui::Panel::top(id)
                    .exact_size(height.clamp(min_height, max_height))
                    .frame(egui::Frame::new().fill(crate::theme::bg()).inner_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 3 }))
                    .show_inside(ui, |ui| {
                        widgets::panel_frame().show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            self.sidebar_item_body(ui, p);
                        });
                    });
                let rect = response.response.rect;
                let divider = egui::Rect::from_x_y_ranges(rect.x_range(), rect.bottom()..=rect.bottom())
                    .expand2(vec2(0.0, ui.style().interaction.resize_grab_radius_side));
                ui.interact(divider, divider_id, Sense::drag()).on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical);
            }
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
            Panel::Figures => { self.dock_header(ui, panel); self.figures_view(ui); },
            Panel::Documents => self.documents(ui),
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
        let detached = self.detached_panels.contains_key(&panel);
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
            self.drag = Some(panel);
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
        ui.menu_button("Mover painel", |ui| {
            for zone in Zone::ALL {
                if ui.add_enabled(self.dock.zone_of(panel) != Some(zone), egui::Button::new(zone.short())).clicked() {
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

    pub(super) fn detached_panel_windows(&mut self, ctx: &egui::Context) {
        let panels: Vec<_> = self.detached_panels.keys().copied().collect();
        for panel in panels {
            let id = egui::ViewportId::from_hash_of(("detached_panel", panel));
            let builder = egui::ViewportBuilder::default()
                .with_title(panel.label()).with_inner_size([430.0, 570.0]);
            let closed = ctx.show_viewport_immediate(id, builder, |ctx, class| {
                self.figwin.collect_capture_screenshot(ctx);
                if class == egui::ViewportClass::EmbeddedWindow {
                    let mut open = true;
                    egui::Window::new(panel.label()).id(egui::Id::new(("floating_panel", panel)))
                        .open(&mut open).default_size([370.0, 440.0])
                        .show(ctx, |ui| self.panel_body(ui, panel));
                    !open
                } else {
                    egui::CentralPanel::default().show(ctx, |ui| self.panel_body(ui, panel));
                    ctx.input(|input| input.viewport().close_requested())
                }
            });
            if closed {
                self.actions.push(Action::RedockPanel(panel));
            }
        }
    }

    /// Enquanto se arrasta um painel: realça o sítio debaixo do rato e larga lá o painel.
    pub(super) fn dock_drag_finish(&mut self, ctx: &egui::Context) {
        let Some(panel) = self.drag else { return };
        let pos = ctx.input(|i| i.pointer.latest_pos());
        let released = ctx.input(|i| i.pointer.any_released());
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("dock_drag")));
        if let Some(pos) = pos {
            let hit = self.drops.iter().find(|(_, r)| r.contains(pos)).map(|(z, r)| (*z, *r));
            if let Some((zone, rect)) = hit {
                painter.rect_filled(rect, 2.0, crate::theme::select().gamma_multiply(0.45));
                painter.rect_stroke(rect, 2.0, Stroke::new(2.0_f32, BLUE), egui::StrokeKind::Inside);
                let tag = format!("{} → {}", panel.label(), zone.label());
                let font = FontId::proportional(13.0);
                let galley = painter.layout_no_wrap(tag, font, Color32::WHITE);
                let box_ = egui::Rect::from_min_size(pos2(pos.x + 12.0, pos.y + 12.0), galley.size() + vec2(12.0, 6.0));
                painter.rect_filled(box_, 3.0, Color32::from_rgb(0x33, 0x3a, 0x42));
                painter.galley(box_.min + vec2(6.0, 3.0), galley, Color32::WHITE);
                if released {
                    if panel == Panel::Figures && zone == Zone::Center {
                        self.hide_panel(panel);
                        self.show_fig_tab = true;
                        self.doc = Doc::Figures;
                    } else {
                    self.place_panel(panel, zone);
                    if panel == Panel::Figures && self.doc == Doc::Figures { self.doc = Doc::Script(0); }
                    if zone == Zone::Center {
                        self.doc = Doc::Panel(panel);
                    } else if matches!(&self.doc, Doc::Panel(q) if *q == panel) {
                        self.doc = Doc::Script(0);
                    }
                    }
                }
            } else {
                let galley = painter.layout_no_wrap(panel.label().to_string(), FontId::proportional(13.0), Color32::WHITE);
                let box_ = egui::Rect::from_min_size(pos2(pos.x + 12.0, pos.y + 12.0), galley.size() + vec2(12.0, 6.0));
                painter.rect_filled(box_, 3.0, Color32::from_rgb(0x5b, 0x63, 0x6b));
                painter.galley(box_.min + vec2(6.0, 3.0), galley, Color32::WHITE);
            }
        }
        if released {
            self.drag = None;
        }
    }

    fn files_panel(&mut self, ui: &mut egui::Ui) {
        self.refresh_files_if_changed();
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        self.dock_header(ui, Panel::Files);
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
                    if f.is_dir && matches!(self.active_lang(), Lang::Python | Lang::Julia) {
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
        let pane = ActivePane::Docked(Panel::Workspace);
        self.focus_pane_on_press(ui, if self.workspace_collapsed { header } else { body }, pane);
        let painter = ui.painter();

        let toggle = egui::Rect::from_min_max(header.min, pos2(header.left() + 22.0, header.bottom()));
        let title = egui::Rect::from_min_max(toggle.right_top(), pos2(header.right() - 24.0, header.bottom()));
        let menu = egui::Rect::from_min_max(title.right_top(), header.max);
        let collapse = ui.interact(toggle, ui.id().with("workspace_collapse"), Sense::click())
            .on_hover_text(if self.workspace_collapsed { "Expand Panel" } else { "Collapse Panel" });
        let drag = ui.interact(title, ui.id().with("workspace_drag"), Sense::click_and_drag());
        let menu = ui.interact(menu, ui.id().with("workspace_menu"), Sense::click())
            .on_hover_text("Workspace menu");

        if !self.detached_panels.contains_key(&Panel::Workspace) {
            if drag.drag_started() {
                self.drag = Some(Panel::Workspace);
            }
            drag.context_menu(|ui| self.panel_dock_menu(ui, Panel::Workspace));
        }
        if collapse.clicked() {
            self.workspace_collapsed = !self.workspace_collapsed;
        }
        let popup = egui::Popup::menu(&menu);
        let accent = self.active_pane == pane;
        let foreground = if accent { Color32::WHITE } else { crate::theme::text() };
        painter.rect_filled(header, 0.0, if accent { crate::theme::header_blue() } else { Color32::WHITE });
        if menu.hovered() {
            painter.rect_filled(menu.rect, 0.0, if accent { crate::theme::context_blue() } else { crate::theme::hover() });
        }
        let center = toggle.center();
        let arrow = if self.workspace_collapsed {
            [vec2(-2.0, -3.5), vec2(2.5, 0.0), vec2(-2.0, 3.5)]
        } else {
            [vec2(-3.5, -2.0), vec2(3.5, -2.0), vec2(0.0, 2.5)]
        };
        painter.add(egui::Shape::convex_polygon(
            arrow.into_iter().map(|point| center + point).collect(),
            foreground,
            Stroke::NONE,
        ));
        painter.text(title.left_center(), Align2::LEFT_CENTER,
            "Workspace", FontId::proportional(13.0), foreground);
        for offset in [-3.0, 0.0, 3.0] {
            painter.circle_filled(menu.rect.center() + vec2(0.0, offset), 0.9, foreground);
        }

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
        let detached = self.detached_panels.contains_key(&panel);
        let ready = self.active.as_ref().is_some_and(|kernel| self.workspace_kernel_ready(kernel));
        let has_variables = !self.vars.is_empty();
        ui.set_min_width(155.0);
        let item = |ui: &mut egui::Ui, label, enabled| {
            ui.add_enabled(enabled, egui::Button::new(label).frame_when_inactive(false))
        };
        for (label, enabled, action) in [
            ("New", ready, Action::NewUnnamedVariable),
            ("Save Workspace", ready && has_variables, Action::SaveWorkspace),
            ("Import .mat…", ready && self.active.as_ref().is_some_and(|kernel| self.kernel_is_octave(kernel)), Action::ImportMat),
            ("Delete Workspace", ready && has_variables, Action::RequestDeleteWorkspace),
            ("Refresh", ready, Action::RefreshWorkspace),
        ] {
            if item(ui, label, enabled).clicked() {
                self.actions.push(action);
                ui.close();
            }
        }
        ui.separator();
        if item(ui, "Select All", has_variables).clicked() {
            self.var_selection = self.vars.iter().map(|v| v.name.clone()).collect();
            ui.close();
        }
        ui.separator();
        item(ui, "Print…", false);
        ui.separator();
        ui.menu_button("Open more panels…", |ui| {
            for other in Panel::ALL.into_iter().filter(|&other| other != panel) {
                let shown = self.dock.is_shown(other) || self.detached_panels.contains_key(&other);
                if ui.selectable_label(shown, other.label()).clicked() {
                    self.actions.push(Action::TogglePanel(other));
                    ui.close();
                }
            }
        });
        ui.menu_button("Move Workspace", |ui| {
            let current = self.dock.zone_of(panel);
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
        item(ui, "Maximize", false);
        let collapse = if self.workspace_collapsed { "Expand Panel" } else { "Collapse Panel" };
        if item(ui, collapse, true).clicked() {
            self.workspace_collapsed = !self.workspace_collapsed;
            ui.close();
        }
        item(ui, "Minimize Sidebar", false);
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
        let ready = self.active.as_ref().is_some_and(|kernel| self.status(kernel) == KStatus::Idle && !self.busy(kernel));
        let w = ui.available_width();
        let value_column = (0.26_f32 * w).max(91.0);
        let cols = [("Name", 0.0), ("Value", value_column / w.max(1.0)), ("Size", 0.66), ("Class", 0.80)];
        let (r, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
        ui.painter().rect_filled(r, 0.0, crate::theme::bg());
        let divider = Stroke::new(1.0_f32, crate::theme::border());
        for (name, fraction) in cols {
            let x = r.left() + w * fraction;
            if fraction > 0.0 {
                ui.painter().line_segment([pos2(x, r.top()), pos2(x, r.bottom())], divider);
            }
            ui.painter().text(pos2(x + 4.0, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(11.5), crate::theme::text());
        }
        ui.painter().line_segment([r.left_bottom(), r.right_bottom()], divider);
        let mut acts = vec![];
        let mut new_sel = None;
        let mut table_focused = false;
        let msg = match &self.active {
            Some(k) if self.status(k) == KStatus::Idle => "Nenhuma variável ainda.",
            Some(_) => "O Workspace aparece quando o kernel estiver pronto.",
            None => "Sem kernel ativo.",
        };
        egui::ScrollArea::vertical().id_salt("ws").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.vars.is_empty() {
                ui.add_space(10.0);
                ui.label(RichText::new(format!("   {msg}")).color(crate::theme::muted()));
            }
            for v in &self.vars {
                let (_, r) = ui.allocate_space(vec2(w, 21.0));
                let resp = ui.interact(r, ui.id().with(("workspace_variable", &v.name)), Sense::click());
                if self.var_selection.contains(&v.name) || (self.var_selection.is_empty() && self.var_sel.as_deref() == Some(&v.name)) {
                    ui.painter().rect_filled(r, 0.0, crate::theme::select());
                } else if resp.hovered() {
                    ui.painter().rect_filled(r, 0.0, crate::theme::hover());
                }
                let scalar = matches!(v.kind, wire::Kind::Scalar);
                let ic = if scalar || matches!(v.kind, wire::Kind::Other) { Icon::Script } else { Icon::Table };
                icons::paint(ui.painter(), egui::Rect::from_min_size(pos2(r.left() + 6.0, r.center().y - 7.0), vec2(14.0, 14.0)), ic, if scalar { ORANGE } else { BLUE });
                let p = ui.painter();
                let clip = |x0: f32, x1: f32, text: &str, c: Color32| {
                    let cr = egui::Rect::from_min_max(pos2(x0, r.top()), pos2(x1 - 6.0, r.bottom()));
                    p.with_clip_rect(cr).text(pos2(x0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(12.5), c);
                };
                let dim = crate::theme::text();
                clip(r.left() + 24.0, r.left() + value_column + 8.0, &v.name, crate::theme::text());
                clip(r.left() + 8.0 + value_column, r.left() + w * 0.66 + 8.0, &v.summary, dim);
                clip(r.left() + 8.0 + w * 0.66, r.left() + w * 0.80 + 8.0, &shape_text(v), dim);
                clip(r.left() + 8.0 + w * 0.80, r.right(), &v.type_name, dim);
                let resp = resp.on_hover_text(format!("{} : {} ({})\n{}", v.name, v.type_name, human_size(v.size_bytes), v.summary));
                if resp.clicked() {
                    resp.request_focus();
                    if ui.input(|input| input.modifiers.command) {
                        if !self.var_selection.remove(&v.name) {
                            self.var_selection.insert(v.name.clone());
                        }
                    } else {
                        self.var_selection.clear();
                        self.var_selection.insert(v.name.clone());
                    }
                    self.var_sel = self.var_selection.get(&v.name).or_else(|| self.var_selection.iter().next()).cloned();
                }
                table_focused |= resp.has_focus();
                if resp.double_clicked() && !matches!(v.kind, wire::Kind::Other | wire::Kind::Scalar) {
                    acts.push(Action::OpenVariable(v.name.clone()));
                }
                resp.context_menu(|ui| {
                    if ui.add_enabled(ready, egui::Button::new("Save Selection…")).clicked() {
                        let selection = if self.var_selection.contains(&v.name) {
                            self.var_selection.iter().cloned().collect()
                        } else {
                            vec![v.name.clone()]
                        };
                        acts.push(Action::SaveSelectedVariables(selection));
                        ui.close();
                    }
                    if ui.add_enabled(ready, egui::Button::new("Refresh")).clicked() {
                        acts.push(Action::RefreshWorkspace);
                        ui.close();
                    }
                    if ui.button("Abrir variável").clicked() {
                        acts.push(Action::OpenVariable(v.name.clone()));
                        ui.close();
                    }
                    let can_plot = crate::figure::plottable(v);
                    if ui.add_enabled(can_plot, egui::Button::new("Plot (janela Figures)")).clicked() {
                        new_sel = Some(v.name.clone());
                        acts.push(Action::PlotFig(crate::figure::FigKind::Plot));
                        ui.close();
                    }
                    ui.add_enabled_ui(can_plot, |ui| {
                        ui.menu_button("Plot pelo kernel (Figures)", |ui| {
                            let (rows, cols) = crate::figure::var_shape(v);
                            let available = crate::figure::FigKind::available(rows, cols);
                            for category in crate::figure::Category::ALL {
                                let kinds: Vec<_> = crate::figure::FigKind::in_category(category).into_iter().filter(|k| available.contains(k)).collect();
                                if kinds.is_empty() {
                                    continue;
                                }
                                ui.label(RichText::new(category.label()).small().color(crate::theme::muted()));
                                for kind in kinds {
                                    if ui.button(kind.label()).clicked() {
                                        new_sel = Some(v.name.clone());
                                        acts.push(Action::PlotKernelFig(kind));
                                        ui.close();
                                    }
                                }
                                ui.separator();
                            }
                        });
                    });
                });
            }
        });
        if new_sel.is_some() {
            self.var_sel = new_sel;
        }
        if table_focused && !self.var_selection.is_empty() && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, Key::Delete))
        {
            if let Some(kernel) = self.active.clone().filter(|kernel| self.workspace_kernel_ready(kernel)) {
                acts.push(Action::DeleteWorkspaceSelection {
                    kernel,
                    names: self.var_selection.iter().cloned().collect(),
                });
            }
        }
        self.actions.extend(acts);
    }

    pub(super) fn history_panel(&mut self, ui: &mut egui::Ui) {
        self.dock_header(ui, Panel::History);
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
        let mut acts = Vec::new();
        egui::ScrollArea::vertical().id_salt("hist").auto_shrink([false, false])
            .stick_to_bottom(query.is_empty() && self.history_result.is_none()).show(ui, |ui| {
                let mut previous_mark = None;
                for index in matches {
                    let command = &self.history[index];
                    if let Some((&at, mark)) = self.history_marks.range(..=index).next_back() {
                        if previous_mark != Some(at) {
                            ui.label(RichText::new(mark).small().color(crate::theme::muted()));
                            previous_mark = Some(at);
                        }
                    }
                    let selected = self.history_result == Some(index);
                    let (rect, row) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                    if selected || row.hovered() {
                        ui.painter().rect_filled(rect, 0.0, if selected { crate::theme::select() } else { crate::theme::hover() });
                    }
                    ui.painter().with_clip_rect(rect).text(pos2(rect.left() + 8.0, rect.center().y),
                        Align2::LEFT_CENTER, command, FontId::monospace(12.0), crate::theme::text());
                    if selected && direction != 0 {
                        row.scroll_to_me(Some(Align::Center));
                    }
                    if row.on_hover_text("Clique duplo para executar de novo").double_clicked() {
                        acts.push(Action::RunCommand(command.clone()));
                    }
                }
                if query.is_empty() {
                    if let Some(mark) = self.history_marks.get(&self.history.len()) {
                        ui.label(RichText::new(mark).small().color(crate::theme::muted()));
                    }
                }
            });
        self.actions.extend(acts);
    }
}
