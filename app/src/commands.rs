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
use crate::dock::{Panel, Preset};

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
    /// Cria uma variável sem nome no Workspace.
    #[command(label = "New Variable")]
    NewVariable,
    /// Grava o Workspace num `.mat`.
    #[command(label = "Save Workspace")]
    SaveWorkspace,
    /// Importa um `.mat` para o Workspace.
    #[command(label = "Import MAT-File…")]
    ImportMat,
    /// Apaga o Workspace do kernel.
    #[command(label = "Delete Workspace")]
    DeleteWorkspace,
    /// Pede ao kernel a lista de variáveis outra vez.
    #[command(label = "Refresh Workspace")]
    RefreshWorkspace,
}

impl Cmd {
    /// Os comandos, na ordem em que a tabela os declara.
    pub(crate) const ALL: [Cmd; 20] = [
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
        Cmd::NewVariable,
        Cmd::SaveWorkspace,
        Cmd::ImportMat,
        Cmd::DeleteWorkspace,
        Cmd::RefreshWorkspace,
    ];

    /// O chord padrão deste comando, lido dos `defs()` do derive: uma tabela só, a declaração.
    ///
    /// O app resolve os chords por aqui enquanto o runtime do Craft não roda o *key stage* do
    /// keymap num pass — em `embed`, o app desenha a própria UI e esse estágio não acontece
    /// (P1.6b). Quando acontecer, o `accept_fired` entrega o comando e esta resolução é pulada.
    pub(crate) fn shortcut(self) -> Option<(egui::Modifiers, egui::Key)> {
        let defs = Self::defs().ok()?;
        let def = defs.into_iter().find(|def| def.command.id == self.id())?;
        let binding = def.defaults.first()?;
        let chord = &binding.trigger.chord;
        // `consume_key` compara os modificadores exatos.
        Some((chord.mods.to_egui(craft::keymap::Platform::current()), chord.key.to_egui()))
    }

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
            Self::NewVariable => Action::NewUnnamedVariable,
            Self::SaveWorkspace => Action::SaveWorkspace,
            Self::ImportMat => Action::ImportMat,
            Self::DeleteWorkspace => Action::RequestDeleteWorkspace,
            Self::RefreshWorkspace => Action::RefreshWorkspace,
        }
    }

    /// O rótulo que a tabela de comandos declara (para o menu do app não ter uma segunda lista).
    pub(crate) fn label(self) -> String {
        Self::defs()
            .ok()
            .and_then(|defs| defs.into_iter().find(|def| def.command.id == self.id()).map(|def| def.label))
            .unwrap_or_default()
    }

    /// A ação de um comando disparado, se ele é nosso.
    pub(crate) fn action_of(fired: &craft::keymap::CommandRef) -> Option<Action> {
        Self::from_ref(fired).map(Self::action)
    }
}

/// Atalhos do Workspace têm precedência sobre os globais enquanto o painel está ativo.
#[derive(Clone, Copy)]
pub(crate) enum WorkspaceShortcut {
    New,
    Save,
    Refresh,
    SelectAll,
    Print,
    Maximize,
}

impl WorkspaceShortcut {
    pub(crate) const ALL: [Self; 6] = [
        Self::New, Self::Save, Self::Refresh, Self::SelectAll, Self::Print, Self::Maximize,
    ];

    pub(crate) fn binding(self) -> (egui::KeyboardShortcut, &'static str) {
        use egui::{Key, KeyboardShortcut, Modifiers};

        let (modifiers, key, label) = match self {
            Self::New => (Modifiers::CTRL, Key::N, "Ctrl+N"),
            Self::Save => (Modifiers::CTRL, Key::S, "Ctrl+S"),
            Self::Refresh => (Modifiers::NONE, Key::F5, "F5"),
            Self::SelectAll => (Modifiers::CTRL, Key::A, "Ctrl+A"),
            Self::Print => (Modifiers::CTRL, Key::P, "Ctrl+P"),
            Self::Maximize => (Modifiers::CTRL | Modifiers::SHIFT, Key::M, "Ctrl+Shift+M"),
        };
        (KeyboardShortcut::new(modifiers, key), label)
    }

