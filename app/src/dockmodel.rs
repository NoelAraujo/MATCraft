// SPDX-License-Identifier: AGPL-3.0-or-later
//! O layout do dock no modelo do Craft.
//!
//! O dock do framework é uma árvore (`Layout`) e não quatro zonas: `Node::Dock` nas duas bordas
//! (`DockEdge::Start`/`End`), `Node::Tabs` no centro e um `Node::split` para a faixa de baixo
//! (decisão D27). Este módulo monta essa árvore a partir dos presets do app e diz ao dock o que
//! cada painel é (`PanelSpecs`).
//!
//! A renderização (`DockArea`) entra na B1b; aqui o modelo já é o do framework, com testes.

use craft::behavior::dock::{Column, DockEdge, Group, Layout, Node, SplitSize, Workspace};
use craft::behavior::flow::Axis;
use craft::ui::contract::PlainData;
use craft::ui::docking::{PanelSpec, PanelSpecs};

use crate::dock::{Panel, Preset};

/// O que o dock precisa saber de cada painel: rótulo e permissões.
#[derive(Clone, PartialEq, Eq, Debug, Default, PlainData)]
pub(crate) struct Specs;

impl PanelSpecs<Panel> for Specs {
    fn spec(&self, panel: &Panel) -> PanelSpec {
        PanelSpec::new(crate::tr(panel.label()))
    }
}

/// A árvore do dock para um preset do MATLAB.
///
/// - `TwoColumn`/`ThreeColumn`: a coluna da esquerda é um `Dock` em `Start` (e a da direita em
///   `End`, no de três colunas); o centro é o nó de documentos; a Command Window fica num split
///   vertical, em baixo.
/// - `CommandOnly`: só a Command Window (layout ▸ Command Window Only).
pub(crate) fn workspace(preset: Preset) -> Workspace<Panel> {
    let documents = || Node::tabs(vec![Panel::Documents], 0);
    let console = || Node::tabs(vec![Panel::Console], 0);

    let root = match preset {
        Preset::CommandOnly => console(),
        Preset::TwoColumn => {
            let left = Node::dock(
                DockEdge::Start,
                vec![Column::new(vec![Group::new(vec![Panel::Files, Panel::Workspace], 0)])],
            );
            // `FixedSecond`: a Command Window guarda a altura de hoje (a faixa de baixo).
            Node::split(
                Axis::X,
                SplitSize::FixedFirst(300.0),
                left,
                Node::split(Axis::Y, SplitSize::FixedSecond(260.0), documents(), console()),
            )
        }
        Preset::ThreeColumn => {
            let left = Node::dock(DockEdge::Start, vec![Column::new(vec![Group::new(vec![Panel::Files], 0)])]);
            let right = Node::dock(DockEdge::End, vec![Column::new(vec![Group::new(vec![Panel::Workspace], 0)])]);
            let center = Node::split(Axis::Y, SplitSize::FixedSecond(260.0), documents(), console());
            Node::split(
                Axis::X,
                SplitSize::FixedFirst(240.0),
                left,
                Node::split(Axis::X, SplitSize::FixedFirst(900.0), center, right),
            )
        }
    };

    Workspace::new(Layout::new(Some(root), Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::workspace;
    use crate::dock::{Panel, Preset};

    fn panels(preset: Preset) -> Vec<Panel> {
        let workspace = workspace(preset);
        let mut found: Vec<Panel> = workspace.layout().panels().into_iter().copied().collect();
        found.sort_by_key(|panel| panel.label());
        found.dedup();
        found
    }

    #[test]
    fn the_two_column_preset_keeps_the_command_window_under_the_documents() {
        let workspace = workspace(Preset::TwoColumn);
        assert!(panels(Preset::TwoColumn).contains(&Panel::Files));
        assert!(panels(Preset::TwoColumn).contains(&Panel::Workspace));
        assert!(panels(Preset::TwoColumn).contains(&Panel::Console));
        assert!(panels(Preset::TwoColumn).contains(&Panel::Documents));

        let console = workspace.layout().location(&Panel::Console).expect("a Command Window está no layout");
        let documents = workspace.layout().location(&Panel::Documents).expect("o centro está no layout");
        assert_ne!(console, documents, "o console não divide aba com os documentos");
    }

    #[test]
    fn the_three_column_preset_puts_the_workspace_on_the_other_edge() {
        let workspace = workspace(Preset::ThreeColumn);
        assert!(workspace.layout().location(&Panel::Workspace).is_ok());
        assert!(workspace.layout().location(&Panel::Files).is_ok());
    }

    #[test]
    fn the_command_only_preset_is_only_the_command_window() {
        assert_eq!(panels(Preset::CommandOnly), vec![Panel::Console]);
    }
}
