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

