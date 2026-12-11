// SPDX-License-Identifier: AGPL-3.0-or-later
//! Área de documentos (editor, figuras, variável) e Command Window.

use super::menus::*;
use super::*;

// Medidas do desenho desta área (docs/craft-framework.md §5.4): as que são do desenho do
// próprio componente ficam nomeadas aqui; os valores são os que a tela já usa.

/// Espessura de um traço fino (bordas e separadores pintados à mão).
const HAIRLINE: f32 = 1.0;
/// Espessura do traço que marca a aba ativa.
const STROKE_2: f32 = 2.0;
/// Raio dos cantos dos retângulos pequenos pintados à mão.
const RADIUS_2: f32 = 2.0;

/// Altura da barra de abas de documentos.
const TAB_BAR_H: f32 = 27.0;
/// Largura de uma aba de documento além do rótulo (ícone, respiro e fechar).
const TAB_EXTRA_W: f32 = 52.0;
/// Lado do ícone e do alvo de fechar de uma aba de documento.
const TAB_ICON: f32 = 14.0;
/// Corpo do rótulo de uma aba de documento.
const TAB_LABEL_PT: f32 = 12.5;
/// Corpo dos glifos "×" e "+" da barra de abas.
const TAB_GLYPH_PT: f32 = 14.0;
/// Corpo do "+" de nova aba, no fim da barra de abas.
const NEW_TAB_PT: f32 = 16.0;
/// Alvo do "+" de nova aba, no fim da barra de abas.
const NEW_TAB_SIZE: egui::Vec2 = egui::vec2(20.0, 19.0);

/// Lado de uma célula do seletor de arranjo de tiles.
const TILE_CELL: f32 = 18.0;
/// Espaço entre as células do seletor de arranjo de tiles.
const TILE_GAP: f32 = 4.0;
/// Lado do quadrado de células do seletor de arranjo de tiles.
const TILE_GRID: f32 = 5.0 * TILE_CELL + 4.0 * TILE_GAP;
/// Respiro vertical abaixo do quadrado do seletor de arranjo de tiles.
const TILE_GRID_PAD: f32 = 8.0;
/// Altura da barra de abas de um tile do editor.
const TILE_BAR_H: f32 = 24.0;
/// Corpo do rótulo da aba de um tile do editor.
const TILE_LABEL_PT: f32 = 12.0;
/// Corpo do "×" de fechar da aba de um tile do editor.
const TILE_CLOSE_PT: f32 = 13.0;
/// Alvo de fechar da aba de um tile do editor.
const TILE_CLOSE_SIZE: egui::Vec2 = egui::vec2(16.0, 16.0);
/// Alvo do "+" de nova aba na barra de um tile do editor.
const TILE_PLUS_SIZE: egui::Vec2 = egui::vec2(20.0, 20.0);

/// Respiro do rótulo do caminho do arquivo, acima do editor.
const FILE_PATH_MARGIN: egui::Margin = egui::Margin::symmetric(6, 2);
/// Corpo do rótulo do caminho do arquivo, acima do editor.
const FILE_PATH_PT: f32 = 12.0;

/// Espaço de 3 pt nos painéis Figures e Variable.
const GAP_3: f32 = 3.0;
/// Espaço de 6 pt nos painéis Figures e Variable.
const GAP_6: f32 = 6.0;
/// Espaço de 8 pt nos painéis Figures e Variable.
const GAP_8: f32 = 8.0;
/// Espaço de 10 pt nos painéis Figures e Variable.
const GAP_10: f32 = 10.0;
/// Espaço de 12 pt nos painéis Figures e Variable.
const GAP_12: f32 = 12.0;

/// Altura da tira que reserva a coluna do gutter do editor.
const GUTTER_H: f32 = 10.0;
/// Alvo de clique da dobra de bloco, no gutter do editor.
const FOLD_HIT_SIZE: egui::Vec2 = egui::vec2(18.0, 14.0);
/// Lado do quadrado que marca uma dobra de bloco.
const FOLD_SQUARE: f32 = 10.0;
/// Metade do braço do "+" e do "−" da marca de dobra.
const FOLD_ARM: f32 = 3.0;

/// Corpo do indicador de zoom do editor.
const ZOOM_BADGE_PT: f32 = 15.0;
/// Distância do indicador de zoom ao canto do editor.
const ZOOM_BADGE_INSET: f32 = 5.0;
/// Respiro interno do indicador de zoom.
const ZOOM_BADGE_PAD: egui::Vec2 = egui::vec2(22.0, 14.0);