    pub(crate) fn consume(ctx: &egui::Context) -> Vec<Self> {
        ctx.input_mut(|input| {
            let mut commands = Vec::new();
            input.events.retain(|event| {
                if let egui::Event::Key { key, pressed: true, modifiers, repeat, .. } = event {
                    for command in Self::ALL {
                        let (binding, _) = command.binding();
                        if *key == binding.logical_key && modifiers.matches_exact(binding.modifiers) {
                            if !repeat {
                                commands.push(command);
                            }
                            return false;
                        }
                    }
                }
                true
            });
            commands
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{set_actions, Cmd};
    use crate::app::Action;
    use crate::dock::Panel;
    use craft::keymap::CommandRef;
    use craft::ui::contract::CommandSet as _;

    #[test]
    fn every_command_has_an_action_and_a_unique_id() {
        let mut ids = std::collections::BTreeSet::new();
        for cmd in Cmd::ALL {
            assert!(ids.insert(cmd.id()), "id repetido: {}", cmd.id());
            assert!(cmd.id().starts_with("matcraft."), "id fora do prefixo: {}", cmd.id());
            // A ação não pode entrar em pânico nem ser vazia.
            let _ = cmd.action();
        }
    }

    #[test]
    fn ui_set_nomes_o_layout_e_o_painel() {
        let actions = set_actions(&serde_json::json!({ "layout": "three-column", "panel": "terminal" }))
            .expect("params válidos");
        assert_eq!(actions.actions.len(), 2);
        assert!(matches!(actions.actions[1], Action::FocusPanel(Panel::Terminal)));
        assert!(actions.focus.is_empty());
        let focused = set_actions(&serde_json::json!({ "panel": "workspace", "focus": true }))
            .expect("foco válido");
        assert!(focused.actions.is_empty());
        assert!(matches!(focused.focus.as_slice(), [Panel::Workspace]));
        let unfocused = set_actions(&serde_json::json!({ "panel": "workspace", "focus": false }))
            .expect("focus false mantém a ação antiga");
        assert!(matches!(unfocused.actions.as_slice(), [Action::FocusPanel(Panel::Workspace)]));
        assert!(unfocused.focus.is_empty());
        assert!(set_actions(&serde_json::json!({ "layout": "quatro" })).is_err());
        assert!(set_actions(&serde_json::json!({ "panel": "inexistente" })).is_err());
        assert!(set_actions(&serde_json::json!({ "focus": true })).is_err());
        assert!(set_actions(&serde_json::json!({ "panel": "workspace", "focus": "yes" })).is_err());
        assert!(set_actions(&serde_json::json!({ "cor": "azul" })).is_err());
        assert!(set_actions(&serde_json::json!("texto")).is_err());
    }

    #[test]
    fn the_default_chord_is_read_from_the_declaration() {
        // F5: sem modificador nenhum.
        let (mods, key) = Cmd::RunScript.shortcut().expect("Run Script tem chord");
        assert_eq!(mods, egui::Modifiers::NONE);
        assert_eq!(key, egui::Key::F5);
        // Cmd+S: o "cmd" do chord vira o modificador de comando da plataforma.
        let (mods, key) = Cmd::Save.shortcut().expect("Save tem chord");
        assert_eq!(key, egui::Key::S);
        assert!(mods.ctrl || mods.command, "Save sem modificador: {mods:?}");
    }

    #[test]
    fn a_fired_id_maps_back_to_the_command() {
        let fired = CommandRef::new("matcraft.run_script");
        assert!(matches!(Cmd::action_of(&fired), Some(Action::RunScript)));
        // Um comando do framework não é do app.
        assert!(Cmd::action_of(&CommandRef::new("window.quit")).is_none());
    }
}

/// `ui.set`: o estado que o app aceita mudar de fora (P0.6 usa para os estados das capturas).
///
/// Campos:
/// - `layout`: `"two-column"`, `"three-column"` ou `"command-only"` — troca o layout pronto;
/// - `panel`: `"files"`, `"workspace"`, `"history"`, `"console"`, `"terminal"` ou `"figures"`;
/// - `focus`: booleano opcional; `true` seleciona a aba sem mover/reabrir o painel. Sem `focus`
///   (ou com `false`), `panel` mantém a ação existente de mostrar e focar.
///
/// É declarativo de propósito: a captura de um estado não depende de acertar num ponto da tela
/// nem de a entrada sintética chegar (P1.6b).
pub(crate) struct SetActions {
    pub(crate) actions: Vec<Action>,
    pub(crate) focus: Vec<Panel>,
}

pub(crate) fn set_actions(params: &serde_json::Value) -> Result<SetActions, String> {
    let object = params.as_object().ok_or("`ui.set` espera um objeto")?;
    let mut actions = Vec::new();
    let focus = match object.get("focus") {
        Some(value) => value.as_bool().ok_or("`focus` espera booleano")?,
        None => false,
    };
    let mut selected_panel = None;
    for (key, value) in object {
        match key.as_str() {
            "layout" => {
                let name = value.as_str().ok_or("`layout` espera texto")?;
                let preset = match name {
                    "two-column" => Preset::TwoColumn,
                    "three-column" => Preset::ThreeColumn,
                    "command-only" => Preset::CommandOnly,
                    other => return Err(format!("layout desconhecido: {other}")),
                };
                actions.push(Action::Layout(preset));
            }
            "panel" => {
                let name = value.as_str().ok_or("`panel` espera texto")?;
                // `Panel::ALL` são os painéis que se movem; `Documents` e `Tools` não estão lá,
                // mas o canal também precisa de os nomear.
                let panel = crate::dockmodel::PANELS
                    .into_iter()
                    .find(|panel| panel.label().to_lowercase().contains(name.to_lowercase().as_str()))
                    .ok_or_else(|| format!("painel desconhecido: {name}"))?;
                selected_panel = Some(panel);
            }
            "focus" => {}
            other => return Err(format!("campo desconhecido: {other}")),
        }
    }
    let mut focus_panels = Vec::new();
    if let Some(panel) = selected_panel {
        if focus {
            focus_panels.push(panel);
        } else {
            actions.push(Action::FocusPanel(panel));
        }
    } else if focus {
        return Err("`focus` requer `panel`".into());
    }
    Ok(SetActions { actions, focus: focus_panels })
}
