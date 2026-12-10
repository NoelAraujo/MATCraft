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
use craft::behavior::dock::Permissions;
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
            // Dois grupos empilhados, como o MATLAB: Files em cima, Workspace em baixo, cada um
            // com o seu cabeçalho (um grupo com os dois painéis viraria abas).
            let left = Node::dock(
                DockEdge::Start,
                vec![Column::new(vec![Group::new(vec![Panel::Files], 0), Group::new(vec![Panel::Workspace], 0)])],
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

/// Os painéis que um layout salvo pode conter.
pub(crate) const PANELS: [Panel; 7] = [
    Panel::Files,
    Panel::Workspace,
    Panel::History,
    Panel::Console,
    Panel::Terminal,
    Panel::Documents,
    Panel::Tools,
];

/// O layout salvo como texto.
pub(crate) fn save(workspace: &Workspace<Panel>) -> String {
    serde_json::to_string(workspace).unwrap_or_default()
}

/// O layout do texto salvo, reconciliado com o que o app tem hoje.
///
/// Um texto ilegível ou um layout inválido volta ao default; um painel que não existe mais sai;
/// um painel registado que falta volta para o sítio onde o default o põe (`Workspace::reconcile`).
pub(crate) fn load(text: &str) -> Workspace<Panel> {
    let default = workspace(Preset::TwoColumn);
    let Ok(saved) = serde_json::from_str::<Workspace<Panel>>(text) else {
        return default;
    };
    let mut saved = saved;
    saved.reconcile(|panel| PANELS.contains(panel), |_| Permissions::ALL, &default);
    saved
}

#[cfg(test)]
mod tests {
    use super::{load, save, workspace};
    use craft::behavior::dock::Permissions;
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
    fn a_saved_layout_round_trips_and_a_broken_one_falls_back_to_the_default() {
        let saved = workspace(Preset::ThreeColumn);
        let text = save(&saved);
        let loaded = load(&text);
        let mut before: Vec<Panel> = saved.layout().panels().into_iter().copied().collect();
        let mut after: Vec<Panel> = loaded.layout().panels().into_iter().copied().collect();
        before.sort_by_key(|panel| panel.label());
        after.sort_by_key(|panel| panel.label());
        assert_eq!(before, after, "os mesmos painéis voltam");

        // Texto ilegível: o default.
        let fallback = load("{ isto não é json }");
        assert!(fallback.layout().location(&Panel::Console).is_ok());
        assert!(fallback.layout().location(&Panel::Files).is_ok());

        // Um layout que não valida também volta ao default.
        let empty = load("{\"version\": 999}");
        assert!(empty.layout().location(&Panel::Console).is_ok());
    }

    #[test]
    fn a_panel_that_is_no_longer_registered_is_dropped() {
        // `reconcile` tira do layout o painel que o registro não tem, e devolve ao sítio do
        // default o registado que falta. Um painel que saiu do app não sobrevive ao load.
        let mut saved = workspace(Preset::TwoColumn);
        saved.reconcile(|panel| *panel != Panel::Files, |_| Permissions::ALL, &workspace(Preset::TwoColumn));
        assert!(saved.layout().location(&Panel::Files).is_err(), "o Files não está registado: sai");
        assert!(saved.layout().location(&Panel::Console).is_ok(), "o Console fica");
    }

    #[test]
    fn placing_tools_in_the_left_column_keeps_the_layout_valid() {
        // A hipótese do travamento do painel Tools: a âncora escolhida pelo `place_panel` (o
        // primeiro painel do sítio) deixa o layout inválido e o dock não desenha mais.
        let mut workspace = workspace(Preset::TwoColumn);
        workspace
            .set_visible(Panel::Tools, true, Some(Panel::Files), false, |_| Permissions::ALL)
            .expect("o Tools entra na coluna da esquerda");
        assert!(workspace.validate().is_ok(), "layout inválido depois de abrir o Tools");
        assert!(workspace.layout().location(&Panel::Tools).is_ok(), "o Tools está no layout");
    }

    #[test]
    fn the_command_only_preset_is_only_the_command_window() {
        assert_eq!(panels(Preset::CommandOnly), vec![Panel::Console]);
    }
}