impl MATCraft {
    fn script_tab_menu(&self, ui: &mut egui::Ui, i: usize, acts: &mut Vec<Action>) {
        const WIDTH: f32 = 282.0;
        ui.set_width(WIDTH);
        ui.spacing_mut().item_spacing.y = 1.0;
        let script = &self.scripts[i];
        let doc = Doc::Script(i);
        let fullscreen = ui.input(|input| input.viewport().fullscreen.unwrap_or(false));
        let order = self.docked_script_order();
        let multiple = order.len() > 1;
        let close_right = matches!(self.tab_position, TabPosition::Top | TabPosition::Bottom)
            && order.iter().position(|&index| index == i).is_some_and(|pos| pos + 1 < order.len());

        let mut row = |ui: &mut egui::Ui, label: &str, action: Option<Action>| {
            let response = ui.add_enabled_ui(action.is_some(), |ui| {
                ui.add_sized([WIDTH, 21.0], egui::Button::new(label).right_text("").truncate().frame(true).frame_when_inactive(false))
            }).inner;
            let response = if action.is_some() {
                response.on_hover_text(label)
            } else {
                response.on_disabled_hover_text("Live Scripts não são suportados pelo editor atual.")
            };
            if response.clicked() {
                if let Some(action) = action {
                    if matches!(action, Action::ToggleEditorMaximized) {
                        acts.push(Action::ShowDoc(doc.clone()));
                    }
                    acts.push(action);
                    ui.close();
                }
            }
        };
        if let Some(path) = &script.path {
            if let Some(folder) = path.parent() {
                let full_folder = folder.to_string_lossy();
                let mut chars = full_folder.chars();
                let folder_label = if chars.clone().count() > 28 {
                    let start: String = chars.by_ref().take(11).collect();
                    let end: String = chars.rev().take(14).collect::<Vec<_>>().into_iter().rev().collect();
                    format!("{start}…{end}")
                } else {
                    full_folder.into_owned()
                };
                let can_add_to_path = self.active.as_ref().is_some_and(|kernel| {
                    self.workspace_kernel_ready(kernel) && self.lang_of(kernel) == Lang::Julia
                });
                row(ui, &format!("Change Current Folder to {folder_label}"),
                    (folder != self.cwd && folder.is_dir()).then(|| Action::ChangeDir(folder.to_path_buf())));
                if can_add_to_path && folder.is_dir() {
                    row(ui, &format!("Add {folder_label} to Search Path"), Some(Action::ChangeSearchPath {
                        folder: folder.to_path_buf(), add: true, recursive: false,
                    }));
                }
            }
            row(ui, "Show in File Manager", Some(Action::OpenExternal(path.clone(), true)));
            row(ui, "Copy Full Path to Clipboard", Some(Action::CopyFilePath(path.clone())));
            row(ui, if self.editor_file_paths { "Hide Full Path of Files" } else { "Show Full Path of Files" },
                Some(Action::ToggleEditorFilePaths));
            ui.separator();
            row(ui, &format!("Open {} as Live Script", script.name), None);
            ui.separator();
        }
        row(ui, "New Script", Some(Action::NewScript));
        ui.separator();
        row(ui, if self.editor_maximized { "Restore Editor" } else { "Maximize" }, Some(Action::ToggleEditorMaximized));
        row(ui, if fullscreen { "Exit Fullscreen" } else { "Fullscreen" }, Some(Action::ToggleFullscreen));
        row(ui, &format!("Undock {}", script.name), Some(Action::UndockScript(script.uid)));
        ui.separator();
        row(ui, "Close", Some(Action::CloseDoc(doc.clone())));
        if multiple {
            row(ui, &format!("Close All Except {}", script.name), Some(Action::CloseScripts(Some(i))));
            row(ui, "Close All", Some(Action::CloseScripts(None)));
        }
        if close_right {
            row(ui, "Close All to the Right", Some(Action::CloseScriptsToRight(i)));
        }
        ui.separator();
        if multiple {
            ui.menu_button("Tile Tabs", |ui| {
            ui.set_width(118.0);
            for (label, shape) in [("Single", (1, 1)), ("Left/Right", (1, 2)), ("Top/Bottom", (2, 1))] {
                if ui.radio(self.tile_tabs == shape, label).clicked() {
                    acts.extend([Action::ShowDoc(doc.clone()), Action::TileTabs(shape.0, shape.1)]);
                    ui.close();
                }
            }
            ui.separator();
            let width = ui.available_width().max(TILE_GRID);
            let (bounds, _) = ui.allocate_exact_size(vec2(width, TILE_GRID + TILE_GRID_PAD), Sense::hover());
            let origin = bounds.center() - vec2(TILE_GRID, TILE_GRID) * 0.5;
            for row in 0..5 {
                for column in 0..5 {
                    let shape = (row + 1, column + 1);
                    let offset = vec2(column as f32, row as f32) * (TILE_CELL + TILE_GAP);
                    let rect = egui::Rect::from_min_size(origin + offset, vec2(TILE_CELL, TILE_CELL));
                    let response = ui.interact(rect, ui.id().with(("tile_cell", script.uid, shape)), Sense::click());
                    let selected = self.tile_tabs == shape;
                    if response.hovered() || selected {
                        ui.painter().rect_filled(rect, RADIUS_2, crate::theme::hover());
                    }
                    ui.painter().rect_stroke(rect, RADIUS_2, Stroke::new(HAIRLINE, if selected { BLUE } else { crate::theme::muted() }), egui::StrokeKind::Inside);
                    if response.on_hover_text(format!("{} × {}", shape.0, shape.1)).clicked() {
                        acts.extend([Action::ShowDoc(doc.clone()), Action::TileTabs(shape.0, shape.1)]);
                        ui.close();
                    }
                }
            }
        });
        }
        ui.menu_button("Tab Position", |ui| {
            for (label, position) in [
                ("Top", TabPosition::Top), ("Bottom", TabPosition::Bottom),
                ("Left", TabPosition::Left), ("Right", TabPosition::Right),
            ] {
                if ui.radio(self.tab_position == position, label).clicked() {
                    acts.push(Action::SetTabPosition(position));
                    ui.close();
                }
            }
        });
        if multiple {
            ui.separator();
            if ui.add(egui::Button::new(if self.alphabetize_tabs { "Original Tab Order" } else { "Alphabetize" }).frame(false)).clicked() {
                acts.push(Action::ToggleAlphabetizeTabs);
                ui.close();
            }
        }
    }

    fn other_document_tab_menu(&self, ui: &mut egui::Ui, doc: &Doc, acts: &mut Vec<Action>) {
        if ui.button("Close").clicked() {
            acts.push(Action::CloseDoc(doc.clone()));
            ui.close();
        }
        let others = self.tab_entries().into_iter().map(|(other, _, _)| other)
            .filter(|other| other != doc).collect::<Vec<_>>();
        if !others.is_empty() {
            let can_close = others.iter().all(|other| !matches!(other, Doc::Script(i) if self.scripts[*i].dirty));
            if ui.add_enabled(can_close, egui::Button::new("Close Other Tabs"))
                .on_disabled_hover_text("Salve os outros scripts antes de fechar todas as abas.").clicked()
            {
                acts.extend(others.into_iter().map(Action::CloseDoc));
                ui.close();
            }
        }
        if let Doc::Panel(panel) = doc {
            if ui.button(format!("Float {}", panel.label())).clicked() {
                acts.push(Action::UndockPanel(*panel));
                ui.close();
            }
        }
        ui.add_enabled(false, egui::Button::new("Maximize"))
            .on_disabled_hover_text("A maximização de abas de painel não está disponível neste dock.");
    }

    pub(super) fn docked_script_order(&self) -> Vec<usize> {
        let mut indices: Vec<_> = self.scripts.iter().enumerate()
            .filter(|(_, script)| !self.undocked.contains(&script.uid)).map(|(i, _)| i).collect();
        if self.alphabetize_tabs {
            indices.sort_by_cached_key(|&i| self.scripts[i].name.to_lowercase());
        }
        indices
    }

