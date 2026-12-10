// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tipos de estado da interface: abas, documentos, ações, comandos favoritos e o que se
//! guarda entre sessões. Saíram de `app.rs` na tarefa P0.4 para que cada área tenha o seu
//! arquivo; a struct `MATCraft` continua em `app.rs`.

use crate::dock::{Dock, Panel, Preset, Zone};
use crate::lang::Lang;

use serde::{Deserialize, Serialize};

use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Home,
    Plots,
    Apps,
    Editor,
    View,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActivePane {
    Editor,
    Docked(Panel),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum KStatus {
    Off,
    Starting,
    Idle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineKind {
    Prompt,
    Out,
    Result,
    Err,
    Info,
    Figure(usize),
}

pub(crate) struct Line {
    pub(crate) kind: LineKind,
    pub(crate) text: String,
    pub(crate) run: Option<String>,
}

pub(crate) struct Script {
    pub(crate) uid: u64,
    pub(crate) path: Option<PathBuf>,
    pub(crate) name: String,
    pub(crate) text: String,
    pub(crate) lang: Lang,
    pub(crate) dirty: bool,
    /// seleção (índices de caractere)
    pub(crate) sel: (usize, usize),
}

pub(crate) struct PendingRun {
    pub(crate) kernel: String,
    pub(crate) code: String,
    pub(crate) profile: Option<super::profiling::ProfileCapture>,
}

pub(crate) struct FigureRenderRequest {
    pub(crate) kernel: String,
    pub(crate) figure: crate::figure::Fig,
    pub(crate) renderer: crate::figure::FigureRenderer,
    pub(crate) revision: u64,
    pub(crate) plot_area: Option<[f32; 4]>,
}

/// Renderização em andamento para uma figura editável da janela Figures.
pub(crate) struct KernelPlotJob {
    pub(crate) request: FigureRenderRequest,
    pub(crate) run: String,
    pub(crate) missing_library: bool,
    pub(crate) stream_tail: String,
    /// o pedido é o HTML interativo (Plotly), não um PNG
    pub(crate) interactive: bool,
    pub(crate) got_html: bool,
}

#[derive(Clone)]
pub(crate) struct FigurePackageInstall {
    pub(crate) figure_number: usize,
    pub(crate) kernel: String,
    pub(crate) package: String,
    pub(crate) renderer: crate::figure::FigureRenderer,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Doc {
    Script(usize),
    Figures,
    Variable(String),
    /// Um painel encaixado na área central (por exemplo o Command Window).
    Panel(Panel),
}

/// Lista de sugestões aberta sob o Command Window: vale enquanto o texto for o mesmo.
pub(crate) struct CompletionList {
    pub(crate) text: String,
    pub(crate) matches: Vec<String>,
    pub(crate) selected: usize,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

#[derive(Clone)]
pub(crate) struct FileEntry {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) is_dir: bool,
    pub(crate) expandable: bool,
    pub(crate) size: u64,
    /// segundos desde 1970, quando a plataforma informa
    pub(crate) modified: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TabPosition { Top, Bottom, Left, Right }

#[derive(Clone)]
pub(crate) enum Action {
    ToggleTerminal,
    SendToTerminal,
    NewScript,
    OpenDialog,
    OpenFile(PathBuf),
    Save,
    SaveAs,
    ImportData,
    ImportMat,
    NewVariable,
    NewUnnamedVariable,
    RequestDeleteWorkspace,
    DeleteWorkspace(String),
    DeleteWorkspaceSelection { kernel: String, names: Vec<String> },
    SaveWorkspace,
    SaveSelectedVariables(Vec<String>),
    RefreshWorkspace,
    CleanVariable,
    RunTimed,
    BenchmarkSelection,
    ClearWorkspace,
    RequestWorkspaceClear(bool),
    ClearWorkspaceVariables,
    ClearCommands,
    ClearHistory,
    RunScript,
    RunSelection,
    RunSection,
    RunAndAdvance,
    RunToEnd,
    RunFile(PathBuf),
    Interrupt,
    SetPath,
    Preferences,
    About,
    Diagnose,
    ShowOctaveHelp,
    Layout(Preset),
    /// Mostrar/ocultar um painel.
    TogglePanel(Panel),
    /// Mudar um painel para outro sítio (coluna esquerda/direita, faixa de baixo, centro).
    DockTo(Panel, Zone),
    ToggleRibbon,
    ShowTab(Tab),
    PlotKernelFig(crate::figure::FigKind),
    /// Gráfico editável na janela Figures (galeria do PLOTS).
    PlotFig(crate::figure::FigKind),
    /// Script novo já com este texto (código gerado pela janela Figures).
    NewScriptWith(String),
    OpenVariable(String),
    SelectKernel(String),
    StartKernel,
    RestartKernel,
    ShutdownKernel,
    ChangeDir(PathBuf),
    FolderBack,
    FolderForward,
    FolderUp,
    BrowseFolder,
    NewFolderInline,
    NewTextFile,
    NewTemplate(&'static str),
    FocusPanel(Panel),
    ShowShortcuts,
    SaveCurrentLayout,
    PanelHeadersOnHover(bool),
    ApplyNamedLayout(String),
    OpenExternal(PathBuf, bool),
    CopyFilePath(PathBuf),
    ToggleEditorFilePaths,
    ChangeSearchPath { folder: PathBuf, add: bool, recursive: bool },
    GoToLine,
    EditorFind(bool),
    EditorFindStep(bool),
    EditorFindSelection,
    DuplicateLine,
    RunToCursor,
    ToggleBookmark,
    JumpBookmark(bool),
    SectionBreak,
    Comment,
    SetComment(bool),
    Indent(bool),
    SmartIndent,
    Zoom(f32),
    ZoomReset,
    ToggleLineNumbers,
    CloseDoc(Doc),
    CloseScripts(Option<usize>),
    ToggleAlphabetizeTabs,
    ToggleEditorMaximized,
    ToggleFullscreen,
    UndockScript(u64),
    UndockPanel(Panel),
    RedockPanel(Panel),
    TileTabs(usize, usize),
    SetTabPosition(TabPosition),
    CloseScriptsToRight(usize),
    RequestClearCommands,
    FindFiles,
    GoToFile,
    OpenAsText,
    ReopenClosed,
    SaveAll,
    SaveCopy,
    OpenAtLine(PathBuf, usize),
    ManagePackage { kernel: String, name: String, install: bool },
    InstallFigurePackage(FigurePackageInstall),
    AddOns,
    ShowDoc(Doc),
    ShowFigure(usize),
    RunCommand(String),
    RefreshFiles,
}

/// Pedido de plataforma à espera de resposta do servidor.
pub(crate) enum PlatformWait {
    Environment,
    ReadState,
    ListDir { path: PathBuf, revert: Option<PathBuf> },
    /// Listagem de uma pasta da árvore (o painel Files já sabe qual é).
    Children { path: PathBuf },
    ReadFile { path: PathBuf },
    WriteFile { uid: u64, sent: String },
    /// Passo de uma operação de arquivo (criar, copiar, mover, renomear, apagar, substituir).
    File,
    /// Consulta de tipo antes de substituir; `source` diz qual dos dois lados foi consultado.
    FileStat { source: bool },
    /// Listagem do seletor de arquivos do navegador.
    Dialog,
}

/// Sequência de abertura no navegador: ambiente, estado salvo, kernels e só então a pasta.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Boot {
    Ready,
    Environment,
    State,
    Kernels,
    Folder,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct FavoriteCommand {
    pub(crate) label: String,
    pub(crate) command: String,
}

/// Um documento aberto, guardado para a página voltar com o mesmo texto (salvo ou não).
#[derive(Serialize, Deserialize, Default)]
pub(crate) struct SavedFile {
    #[serde(default)]
    pub(crate) path: Option<PathBuf>,
    #[serde(default)]
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) dirty: bool,
    /// extensão da linguagem quando o documento ainda não tem caminho (`untitled.jl`)
    #[serde(default)]
    pub(crate) ext: String,
}

#[derive(Clone, Copy, Serialize, Deserialize, Default)]
pub(crate) struct SavedWindow {
    pub(crate) size: Option<[f32; 2]>,
    pub(crate) maximized: bool,
}

impl SavedWindow {
    pub(crate) fn capture(&mut self, input: &egui::InputState) {
        let viewport = input.viewport();
        if viewport.minimized == Some(true) || viewport.fullscreen == Some(true) {
            return;
        }
        if let Some(maximized) = viewport.maximized {
            self.maximized = maximized;
        }
        let size = input.viewport_rect().size();
        if !self.maximized && size.is_finite() && size.x >= 640.0 && size.y >= 560.0 {
            self.size = Some([size.x, size.y]);
        }
    }

    pub(crate) fn apply(&self, viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
        let mut viewport = viewport.with_maximized(self.maximized);
        if let Some([width, height]) = self.size {
            if width.is_finite() && height.is_finite() && width >= 640.0 && height >= 560.0 {
                viewport = viewport.with_inner_size([width, height]);
            }
        }
        viewport
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn restore_desktop_window(viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
    let crate::platform::Reply::Ready(Ok(Some(text))) = crate::platform::Platform::new().read_state() else {
        return viewport;
    };
    #[derive(Deserialize)]
    struct WindowState {
        #[serde(default)]
        window: SavedWindow,
    }
    match serde_json::from_str::<WindowState>(&text) {
        Ok(state) => state.window.apply(viewport),
        Err(_) => viewport,
    }
}

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Saved {
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) kernel: Option<String>,
    pub(crate) preset: Preset,
    /// O layout do dock no formato do framework (JSON do `Workspace`). Só ele é lido; o `dock`
    /// antigo fica para o formato do arquivo não quebrar (D31).
    #[serde(default)]
    pub(crate) workspace: Option<String>,
    #[serde(default)]
    pub(crate) dock: Dock,
    #[serde(default)]
    pub(crate) dock_sizes: std::collections::BTreeMap<String, f32>,
    #[serde(default)]
    pub(crate) window: SavedWindow,
    pub(crate) history: Vec<String>,
    #[serde(default)]
    pub(crate) history_marks: std::collections::BTreeMap<usize, String>,
    #[serde(default)]
    pub(crate) favorites: std::collections::BTreeMap<String, Vec<FavoriteCommand>>,
    #[serde(default)]
    pub(crate) named_layouts: std::collections::BTreeMap<String, Dock>,
    #[serde(default)]
    pub(crate) skip_clear_console_prompt: bool,
    #[serde(default)]
    pub(crate) skip_delete_workspace_prompt: bool,
    #[serde(default)]
    pub(crate) panel_headers_on_hover: bool,
    #[serde(default)]
    pub(crate) pinned_folders: Vec<PathBuf>,
    pub(crate) font: Option<f32>,
    /// documentos abertos: no navegador a página recarregada volta com eles
    #[serde(default)]
    pub(crate) open_files: Vec<SavedFile>,
    /// documento (índice em `open_files`) que estava à frente
    #[serde(default)]
    pub(crate) active_doc: Option<usize>,
}
