// SPDX-License-Identifier: AGPL-3.0-or-later
//! Estado do app e o desenho de cada frame.

use crate::dock::{Dock, Panel, Preset, Zone};
use crate::editor;
use crate::icons::{self, Icon, AMBER, BLUE, GRAY, GREEN, ORANGE, RED, TEAL};
use crate::kernel::{strip_ansi, UiEvent};
use crate::platform::{DialogRequest, PlatformNotice};
use crate::session::Session;
use crate::lang::Lang;
use crate::widgets::{
    self, human_size, large_button, small_button, BG, BORDER, CONTEXT_BLUE, DISABLED, HEADER_BLUE, HOVER,
    MUTED, PANEL_HEAD, SELECT, TEXT,
};
use egui::text::{CCursor, CCursorRange};
use egui::{pos2, vec2, Align, Align2, Color32, FontId, Key, Layout, RichText, Sense, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::Duration;
use web_time::Instant;
use wire::platform::{Capabilities, EnvironmentInfo};
use wire::{KernelInfo, VarSlice, Variable};

mod actions;
mod documents;
mod docs;
mod editor_find;
mod file_browser;
mod file_dialog;
mod figures_window;
mod interactive_view;
mod file_ops;
mod menus;
mod panels;
mod profiling;
mod runtime;
mod script_execution;
mod terminal_panel;
#[cfg(all(test, unix))]
mod consoletest;
mod tools_panel;
mod ui;
mod octave_mat;
mod workspace;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Home,
    Plots,
    Apps,
    Editor,
    View,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActivePane {
    Editor,
    Docked(Panel),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum KStatus {
    Off,
    Starting,
    Idle,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Prompt,
    Out,
    Result,
    Err,
    Info,
    Figure(usize),
}

struct Line {
    kind: LineKind,
    text: String,
    run: Option<String>,
}

struct Script {
    uid: u64,
    path: Option<PathBuf>,
    name: String,
    text: String,
    lang: Lang,
    dirty: bool,
    /// seleção (índices de caractere)
    sel: (usize, usize),
}

struct PendingRun {
    kernel: String,
    code: String,
    profile: Option<profiling::ProfileCapture>,
}

struct FigureRenderRequest {
    kernel: String,
    figure: crate::figure::Fig,
    renderer: crate::figure::FigureRenderer,
    revision: u64,
    plot_area: Option<[f32; 4]>,
}

/// Renderização em andamento para uma figura editável da janela Figures.
struct KernelPlotJob {
    request: FigureRenderRequest,
    run: String,
    missing_library: bool,
    stream_tail: String,
    /// o pedido é o HTML interativo (Plotly), não um PNG
    interactive: bool,
    got_html: bool,
}

#[derive(Clone)]
struct FigurePackageInstall {
    figure_number: usize,
    kernel: String,
    package: String,
    renderer: crate::figure::FigureRenderer,
}

#[derive(Clone, PartialEq, Eq, Debug)]
enum Doc {
    Script(usize),
    Figures,
    Variable(String),
    /// Um painel encaixado na área central (por exemplo o Command Window).
    Panel(Panel),
}

/// Lista de sugestões aberta sob o Command Window: vale enquanto o texto for o mesmo.
struct CompletionList {
    text: String,
    matches: Vec<String>,
    selected: usize,
    start: usize,
    end: usize,
}

#[derive(Clone)]
struct FileEntry {
    path: PathBuf,
    name: String,
    is_dir: bool,
    expandable: bool,
    size: u64,
    /// segundos desde 1970, quando a plataforma informa
    modified: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TabPosition { Top, Bottom, Left, Right }

#[derive(Clone)]
enum Action {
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
enum PlatformWait {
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
enum Boot {
    Ready,
    Environment,
    State,
    Kernels,
    Folder,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct FavoriteCommand {
    label: String,
    command: String,
}

/// Um documento aberto, guardado para a página voltar com o mesmo texto (salvo ou não).
#[derive(Serialize, Deserialize, Default)]
struct SavedFile {
    #[serde(default)]
    path: Option<PathBuf>,
    #[serde(default)]
    name: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    dirty: bool,
    /// extensão da linguagem quando o documento ainda não tem caminho (`untitled.jl`)
    #[serde(default)]
    ext: String,
}

#[derive(Clone, Copy, Serialize, Deserialize, Default)]
struct SavedWindow {
    size: Option<[f32; 2]>,
    maximized: bool,
}

impl SavedWindow {
    fn capture(&mut self, input: &egui::InputState) {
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

    fn apply(&self, viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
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
struct Saved {
    cwd: Option<PathBuf>,
    kernel: Option<String>,
    preset: Preset,
    #[serde(default)]
    dock: Dock,
    #[serde(default)]
    dock_sizes: std::collections::BTreeMap<String, f32>,
    #[serde(default)]
    window: SavedWindow,
    history: Vec<String>,
    #[serde(default)]
    history_marks: std::collections::BTreeMap<usize, String>,
    #[serde(default)]
    favorites: std::collections::BTreeMap<String, Vec<FavoriteCommand>>,
    #[serde(default)]
    named_layouts: std::collections::BTreeMap<String, Dock>,
    #[serde(default)]
    skip_clear_console_prompt: bool,
    #[serde(default)]
    skip_delete_workspace_prompt: bool,
    #[serde(default)]
    panel_headers_on_hover: bool,
    #[serde(default)]
    pinned_folders: Vec<PathBuf>,
    font: Option<f32>,
    /// documentos abertos: no navegador a página recarregada volta com eles
    #[serde(default)]
    open_files: Vec<SavedFile>,
    /// documento (índice em `open_files`) que estava à frente
    #[serde(default)]
    active_doc: Option<usize>,
}

pub struct MATCraft {
    bridge: Session,
    /// Arquivos, ambiente e estado: direto no desktop, por pedido e resposta no navegador.
    platform: crate::platform::Platform,
    platform_wait: HashMap<u64, PlatformWait>,
    /// continuações de respostas avulsas (busca de arquivo, leitura para importar)
    platform_actions: HashMap<u64, Box<dyn FnOnce(&mut MATCraft, crate::platform::PlatformResult)>>,
    /// seletor de arquivos do navegador; `None` no desktop e quando fechado
    dialog: Option<file_dialog::FileDialogState>,
    boot: Boot,
    /// já chegou uma lista de kernels (mesmo antes de a abertura terminar, na reconexão)
    kernels_seen: bool,
    /// ligação atual com o servidor local (no desktop é sempre `Connected`)
    connection: crate::platform::Connection,
    /// há alterações no editor: liga o aviso do navegador ao fechar a página
    unsaved_guard: bool,
    /// último título aplicado à janela/aba, para não repetir o pedido a cada quadro
    window_title: String,
    /// kernel que o estado guardado pediu para retomar; consumido quando a lista chega
    resume_kernel: Option<String>,
    /// kernel que estava pronto quando o socket caiu; consumido na reconexão
    recover_kernel: Option<String>,
    /// o estado guardado no servidor tem alterações que ainda não foram gravadas
    state_dirty: bool,
    state_saved_at: Option<Instant>,
    /// impressão dos documentos abertos: evita reescrever o estado quando nada mudou
    state_fingerprint: u64,
    caps: Capabilities,
    tab: Tab,
    preset: Preset,
    show_ribbon: bool,
    line_numbers: bool,
    font_size: f32,

    /// Onde cada painel está encaixado, o painel que se está a arrastar e as zonas por onde se
    /// pode largar (recolhidas a cada frame).
    dock: Dock,
    dock_sizes: std::collections::BTreeMap<String, f32>,
    window: SavedWindow,
    drag: Option<Panel>,
    drops: Vec<(Zone, egui::Rect)>,

    kernels: Vec<KernelInfo>,
    kstate: HashMap<String, KStatus>,
    active: Option<String>,
    runs: HashMap<String, String>,
    foreign_runs: HashMap<String, String>,
    terminals: terminal_panel::Sessions,
    /// com Command Window e Terminal na faixa de baixo, qual está à frente
    bottom_tab: Panel,
    pending: Vec<PendingRun>,
    run_counter: u64,
    profile_counter: u64,
    profile_runs: HashMap<String, profiling::ProfileCapture>,
    profile_report: Option<std::sync::Arc<profiling::ProfileReport>>,
    profile_view: std::sync::Arc<std::sync::Mutex<profiling::ProfilerWindowState>>,
    profiler_open: bool,
    profile_running: bool,
    profile_error: Option<String>,
    autostart: bool,

    console: Vec<Line>,
    /// `-logfile arquivo`: para onde se copia o que aparece na Command Window (e quantas linhas já foram).
    log: Option<std::fs::File>,
    logged: usize,
    cmd: String,
    hist_pos: Option<usize>,
    history: Vec<String>,
    input_req: Option<(String, String, String, bool)>,
    /// autocompletar (Tab): contador de pedidos, pedido em andamento (token, texto, cursor) e a lista aberta
    completion_token: u64,
    completion_req: Option<(u64, String, usize)>,
    completion_list: Option<CompletionList>,
    input_text: String,
    focus_cmd: bool,

    scripts: Vec<Script>,
    /// script que acabou de ser aberto e deve receber o teclado
    editor_focus: Option<u64>,
    editor_find: editor_find::EditorFind,
    doc: Doc,
    show_fig_tab: bool,
    show_var_tab: bool,
    uid: u64,

    cwd: PathBuf,
    files: Vec<FileEntry>,
    file_sel: Option<PathBuf>,
    recent_files: Vec<PathBuf>,
    closed_files: Vec<PathBuf>,
    favorite_filter: String,
    favorites: std::collections::BTreeMap<String, Vec<FavoriteCommand>>,
    favorite_editor: bool,
    shortcut_window: bool,
    favorite_edit_category: String,
    favorite_draft: FavoriteCommand,
    named_layouts: std::collections::BTreeMap<String, Dock>,
    panel_headers_on_hover: bool,
    workspace_collapsed: bool,
    active_pane: ActivePane,
    pinned_folders: Vec<PathBuf>,
    layout_name: Option<String>,
    go_to_line: Option<String>,
    bookmarks: HashMap<u64, std::collections::BTreeSet<usize>>,
    file_view: file_ops::FileView,
    file_clipboard: Option<(Vec<PathBuf>, bool)>,
    file_selection: std::collections::BTreeSet<PathBuf>,
    file_prompt: Option<file_ops::FilePrompt>,
    /// fila de criar/copiar/mover/renomear/apagar, um passo de cada vez
    file_job: Option<file_ops::FileJob>,
    inline_folder_name: Option<file_ops::InlineFolderName>,
    back: Vec<PathBuf>,
    fwd: Vec<PathBuf>,

    vars: Vec<Variable>,
    var_sel: Option<String>,
    var_selection: std::collections::HashSet<String>,
    open_variables: Vec<String>,
    variable_views: HashMap<String, Option<Result<VarSlice, String>>>,

    plot_job: Option<KernelPlotJob>,
    figwin: figures_window::FigWin,
    fig_jobs: HashMap<u64, figures_window::FigJob>,
    figure_render_targets: HashMap<usize, (String, Lang)>,
    figure_package_pending: Option<FigurePackageInstall>,
    figure_package_runs: HashMap<String, FigurePackageInstall>,
    /// variáveis de demonstração (MATCRAFT_DEMO), plotáveis sem kernel
    demo_data: HashMap<String, crate::figure::FigData>,
    plots_gallery: bool,
    /// o que a figura interativa visível pede ao webview neste quadro: (figura, retângulo, janela)
    web_want: Option<(usize, egui::Rect, interactive_view::WebHost)>,
    web_reload: bool,
    web_shown: Option<usize>,
    /// motivo pelo qual o webview embutido não está disponível (então o HTML abre no navegador)
    web_unavailable: Option<String>,
    /// webview interativo (Plotly) filho da janela principal
    #[cfg(target_os = "linux")]
    webpane: Option<(interactive_view::WebHost, crate::interactive::WebPane)>,
    /// galeria "todos os tipos": texto da busca, filtro (todos x só os da seleção) e categorias recolhidas
    plots_search: String,
    plots_all: bool,
    plots_collapsed: std::collections::HashSet<crate::figure::Category>,

    menu: Option<(&'static str, egui::Pos2, u64)>,
    frame: u64,
    search: String,
    about: bool,
    prefs: bool,
    new_variable: Option<(String, String)>,
    diag: Option<Option<wire::DiagnosticReport>>,
    /// Passos para instalar o Octave quando Run não encontra um kernel utilizável.
    octave_help: Option<String>,
    paths: Option<Option<Result<Vec<String>, String>>>,
    confirm_close: Option<usize>,
    /// Script Octave com alterações ou ainda sem caminho: como executar.
    confirm_octave_run: Option<usize>,
    /// Gravação ou leitura de `.mat` v7 à espera de confirmação.
    octave_mat: Option<octave_mat::OctaveMatPrompt>,
    /// Pedido silencioso que lista as variáveis de um `.mat` (`token`, caminho).
    mat_list: Option<(u64, PathBuf)>,
    close_queue: Vec<usize>,
    alphabetize_tabs: bool,
    editor_maximized: bool,
    editor_file_paths: bool,
    undocked: std::collections::HashSet<u64>,
    detached_panels: std::collections::HashMap<Panel, Zone>,
    tile_tabs: (usize, usize),
    tab_position: TabPosition,
    confirm_clear_console: bool,
    confirm_workspace_clear: Option<(String, bool)>,
    confirm_delete_workspace: Option<(String, bool)>,
    skip_delete_workspace_prompt: bool,
    skip_clear_console_prompt: bool,
    tool_panels: tools_panel::ToolPanels,
    sidebar_history: bool,
    sidebar_history_origin: Option<(usize, Zone)>,
    history_filter: String,
    history_focus: bool,
    history_result: Option<usize>,
    history_marks: std::collections::BTreeMap<usize, String>,
    toast: Option<(String, Instant)>,
    actions: Vec<Action>,

    screenshot: Option<PathBuf>,
    shot_requested: bool,
    ctx_handle: Option<egui::Context>,
}

const SPEC_ORDER: [&str; 3] = ["julia", "python", "r"];

impl MATCraft {
    /// Monta a interface. A sessão (kernels) e a plataforma (arquivos, diálogos, estado)
    /// vêm de fora: o desktop cria o `Host` local, o navegador liga o WebSocket do servidor.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        screenshot: Option<PathBuf>,
        bridge: Session,
        platform: crate::platform::Platform,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        setup_style(&ctx);
        let web = platform.is_web();
        let connection = platform.connection();
        let saved: Saved = if web || screenshot.is_some() {
            Saved::default()
        } else {
            match platform.read_state() {
                crate::platform::Reply::Ready(Ok(Some(text))) => serde_json::from_str(&text).unwrap_or_default(),
                _ => Saved::default(),
            }
        };
        let cwd = if web {
            platform.root().unwrap_or_default()
        } else {
            crate::startup()
                .folder
                .clone()
                .filter(|p| p.is_dir())
                .or(saved.cwd)
                .filter(|p| p.is_dir())
                .or_else(|| std::env::current_dir().ok().filter(|p| p.is_dir() && p != Path::new("/")))
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from("/"))
        };
        let caps = if web {
            Capabilities {
                files: false,
                search: false,
                state: false,
                git: false,
                open_external: false,
                terminal: false,
                native_dialogs: false,
            }
        } else {
            Capabilities {
                files: true,
                search: true,
                state: true,
                git: true,
                open_external: true,
                terminal: true,
                native_dialogs: true,
            }
        };
        let mut s = MATCraft {
            bridge,
            platform,
            platform_wait: HashMap::new(),
            platform_actions: HashMap::new(),
            dialog: None,
            boot: if web { Boot::Environment } else { Boot::Ready },
            kernels_seen: false,
            connection,
            unsaved_guard: false,
            window_title: String::new(),
            resume_kernel: None,
            recover_kernel: None,
            state_dirty: false,
            state_saved_at: None,
            state_fingerprint: 0,
            caps,
            tab: Tab::Home,
            preset: saved.preset,
            show_ribbon: true,
            line_numbers: true,
            font_size: saved.font.unwrap_or(editor::BASE_FONT_SIZE),
            dock: {
                // Para conferir os layouts sem mexer no rato: MATCRAFT_LAYOUT=two|three|command
                let mut d = saved.dock;
                if let Ok(v) = crate::app_env::var("MATCRAFT_LAYOUT") {
                    d.apply(match v.to_lowercase().as_str() {
                        "three" | "3" => Preset::ThreeColumn,
                        "command" | "only" => Preset::CommandOnly,
                        _ => Preset::TwoColumn,
                    });
                }
                d
            },
            drag: None,
            drops: vec![],
            kernels: vec![],
            kstate: HashMap::new(),
            active: saved.kernel,
            foreign_runs: Default::default(),
            terminals: terminal_panel::Sessions::new(),
            bottom_tab: Panel::Console,
            runs: HashMap::new(),
            pending: vec![],
            run_counter: 0,
            profile_counter: 0,
            profile_runs: HashMap::new(),
            profile_report: None,
            profile_view: Default::default(),
            profiler_open: false,
            profile_running: false,
            profile_error: None,
            // No navegador o kernel nasce quando o primeiro comando precisar dele.
            autostart: !web && screenshot.is_none(),
            console: vec![],
            log: crate::startup().logfile.as_ref().and_then(|path| match std::fs::File::create(path) {
                Ok(file) => Some(file),
                Err(error) => {
                    eprintln!("não consegui escrever o -logfile {}: {error}", path.display());
                    None
                }
            }),
            logged: 0,
            cmd: String::new(),
            hist_pos: None,
            history: saved.history,
            input_req: None,
            completion_token: 0,
            completion_req: None,
            completion_list: None,
            input_text: String::new(),
            focus_cmd: true,
            scripts: vec![],
            editor_focus: None,
            editor_find: Default::default(),
            doc: Doc::Script(0),
            show_fig_tab: false,
            show_var_tab: false,
            uid: 0,
            cwd,
            files: vec![],
            file_sel: None,
            recent_files: Vec::new(),
            closed_files: Vec::new(),
            favorite_filter: String::new(),
            favorites: saved.favorites,
            favorite_editor: false,
            shortcut_window: false,
            favorite_edit_category: String::new(),
            favorite_draft: Default::default(),
            named_layouts: saved.named_layouts,
            dock_sizes: saved.dock_sizes,
            window: saved.window,
            workspace_collapsed: false,
            active_pane: ActivePane::Docked(Panel::Files),
            panel_headers_on_hover: saved.panel_headers_on_hover,
            pinned_folders: saved.pinned_folders,
            layout_name: None,
            go_to_line: None,
            bookmarks: HashMap::new(),
            file_view: Default::default(),
            file_clipboard: None,
            file_selection: Default::default(),
            file_prompt: None,
            file_job: None,
            inline_folder_name: None,
            back: vec![],
            fwd: vec![],
            vars: vec![],
            var_sel: None,
            var_selection: Default::default(),
            open_variables: vec![],
            variable_views: HashMap::new(),
            plot_job: None,
            figwin: Default::default(),
            fig_jobs: HashMap::new(),
            figure_render_targets: HashMap::new(),
            figure_package_pending: None,
            figure_package_runs: HashMap::new(),
            demo_data: HashMap::new(),
            plots_gallery: false,
            web_want: None,
            web_reload: false,
            web_shown: None,
            web_unavailable: None,
            #[cfg(target_os = "linux")]
            webpane: None,
            plots_search: String::new(),
            plots_all: true,
            plots_collapsed: std::collections::HashSet::new(),
            menu: None,
            frame: 0,
            search: String::new(),
            about: false,
            prefs: false,
            new_variable: None,
            diag: None,
            octave_help: None,
            paths: None,
            confirm_close: None,
            confirm_octave_run: None,
            octave_mat: None,
            mat_list: None,
            close_queue: Vec::new(),
            alphabetize_tabs: false,
            editor_maximized: false,
            editor_file_paths: true,
            undocked: Default::default(),
            detached_panels: Default::default(),
            tile_tabs: (1, 1),
            tab_position: TabPosition::Top,
            confirm_clear_console: false,
            confirm_workspace_clear: None,
            confirm_delete_workspace: None,
            skip_delete_workspace_prompt: saved.skip_delete_workspace_prompt,
            skip_clear_console_prompt: saved.skip_clear_console_prompt,
            tool_panels: Default::default(),
            sidebar_history: false,
            sidebar_history_origin: None,
            history_filter: String::new(),
            history_focus: false,
            history_result: None,
            history_marks: saved.history_marks,
            toast: None,
            actions: vec![],
            screenshot,
            shot_requested: false,
            ctx_handle: Some(ctx),
        };
        // No navegador não há janelas nativas: a janela Figures é uma janela do egui dentro da página.
        s.figwin.embedded = web;
        s.state_fingerprint = s.open_state_fingerprint();
        s.info("Procurando kernels Jupyter instalados...");
        s.insert_history_stamp("Sessão");
        if web {
            // ambiente, estado salvo, kernels e só depois a pasta do projeto
            s.request_environment();
        } else {
            s.bridge.startup();
            s.refresh_files();
        }
        s
    }

    /// Primeiro passo da abertura no navegador. A resposta chega em `pump_platform`.
    fn request_environment(&mut self) {
        match self.platform.environment() {
            crate::platform::Reply::Ready(Ok(info)) => self.apply_environment(info),
            crate::platform::Reply::Ready(Err(error)) => self.info(&format!("Ambiente indisponível: {error}")),
            crate::platform::Reply::Pending(id) => {
                self.platform_wait.insert(id, PlatformWait::Environment);
            }
        }
    }

    fn apply_environment(&mut self, info: EnvironmentInfo) {
        self.cwd = PathBuf::from(&info.project);
        self.caps = info.capabilities.clone();
        self.boot = Boot::State;
        self.request_saved_state();
    }

    /// Pede de novo o estado guardado; serve na abertura e quando o socket volta a meio dela.
    fn request_saved_state(&mut self) {
        self.boot = Boot::State;
        match self.platform.read_state() {
            crate::platform::Reply::Ready(result) => self.apply_saved_state(result),
            crate::platform::Reply::Pending(id) => {
                self.platform_wait.insert(id, PlatformWait::ReadState);
            }
        }
    }

    /// Aplica o estado guardado e passa a pedir a lista de kernels. A pasta guardada não vale
    /// no navegador: quem manda é a pasta do projeto que o servidor informou.
    fn apply_saved_state(&mut self, result: Result<Option<String>, String>) {
        match result {
            Ok(Some(text)) => match serde_json::from_str::<Saved>(&text) {
                Ok(saved) => {
                    self.preset = saved.preset;
                    self.dock = saved.dock;
                    if let Some(ctx) = &self.ctx_handle {
                        // A interface web pode já ter desenhado os painéis enquanto lia o estado.
                        ctx.data_mut(|data| {
                            for key in saved.dock_sizes.keys() {
                                data.remove::<egui::containers::panel::PanelState>(egui::Id::new(key));
                            }
                        });
                    }
                    self.dock_sizes = saved.dock_sizes;
                    self.history = saved.history;
                    self.favorites = saved.favorites;
                    self.named_layouts = saved.named_layouts;
                    self.skip_clear_console_prompt = saved.skip_clear_console_prompt;
                    self.skip_delete_workspace_prompt = saved.skip_delete_workspace_prompt;
                    self.panel_headers_on_hover = saved.panel_headers_on_hover;
                    self.pinned_folders = saved.pinned_folders;
                    if let Some(font) = saved.font {
                        self.font_size = font;
                    }
                    if self.platform.is_web() {
                        self.resume_kernel = saved.kernel.clone();
                        if saved.kernel.is_some() {
                            self.active = saved.kernel;
                        }
                        self.restore_open_files(saved.open_files, saved.active_doc);
                    } else if saved.kernel.is_some() {
                        self.active = saved.kernel;
                    }
                }
                Err(error) => self.info(&format!("Estado guardado ilegível: {error}")),
            },
            Ok(None) => {}
            Err(error) => self.info(&format!("Estado guardado indisponível: {error}")),
        }
        self.bridge.startup();
        if self.kernels_seen {
            // a lista de kernels já tinha chegado (reconexão): agora a pasta
            self.boot = Boot::Folder;
            self.refresh_files();
        } else {
            self.boot = Boot::Kernels;
        }
    }

    /// Reconstrói as abas do editor com o que ficou guardado no servidor. Os textos são os
    /// mesmos, inclusive o que ainda não tinha sido salvo no disco; a seleção recomeça no início.
    fn restore_open_files(&mut self, files: Vec<SavedFile>, active: Option<usize>) {
        if files.is_empty() {
            return;
        }
        self.scripts.clear();
        for file in files {
            self.uid += 1;
            let lang = file
                .path
                .as_ref()
                .and_then(|path| Lang::from_path(&path.to_string_lossy()))
                .or_else(|| Lang::from_path(&format!("documento.{}", file.ext)))
                .unwrap_or(Lang::Other);
            self.scripts.push(Script {
                uid: self.uid,
                path: file.path,
                name: file.name,
                text: file.text,
                lang,
                dirty: file.dirty,
                sel: (0, 0),
            });
        }
        self.doc = Doc::Script(active.unwrap_or(0).min(self.scripts.len().saturating_sub(1)));
        self.state_fingerprint = self.open_state_fingerprint();
    }

    /// Impressão barata do que interessa para a página voltar: abas, textos, marca de alterado
    /// e documento à frente. Só se grava o estado quando isto muda.
    fn open_state_fingerprint(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        for script in &self.scripts {
            script.uid.hash(&mut hasher);
            script.path.hash(&mut hasher);
            script.name.hash(&mut hasher);
            script.text.hash(&mut hasher);
            script.dirty.hash(&mut hasher);
        }
        self.active.hash(&mut hasher);
        match self.doc {
            Doc::Script(index) => index.hash(&mut hasher),
            _ => u64::MAX.hash(&mut hasher),
        }
        hasher.finish()
    }

    /// A ligação caiu ou voltou: avisa na tela e, ao voltar, pede outra vez o estado do kernel.
    fn poll_connection(&mut self) {
        let next = self.platform.connection();
        if next == self.connection {
            return;
        }
        let previous = std::mem::replace(&mut self.connection, next.clone());
        match (&previous, &next) {
            (crate::platform::Connection::Connected, crate::platform::Connection::Disconnected { .. }) => {
                self.recover_kernel = self.active.clone().filter(|kernel| self.status(kernel) != KStatus::Off);
                self.info(&next.label());
                self.toast(next.label());
            }
            (crate::platform::Connection::Disconnected { .. }, crate::platform::Connection::Connected) => {
                self.info("Conexão restabelecida; recuperando o estado do kernel.");
                self.toast("Conexão restabelecida.".to_string());
                // Uma queda a meio da abertura não pode deixar a interface presa.
                self.platform_wait.retain(|_, wait| {
                    !matches!(wait, PlatformWait::Environment | PlatformWait::ReadState | PlatformWait::ListDir { .. })
                });
                match self.boot {
                    Boot::Environment => self.request_environment(),
                    Boot::State => self.request_saved_state(),
                    Boot::Kernels => self.bridge.startup(),
                    Boot::Folder => self.refresh_files(),
                    Boot::Ready => self.bridge.startup(),
                }
            }
            _ => {}
        }
    }

    /// Grava o estado no servidor enquanto há alterações. O `on_exit` não corre quando a página
    /// é recarregada, por isso o navegador guarda aos poucos o que está aberto no editor.
    fn web_autosave(&mut self) {
        if !self.platform.is_web() || self.boot != Boot::Ready {
            // Durante a abertura o estado do servidor ainda não foi lido: gravar agora
            // apagaria os arquivos e o kernel guardados.
            return;
        }
        let fingerprint = self.open_state_fingerprint();
        if !self.state_dirty && fingerprint == self.state_fingerprint {
            return;
        }
        let now = Instant::now();
        if self.state_saved_at.is_some_and(|last| now.duration_since(last) < Duration::from_millis(700)) {
            return;
        }
        self.state_saved_at = Some(now);
        self.state_dirty = false;
        self.state_fingerprint = fingerprint;
        self.save_state();
    }

    /// Estado das janelas para o teste de navegador. O desenho do egui é opaco para o DOM; este
    /// resumo publicado no canvas deixa o teste conferir o que abriu sem ler a tela.
    #[cfg(target_arch = "wasm32")]
    fn publish_ui_state(&self) {
        use serde_json::json;
        if !crate::web::ui_state_wanted() {
            return;
        }
        let boot = match self.boot {
            Boot::Ready => "ready",
            Boot::Environment => "environment",
            Boot::State => "state",
            Boot::Kernels => "kernels",
            Boot::Folder => "folder",
        };
        let state = json!({
            "boot": boot,
            "figures_open": self.figwin.open,
            "fitting_open": self.figwin.fitting_open,
            "stats_open": self.figwin.stats_open,
            "save_menu": self.figwin.save_menu,
            "profiler_open": self.profiler_open,
            "profile_running": self.profile_running,
            "profile_report": self.profile_report.is_some(),
            "detached": self.detached_panels.keys().map(|panel| panel.label()).collect::<Vec<_>>(),
            "undocked": self.scripts.iter().filter(|script| self.undocked.contains(&script.uid)).map(|script| script.name.clone()).collect::<Vec<_>>(),
            "find_open": self.tool_panels.find_open,
            "find_floating": self.tool_panels.floating_open(),
            "plots_gallery": self.plots_gallery,
            "active": self.active,
            "var_sel": self.var_sel,
            "vars": self.vars.iter().map(|var| var.name.clone()).collect::<Vec<_>>(),
            "kernels": self.kernels.iter().map(|kernel| json!({
                "name": kernel.name,
                "language": kernel.language,
                "available": kernel.available,
            })).collect::<Vec<_>>(),
            "interactive": self.figwin.interactive.iter().map(|(number, (renderer, html))| {
                (number.to_string(), json!({"renderer": renderer.label(), "bytes": html.len()}))
            }).collect::<serde_json::Map<_, _>>(),
            "web_unavailable": self.web_unavailable,
            "figures": self.figwin.figs.iter().map(|fig| json!({
                "number": fig.number,
                "name": fig.name(),
                "var": fig.var,
                "kind": fig.kind.label(),
                "renderer": fig.renderer.label(),
                "external": fig.external,
                "editable": fig.editable(),
                "has_png": fig.current_render().is_some(),
                "svg_len": fig.current_render().and_then(|render| render.svg.as_ref()).map(|svg| svg.bytes.len()),
                "png_len": fig.current_render().map(|render| render.png.len()),
                "title": fig.title,
                "xlabel": fig.xlabel,
                "ylabel": fig.ylabel,
            })).collect::<Vec<_>>(),
        });
        crate::web::publish_ui_state(&state.to_string());
    }

    /// Recolhe as respostas de plataforma e aplica-as. O desktop não tem nada pendente.
    fn pump_platform(&mut self) {
        self.poll_connection();
        for (id, result) in self.platform.poll() {
            if let Some(action) = self.platform_actions.remove(&id) {
                action(self, result);
                continue;
            }
            let wait = self.platform_wait.remove(&id);
            match (wait, result) {
                (Some(PlatformWait::Environment), crate::platform::PlatformResult::Environment(info)) => {
                    self.apply_environment(info)
                }
                (Some(PlatformWait::ReadState), crate::platform::PlatformResult::State(content)) => {
                    self.apply_saved_state(Ok(content))
                }
                (Some(PlatformWait::ListDir { .. }), crate::platform::PlatformResult::Listed { entries, .. }) => {
                    self.apply_file_listing(entries)
                }
                (Some(PlatformWait::ListDir { revert, .. }), crate::platform::PlatformResult::Error { message, .. }) => {
                    if let Some(previous) = revert {
                        self.cwd = previous;
                        self.refresh_files();
                    }
                    self.toast(message);
                }
                (Some(PlatformWait::Children { path }), crate::platform::PlatformResult::Listed { entries, .. }) => {
                    self.file_view.children.insert(path, Ok(convert_entries(entries)));
                }
                (Some(PlatformWait::Children { path }), crate::platform::PlatformResult::Error { message, .. }) => {
                    self.file_view.children.insert(path, Err(message.clone()));
                    self.toast(message);
                }
                (Some(PlatformWait::ReadFile { path }), crate::platform::PlatformResult::Read { content, .. }) => {
                    self.apply_opened_text(path, content)
                }
                (Some(PlatformWait::ReadFile { path }), crate::platform::PlatformResult::Error { message, .. }) => {
                    self.toast(format!("Não foi possível abrir {}: {message}", path.display()));
                }
                (Some(PlatformWait::WriteFile { uid, sent }), crate::platform::PlatformResult::Written { .. }) => {
                    if let Some(script) = self.scripts.iter_mut().find(|script| script.uid == uid) {
                        if script.text == sent {
                            script.dirty = false;
                        }
                    }
                    self.state_dirty = true;
                    self.refresh_files();
                }
                (Some(PlatformWait::WriteFile { .. }), crate::platform::PlatformResult::Error { message, .. }) => {
                    // o texto do editor nunca é descartado por um erro de disco
                    self.toast(format!("Erro ao salvar: {message}"));
                }
                (Some(PlatformWait::File), result) => {
                    let step = match result {
                        crate::platform::PlatformResult::Error { message, .. } => Err(message),
                        _ => Ok(()),
                    };
                    if self.finish_file_step(step) {
                        self.run_file_job();
                    }
                }
                (Some(PlatformWait::FileStat { source }), result) => {
                    let stat = match result {
                        crate::platform::PlatformResult::Stat { entry, .. } => Ok(entry.is_dir),
                        crate::platform::PlatformResult::Error { message, .. } => Err(message),
                        _ => Err("resposta inesperada ao consultar o item".to_string()),
                    };
                    self.finish_file_stat(source, stat);
                }
                (Some(PlatformWait::Dialog), result) => match result {
                    crate::platform::PlatformResult::Listed { path, entries } => self.dialog_listed(path, entries),
                    crate::platform::PlatformResult::Error { message, .. } => self.dialog_failed(message),
                    _ => {}
                },
                (_, crate::platform::PlatformResult::Error { op, message }) => {
                    self.info(&format!("{op}: {message}"));
                }
                _ => {}
            }
        }
        // Arquivos enviados ou baixados pelo navegador: avisa e relê a pasta.
        for notice in self.platform.take_notices() {
            match notice {
                PlatformNotice::Uploaded { count, failed } => {
                    if count > 0 {
                        self.refresh_files();
                    }
                    if failed.is_empty() {
                        if count > 0 {
                            self.info(&format!("{count} arquivo(s) enviado(s) para a pasta."));
                        }
                    } else {
                        self.toast(format!("{count} arquivo(s) enviado(s); falharam: {}", failed.join(", ")));
                    }
                }
                PlatformNotice::Downloaded { path } => {
                    self.info(&format!("Baixando {}.", path.display()));
                }
                PlatformNotice::ClipboardFailed(message) => {
                    self.toast(format!("Não foi possível copiar: {message}"));
                }
            }
        }
    }

    /// Lê um texto pela plataforma e chama `on_ok` quando o conteúdo chegar.
    /// No desktop responde no mesmo quadro; no navegador a resposta entra em `pump_platform`.
    pub(super) fn read_text_async(&mut self, path: PathBuf, on_ok: impl FnOnce(&mut MATCraft, String) + 'static) {
        match self.platform.read_text(&path) {
            crate::platform::Reply::Ready(Ok(text)) => on_ok(self, text),
            crate::platform::Reply::Ready(Err(error)) => {
                self.toast(format!("Não foi possível ler {}: {error}", path.display()))
            }
            crate::platform::Reply::Pending(id) => {
                self.platform_actions.insert(id, Box::new(move |app, result| match result {
                    crate::platform::PlatformResult::Read { content, .. } => on_ok(app, content),
                    crate::platform::PlatformResult::Error { message, .. } => {
                        app.toast(format!("Não foi possível ler {}: {message}", path.display()))
                    }
                    _ => {}
                }));
            }
        }
    }

    /// Grava um texto pela plataforma e chama `on_ok` quando a gravação terminar.
    pub(super) fn write_text_async(&mut self, path: PathBuf, text: String, on_ok: impl FnOnce(&mut MATCraft) + 'static) {
        match self.platform.write_text(&path, &text) {
            crate::platform::Reply::Ready(Ok(())) => on_ok(self),
            crate::platform::Reply::Ready(Err(error)) => {
                self.toast(format!("Não foi possível gravar {}: {error}", path.display()))
            }
            crate::platform::Reply::Pending(id) => {
                self.platform_actions.insert(id, Box::new(move |app, result| match result {
                    crate::platform::PlatformResult::Written { .. } => on_ok(app),
                    crate::platform::PlatformResult::Error { message, .. } => {
                        app.toast(format!("Não foi possível gravar {}: {message}", path.display()))
                    }
                    _ => {}
                }));
            }
        }
    }

    /// Lista de uma pasta recebida do servidor, já no formato usado pelo painel Files.
    fn apply_file_listing(&mut self, entries: Vec<crate::platform::Entry>) {
        self.files = convert_entries(entries);
        self.file_view.children.clear();
        let visible: std::collections::HashSet<PathBuf> = self.files.iter().map(|entry| entry.path.clone()).collect();
        self.file_selection.retain(|path| visible.contains(path));
        self.file_view.last_refresh = Some(Instant::now());
        // a abertura no navegador termina quando a pasta do projeto aparece
        self.boot = Boot::Ready;
    }

    /// Há um seletor de arquivos: o nativo no desktop e o desenhado no egui no navegador.
    pub(super) fn dialogs_ok(&self) -> bool {
        self.caps.files
    }

    pub(super) fn open_external_ok(&self) -> bool {
        self.caps.open_external
    }

    pub(super) fn terminal_ok(&self) -> bool {
        self.caps.terminal
    }

    pub(super) fn git_ok(&self) -> bool {
        self.caps.git
    }

    fn continue_close_scripts(&mut self) {
        while let Some(i) = self.close_queue.pop() {
            if self.scripts[i].dirty {
                self.confirm_close = Some(i);
                return;
            }
            self.close_script(i);
        }
    }

    fn close_script(&mut self, i: usize) {
        self.state_dirty = true;
        let script = self.scripts.remove(i);
        if let Some(ctx) = &self.ctx_handle {
            let fold_id = egui::Id::new(("script", script.uid)).with("folds");
            ctx.data_mut(|data| data.remove::<editor::folding::Folds>(fold_id));
        }
        if let Some(path) = script.path {
            self.closed_files.retain(|entry| entry != &path);
            if self.closed_files.len() == 20 {
                self.closed_files.remove(0);
            }
            self.closed_files.push(path);
        }
        self.undocked.remove(&script.uid);
        self.bookmarks.remove(&script.uid);
        self.doc = match &self.doc {
            Doc::Script(active) if *active == i => Doc::Script(i.min(self.scripts.len().saturating_sub(1))),
            Doc::Script(active) if *active > i => Doc::Script(*active - 1),
            other => other.clone(),
        };
    }

    fn edit_lines(&mut self, action: Action) {
        let Some(i) = self.cur_script() else { return };
        let s = &mut self.scripts[i];
        let (a, b) = (s.sel.0.min(s.sel.1), s.sel.0.max(s.sel.1));
        let (la, lb) = (editor::line_of(&s.text, a), editor::line_of(&s.text, b));
        let text = match action {
            Action::Comment => editor::toggle_comment(&s.text, la, lb, s.lang),
            Action::SetComment(comment) => editor::set_comment(&s.text, la, lb, s.lang, Some(comment)),
            Action::Indent(outdent) => editor::indent(&s.text, la, lb, outdent),
            Action::SmartIndent => editor::smart_indent(&s.text, la, lb, s.lang),
            _ => return,
        };
        if text == s.text { return; }
        s.text = text;
        s.dirty = true;
        let (st, en) = (editor::line_start_char(&s.text, la), editor::line_start_char(&s.text, lb + 1).saturating_sub(1));
        s.sel = (st, en.max(st));
        let uid = s.uid;
        set_cursor(&self.bridge_ctx(), uid, st, en.max(st));
    }

    fn submit_command(&mut self, c: String) {
        let c = c.trim_end().to_string();
        if c.trim().is_empty() {
            return;
        }
        if self.history.last() != Some(&c) {
            self.history.push(c.clone());
        }
        self.hist_pos = None;
        let octave = self.active.as_deref().is_some_and(|kernel| self.kernel_is_octave(kernel));
        // comandos do próprio ambiente, como no MATLAB
        match c.trim() {
            "clc" => {
                self.clear_command_window();
                return;
            }
            "clear" | "clear all" | "clearvars" if !octave && self.active_lang() != Lang::R => {
                self.console.push(Line { kind: LineKind::Prompt, text: format!("{} {c}", self.active_lang().prompt()), run: None });
                self.clear_workspace();
                return;
            }
            _ => {}
        }
        let echo = crate::repl::echo(self.active_lang(), &c);
        self.run_active(&c, Some(echo));
    }

    /// `-logfile`: copia para o arquivo as linhas que apareceram na Command Window desde a última vez.
    pub(super) fn mirror_log(&mut self) {
        if self.log.is_none() {
            return;
        }
        // O console pode ser limpo (`clear`) ou cortado: nesse caso recomeça-se a contagem.
        if self.console.len() < self.logged {
            self.logged = 0;
        }
        if self.console.len() == self.logged {
            return;
        }
        let mut text = String::new();
        for line in &self.console[self.logged..] {
            text.push_str(&line.text);
            if !text.ends_with('\n') {
                text.push('\n');
            }
        }
        if let Some(file) = self.log.as_mut() {
            use std::io::Write;
            let _ = file.write_all(text.as_bytes());
            let _ = file.flush();
        }
        self.logged = self.console.len();
    }

    fn save_state(&self) {
        if self.screenshot.is_some() {
            return;
        }
        // `MATCRAFT_LAYOUT` é só para conferir os layouts: não estraga o estado guardado.
        if crate::app_env::var_os("MATCRAFT_LAYOUT").is_some() {
            return;
        }
        let mut dock = self.dock.clone();
        if self.sidebar_history {
            dock.hide(Panel::History);
            if let Some((index, zone)) = self.sidebar_history_origin {
                dock.slots.insert(index.min(dock.slots.len()), (zone, Panel::History));
            }
        }
        for (&panel, &zone) in &self.detached_panels {
            dock.place(panel, zone);
        }
        let s = Saved {
            cwd: Some(self.cwd.clone()),
            kernel: self.active.clone(),
            preset: self.preset,
            dock,
            dock_sizes: self.dock_sizes.clone(),
            window: self.window,
            history: self.history.iter().rev().take(500).rev().cloned().collect(),
            history_marks: {
                let offset = self.history.len().saturating_sub(500);
                self.history_marks.range(offset..).map(|(&index, mark)| (index - offset, mark.clone())).collect()
            },
            favorites: self.favorites.clone(),
            named_layouts: self.named_layouts.clone(),
            skip_clear_console_prompt: self.skip_clear_console_prompt,
            skip_delete_workspace_prompt: self.skip_delete_workspace_prompt,
            panel_headers_on_hover: self.panel_headers_on_hover,
            pinned_folders: self.pinned_folders.clone(),
            font: Some(self.font_size),
            // No desktop o estado é o mesmo de sempre; só a web precisa dos documentos abertos
            // para a página recarregada voltar ao mesmo sítio.
            open_files: if self.platform.is_web() {
                self.scripts
                    .iter()
                    .map(|script| SavedFile {
                        path: script.path.clone(),
                        name: script.name.clone(),
                        text: script.text.clone(),
                        dirty: script.dirty,
                        ext: script.lang.ext().to_string(),
                    })
                    .collect()
            } else {
                Vec::new()
            },
            active_doc: if self.platform.is_web() {
                match self.doc {
                    Doc::Script(i) if i < self.scripts.len() => Some(i),
                    _ if !self.scripts.is_empty() => Some(0),
                    _ => None,
                }
            } else {
                None
            },
        };
        let mut bytes = serde_json::to_vec_pretty(&s).unwrap_or_default();
        if bytes.is_empty() {
            bytes = b"{}".to_vec();
        }
        // No desktop grava no `state.json`; no navegador o servidor guarda o estado da web.
        let _ = self.platform.write_state(&String::from_utf8_lossy(&bytes));
    }
}

fn convert_entries(entries: Vec<crate::platform::Entry>) -> Vec<FileEntry> {
    entries
        .into_iter()
        .map(|entry| FileEntry {
            path: entry.path,
            name: entry.name,
            is_dir: entry.is_dir,
            expandable: entry.expandable,
            size: entry.size,
            modified: entry.modified,
        })
        .collect()
}

fn pend_none(runs: &HashMap<String, String>, k: &str) -> bool {
    !runs.values().any(|x| x == k)
}


/// Põe o cursor de um campo de texto (identificado por `id`) na posição `at`, em caracteres.
fn set_text_cursor(ctx: &egui::Context, id: egui::Id, at: usize) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(at))));
    state.store(ctx, id);
}

fn set_cursor(ctx: &egui::Context, uid: u64, a: usize, b: usize) {
    let id = egui::Id::new(("script", uid));
    ctx.data_mut(|data| data.remove::<editor::folding::Folds>(id.with("folds")));
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(a), CCursor::new(b))));
    state.store(ctx, id);
}

impl MATCraft {
    /// Título da janela/aba e aviso ao fechar a página. No desktop só o título muda.
    fn sync_window_state(&mut self, ctx: &egui::Context) {
        if !self.platform.is_web() {
            ctx.input(|input| self.window.capture(input));
        }
        let unsaved = self.scripts.iter().any(|script| script.dirty);
        if unsaved != self.unsaved_guard {
            self.unsaved_guard = unsaved;
            self.platform.set_unsaved(unsaved);
        }
        let title = match self.cur_script() {
            Some(i) => {
                let script = &self.scripts[i];
                format!("{}{} — MATCraft", script.name, if script.dirty { " *" } else { "" })
            }
            None => "MATCraft".to_string(),
        };
        if title != self.window_title {
            self.window_title = title.clone();
            self.platform.set_title(ctx, &title);
        }
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let family = "Liberation Sans";
    let data = egui::FontData::from_static(include_bytes!("../assets/fonts/LiberationSans-Regular.ttf"));
    fonts.font_data.insert(family.to_owned(), data.into());
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, family.to_owned());
    ctx.set_fonts(fonts);

    ctx.options_mut(|options| options.zoom_with_keyboard = false);
    ctx.set_visuals(egui::Visuals::light());
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(6.0, 4.0);
        s.spacing.button_padding = vec2(6.0, 2.0);
        s.visuals.panel_fill = BG;
        s.visuals.window_fill = PANEL_HEAD;
        s.visuals.extreme_bg_color = Color32::WHITE;
        s.visuals.selection.bg_fill = SELECT;
        s.visuals.selection.stroke = Stroke::new(1.0_f32, CONTEXT_BLUE);
        s.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        s.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        s.visuals.window_corner_radius = egui::CornerRadius::same(4);
        s.visuals.menu_corner_radius = egui::CornerRadius::ZERO;
        s.visuals.popup_shadow = egui::Shadow::NONE;
        s.visuals.widgets.inactive.weak_bg_fill = PANEL_HEAD;
        s.visuals.widgets.hovered.weak_bg_fill = SELECT;
        s.visuals.widgets.active.weak_bg_fill = SELECT;
        s.visuals.widgets.noninteractive.bg_stroke.color = BORDER;
        for (t, size) in [
            (egui::TextStyle::Body, 12.5),
            (egui::TextStyle::Button, 12.5),
            (egui::TextStyle::Small, 10.5),
            (egui::TextStyle::Monospace, 13.0),
            (egui::TextStyle::Heading, 16.0),
        ] {
            if let Some(f) = s.text_styles.get_mut(&t) {
                f.size = size;
            }
        }
    });
}