    pub(super) fn documents(&mut self, ui: &mut egui::Ui) {
        let doc = self.doc.clone();
        let panel = Panel::Documents;
        let embedded_panel = matches!(doc, Doc::Panel(p) if p != panel && self.zone_of(p) == Some(Zone::Center));
        let bounds = ui.available_rect_before_wrap();
        let focus_rect = if embedded_panel {
            bounds.with_max_y(bounds.top() + widgets::PANEL_HEADER_HEIGHT)
        } else {
            bounds
        };
        self.focus_pane_on_press(ui, focus_rect, ActivePane::Editor);
        let close = match &doc {
            Doc::Script(i) => self.scripts.get(*i).is_some(),
            Doc::Panel(p) => *p != panel && self.panel_shown(*p),
            _ => true,
        }.then_some("Close document");
        let mut acts = Vec::new();
        let (title, more, closed) =
            widgets::panel_header(ui, panel.icon(), panel.label(), self.active_pane == ActivePane::Editor, close);
        let mut menu = |ui: &mut egui::Ui| {
            match &doc {
                Doc::Script(i) if self.scripts.get(*i).is_some() => self.script_tab_menu(ui, *i, &mut acts),
                _ if close.is_some() => self.other_document_tab_menu(ui, &doc, &mut acts),
                _ if ui.button("New Script").clicked() => {
                    acts.push(Action::NewScript);
                    ui.close();
                }
                _ => {}
            }
            ui.separator();
            let dock_options = ui.button("Dock Options…");
            if dock_options.clicked() {
                ui.close();
                Self::open_dock_menu(ui, panel, dock_options.rect.right_top());
            }
        };
        egui::Popup::menu(&more).show(&mut menu);
        title.context_menu(menu);
        if closed {
            acts.push(Action::CloseDoc(doc));
        }
        self.actions.extend(acts);
        ui.add_space(-ui.spacing().item_spacing.y);
        if self.tile_tabs.0 * self.tile_tabs.1 > 1 && matches!(self.doc, Doc::Script(_)) {
            self.document_body(ui);
            return;
        }
        if matches!(self.tab_position, TabPosition::Left | TabPosition::Right) && ui.available_width() > 230.0 {
            let bounds = ui.available_rect_before_wrap();
            let width = (bounds.width() * 0.26).clamp(108.0, 165.0);
            let (bar, body) = if self.tab_position == TabPosition::Left {
                (bounds.with_max_x(bounds.left() + width), bounds.with_min_x(bounds.left() + width + 3.0))
            } else {
                (bounds.with_min_x(bounds.right() - width), bounds.with_max_x(bounds.right() - width - 3.0))
            };
            ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(bar));
                self.vertical_document_tabs(ui);
            });
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(body));
                self.document_body(ui);
            });
        } else if self.tab_position == TabPosition::Bottom && ui.available_height() > 55.0 {
            let bounds = ui.available_rect_before_wrap();
            let split = bounds.bottom() - 27.0;
            let bar = bounds.with_min_y(split);
            let body = bounds.with_max_y(split - 2.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| self.document_tabs(ui));
            ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(body));
                self.document_body(ui);
            });
        } else {
            self.document_tabs(ui);
            self.document_body(ui);
        }
    }

    fn tab_entries(&self) -> Vec<(Doc, String, Option<Color32>)> {
        let mut tabs = self.docked_script_order().into_iter().map(|i| {
            let script = &self.scripts[i];
            let label = format!("{}{}", script.name, if script.dirty { " *" } else { "" });
            (Doc::Script(i), label, Some(script.lang.color()))
        }).collect::<Vec<_>>();
        if self.show_fig_tab && self.zone_of(Panel::Figures).is_none() {
            tabs.push((Doc::Figures, format!("Figures ({})", self.figwin.figs.len()), None));
        }
        for name in &self.open_variables {
            tabs.push((Doc::Variable(name.clone()), format!("Variable - {}", name), None));
        }
        for p in self.panels_in_zone(Zone::Center) {
            tabs.push((Doc::Panel(p), p.label().to_string(), None));
        }
        tabs
    }

    fn vertical_document_tabs(&mut self, ui: &mut egui::Ui) {
        let mut acts = Vec::new();
        egui::ScrollArea::vertical().id_salt("vertical_tabs").show(ui, |ui| {
            if ui.button("+ New Script").clicked() {
                acts.push(Action::NewScript);
            }
            for (doc, label, _) in self.tab_entries() {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 24.0).max(48.0);
                    let tab = ui.add_sized([width, 24.0], egui::Button::selectable(self.doc == doc, label).truncate());
                    if tab.clicked() {
                        acts.push(Action::ShowDoc(doc.clone()));
                    }
                    tab.context_menu(|ui| match &doc {
                        Doc::Script(i) => self.script_tab_menu(ui, *i, &mut acts),
                        _ => self.other_document_tab_menu(ui, &doc, &mut acts),
                    });
                    if ui.small_button("×").clicked() {
                        acts.push(Action::CloseDoc(doc.clone()));
                    }
                });
            }
        });
        self.actions.extend(acts);
    }

    fn document_tabs(&mut self, ui: &mut egui::Ui) {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), TAB_BAR_H), Sense::hover());
        ui.painter().rect_filled(bar, 0.0, crate::theme::panel_head());
        ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
        let tabs = self.tab_entries();
        let mut x = bar.left();
        let mut acts = vec![];
        for (k, (d, label, col)) in tabs.into_iter().enumerate() {
            let g = ui.painter().layout_no_wrap(label.clone(), FontId::proportional(TAB_LABEL_PT), crate::theme::text());
            let tr = egui::Rect::from_min_size(pos2(x, bar.top()), vec2(g.size().x + TAB_EXTRA_W, TAB_BAR_H));
            if tr.left() > bar.right() {
                break;
            }
            let resp = ui.interact(tr, ui.id().with(("doc", k)), Sense::click_and_drag());
            resp.context_menu(|ui| match &d {
                Doc::Script(i) => self.script_tab_menu(ui, *i, &mut acts),
                _ => self.other_document_tab_menu(ui, &d, &mut acts),
            });
            if resp.drag_started() {
                match d {
                    _ => {}
                }
            }
            let active = self.doc == d;
            if active {
                ui.painter().rect_filled(tr, 0.0, crate::theme::panel());
                ui.painter().line_segment([tr.left_top() + vec2(0.0, 1.0), tr.right_top() + vec2(0.0, 1.0)], Stroke::new(STROKE_2, BLUE));
            } else if resp.hovered() {
                ui.painter().rect_filled(tr, 0.0, crate::theme::hover());
            }
            ui.painter().line_segment([tr.right_top(), tr.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
            let ic = match d {
                Doc::Script(_) => Icon::Script,
                Doc::Figures => Icon::LineChart,
                Doc::Variable(_) => Icon::Table,
                Doc::Panel(p) => p.icon(),
            };
            icons::paint(ui.painter(), egui::Rect::from_min_size(pos2(tr.left() + 6.0, tr.center().y - 7.0), vec2(TAB_ICON, TAB_ICON)), ic, col.unwrap_or(BLUE));
            ui.painter().text(pos2(tr.left() + 24.0, tr.center().y), Align2::LEFT_CENTER, &label, FontId::proportional(TAB_LABEL_PT), crate::theme::text());
            let cx = egui::Rect::from_center_size(pos2(tr.right() - 13.0, tr.center().y), vec2(TAB_ICON, TAB_ICON));
            let cresp = ui.interact(cx, ui.id().with(("close", k)), Sense::click());
            if active || resp.hovered() || cresp.hovered() {
                ui.painter().text(cx.center(), Align2::CENTER_CENTER, "×", FontId::proportional(TAB_GLYPH_PT), if cresp.hovered() { RED } else { crate::theme::muted() });
            }
            if cresp.clicked() {
                acts.push(Action::CloseDoc(d));
            } else if resp.clicked() {
                acts.push(Action::ShowDoc(d));
            }
            x = tr.right();
        }
        let plus = egui::Rect::from_min_size(pos2(x + 4.0, bar.top() + 4.0), NEW_TAB_SIZE);
        let presp = ui.interact(plus, ui.id().with("newtab"), Sense::click());
        ui.painter().text(plus.center(), Align2::CENTER_CENTER, "+", FontId::proportional(NEW_TAB_PT), if presp.hovered() { BLUE } else { crate::theme::muted() });
        if presp.on_hover_text("Novo script (Ctrl+N)").clicked() {
            acts.push(Action::NewScript);
        }
        self.actions.extend(acts);
    }

    fn document_body(&mut self, ui: &mut egui::Ui) {
        match &self.doc {
            Doc::Script(i) if *i < self.scripts.len() => {
                if self.undocked.contains(&self.scripts[*i].uid) {
                    if let Some((other, _)) = self.scripts.iter().enumerate().find(|(_, s)| !self.undocked.contains(&s.uid)) {
                        self.tiled_editors(ui, other);
                    } else {
                        ui.label("Os scripts abertos estão em janelas separadas.");
                    }
                } else {
                    self.tiled_editors(ui, *i);
                }
            },
            Doc::Figures => self.figures_view(ui),
            Doc::Variable(name) => self.variable_view(ui, &name.clone()),
            // `Documents` É esta área: desenhá-lo como painel do centro chamaria `documents()`
            // outra vez (`documents` → `document_body` → `panel_body` → `documents`…), e a
            // recursão estoura a pilha e aborta o app (crash de 2026-12-10, signal 6).
            Doc::Panel(Panel::Documents) => self.documents_fallback(ui),
            Doc::Panel(p) if self.zone_of(*p) == Some(Zone::Center) => self.panel_body(ui, *p),
            _ => {
                if let Some(p) = self.panels_in_zone(Zone::Center).into_iter().find(|p| *p != Panel::Documents) {
                    self.doc = Doc::Panel(p);
                } else if !self.scripts.is_empty() {
                    self.doc = Doc::Script(0);
                } else {
                    ui.centered_and_justified(|ui| ui.label(RichText::new("Nenhum documento aberto. Clique em + para criar um script.").color(crate::theme::muted())));
                }
            }
        }
    }

    /// O que a área de documentos mostra quando `doc` aponta para ela mesma: um script, ou o
    /// aviso de área vazia. Nunca volta a chamar `documents()`.
    fn documents_fallback(&mut self, ui: &mut egui::Ui) {
        if !self.scripts.is_empty() {
            self.doc = Doc::Script(0);
            self.document_body(ui);
        } else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Nenhum documento aberto. Clique em + para criar um script.").color(crate::theme::muted()));
            });
        }
    }

    fn tiled_editors(&mut self, ui: &mut egui::Ui, active: usize) {
        let (rows, columns) = self.tile_tabs;
        if rows * columns == 1 {
            self.editor_view(ui, active);
            return;
        }
        let mut indices: Vec<_> = self.scripts.iter().enumerate()
            .filter(|(_, s)| !self.undocked.contains(&s.uid))
            .map(|(i, _)| i)
            .collect();
        let start = indices.iter().position(|i| *i == active).unwrap_or(0) / (rows * columns) * (rows * columns);
        indices.drain(..start);
        let visible = indices.len().max(1).min(rows * columns);
        let columns = columns.min(visible);
        let rows = rows.min(visible.div_ceil(columns));
        let (bounds, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let cell_size = vec2(bounds.width() / columns as f32, bounds.height() / rows as f32);
        for cell in 0..(rows * columns) {
            let offset = vec2((cell % columns) as f32 * cell_size.x, (cell / columns) as f32 * cell_size.y);
            let rect = egui::Rect::from_min_size(bounds.min + offset, cell_size).shrink(2.0);
            if rect.width() < 45.0 || rect.height() < 40.0 {
                continue;
            }
            if let Some(&i) = indices.get(cell) {
                let is_active = self.doc == Doc::Script(i);
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(HAIRLINE, if is_active { BLUE } else { crate::theme::border() }),
                    egui::StrokeKind::Inside,
                );
                let inner = rect.shrink(1.0);
                ui.scope_builder(egui::UiBuilder::new().id_salt(("tile", cell, i)).max_rect(inner), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(inner));
                    let (bar_rect, _) = ui.allocate_exact_size(vec2(inner.width(), TILE_BAR_H), Sense::hover());
                    ui.painter().rect_filled(bar_rect, 0.0, crate::theme::panel_head());
                    ui.painter().line_segment([bar_rect.left_bottom(), bar_rect.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));

                    let galley = ui.painter().layout_no_wrap(
                        self.scripts[i].name.clone(),
                        FontId::proportional(TILE_LABEL_PT),
                        if is_active { crate::theme::text() } else { crate::theme::muted() },
                    );
                    let tab_w = (galley.size().x + 34.0).min((bar_rect.width() - 26.0).max(48.0));
                    let tab_rect = egui::Rect::from_min_size(bar_rect.min, vec2(tab_w, bar_rect.height()));
                    ui.painter().rect_filled(tab_rect, 0.0, if is_active { crate::theme::bg() } else { crate::theme::panel_head() });
                    ui.painter().line_segment([tab_rect.right_top(), tab_rect.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
                    if is_active {
                        ui.painter().line_segment([tab_rect.left_top(), tab_rect.right_top()], Stroke::new(STROKE_2, BLUE));
                    } else {
                        ui.painter().line_segment([tab_rect.left_bottom(), tab_rect.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
                    }

                    let close_rect = egui::Rect::from_min_size(
                        pos2(tab_rect.right() - 20.0, tab_rect.top() + 4.0),
                        TILE_CLOSE_SIZE,
                    );
                    let tab_resp = ui.interact(tab_rect, ui.id().with(("tile_tab", cell, i)), Sense::click());
                    let close_resp = ui.interact(close_rect, ui.id().with(("tile_close", cell, i)), Sense::click());

                    ui.painter().galley(pos2(tab_rect.left() + 8.0, tab_rect.center().y - galley.size().y * 0.5), galley, crate::theme::text());
                    if close_resp.hovered() {
                        ui.painter().rect_filled(close_rect, RADIUS_2, crate::theme::hover());
                    }
                    ui.painter().text(close_rect.center(), Align2::CENTER_CENTER, "×", FontId::proportional(TILE_CLOSE_PT), crate::theme::muted());

                    if close_resp.on_hover_text("Close").clicked() {
                        self.actions.push(Action::CloseDoc(Doc::Script(i)));
                    } else if tab_resp.clicked() {
                        self.doc = Doc::Script(i);
                    }
                    let mut acts = Vec::new();
                    tab_resp.context_menu(|ui| self.script_tab_menu(ui, i, &mut acts));
                    self.actions.extend(acts);

                    let plus_rect = egui::Rect::from_min_size(pos2(tab_rect.right() + 4.0, bar_rect.top() + 2.0), TILE_PLUS_SIZE);
                    if plus_rect.right() <= bar_rect.right() {
                        let plus_resp = ui.interact(plus_rect, ui.id().with(("tile_plus", cell, i)), Sense::click());
                        if plus_resp.hovered() {
                            ui.painter().rect_filled(plus_rect, RADIUS_2, crate::theme::hover());
                        }
                        ui.painter().text(plus_rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(TAB_GLYPH_PT), crate::theme::muted());
                        if plus_resp.on_hover_text("New Script").clicked() {
                            self.actions.push(Action::NewScript);
                        }
                    }

                    self.editor_view(ui, i);
                });
            } else {
                ui.painter().rect_filled(rect, 0.0, crate::theme::panel_head());
                ui.painter().rect_stroke(rect, 0.0, Stroke::new(HAIRLINE, crate::theme::border()), egui::StrokeKind::Inside);
                let inner = rect.shrink(1.0);
                ui.scope_builder(egui::UiBuilder::new().id_salt(("tile_empty", cell)).max_rect(inner), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(inner));
                    let (tab_rect, _) = ui.allocate_exact_size(vec2(inner.width(), TILE_BAR_H), Sense::hover());
                    ui.painter().rect_filled(tab_rect, 0.0, crate::theme::panel_head());
                    ui.painter().line_segment([tab_rect.left_bottom(), tab_rect.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
                    let plus_rect = egui::Rect::from_min_size(pos2(tab_rect.left() + 6.0, tab_rect.top() + 2.0), TILE_PLUS_SIZE);
                    let plus_resp = ui.interact(plus_rect, ui.id().with(("tile_plus", cell)), Sense::click());
                    if plus_resp.hovered() {
                        ui.painter().rect_filled(plus_rect, RADIUS_2, crate::theme::hover());
                    }
                    ui.painter().text(plus_rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(TAB_GLYPH_PT), crate::theme::muted());
                    if plus_resp.on_hover_text("New Script").clicked() {
                        self.actions.push(Action::NewScript);
                    }
                });
            }
        }
    }

    pub(super) fn undocked_editors(&mut self, ctx: &egui::Context) {
        let windows: Vec<_> = self.scripts.iter().enumerate()
            .filter(|(_, script)| self.undocked.contains(&script.uid))
            .map(|(i, script)| (i, script.uid, script.name.clone()))
            .collect();
        for (i, uid, name) in windows {
            let id = egui::ViewportId::from_hash_of(("undocked_script", uid));
            let viewport = egui::ViewportBuilder::default().with_title(&name).with_inner_size([760.0, 480.0]);
            let redock = ctx.show_viewport_immediate(id, viewport, |ctx, class| {
                self.figwin.collect_capture_screenshot(ctx);
                if class == egui::ViewportClass::EmbeddedWindow {
                    let mut open = true;
                    let mut dock = false;
                    egui::Window::new(&name).id(egui::Id::new(("undocked", uid)))
                        .open(&mut open).default_size([600.0, 380.0])
                        .show(ctx, |ui| dock = self.detached_editor(ui, i));
                    !open || dock
                } else {
                    let mut dock = ctx.input(|input| input.viewport().close_requested());
                    egui::CentralPanel::default().show(ctx, |ui| {
                        dock |= self.detached_editor(ui, i);
                    });
                    dock
                }
            });
            if redock {
                self.undocked.remove(&uid);
                self.doc = Doc::Script(i);
            }
        }
    }

    fn detached_editor(&mut self, ui: &mut egui::Ui, i: usize) -> bool {
        let mut dock = false;
        ui.horizontal(|ui| {
            dock = ui.button("Dock").clicked();
            if ui.button("Save").clicked() {
                self.actions.push(Action::ShowDoc(Doc::Script(i)));
                self.actions.push(Action::Save);
            }
            if ui.button("Run").clicked() {
                self.actions.push(Action::ShowDoc(Doc::Script(i)));
                self.actions.push(Action::RunScript);
            }
        });
        self.editor_view(ui, i);
        dock
    }

    fn editor_view(&mut self, ui: &mut egui::Ui, i: usize) {
        let id = egui::Id::new(("script", self.scripts[i].uid));
        if self.editor_focus == Some(self.scripts[i].uid) {
            // o arquivo aberto entrega o teclado ao editor, como no desktop
            ui.memory_mut(|memory| memory.request_focus(id));
            self.editor_focus = None;
        }
        if ui.memory(|mem| mem.has_focus(id)) {
            let zoom = ui.input_mut(editor_zoom_shortcut);
            if let Some(steps) = zoom {
                self.zoom_editor(ui.ctx(), i, steps);
            }
        }
        if let Some(path) = self.scripts[i].path.as_ref().filter(|_| self.editor_file_paths) {
            let path = path.to_string_lossy();
            egui::Frame::new().fill(crate::theme::panel_head()).inner_margin(FILE_PATH_MARGIN).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(egui::Label::new(RichText::new(path.as_ref()).size(FILE_PATH_PT).color(crate::theme::text())).truncate())
                    .on_hover_text(path.as_ref());
            });
        }
        let bounds = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        let mut acts = Vec::new();
        if script_editor(ui, &mut self.scripts[i], self.font_size, self.line_numbers, &self.platform, &mut acts) {
            self.doc = Doc::Script(i);
        }
        self.actions.extend(acts);
        self.show_editor_find(ui.ctx(), bounds, i);
    }

    pub(super) fn zoom_editor(&mut self, ctx: &egui::Context, i: usize, steps: f32) {
        let base = editor::BASE_FONT_SIZE;
        self.font_size = if steps == 0.0 {
            base
        } else {
            let step = base / 10.0;
            ((self.font_size / step).round() + steps).clamp(5.0, 30.0) * step
        };
        let id = egui::Id::new(("script", self.scripts[i].uid)).with("zoom_indicator");
        ctx.data_mut(|data| data.insert_temp(id, Instant::now() + Duration::from_millis(1250)));
        ctx.request_repaint();
    }

    /// Painel/aba "Figures": lista as figuras da janela Figures (as do Workspace e as imagens do código) e abre a janela.
    pub(super) fn figures_view(&mut self, ui: &mut egui::Ui) {
        let mut acts = vec![];
        ui.add_space(GAP_3);
        ui.horizontal(|ui| {
            ui.add_space(GAP_6);
            ui.label(RichText::new(if self.figwin.figs.is_empty() { "Nenhuma figura".to_string() } else { format!("{} figura(s)", self.figwin.figs.len()) }).color(crate::theme::text()));
            ui.add_space(GAP_12);
            if ui.button("Abrir a janela Figures").clicked() {
                self.figwin.open = true;
            }
        });
        ui.separator();
        if self.figwin.figs.is_empty() {
            ui.centered_and_justified(|ui| ui.label(RichText::new("Os gráficos do Workspace e as imagens que o código produz (plt.show, Plots.jl…) aparecem na janela Figures.").color(crate::theme::muted())));
        }
        for fig in &self.figwin.figs {
            let kind = if fig.external { "imagem do código".to_string() } else { format!("{} de {}", fig.kind.label(), fig.var) };
            if ui.add(egui::Button::new(format!("Figure {} · {kind}", fig.number)).frame(false)).clicked() {
                acts.push(Action::ShowFigure(fig.number));
            }
        }
        self.actions.extend(acts);
    }

    fn variable_view(&mut self, ui: &mut egui::Ui, name: &str) {
        match self.variable_views.get(name) {
            None | Some(None) => {
                ui.add_space(GAP_12);
                ui.horizontal(|ui| {
                    ui.add_space(GAP_10);
                    ui.spinner();
                    ui.label("Lendo a variável do kernel...");
                });
            }
            Some(Some(Err(e))) => {
                ui.add_space(GAP_12);
                ui.label(RichText::new(format!("  {e}")).color(RED));
            }
            Some(Some(Ok(sl))) => {
                ui.add_space(GAP_3);
                ui.horizontal(|ui| {
                    ui.add_space(GAP_8);
                    ui.label(RichText::new(&sl.name).strong().color(crate::theme::text()));
                    ui.label(RichText::new(format!("{} × {}  ({:?})", sl.shape[0], sl.shape[1], sl.kind).to_lowercase()).color(crate::theme::muted()));
                    if sl.shape[0] > sl.rows.len() as u64 {
                        ui.label(RichText::new(format!("mostrando as primeiras {} linhas", sl.rows.len())).small().color(crate::theme::muted()));
                    }
                });
                ui.separator();
                let ncols = sl.rows.iter().map(|r| r.len()).max().unwrap_or(0).max(sl.columns.len());
                egui::ScrollArea::both().id_salt(("varview", name)).auto_shrink([false, false]).show(ui, |ui| {
                    egui::Grid::new(("vargrid", name)).min_col_width(50.0).spacing(vec2(0.0, 0.0)).show(ui, |ui| {
                        cell(ui, "", true, 50.0);
                        for c in 0..ncols {
                            let name = sl.columns.get(c).map(|x| x.name.clone()).unwrap_or_else(|| format!("{}", sl.col_offset + c as u64 + 1));
                            cell(ui, &name, true, 90.0);
                        }
                        ui.end_row();
                        for (ri, row) in sl.rows.iter().enumerate() {
                            let label = sl.row_labels.as_ref().and_then(|l| l.get(ri).cloned()).unwrap_or_else(|| format!("{}", sl.row_offset + ri as u64 + 1));
                            cell(ui, &label, true, 50.0);
                            for c in 0..ncols {
                                let v = row.get(c).map(fmt_val).unwrap_or_default();
                                cell(ui, &v, false, 90.0);
                            }
                            ui.end_row();
                        }
                    });
                });
            }
        }
    }

    pub(super) fn command_window(&mut self, ui: &mut egui::Ui) {
        if self.input_req.is_none() {
            // No navegador o Command Window desenha o log inteiro; repetir aqui os últimos avisos
            // fazia cada um aparecer duas vezes.
            #[cfg(not(target_arch = "wasm32"))]
            self.app_notices(ui);
            if !self.show_command_repl(ui) {
                ui.horizontal(|ui| match self.active.as_deref().map(|kernel| self.status(kernel)) {
                    Some(KStatus::Starting) => {
                        ui.spinner();
                        ui.label("Iniciando o kernel…");
                    }
                    Some(KStatus::Off) => {
                        if ui.button("Iniciar kernel").clicked() {
                            self.actions.push(Action::StartKernel);
                        }
                    }
                    _ if self.kernels.is_empty() => {
                        ui.label("Procurando kernels Jupyter…");
                    }
                    _ => {
                        ui.label("Selecione um kernel para abrir o REPL.");
                    }
                });
            }
            return;
        }
        self.release_command_repl_focus(ui.ctx());
        let mono = FontId::monospace(editor::BASE_FONT_SIZE);
        if let Some((k, id, prompt, pw)) = self.input_req.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(if prompt.is_empty() { "input>".to_string() } else { prompt.clone() }).font(mono.clone()).strong().color(crate::theme::text()));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.input_text)
                        .font(mono.clone())
                        .password(pw)
                        .frame(egui::Frame::NONE)
                        .background_color(Color32::from_rgb(0xff, 0xfb, 0xe6))
                        .desired_width(f32::INFINITY),
                );
                if self.focus_cmd {
                    r.request_focus();
                    self.focus_cmd = false;
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    let v = std::mem::take(&mut self.input_text);
                    let shown = if pw { "••••".to_string() } else { v.clone() };
                    self.console.push(Line { kind: LineKind::Out, text: format!("{prompt}{shown}"), run: None });
                    self.bridge.send_input(&k, &id, &v);
                    self.input_req = None;
                    self.focus_cmd = true;
                }
            });
        }

    }
}


