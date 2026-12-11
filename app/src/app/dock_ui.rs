// SPDX-License-Identifier: AGPL-3.0-or-later
//! O dock desenhado pelo framework (B1b-2).
//!
//! A verdade do layout é o `Workspace<Panel>` (um `Arc` entre passes, como o guia manda); o
//! `Dock` antigo sobrevive só como **leitura derivada** (`sync_zone_cache`), para os menus que
//! perguntam "este painel está à mostra?" e "onde?". Escritas vão sempre para o `Workspace`.

use std::sync::Arc;

use craft::behavior::dock::{ColumnLocation, DockEdge, GroupLocation, Layout, Permissions, Workspace};
use craft::ui::contract::{Bind, BodyCx};
use craft::ui::docking::{DockConfig, DockEvent, DockPanels};
use craft::ui::patterns::dock::DockArea;

use crate::app::{MATCraft, Preset, Zone};
use crate::dock::Panel;

/// Tamanho com que um painel solto nasce na janela flutuante do dock (desenho do componente).
const FLOATING_PANEL_SIZE: egui::Vec2 = egui::Vec2::new(430.0, 570.0);

/// Os painéis que o `DockPanels` desenha: o app inteiro, emprestado.
struct Bodies<'a> {
    app: &'a mut MATCraft,
}

impl DockPanels<Panel> for Bodies<'_> {
    fn body(&mut self, panel: &Panel, ui: &mut egui::Ui, _: &mut BodyCx<'_>) {
        self.app.panel_body(ui, *panel);
    }
}

impl MATCraft {
    /// Ativa a aba de um painel que já pertence ao dock, sem alterar o seu sítio.
    pub(super) fn select_panel(&mut self, panel: Panel, ctx: &egui::Context) {
        if !self.workspace.layout().contains(&panel) {
            return;
        }
        let action = craft::behavior::dock::Action::activate(panel);
        let workspace = Arc::make_mut(&mut self.workspace);
        let _ = workspace.apply(action, false, |_| Permissions::ALL);
        self.active_pane = if panel == Panel::Documents {
            crate::app::ActivePane::Editor
        } else {
            crate::app::ActivePane::Docked(panel)
        };
        ctx.request_repaint();
    }

    /// Desenha o dock: a `DockArea` do framework sobre o `Workspace`, e o cache de sítios que os
    /// menus leem.
    pub(super) fn dock_area(&mut self, ui: &mut egui::Ui) {
        for panel in self.runtime.take_pending_focus() {
            self.select_panel(panel, ui.ctx());
        }
        let mut workspace = Arc::clone(&self.workspace);
        let specs = self.specs.clone();
        let maximize_id = ui.scope_id().with("matcraft dock maximized");
        let saved_maximized = ui.data(|data| data.get_temp::<Panel>(maximize_id));
        let maximized = saved_maximized.filter(|panel| {
            workspace.layout().location(panel).is_ok_and(|location| location.floating.is_none())
        });
        // O painel em que o utilizador está a trabalhar: o dock desenha a regra `line.focus` no topo
        // do grupo dele (`current_outline`), que é a marca azul de painel ativo do MATLAB.
        let current = match self.active_pane {
            crate::app::ActivePane::Editor => Some(Panel::Documents),
            crate::app::ActivePane::Docked(panel) => Some(panel),
        };
        let output = {
            let mut bodies = Bodies { app: self };
            let config = DockConfig::default().current_outline(true).close_others_item(true).maximize_item(true);
            let mut area = DockArea::new("MatCraft dock", Bind::bound(&mut workspace), &specs, &mut bodies, config);
            if let Some(panel) = maximized {
                area = area.maximized(panel);
            }
            if let Some(panel) = current {
                area = area.current_panel(panel);
            }
            area.show(ui)
        };
        self.workspace = workspace;
        self.dock_focused = output.focused;
        // O framework emite o pedido, e o host mantém qual grupo aparece maximizado.
        // Ao trocar de aba dentro dele, a nova aba passa a oferecer Restaurar.
        let mut next_maximized = maximized.map(|panel| output.picked.unwrap_or(panel));
        for event in output.events {
            if let DockEvent::ToggleMaximize { panel, .. } = event {
                next_maximized = if next_maximized.is_some() { None } else { Some(panel) };
            }
        }
        if next_maximized != saved_maximized {
            ui.data_mut(|data| {
                if let Some(panel) = next_maximized {
                    data.insert_temp(maximize_id, panel);
                } else {
                    data.remove::<Panel>(maximize_id);
                }
            });
            ui.ctx().request_repaint();
        }
        // O grupo pode ser escolhido pela aba, ou receber um clique no próprio corpo. `focused`
        // não cobre o segundo caso (os widgets do host mantêm o foco deles), então seguimos
        // `picked`/`pressed`, que representam a interação do usuário nesta passagem.
        if let Some(panel) = output.picked.or(output.pressed) {
            let active_pane = if panel == Panel::Documents {
                crate::app::ActivePane::Editor
            } else {
                crate::app::ActivePane::Docked(panel)
            };
            if self.active_pane != active_pane {
                self.active_pane = active_pane;
                ui.ctx().request_repaint();
            }
        }
    }

