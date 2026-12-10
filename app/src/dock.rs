// SPDX-License-Identifier: AGPL-3.0-or-later
//! Encaixe dos painéis ("docking") ao estilo do MATLAB.
//!
//! Cada painel tem um sítio: a coluna da esquerda, a coluna da direita, a faixa de baixo ou a
//! área central (onde fica como aba, ao lado do Editor e das Figures). Um painel que não está em
//! nenhum sítio está oculto. O sítio arrasta-se com o rato pelo cabeçalho do painel, escolhe-se no
//! menu do botão direito desse cabeçalho, ou pelo menu View. Os sítios guardam-se entre sessões.

use crate::icons::Icon;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Os painéis que se podem encaixar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Panel {
    Files,
    Workspace,
    History,
    Console,
    Figures,
    Terminal,
    /// A área de documentos (scripts, figuras soltas): o nó central do dock, que não se move.
    Documents,
    /// As ferramentas (Find in Files, Add-ons), que antes eram uma lateral própria (D30).
    Tools,
}

impl Panel {
    /// Os painéis que se podem mover. `Documents` fica de fora: é o nó central do dock e não
    /// tem menu de "mover para".
    pub const ALL: [Panel; 6] = [Panel::Files, Panel::Workspace, Panel::History, Panel::Console, Panel::Terminal, Panel::Tools];

    pub fn label(self) -> &'static str {
        match self {
            Panel::Files => "Files",
            Panel::Workspace => "Workspace",
            Panel::History => "Command History",
            Panel::Console => "Command Window",
            Panel::Figures => "Figures",
            Panel::Terminal => "Terminal",
            Panel::Documents => "Documents",
            Panel::Tools => "Tools",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Panel::Files => Icon::Folder,
            Panel::Workspace => Icon::Table,
            Panel::History => Icon::Clock,
            Panel::Console | Panel::Terminal => Icon::Terminal,
            Panel::Figures => Icon::LineChart,
            Panel::Documents => Icon::Script,
            Panel::Tools => Icon::Search,
        }
    }

    /// Sítio onde o painel nasce quando voltamos a mostrá-lo.
    pub fn home(self) -> Zone {
        match self {
            Panel::Files | Panel::Workspace | Panel::History => Zone::Left,
            Panel::Console | Panel::Terminal => Zone::Bottom,
            Panel::Figures => Zone::Center,
            Panel::Documents => Zone::Center,
            Panel::Tools => Zone::Left,
        }
    }
}

/// Onde os painéis podem ficar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
pub enum Zone {
    Left,
    Right,
    Bottom,
    Center,
}

impl Zone {
    pub const ALL: [Zone; 4] = [Zone::Left, Zone::Right, Zone::Bottom, Zone::Center];

    pub fn label(self) -> &'static str {
        match self {
            Zone::Left => "coluna da esquerda",
            Zone::Right => "coluna da direita",
            Zone::Bottom => "faixa de baixo",
            Zone::Center => "área central",
        }
    }

    /// Nome curto para os menus.
    pub fn short(self) -> &'static str {
        match self {
            Zone::Left => "Esquerda",
            Zone::Right => "Direita",
            Zone::Bottom => "Em baixo",
            Zone::Center => "Centro",
        }
    }
}

/// Os layouts prontos do MATLAB (View ▸ Layout).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Preset {
    #[default]
    TwoColumn,
    ThreeColumn,
    CommandOnly,
}

impl Preset {
    pub fn label(self) -> &'static str {
        match self {
            Preset::TwoColumn => "Two Column (Default)",
            Preset::ThreeColumn => "Three Column",
            Preset::CommandOnly => "Command Window Only",
        }
    }

    pub fn slots(self) -> &'static [(Zone, Panel)] {
        match self {
            Preset::TwoColumn => &[
                (Zone::Left, Panel::Files),
                (Zone::Left, Panel::Workspace),
                (Zone::Bottom, Panel::Console),
            ],
            Preset::ThreeColumn => &[
                (Zone::Left, Panel::Files),
                (Zone::Right, Panel::Workspace),
                (Zone::Bottom, Panel::Console),
            ],
            Preset::CommandOnly => &[(Zone::Center, Panel::Console)],
        }
    }
}

/// O estado do encaixe: a lista de painéis na ordem em que aparecem em cada sítio.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Dock {
    pub slots: Vec<(Zone, Panel)>,
}