pub(super) fn error_source_locations(text: &str, cwd: &std::path::Path) -> Vec<(PathBuf, usize)> {
    static SOURCE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    // Octave: "near line N, column C in file caminho.m" e "caminho.m at line N column C".
    // O caminho pode ter espaços e acentos; o `.m` final é o do arquivo, não o de uma pasta.
    let source = SOURCE.get_or_init(|| regex::Regex::new(
        r#"(?m)File ["'](?P<python>[^"'\n]+)["'], line (?P<pyline>[0-9]+)|(?P<julia>[^\s:]+\.jl):(?P<jlline>[0-9]+)|near line (?P<near>[0-9]+), column [0-9]+ in file (?P<infile>[^\n]+)|(?P<atfile>.*(?i:\.m)) at line (?P<atline>[0-9]+) column"#
    ).expect("valid traceback pattern"));
    let mut results = Vec::new();
    for reference in source.captures_iter(text) {
        let octave = reference.name("infile").is_some() || reference.name("atfile").is_some();
        let path = reference.name("python").or_else(|| reference.name("julia")).or_else(|| reference.name("infile")).or_else(|| reference.name("atfile"));
        let line = reference.name("pyline").or_else(|| reference.name("jlline")).or_else(|| reference.name("near")).or_else(|| reference.name("atline"));
        let Some((path, line)) = path.zip(line) else { continue };
        let path = path.as_str().trim();
        if path.is_empty() || (octave && !path.to_ascii_lowercase().ends_with(".m")) {
            continue;
        }
        let Ok(line) = line.as_str().parse::<usize>() else { continue };
        let path = cwd.join(path);
        if path.is_file() && !results.contains(&(path.clone(), line.saturating_sub(1))) {
            results.push((path, line.saturating_sub(1)));
        }
    }
    results
}