/// Quantos valores o renderizador de gráficos lê da variável (linhas × colunas da fatia).
/// 400 pontos dão um traço suave; 120 colunas bastam para um mapa de calor legível.
/// Janela de valores lida para a janela Figures (o máximo que a fatia aceita por pedido).
const FIG_ROWS: u64 = 1000;
const FIG_COLS: u64 = 200;

/// O kernel reclamou de uma biblioteca de gráficos que não existe (e não de um erro do usuário)?
pub(crate) fn missing_plot_library(content: &serde_json::Value) -> bool {
    let ename = content["ename"].as_str().unwrap_or_default().to_lowercase();
    let mut texto = content["evalue"].as_str().unwrap_or_default().to_lowercase();
    if let Some(tb) = content["traceback"].as_array() {
        for l in tb {
            if let Some(s) = l.as_str() {
                texto.push('\n');
                texto.push_str(&s.to_lowercase());
            }
        }
    }
    // Marcas de "esta biblioteca de gráficos não está instalada", nas três linguagens.
    let marcas = [
        "no module named 'matplotlib'",
        "no module named 'numpy'",
        "no package called 'ggplot2'",
        "no package called 'png'",
        "package plots not found",
        "package cairomakie not found",
        "package wglmakie not found",
        "cairomakie not found in current path",
        "plots not found",
        "matplotlib",
        "without graphics support",
    ];
    marcas.iter().any(|m| texto.contains(m))
        || (ename == "modulenotfounderror" && texto.contains("matplotlib"))
}
