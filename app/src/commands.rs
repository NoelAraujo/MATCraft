// SPDX-License-Identifier: AGPL-3.0-or-later
//! Comandos globais do app: o id, o rótulo e o atalho padrão de cada um.
//!
//! O `#[derive(CommandSet)]` registra o conjunto; o runtime do Craft carrega o registro no
//! `install`, resolve os chords e devolve o que disparou em `FrameOutput::fired`. O app só
//! traduz o comando para uma `Action` (`Cmd::action`).
//!
//! Ficam **fora** daqui, por enquanto, os chords contextuais (busca do editor, favoritos,
//! marcadores) e os alternativos do navegador: eles dependem do foco e de a área ter migrado
//! para os componentes do framework. A tabela antiga continua em `ui.rs::shortcuts` só para eles
//! (decisão D26).

use craft::ui::contract::CommandSet;

use crate::app::Action;
use crate::dock::Panel;

/// Um comando global do app. O id é `matcraft.<variante em snake_case>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, CommandSet)]
#[command(prefix = "matcraft")]
#[non_exhaustive]
pub(crate) enum Cmd {
    /// Mostra ou esconde o painel Terminal.
    #[command(label = "Toggle Terminal", default = "Cmd+Backquote")]
    ToggleTerminal,
    /// Põe o teclado na Command Window.
    #[command(label = "Focus Command Window", default = "Cmd+1")]
    FocusConsole,
    /// Põe o teclado no Command History.
    #[command(label = "Focus Command History", default = "Cmd+2")]
    FocusHistory,
    /// Põe o teclado no painel Files.
    #[command(label = "Focus Current Folder", default = "Cmd+3")]
    FocusFiles,
    /// Põe o teclado no Workspace.
    #[command(label = "Focus Workspace", default = "Cmd+4")]
    FocusWorkspace,
    /// Cola a seleção do editor no shell do Terminal.
    #[command(label = "Send Selection to Terminal", default = "Shift+F9")]
    SendToTerminal,
    /// Executa o script inteiro.
    #[command(label = "Run Script", default = "F5")]
    RunScript,
    /// Executa a seleção ou a linha do cursor.
    #[command(label = "Run Selection", default = "F9")]
    RunSelection,
    /// Executa a seção `%%` do cursor.
    #[command(label = "Run Section", default = "Cmd+Enter")]
    RunSection,
    /// Executa a seção e avança o cursor.
    #[command(label = "Run and Advance", default = "Cmd+Shift+Enter")]
    RunAndAdvance,
    /// Grava o documento atual.
    #[command(label = "Save", default = "Cmd+S")]
    Save,
    /// Cria um script novo.
    #[command(label = "New Script", default = "Cmd+N")]
    NewScript,
    /// Abre o seletor de arquivos.
    #[command(label = "Open…", default = "Cmd+O")]
    Open,
    /// Reabre o último documento fechado.
    #[command(label = "Reopen Closed Editor", default = "Cmd+Shift+T")]
    ReopenClosed,
    /// Comenta ou descomenta as linhas selecionadas.
    #[command(label = "Comment", default = "Cmd+R")]
    Comment,
}

impl Cmd {
    /// A ação que este comando executa.
    pub(crate) fn action(self) -> Action {
        match self {
            Self::ToggleTerminal => Action::ToggleTerminal,
            Self::FocusConsole => Action::FocusPanel(Panel::Console),
            Self::FocusHistory => Action::FocusPanel(Panel::History),
            Self::FocusFiles => Action::FocusPanel(Panel::Files),
            Self::FocusWorkspace => Action::FocusPanel(Panel::Workspace),
            Self::SendToTerminal => Action::SendToTerminal,
            Self::RunScript => Action::RunScript,
            Self::RunSelection => Action::RunSelection,
            Self::RunSection => Action::RunSection,
            Self::RunAndAdvance => Action::RunAndAdvance,
            Self::Save => Action::Save,
            Self::NewScript => Action::NewScript,
            Self::Open => Action::OpenDialog,
            Self::ReopenClosed => Action::ReopenClosed,
            Self::Comment => Action::Comment,
        }
    }

    /// A ação de um comando disparado, se ele é nosso.
    pub(crate) fn action_of(fired: &craft::keymap::CommandRef) -> Option<Action> {
        Self::from_ref(fired).map(Self::action)
    }
}

#[cfg(test)]
mod tests {
    use super::Cmd;
    use crate::app::Action;
    use craft::keymap::CommandRef;
    use craft::ui::contract::CommandSet as _;

    #[test]
    fn every_command_has_an_action_and_a_unique_id() {
        let mut ids = std::collections::BTreeSet::new();
        for cmd in [
            Cmd::ToggleTerminal,
            Cmd::FocusConsole,
            Cmd::FocusHistory,
            Cmd::FocusFiles,
            Cmd::FocusWorkspace,
            Cmd::SendToTerminal,
            Cmd::RunScript,
            Cmd::RunSelection,
            Cmd::RunSection,
            Cmd::RunAndAdvance,
            Cmd::Save,
            Cmd::NewScript,
            Cmd::Open,
            Cmd::ReopenClosed,
            Cmd::Comment,
        ] {
            assert!(ids.insert(cmd.id()), "id repetido: {}", cmd.id());
            assert!(cmd.id().starts_with("matcraft."), "id fora do prefixo: {}", cmd.id());
            // A ação não pode entrar em pânico nem ser vazia.
            let _ = cmd.action();
        }
    }

    #[test]
    fn a_fired_id_maps_back_to_the_command() {
        let fired = CommandRef::new("matcraft.run_script");
        assert!(matches!(Cmd::action_of(&fired), Some(Action::RunScript)));
        // Um comando do framework não é do app.
        assert!(Cmd::action_of(&CommandRef::new("window.quit")).is_none());
    }
}