fn editor_zoom_shortcut(input: &mut egui::InputState) -> Option<f32> {
    let command = egui::Modifiers::COMMAND;
    let plus = input.consume_key(command, Key::Plus);
    let equals = input.consume_key(command, Key::Equals);
    let minus = input.consume_key(command, Key::Minus);
    let reset = input.consume_key(command, Key::Num0);
    let steps = if reset {
        0.0
    } else if plus || equals {
        1.0
    } else if minus {
        -1.0
    } else {
        return None;
    };
    // Some keyboard layouts also emit a text event for the shortcut key.
    input.events.retain(|event| {
        !matches!(event, egui::Event::Text(text) if matches!(text.as_str(), "+" | "=" | "-" | "0"))
    });
    Some(steps)
}

fn script_editor(
    ui: &mut egui::Ui,
    s: &mut Script,
    fs: f32,
    ln: bool,
    platform: &crate::platform::Platform,
    actions: &mut Vec<Action>,
) -> bool {
    let mut focused = false;
    let lang = s.lang;
    let id = egui::Id::new(("script", s.uid));
    let fold_id = id.with("folds");
    let had_focus = ui.memory(|mem| mem.has_focus(id));
    let previous_selection = s.sel;
    let find_match = ui.data(|data| data.get_temp::<(usize, usize)>(id.with("find_match")))
        .filter(|range| *range == s.sel);
    let reveal_match = ui.data_mut(|data| data.remove_temp::<()>(id.with("find_reveal"))).is_some();
    let matlab = lang == Lang::Matlab;
    let mut folds = ui.data_mut(|data| data.remove_temp::<editor::folding::Folds>(fold_id))
        .unwrap_or_default();
    // Resume the regular editor before passing it an edit or undo event.
    let editing = ui.memory(|mem| mem.has_focus(id)) && ui.input(|input| {
        input.events.iter().any(|event| match event {
            egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Ime(_) => true,
            egui::Event::Key { key, pressed: true, modifiers, .. } => {
                matches!(key, Key::Backspace | Key::Delete | Key::Tab | Key::Enter)
                    || (modifiers.command && matches!(key, Key::Z | Key::Y))
                    || (modifiers.ctrl && matches!(key, Key::H | Key::K | Key::U | Key::W))
            }
            _ => false,
        })
    });
    if editing || (!folds.collapsed.is_empty() && folds.source != s.text) {
        folds.collapsed.clear();
    }

    let mut blocks = editor::folding::blocks(&s.text, lang, matlab);
    folds.collapsed.retain(|line| blocks.contains_key(line));
    let projection = (!folds.collapsed.is_empty())
        .then(|| editor::folding::Projection::new(&s.text, &blocks, &folds.collapsed));
    let scroll = egui::ScrollArea::both().id_salt(("ed", s.uid)).auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let n = s.text.split('\n').count();
            let gutter = lang != Lang::Other || matlab;
            let fold_width = if gutter { 20.0 } else { 0.0 };
            let gw = fold_width + if ln { 18.0 + fs * 0.62 * (n.to_string().len().max(2) as f32) } else { 6.0 };
            let (gr, _) = ui.allocate_exact_size(vec2(gw, GUTTER_H), Sense::hover());
            let cursor = (had_focus && s.sel.0 == s.sel.1)
                .then(|| projection.as_ref().map_or(s.sel.1, |view| view.to_view(s.sel.1)));
            let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _w: f32| {
                let mut job = editor::highlight(buf.as_str(), lang, fs);
                if let Some(cursor) = cursor {
                    editor::highlight_identifier(&mut job, lang, matlab, cursor);
                }
                if let Some((start, end)) = find_match.filter(|_| projection.is_none()) {
                    let start = editor::char_to_byte(&job.text, start);
                    let end = editor::char_to_byte(&job.text, end);
                    super::editor_find::highlight_match(&mut job, start..end);
                }
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let avail = ui.available_width().max(200.0);
            let mut visible_text = projection.as_ref().map(|view| view.text.as_str());
            let mut source_state = projection.as_ref().map(|view| {
                let original = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                let mut display = egui::text_edit::TextEditState::default();
                let cursor = original.cursor.char_range()
                    .unwrap_or_else(|| CCursorRange::one(CCursor::new(s.sel.1)));
                display.cursor.set_char_range(Some(CCursorRange::two(
                    CCursor::new(view.to_view(cursor.secondary.index.0)),
                    CCursor::new(view.to_view(cursor.primary.index.0)),
                )));
                display.store(ui.ctx(), id);
                original
            });
            let copy = ui.memory(|mem| mem.has_focus(id))
                && ui.input_mut(|input| {
                    let mut copy = false;
                    input.events.retain(|event| {
                        let is_copy = matches!(event, egui::Event::Copy);
                        copy |= is_copy;
                        !is_copy
                    });
                    copy
                });
            let buffer: &mut dyn egui::TextBuffer = match visible_text.as_mut() {
                Some(text) => text,
                None => &mut s.text,
            };
            let out = egui::TextEdit::multiline(buffer)
                .id(id)
                .code_editor()
                .frame(egui::Frame::NONE)
                .desired_width(avail)
                .desired_rows(30)
                .lock_focus(true)
                .layouter(&mut layouter)
                .show(ui);
            let selection = if s.sel.0 != s.sel.1 {
                Some(editor::folding::selection(&s.text, s.sel.0, s.sel.1).to_owned())
            } else {
                None
            };
            out.response.context_menu(|ui| {
                if ui.add_enabled(selection.is_some(), egui::Button::new("Copy"))
                    .on_disabled_hover_text("Selecione texto para copiar.").clicked()
                {
                    if let Some(selection) = &selection { platform.copy_text(ui.ctx(), selection); }
                    ui.close();
                }
                if ui.button("Comment / Uncomment").clicked() {
                    actions.push(Action::Comment);
                    ui.close();
                }
                if ui.button("Go to Line…").clicked() {
                    actions.push(Action::GoToLine);
                    ui.close();
                }
                ui.add_enabled(false, egui::Button::new("Paste"))
                    .on_disabled_hover_text("A leitura da área de transferência ainda não está disponível no editor.");
                ui.add_enabled(false, egui::Button::new("Format Code"))
                    .on_disabled_hover_text("O formatador de código ainda não está implementado.");
            });
            if reveal_match {
                let end = projection.as_ref().map_or(s.sel.1, |view| view.to_view(s.sel.1));
                let caret = out.galley.pos_from_cursor(CCursor::new(end)).translate(out.galley_pos.to_vec2());
                ui.scroll_to_rect(caret, Some(Align::Center));
            }
            if out.response.has_focus() {
                focused = true;
            }
            if out.response.changed() && projection.is_none() {
                s.dirty = true;
                blocks = editor::folding::blocks(&s.text, lang, matlab);
            }
            if let Some(mut cursor) = out.state.cursor.char_range() {
                if let Some(view) = &projection {
                    cursor.secondary.index = view.to_source(cursor.secondary.index.0).into();
                    cursor.primary.index = view.to_source(cursor.primary.index.0).into();
                }
                s.sel = (cursor.secondary.index.0, cursor.primary.index.0);
                if let Some(state) = &mut source_state {
                    state.cursor.set_char_range(Some(cursor));
                }
            }
            if let Some(state) = source_state {
                state.store(ui.ctx(), id);
            }
            if copy && s.sel.0 != s.sel.1 {
                let selection = editor::folding::selection(&s.text, s.sel.0, s.sel.1).to_owned();
                platform.copy_text(ui.ctx(), &selection);
            }

            let clip = ui.clip_rect();
            if let Some(view) = &projection {
                for marker in view.markers() {
                    let caret = out.galley.pos_from_cursor(CCursor::new(marker))
                        .translate(out.galley_pos.to_vec2());
                    let height = (fs * 0.95).min(caret.height());
                    let rect = egui::Rect::from_min_size(
                        pos2(caret.left(), caret.center().y - height / 2.0),
                        vec2(fs * 1.45, height),
                    );
                    if clip.intersects(rect) {
                        let painter = ui.painter();
                        painter.rect_filled(rect, RADIUS_2, crate::theme::bg());
                        painter.rect_stroke(rect, RADIUS_2, Stroke::new(HAIRLINE, crate::theme::muted()), egui::StrokeKind::Inside);
                        let color = if (s.sel.0.min(s.sel.1)..s.sel.0.max(s.sel.1)).contains(&view.to_source(marker)) {
                            BLUE
                        } else {
                            crate::theme::muted()
                        };
                        for offset in [-1.0, 0.0, 1.0] {
                            painter.circle_filled(rect.center() + vec2(offset * fs * 0.32, 0.0), fs * 0.085, color);
                        }
                    }
                }
            }
            if ln || gutter {
                let full = egui::Rect::from_min_max(pos2(gr.left(), clip.top()), pos2(gr.right(), clip.bottom()));
                ui.painter().rect_filled(full, 0.0, crate::theme::panel_head());
                ui.painter().line_segment([full.right_top(), full.right_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
            }
            let cur = editor::line_of(&s.text, s.sel.1);
            let mut guides = Vec::new();
            let mut buttons = Vec::new();
            for (row_index, row) in out.galley.rows.iter().enumerate() {
                let y = out.galley_pos.y + row.pos.y;
                let row_h = row.size.y;
                let line = projection.as_ref().map_or(row_index, |view| view.lines[row_index]);
                if let Some(&end) = blocks.get(&line) {
                    let x = gr.right() - fold_width / 2.0;
                    let center = pos2(x, y + row_h / 2.0);
                    let collapsed = folds.collapsed.contains(&line);
                    if !collapsed {
                        let end_row = projection.as_ref().map_or(end, |view| {
                            view.lines.partition_point(|&visible| visible <= end).saturating_sub(1)
                        });
                        if let Some(last) = out.galley.rows.get(end_row) {
                            let bottom = out.galley_pos.y + last.pos.y + last.size.y / 2.0;
                            if bottom >= clip.top() && center.y <= clip.bottom() {
                                guides.push((center, bottom));
                            }
                        }
                    }
                    if y + row_h >= clip.top() && y <= clip.bottom() {
                        buttons.push((line, center, collapsed));
                    }
                }
                if y + row_h < clip.top() || y > clip.bottom() {
                    continue;
                }
                if ln {
                    let c = if line == cur { crate::theme::text() } else { crate::theme::muted() };
                    ui.painter().text(pos2(gr.right() - fold_width - 8.0, y), Align2::RIGHT_TOP,
                        (line + 1).to_string(), FontId::monospace(fs * 0.9), c);
                }
            }
            for (start, bottom) in guides {
                let stroke = Stroke::new(HAIRLINE, crate::theme::border());
                ui.painter().line_segment([start, pos2(start.x, bottom)], stroke);
                ui.painter().line_segment([pos2(start.x, bottom), pos2(start.x + 4.0, bottom)], stroke);
            }
            for (line, center, collapsed) in buttons {
                let hit = egui::Rect::from_center_size(center, FOLD_HIT_SIZE);
                let response = ui.interact(hit.intersect(clip), id.with(("fold", line)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if collapsed { "Expand block" } else { "Collapse block" });
                let square = egui::Rect::from_center_size(center, vec2(FOLD_SQUARE, FOLD_SQUARE));
                ui.painter().rect_filled(square, 0.0, if response.hovered() { crate::theme::hover() } else { crate::theme::bg() });
                let stroke = Stroke::new(HAIRLINE, crate::theme::muted());
                ui.painter().rect_stroke(square, 0.0, stroke, egui::StrokeKind::Inside);
                ui.painter().line_segment([center - vec2(FOLD_ARM, 0.0), center + vec2(FOLD_ARM, 0.0)], stroke);
                if collapsed {
                    ui.painter().line_segment([center - vec2(0.0, FOLD_ARM), center + vec2(0.0, FOLD_ARM)], stroke);
                }
                if response.clicked() {
                    if !folds.collapsed.remove(&line) {
                        folds.collapsed.insert(line);
                    }
                    ui.memory_mut(|mem| mem.request_focus(id));
                    ui.ctx().request_repaint();
                }
            }
            // Draw section separators at the corresponding visible rows.
            let mut lines = s.text.split('\n').enumerate().peekable();
            for (row_index, row) in out.galley.rows.iter().enumerate().skip(1) {
                let line = projection.as_ref().map_or(row_index, |view| view.lines[row_index]);
                while lines.peek().is_some_and(|&(index, _)| index < line) {
                    lines.next();
                }
                if lines.next_if(|(index, text)| *index == line && lang.is_section_break(text)).is_some() {
                    let y = out.galley_pos.y + row.pos.y - 1.0;
                    if clip.y_range().contains(y) {
                        ui.painter().line_segment([pos2(gr.right(), y), pos2(clip.right(), y)],
                            Stroke::new(HAIRLINE, Color32::from_rgb(0xc4, 0xd3, 0xe6)));
                    }
                }
            }
        });
    });
    if !folds.collapsed.is_empty() {
        if folds.source != s.text {
            folds.source.clone_from(&s.text);
        }
        ui.data_mut(|data| data.insert_temp(fold_id, folds));
    }
    if (focused && previous_selection != s.sel) || had_focus != focused {
        ui.ctx().request_repaint();
    }
    let zoom_id = id.with("zoom_indicator");
    if let Some(deadline) = ui.data(|data| data.get_temp::<Instant>(zoom_id)) {
        if let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            ui.ctx().request_repaint_after(remaining);
            let painter = ui.painter().with_clip_rect(scroll.inner_rect.intersect(ui.clip_rect()));
            let label = format!("{:.0}%", fs * 100.0 / editor::BASE_FONT_SIZE);
            let galley = painter.layout_no_wrap(label, FontId::monospace(ZOOM_BADGE_PT), crate::theme::on_accent());
            let corner = scroll.inner_rect.right_bottom() - vec2(ZOOM_BADGE_INSET, ZOOM_BADGE_INSET);
            let badge = egui::Rect::from_min_max(corner - galley.size() - ZOOM_BADGE_PAD, corner);
            painter.rect_filled(badge, RADIUS_2, crate::theme::muted());
            painter.galley(badge.center() - galley.size() / 2.0, galley, crate::theme::on_accent());
        } else {
            ui.data_mut(|data| data.remove::<Instant>(zoom_id));
        }
    }
    focused
}