impl Default for Dock {
    fn default() -> Self {
        Dock { slots: Preset::TwoColumn.slots().to_vec() }
    }
}

impl Dock {
    pub fn normalise(&mut self) {
        let mut seen = HashSet::new();
        self.slots.retain(|(_, p)| {
            seen.insert(*p)
        });
    }

    pub fn zone_of(&self, panel: Panel) -> Option<Zone> {
        self.slots.iter().find(|(_, p)| *p == panel).map(|(z, _)| *z)
    }

    pub fn is_shown(&self, panel: Panel) -> bool {
        self.zone_of(panel).is_some()
    }

    /// Os painéis de um sítio, pela ordem em que estão empilhados.
    pub fn in_zone(&self, zone: Zone) -> Vec<Panel> {
        self.slots.iter().filter(|(z, _)| *z == zone).map(|(_, p)| *p).collect()
    }

    pub fn zone_empty(&self, zone: Zone) -> bool {
        !self.slots.iter().any(|(z, _)| *z == zone)
    }

    /// Põe o painel num sítio, no fim da pilha desse sítio.
    pub fn place(&mut self, panel: Panel, zone: Zone) {
        self.slots.retain(|(_, p)| *p != panel);
        self.slots.push((zone, panel));
    }

    pub fn hide(&mut self, panel: Panel) {
        self.slots.retain(|(_, p)| *p != panel);
    }

    /// Mostra/oculta. Quando volta, aparece no sítio onde estava antes (ou no sítio de origem).
    pub fn toggle(&mut self, panel: Panel, last: Option<Zone>) {
        if self.is_shown(panel) {
            self.hide(panel);
        } else {
            self.place(panel, last.unwrap_or_else(|| panel.home()));
        }
    }

    pub fn apply(&mut self, preset: Preset) {
        self.slots = preset.slots().to_vec();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mover_um_painel_tira_o_do_sitio_antigo() {
        let mut d = Dock::default();
        assert_eq!(d.zone_of(Panel::Workspace), Some(Zone::Left));
        d.place(Panel::Workspace, Zone::Right);
        assert_eq!(d.zone_of(Panel::Workspace), Some(Zone::Right));
        assert_eq!(d.in_zone(Zone::Left), vec![Panel::Files]);
        assert_eq!(d.slots.iter().filter(|(_, p)| *p == Panel::Workspace).count(), 1);
    }

    #[test]
    fn ocultar_e_mostrar_de_novo_devolve_o_painel_ao_seu_sitio() {
        let mut d = Dock::default();
        d.hide(Panel::Console);
        assert!(!d.is_shown(Panel::Console));
        d.toggle(Panel::Console, None);
        assert_eq!(d.zone_of(Panel::Console), Some(Zone::Bottom));
    }

    #[test]
    fn os_layouts_prontos_montam_as_colunas_do_matlab() {
        let mut d = Dock::default();
        d.apply(Preset::ThreeColumn);
        assert_eq!(d.zone_of(Panel::Files), Some(Zone::Left));
        assert_eq!(d.zone_of(Panel::Workspace), Some(Zone::Right));
        d.apply(Preset::CommandOnly);
        assert_eq!(d.in_zone(Zone::Center), vec![Panel::Console]);
        assert!(d.zone_empty(Zone::Left) && d.zone_empty(Zone::Bottom));
    }

    #[test]
    fn a_ordem_dentro_do_sitio_e_a_da_pilha() {
        let mut d = Dock { slots: vec![(Zone::Left, Panel::Workspace), (Zone::Left, Panel::Files)] };
        assert_eq!(d.in_zone(Zone::Left), vec![Panel::Workspace, Panel::Files]);
        d.place(Panel::History, Zone::Left);
        assert_eq!(d.in_zone(Zone::Left), vec![Panel::Workspace, Panel::Files, Panel::History]);
    }

    #[test]
    fn normalise_remove_repetidos_preservando_a_primeira_posicao() {
        let mut d = Dock {
            slots: vec![
                (Zone::Right, Panel::Workspace),
                (Zone::Left, Panel::Files),
                (Zone::Bottom, Panel::Workspace),
                (Zone::Center, Panel::Console),
            ],
        };
        d.normalise();
        assert_eq!(
            d.slots,
            vec![
                (Zone::Right, Panel::Workspace),
                (Zone::Left, Panel::Files),
                (Zone::Center, Panel::Console),
            ]
        );
    }
}