    /// O sítio de um painel, derivado do `Workspace` (não é o estado: é leitura).
    pub(super) fn zone_of(&self, panel: Panel) -> Option<Zone> {
        if !self.workspace.layout().contains(&panel) {
            return None;
        }
        let location = self.workspace.layout().location(&panel).ok()?;
        if let Some(GroupLocation { column: Some(ColumnLocation { side: Some(edge), .. }), .. }) = location.group {
            return Some(match edge {
                DockEdge::Start => Zone::Left,
                DockEdge::End => Zone::Right,
                _ => Zone::Center,
            });
        }
        // Sem coluna (nó de abas no split): o painel mora onde nasce.
        Some(panel.home())
    }

    /// Se o painel está à mostra (o cache acompanha o `Workspace`).
    pub(super) fn panel_shown(&self, panel: Panel) -> bool {
        self.workspace.layout().contains(&panel)
    }

    /// Solta o painel numa janela flutuante do dock (D32).
    pub(super) fn float_panel(&mut self, panel: Panel) {
        let rect = egui::Rect::from_min_size(egui::pos2(120.0, 120.0), FLOATING_PANEL_SIZE);
        let action = craft::behavior::dock::Action::float(panel, rect);
        let workspace = std::sync::Arc::make_mut(&mut self.workspace);
        let _ = workspace.apply(action, false, |_| craft::behavior::dock::Permissions::ALL);
        self.state_dirty = true;
    }

    /// Se o painel está numa janela flutuante.
    pub(super) fn dock_floating(&self, panel: Panel) -> bool {
        self.workspace.layout().location(&panel).is_ok_and(|location| location.floating.is_some())
    }

    /// Os painéis de um sítio, pela ordem de `PANELS`.
    pub(super) fn panels_in_zone(&self, zone: Zone) -> Vec<Panel> {
        crate::dockmodel::PANELS.into_iter().filter(|panel| self.zone_of(*panel) == Some(zone)).collect()
    }

    /// Põe o painel num sítio: sai do painel destacado, se estava, e entra no `Workspace`.
    pub(super) fn place_panel(&mut self, panel: Panel, zone: Zone) {
        // Sem âncora: com âncora (o primeiro painel do sítio), abrir um painel numa coluna
        // lateral travava o laço de quadros (B6). Sem âncora o dock abre na borda e desenha.
        let anchor = None;
        let workspace = Arc::make_mut(&mut self.workspace);
        let _ = workspace.set_visible(panel, true, anchor, false, |_| Permissions::ALL);
        self.state_dirty = true;
    }

    /// Tira o painel do `Workspace`.
    pub(super) fn hide_panel(&mut self, panel: Panel) {
        let workspace = Arc::make_mut(&mut self.workspace);
        let _ = workspace.set_visible(panel, false, None, false, |_| Permissions::ALL);
        self.state_dirty = true;
    }

    /// Mostra/oculta, voltando ao sítio onde estava (ou ao de origem).
    pub(super) fn toggle_panel(&mut self, panel: Panel, last: Option<Zone>) {
        if self.panel_shown(panel) {
            self.hide_panel(panel);
        } else {
            self.place_panel(panel, last.unwrap_or_else(|| panel.home()));
        }
    }

    /// Aplica um layout pronto.
    pub(super) fn apply_layout(&mut self, preset: Preset) {
        self.preset = preset;
        self.workspace = Arc::new(crate::dockmodel::workspace(preset));
        self.specs = craft::tracked::Tracked::new(crate::dockmodel::Specs);
        self.state_dirty = true;
    }

    /// O layout pronto que o `Workspace` está a mostrar, para os menus.
    pub(super) fn saved_workspace(&self) -> String {
        crate::dockmodel::save(&self.workspace)
    }
}

/// `Layout` vazio, só para o `Workspace::new` no arranque sem estado salvo.
pub(super) fn empty_workspace() -> Workspace<Panel> {
    Workspace::new(Layout::new(None, Vec::new()))
}