#[cfg(test)]
mod error_location_tests {
    use super::error_source_locations;

    #[test]
    fn octave_errors_open_paths_with_spaces_and_accents() {
        let dir = std::env::temp_dir().join(format!("matcraft-octave-err-{}", std::process::id()));
        let folder = dir.join("ação com espaço");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("falha.m");
        std::fs::write(&file, "disp(1)\n").unwrap();
        let syntax = format!("error: syntax error near line 3, column 0 in file {}", file.display());
        let runtime = format!("error: 'nao_existe' undefined near line 1, column 6\nerror: called from\n    {} at line 1 column 1", file.display());
        assert_eq!(error_source_locations(&syntax, &dir), vec![(file.clone(), 2)]);
        assert_eq!(error_source_locations(&runtime, &dir), vec![(file.clone(), 0)]);
        let relative = "ação com espaço/falha.m at line 4 column 2";
        assert_eq!(error_source_locations(relative, &dir), vec![(file, 3)]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod folding_ui_tests {
    use super::*;

    #[test]
    fn editor_consumes_zoom_shortcuts_without_scaling_the_ui() {
        let ctx = egui::Context::default();
        setup_style(&ctx);
        for (key, shift, expected) in [
            (Key::Plus, true, 1.0),
            (Key::Equals, false, 1.0),
            (Key::Minus, false, -1.0),
            (Key::Num0, false, 0.0),
        ] {
            let modifiers = egui::Modifiers { ctrl: true, command: true, shift, ..Default::default() };
            let _ = crate::test_run_frame(&ctx, egui::RawInput {
                // `RawInput::modifiers` saiu no 0.37: os modificadores vêm nos eventos.
                events: vec![egui::Event::Key {
                    key, physical_key: None, pressed: true, repeat: false, modifiers,
                }],
                ..Default::default()
            }, |ui|{
                assert_eq!(ui.ctx().input_mut(editor_zoom_shortcut), Some(expected));
            });
            assert_eq!(ctx.zoom_factor(), 1.0);
        }
    }

    #[test]
    fn gutter_clicks_fold_and_expand_without_editing_the_script() {
        let ctx = egui::Context::default();
        let source = "for i in range(3):\n    print(i)\nprint('fim')\n";
        let mut script = Script {
            uid: 1,
            path: None,
            name: "loop.py".into(),
            text: source.into(),
            lang: Lang::Python,
            dirty: false,
            sel: (0, 0),
        };
        let id = egui::Id::new(("script", script.uid));
        let frame = |script: &mut Script, events| {
            let _ = crate::test_run_frame(&ctx, egui::RawInput { events, ..Default::default() }, |ui|{
                egui::CentralPanel::default().show(ui, |ui| {
                    script_editor(ui, script, 13.0, true, &crate::platform::Platform::new(), &mut Vec::new());
                });
            });
        };
        frame(&mut script, vec![]);
        let click = |script: &mut Script| {
            let pos = ctx.read_response(id.with(("fold", 0))).unwrap().rect.center();
            for pressed in [true, false] {
                frame(script, vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
            frame(script, vec![]);
        };
        let folded = || ctx.data(|data| data.get_temp::<editor::folding::Folds>(id.with("folds")).is_some());
        click(&mut script);
        assert!(folded());
        click(&mut script);
        assert!(!folded());
        assert_eq!(script.text, source);
        assert!(!script.dirty);

        click(&mut script);
        frame(&mut script, vec![egui::Event::Text("# ".into())]);
        assert!(!folded());
        assert_eq!(script.text, format!("# {source}"));
        assert!(script.dirty);
    }
}

#[cfg(all(test, unix))]
mod recursion_tests {
    use super::*;

    /// O crash de 2026-12-10: `doc = Panel(Documents)` fazia
    /// `documents` → `document_body` → `panel_body(Documents)` → `documents`… até estourar a
    /// pilha (signal 6). Aqui o doc aponta para a própria área e um quadro tem de correr.
    #[test]
    fn a_document_area_pointing_at_itself_does_not_recurse() {
        let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
        let session = crate::platform::desktop_session(cc.egui_ctx.clone());
        let mut app = MATCraft::new(&cc, Some(std::env::temp_dir().join("teste-recursao.png")), session, crate::platform::Platform::new());
        let ctx = egui::Context::default();
        app.new_shell(&ctx);
        app.doc = Doc::Panel(Panel::Documents);
        app.scripts.clear();
        let _ = crate::test_run_frame(&ctx, egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| app.documents(ui));
        });
        // Sem scripts, o doc volta a ser um script ou fica como está; o que importa é não recursar.
        assert!(matches!(app.doc, Doc::Panel(Panel::Documents) | Doc::Script(_)));
    }
}
