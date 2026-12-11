// SPDX-License-Identifier: AGPL-3.0-or-later
//! Janela "Figures": abre ao escolher um gráfico no PLOTS e tem o seu próprio ribbon
//! (FIGURE, FORMAT, TOOLS, LAYOUT), as abas "Figure N" e o desenho editável. As janelas
//! "Basic Fitting" e "Data Statistics" abrem a partir do TOOLS.

use super::plot_browser::{self, Action as BrowserAction, BrowserItem as BrowserKey, Objects};
use super::*;
use crate::figure::{self, Annot, Colormap, Dash, Fig, FigData, FigKind, FigLayout, FigureRenderer, FitKind, Marker, Pick, TextAlign};
use egui::{Painter, Pos2, Rect, StrokeKind, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum FigTab {
    Figure,
    Format,
    Tools,
    Layout,
    Camera,
}

#[derive(Clone, Debug)]
pub(super) enum Capture {
    Export { number: usize, setup: ExportSetup, path: Option<PathBuf> },
    Clipboard,
    Print,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExportFormat {
    Png,
    Jpeg,
    Svg,
    Pdf,
}

impl ExportFormat {
    const ALL: [Self; 4] = [Self::Png, Self::Jpeg, Self::Svg, Self::Pdf];

    fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Svg => "SVG",
            Self::Pdf => "PDF",
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Svg => "svg",
            Self::Pdf => "pdf",
        }
    }

    fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Svg => "image/svg+xml",
            Self::Pdf => "application/pdf",
        }
    }

    fn unavailable(self, fig: &Fig) -> Option<&'static str> {
        match self {
            Self::Svg if !fig.current_render().is_some_and(|render| render.svg.is_some()) => {
                Some("O render atual não fornece SVG vetorial.")
            }
            Self::Pdf if !fig.current_render().is_some_and(|render| render.svg.is_some()) => {
                Some("O render atual não fornece vetor para exportar como PDF.")
            }
            Self::Pdf => Some("A conversão SVG → PDF requer a feature pdf-write-svg do Craft."),
            Self::Jpeg if !image::ImageFormat::Jpeg.writing_enabled() => {
                Some("A exportação JPEG requer a feature jpeg da biblioteca image.")
            }
            Self::Png | Self::Jpeg if fig.renderer == FigureRenderer::WGLMakie => {
                Some("O render interativo não fornece imagem estática. Selecione Rust.")
            }
            Self::Png | Self::Jpeg if fig.renderer != FigureRenderer::Rust && fig.current_render().is_none() => {
                Some("Aguarde o render atual ficar pronto para exportação.")
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ExportSetup {
    width: u32,
    height: u32,
    dpi: u16,
    format: ExportFormat,
    background: Color32,
    transparent: bool,
}

impl ExportSetup {
    fn background(self) -> Option<Color32> {
        (!self.transparent || self.format == ExportFormat::Jpeg).then_some(self.background)
    }
}

fn export_file_name(number: usize, setup: ExportSetup) -> String {
    format!("figure{number}.{}", setup.format.extension())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ColorTarget {
    Fill,
    Edge,
}

/// Pedido de dados ao kernel para uma figura (novo gráfico, Reuse Figure ou Data Linking).
pub(super) struct FigJob {
    pub var: String,
    pub kind: FigKind,
    /// número da figura a atualizar; `None` cria uma nova
    pub target: Option<usize>,
    pub refresh: bool,
    pub kernel_render: Option<(String, crate::lang::Lang)>,
}

pub(super) struct FigWin {
    pub open: bool,
    pub figs: Vec<Fig>,
    pub cur: usize,
    pub next_number: usize,
    pub tab: FigTab,
    pub reuse: bool,
    pub plot_edit: bool,
    pub pick: Option<Pick>,
    pub editing: Option<(Annot, String, bool)>,
    pub layout: FigLayout,
    pub tiled: bool,
    pub color_popup: Option<ColorTarget>,
    pub recent: Vec<Color32>,
    pub fitting_open: bool,
    pub fit_tab: usize,
    pub interp: String,
    pub stats_open: bool,
    pub colormap_open: bool,
    pub props_open: bool,
    pub show_code: bool,
    pub generated: Option<String>,
    pub capture: Option<Capture>,
    pub capture_sent: bool,
    export_setup: Option<(usize, ExportSetup)>,
    export_black: Option<image::RgbaImage>,
    capture_slot: Option<std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>>>,
    capture_image: Option<std::sync::Arc<egui::ColorImage>>,
    capture_started: Option<Instant>,
    pub camera: bool,
    pub show_ribbon: bool,
    undo: Vec<(usize, Fig, Objects)>,
    redo: Vec<(usize, Fig, Objects)>,
    browser: std::collections::HashMap<usize, Objects>,
    browser_selection: Option<(usize, BrowserKey)>,
    render_textures: std::collections::HashMap<usize, (u64, egui::TextureHandle, [usize; 2])>,
    render_inputs: std::collections::HashMap<usize, figure::FigureRenderInputs>,
    render_requests: std::collections::HashMap<usize, Instant>,
    pub save_menu: bool,
    pub dots_menu: bool,
    pub axes_menu: bool,
    pub theme_menu: bool,
    pub drag_last: Option<Pos2>,
    /// para conferir a janela com --screenshot: desenhada dentro da janela principal
    pub embedded: bool,
    /// figuras exibidas no modo interativo (Plotly): número da figura -> HTML
    pub interactive: std::collections::BTreeMap<usize, (FigureRenderer, String)>,
    /// figuras interativas cujas propriedades mudaram: aplicar ao vivo / gerar de novo
    pub interactive_live: std::collections::BTreeSet<usize>,
    pub interactive_regen: std::collections::BTreeSet<usize>,
}

impl Default for FigWin {
    fn default() -> Self {
        FigWin {
            open: false,
            figs: vec![],
            cur: 0,
            next_number: 1,
            tab: FigTab::Figure,
            reuse: true,
            plot_edit: false,
            pick: None,
            editing: None,
            layout: FigLayout::default(),
            tiled: false,
            color_popup: None,
            recent: vec![],
            fitting_open: false,
            fit_tab: 0,
            interp: String::new(),
            stats_open: false,
            colormap_open: false,
            props_open: false,
            show_code: false,
            generated: None,
            capture: None,
            capture_sent: false,
            export_setup: None,
            export_black: None,
            capture_slot: None,
            capture_image: None,
            capture_started: None,
            camera: false,
            show_ribbon: true,
            undo: vec![],
            redo: vec![],
            browser: Default::default(),
            browser_selection: None,
            render_textures: std::collections::HashMap::new(),
            render_inputs: std::collections::HashMap::new(),
            render_requests: std::collections::HashMap::new(),
            save_menu: false,
            dots_menu: false,
            axes_menu: false,
            theme_menu: false,
            drag_last: None,
            embedded: false,
            interactive: std::collections::BTreeMap::new(),
            interactive_live: Default::default(),
            interactive_regen: Default::default(),
        }
    }
}

impl FigWin {
    pub(super) fn collect_capture_screenshot(&mut self, _ctx: &egui::Context) {
        // No 0.37 a captura chega por `ScreenshotCallback`, que deposita a imagem no slot.
        let Some(slot) = self.capture_slot.as_ref() else { return };
        let image = slot.lock().ok().and_then(|mut guard| guard.take());
        if image.is_some() {
            self.capture_image = image;
        }
    }

    fn reset_capture_request(&mut self) {
        self.capture_sent = false;
        self.capture_slot = None;
        self.capture_image = None;
        self.capture_started = None;
    }

    pub fn fig(&self) -> Option<&Fig> {
        self.figs.get(self.cur)
    }

    pub fn fig_mut(&mut self) -> Option<&mut Fig> {
        self.figs.get_mut(self.cur)
    }

    /// Acrescenta uma figura que só mostra a imagem produzida pelo código do usuário; devolve o número dela.
    #[cfg(test)]
    pub fn add_image(&mut self, label: &str, png: Vec<u8>) -> Result<usize, String> {
        self.add_image_output(label, png, false)
    }

    pub(super) fn add_image_output(&mut self, label: &str, bytes: Vec<u8>, svg: bool) -> Result<usize, String> {
        let number = self.next_number;
        let fig = Fig::from_image_output(number, label, bytes, svg)?;
        self.next_number += 1;
        self.figs.push(fig);
        self.cur = self.figs.len() - 1;
        self.pick = None;
        self.open = true;
        self.remember_render_inputs(number);
        Ok(number)
    }

    /// Seleciona a figura de número `number` e abre a janela; `false` se ela já foi fechada.
    pub fn show_number(&mut self, number: usize) -> bool {
        let Some(i) = self.figs.iter().position(|fig| fig.number == number) else { return false };
        self.cur = i;
        self.pick = None;
        self.open = true;
        true
    }

    pub fn plot_target(&self) -> Option<usize> {
        // "Reuse Figure" troca os dados da figura atual, mas uma imagem do código (sem modelo de
        // dados) não tem o que reutilizar: um plot novo tem de criar uma figura editável.
        if self.reuse {
            self.fig().filter(|fig| !fig.external || fig.kernel_ref.is_some()).map(|fig| fig.number)
        } else {
            None
        }
    }

    #[cfg(test)]
    fn render_texture(&mut self, ctx: &egui::Context, fig: &Fig) -> Option<(egui::TextureHandle, [usize; 2])> {
        self.render_texture_in(ctx, fig, None)
    }

    fn render_texture_in(&mut self, ctx: &egui::Context, fig: &Fig, area: Option<Rect>) -> Option<(egui::TextureHandle, [usize; 2])> {
        if fig.renderer == FigureRenderer::Rust {
            return None;
        }
        let rendered = fig.last_render.as_ref()?;
        let size = rendered.svg.as_ref().map_or(rendered.size, |svg| {
            let bounds = area.map_or(RENDER_BOX, |rect| rect.size() * ctx.pixels_per_point());
            let limit = ctx.input(|input| input.max_texture_side).min(4096) as f32;
            svg.fit_size([bounds.x.clamp(1.0, limit), bounds.y.clamp(1.0, limit)])
        });
        if let Some((revision, texture, cached_size)) = self.render_textures.get(&fig.number) {
            if *revision == rendered.revision && *cached_size == size {
                return Some((texture.clone(), size));
            }
        }
        let color_image = if let Some(svg) = &rendered.svg {
            let pixels = svg.render(size)?;
            egui::ColorImage::from_rgba_premultiplied(size, pixels.data())
        } else {
            egui::ColorImage::from_rgba_unmultiplied(size, rendered.rgba.as_slice())
        };
        let texture = ctx.load_texture(format!("kernel-figure-{}", fig.number), color_image, egui::TextureOptions::LINEAR);
        self.render_textures.insert(fig.number, (rendered.revision, texture.clone(), size));
        Some((texture, size))
    }

    fn project_browser(&self, fig: &mut Fig) -> Option<Vec<usize>> {
        if self.interactive.contains_key(&fig.number) {
            return None;
        }
        self.browser.get(&fig.number)?.project(fig)
    }

    /// Guarda o estado da figura atual antes de uma mudança (para Undo).
    pub fn checkpoint(&mut self) {
        if let Some(f) = self.figs.get(self.cur) {
            let objects = self.browser.get(&f.number).cloned().unwrap_or_default();
            self.undo.push((self.cur, f.clone(), objects));
            if self.undo.len() > 60 {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
    }

    pub fn detect_render_changes(&mut self) {
        let mut active = std::collections::HashSet::with_capacity(self.figs.len());
        for fig in &mut self.figs {
            active.insert(fig.number);
            let inputs = fig.render_inputs();
            if self.interactive.get(&fig.number).is_some_and(|(renderer, _)| *renderer == FigureRenderer::PlotsJl) {
                if let Some(previous) = self.render_inputs.get(&fig.number).filter(|previous| *previous != &inputs) {
                    if previous.without_live() != inputs.without_live() {
                        self.interactive_regen.insert(fig.number);
                    } else {
                        self.interactive_live.insert(fig.number);
                    }
                }
            }
            if fig.renderer == FigureRenderer::Rust || !fig.editable() {
                self.render_requests.remove(&fig.number);
            } else if self.render_inputs.get(&fig.number).is_some_and(|previous| previous != &inputs) {
                // crate::plog!("detect", "mudança detectada e render enfileirado: {}", fig.debug_line());
                fig.invalidate_render();
                self.render_requests.insert(fig.number, Instant::now());
            }
            self.render_inputs.insert(fig.number, inputs);
        }
        self.render_inputs.retain(|number, _| active.contains(number));
        self.render_requests.retain(|number, _| active.contains(number));
    }

    pub fn select_renderer(&mut self, figure_number: usize, renderer: FigureRenderer) {
        let Some(fig) = self.figs.iter_mut().find(|fig| fig.number == figure_number) else {
            return;
        };
        // crate::plog!("renderer", "select_renderer fig#{figure_number} -> {renderer:?} (antes: {})", fig.debug_line());
        if self.interactive.get(&figure_number).is_some_and(|(old, _)| *old != renderer && (*old == FigureRenderer::WGLMakie || renderer == FigureRenderer::WGLMakie)) {
            self.interactive.remove(&figure_number);
        }
        fig.renderer = renderer;
        fig.invalidate_render();
        let inputs = fig.render_inputs();
        self.render_inputs.insert(figure_number, inputs);
        if renderer == FigureRenderer::Rust {
            self.render_requests.remove(&figure_number);
        } else {
            self.render_requests.insert(figure_number, Instant::now());
        }
    }

    #[cfg(test)]
    pub fn take_render_requests(&mut self) -> Vec<usize> {
        let mut requests: Vec<_> = self.render_requests.drain().map(|(number, _)| number).collect();
        requests.sort_unstable();
        requests
    }

    pub fn ready_render_request(&self, now: Instant, debounce: Duration) -> Option<usize> {
        self.render_requests
            .iter()
            .filter(|(_, requested_at)| now.saturating_duration_since(**requested_at) >= debounce)
            .min_by_key(|(_, requested_at)| **requested_at)
            .map(|(number, _)| *number)
    }

    pub fn has_render_requests(&self) -> bool {
        !self.render_requests.is_empty()
    }

    pub fn remove_render_request(&mut self, figure_number: usize) {
        self.render_requests.remove(&figure_number);
    }

    pub(super) fn remember_render_inputs(&mut self, figure_number: usize) {
        // crate::plog!("remember", "remember_render_inputs fig#{figure_number} (apaga pedido pendente: {})", self.render_requests.contains_key(&figure_number));
        if let Some(fig) = self.figs.iter().find(|fig| fig.number == figure_number) {
            let inputs = fig.render_inputs();
            if self.interactive.get(&figure_number).is_some_and(|(renderer, _)| *renderer == FigureRenderer::PlotsJl) && self.render_inputs.get(&figure_number).is_some_and(|previous| previous.without_live() != inputs.without_live()) {
                self.interactive_regen.insert(figure_number);
            }
            self.render_inputs.insert(figure_number, inputs);
        }
        self.render_requests.remove(&figure_number);
    }

    fn undo_step(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        if let Some((i, f, objects)) = from.pop() {
            if let Some(slot) = self.figs.get_mut(i) {
                let previous = self.browser.insert(f.number, objects).unwrap_or_default();
                to.push((i, std::mem::replace(slot, f), previous));
                self.pick = None;
                self.browser_selection = None;
                self.cur = i;
            }
        }
    }

    /// Estado de todas as figuras, para o log de diagnóstico.
    #[allow(dead_code)]
    pub fn debug_state(&self) -> String {
        let figs: Vec<String> = self.figs.iter().map(|f| f.debug_line()).collect();
        format!(
            "open={} reuse={} cur={} next_number={} requests={:?} textures={:?} figs=[{}]",
            self.open, self.reuse, self.cur, self.next_number,
            self.render_requests.keys().collect::<Vec<_>>(),
            self.render_textures.iter().map(|(n, (r, _, _))| (n, r)).collect::<Vec<_>>(),
            figs.join(" | ")
        )
    }

    /// Cria uma figura nova (New Figure) ou troca os dados da atual (Reuse Figure).
    pub fn place(&mut self, var: &str, kind: FigKind, data: FigData, target: Option<usize>) -> usize {
        // crate::plog!("place", "var={var} kind={kind:?} target={target:?} dados={}x{} antes: {}", data.nrows(), data.ncols(), self.debug_state());
        if let Some(n) = target {
            if let Some(i) = self.figs.iter().position(|f| f.number == n) {
                self.cur = i;
                self.checkpoint();
                self.browser.remove(&n);
                self.browser_selection = None;
                self.figs[i].set_data(var, kind, data);
                // crate::plog!("place", "reuso da fig#{n}: {}", self.figs[i].debug_line());
                // Sem `remember_render_inputs`: se a figura usa um motor do kernel, `detect_render_changes`
                // percebe a mudança de tipo/dados e enfileira a nova renderização. Quem renderiza na hora
                // (caminho do kernel em `UiEvent::PlotData`) chama `remember_render_inputs` depois.
                return i;
            }
        }
        let n = self.next_number;
        self.next_number += 1;
        self.figs.push(Fig::new(n, var, kind, data));
        self.cur = self.figs.len() - 1;
        // crate::plog!("place", "figura nova: {}", self.figs[self.cur].debug_line());
        self.remember_render_inputs(n);
        self.cur
    }

    /// Fecha todas as figuras e esquece tudo o que estava preso aos números delas.
    pub fn clear_all(&mut self) {
        self.interactive.clear();
        self.interactive_live.clear();
        self.interactive_regen.clear();
        // crate::plog!("close", "clear_all: {}", self.debug_state());
        self.figs.clear();
        self.browser.clear();
        self.browser_selection = None;
        self.render_textures.clear();
        self.render_inputs.clear();
        self.render_requests.clear();
        self.undo.clear();
        self.redo.clear();
        self.cur = 0;
        self.pick = None;
        self.editing = None;
        self.open = false;
        self.fitting_open = false;
        self.stats_open = false;
        self.next_number = 1;
    }

    pub fn close(&mut self, i: usize) {
        // crate::plog!("close", "close({i}): {}", self.debug_state());
        if i < self.figs.len() {
            let number = self.figs[i].number;
            self.browser.remove(&number);
            self.browser_selection = None;
            self.interactive.remove(&number);
            self.interactive_live.remove(&number);
            self.interactive_regen.remove(&number);
            self.render_textures.remove(&self.figs[i].number);
            self.render_inputs.remove(&number);
            self.render_requests.remove(&number);
            self.figs.remove(i);
            self.undo.retain(|(k, _, _)| *k != i);
            self.redo.retain(|(k, _, _)| *k != i);
            for (k, _, _) in self.undo.iter_mut().chain(self.redo.iter_mut()) {
                if *k > i {
                    *k -= 1;
                }
            }
            self.cur = self.cur.min(self.figs.len().saturating_sub(1));
            self.pick = None;
            self.editing = None;
        }
        if self.figs.is_empty() {
            self.open = false;
            self.fitting_open = false;
            self.stats_open = false;
            self.next_number = 1;
        }
    }
}

const FIG_HEADER: Color32 = Color32::from_rgb(0x00, 0x3e, 0x74);
const FIG_TABS: Color32 = Color32::from_rgb(0x00, 0x72, 0xbd);
const SEL_BLUE: Color32 = Color32::from_rgb(0x00, 0x72, 0xbd);

// ─── Dimensões do desenho da própria janela Figures (§5.4) ───────────────────
// Cada número abaixo é um tamanho do desenho deste componente: fica nomeado e
// documentado aqui, e o código pede o papel em vez do literal.

/// Altura da faixa do ribbon (FIGURE/FORMAT/TOOLS/LAYOUT/CAMERA).
const RIBBON_H: f32 = 94.0;
/// Altura da barra de abas dos ribbons.
const TABS_BAR_H: f32 = 28.0;
/// Altura da barra de abas das figuras ("Figure 1", …).
const DOC_TABS_H: f32 = 23.0;
/// Altura da barra de ferramentas do canvas interativo.
const CANVAS_TOOLBAR_H: f32 = 26.0;
/// Altura do botão grande, de duas linhas, do ribbon.
const FIG_BUTTON_H: f32 = 74.0;
/// Altura dos botões pequenos de duas colunas ("Copy Figure", "Print", …).
const SMALL_BUTTON_H: f32 = 22.0;
/// Folga à direita do rótulo nos botões pequenos (ícone + respiro).
const SMALL_BUTTON_EXTRA_W: f32 = 28.0;
/// Tamanho mínimo da janela Figures quando é uma janela do egui.
const FIGURE_MIN_SIZE: Vec2 = vec2(700.0, 560.0);
/// Caixa quadrada do render quando o SVG não recebe uma área.
const RENDER_BOX: Vec2 = vec2(1600.0, 1600.0);
/// Caixa do pictograma grande desenhado nos botões do ribbon.
const ICON_SLOT: Vec2 = vec2(24.0, 24.0);
/// Caixa do pictograma pequeno desenhado ao lado do rótulo.
const ICON_SMALL: Vec2 = vec2(16.0, 16.0);
/// Caixa de uma amostra de cor da paleta padrão.
const COLOUR_SWATCH: Vec2 = vec2(24.0, 24.0);
/// Caixa do botão de alinhamento do título (esquerda/centro/direita).
const ALIGN_BUTTON: Vec2 = vec2(22.0, 20.0);
/// Caixa de um ícone de acção do canto direito do ribbon.
const RIBBON_ICON: Vec2 = vec2(20.0, 20.0);
/// Caixa do botão de recolher o ribbon, no canto inferior direito.
const RIBBON_COLLAPSE: Vec2 = vec2(14.0, 12.0);
/// Recuo do conteúdo do ribbon dentro da sua faixa.
const RIBBON_INSET: Vec2 = vec2(4.0, 2.0);
/// Altura da marca azul que assinala a aba activa.
const TAB_MARK_H: f32 = 3.0;
/// Caixa dos três pontos que abrem o menu das figuras.
const DOC_MENU_DOTS: Vec2 = vec2(16.0, 18.0);
/// Caixa do botão de cor de preenchimento/borda.
const COLOUR_CHIP: Vec2 = vec2(108.0, 24.0);
/// Barra da amostra de cor dentro do botão Fill/Edge Color.
const COLOUR_CHIP_BAR: Vec2 = vec2(14.0, 4.0);
/// Papel desenhado dentro do botão Fill/Edge Color.
const COLOUR_CHIP_PAPER: Vec2 = vec2(12.0, 9.0);
/// Caixa da pré-visualização de cor do popup de cores.
const COLOUR_PREVIEW: Vec2 = vec2(206.0, 30.0);
/// Caixa de uma linha do Colormap Editor.
const COLORMAP_ROW: Vec2 = vec2(180.0, 18.0);
/// Caixa do campo de edição inline de título e rótulos.
const LABEL_EDIT: Vec2 = vec2(210.0, 22.0);
/// Caixa por omissão do mesmo campo quando o rótulo não tem geometria.
const LABEL_EDIT_DEFAULT: Vec2 = vec2(200.0, 22.0);
/// Caixa dos três pontos que abrem a barra de ferramentas dos eixos.
const AXES_DOTS: Vec2 = vec2(22.0, 14.0);
/// Caixa do ponto de dados desenhado sobre o render externo.
const LINE_POINT: Vec2 = vec2(5.0, 5.0);
/// Caixa da alça de redimensionar os eixos.
const RESIZE_HANDLE: Vec2 = vec2(7.0, 7.0);
/// Largura máxima do gráfico de resíduos do Basic Fitting.
const RESIDUAL_PLOT_MAX_W: f32 = 400.0;
/// Altura do gráfico de resíduos do Basic Fitting.
const RESIDUAL_PLOT_H: f32 = 60.0;
/// Deslocamento do rótulo dentro de uma figura em mosaico.
const TILE_LABEL: Vec2 = vec2(6.0, 4.0);
/// Deslocamento vertical dos menus que abrem abaixo do seu botão.
const MENU_DROP: Vec2 = vec2(0.0, 2.0);
/// Deslocamento do menu de figuras para a esquerda do botão.
const MENU_DROP_LEFT: Vec2 = vec2(-150.0, 2.0);
/// Deslocamento horizontal do texto da dica de dados.
const DATATIP_DX: f32 = 8.0;
/// Deslocamento vertical do texto da dica de dados.
const DATATIP_DY: f32 = 12.0;
/// Respiro à volta do texto da dica de dados.
const DATATIP_PAD: Vec2 = vec2(10.0, 6.0);
/// Deslocamento do texto dentro da caixa da dica de dados.
const DATATIP_TEXT: Vec2 = vec2(5.0, 3.0);

// Geometria dos pictogramas desenhados à mão no ribbon.

/// Deslocamento da folha de trás no ícone "Copy Figure".
const COPY_BACK: Vec2 = vec2(1.0, 1.0);
/// Deslocamento da folha da frente no ícone "Copy Figure".
const COPY_FRONT: Vec2 = vec2(5.0, 5.0);
/// Tamanho de cada folha no ícone "Copy Figure".
const COPY_SHEET: Vec2 = vec2(9.0, 10.0);
/// Deslocamento do tampo no ícone "Print".
const PRINT_TOP: Vec2 = vec2(4.0, 1.0);
/// Tamanho do tampo e do papel no ícone "Print".
const PRINT_SHEET: Vec2 = vec2(8.0, 5.0);
/// Deslocamento do corpo no ícone "Print".
const PRINT_BODY: Vec2 = vec2(1.0, 6.0);
/// Tamanho do corpo no ícone "Print".
const PRINT_BODY_SIZE: Vec2 = vec2(14.0, 6.0);
/// Deslocamento do papel de saída no ícone "Print".
const PRINT_OUT: Vec2 = vec2(4.0, 10.0);
/// Caixa da marca de verificação do "Show Code".
const CHECK_BOX: Vec2 = vec2(12.0, 12.0);
/// Caixa do "×" que fecha uma aba de figura.
const DOC_CLOSE_BOX: Vec2 = vec2(12.0, 12.0);
/// Vértices do "v" da marca de verificação do "Show Code".
const CHECK_TICK: [Vec2; 3] = [vec2(2.5, 0.0), vec2(-1.0, -3.0), vec2(-2.0, 3.0)];
/// Origem da seta no ícone "Select & plot edit".
const CURSOR_ORIGIN: Vec2 = vec2(7.0, 6.0);
/// Vértices da cauda da seta no ícone "Select & plot edit".
const CURSOR_TAIL: [Vec2; 3] = [vec2(0.0, 13.0), vec2(3.5, 10.0), vec2(9.0, 9.5)];
/// Deslocamento do disco no ícone "Theme".
const SUN_DISC: Vec2 = vec2(-2.0, -2.0);
/// Deslocamento do reflexo no ícone "Theme".
const SUN_GLINT: Vec2 = vec2(6.0, 6.0);
/// Deslocamento do reflexo no ícone "Camera Tools".
const CAMERA_GLINT: Vec2 = vec2(-2.0, -2.0);
/// Extremos da recta de ajuste no ícone "Basic Fitting".
const FIT_LINE: [Vec2; 2] = [vec2(4.0, -5.0), vec2(-4.0, 5.0)];
/// Caixa do relatório no ícone "Data Statistics".
const STATS_SHEET: Vec2 = vec2(11.0, 14.0);
/// Centros dos dois anéis no ícone "Data Linking".
const LINK_RINGS: [Vec2; 2] = [vec2(-7.0, -6.0), vec2(-3.0, -2.0)];
/// Cantos da cabeça da seta no ícone "Generate Function".
const ARROW_HEAD: [Vec2; 2] = [vec2(-8.0, -6.0), vec2(-8.0, 6.0)];
/// Traços do "v" que recolhe o ribbon.
const CHEVRON_STROKE: [Vec2; 2] = [vec2(2.0, 1.0), vec2(-2.0, 1.0)];
/// Ponta do "v" que recolhe o ribbon.
const CHEVRON_TIP: [Vec2; 2] = [vec2(-4.0, 4.0), vec2(4.0, 4.0)];
/// Polilinha da seta "redo" do ribbon.
const REDO_PATH: [Vec2; 4] = [vec2(2.0, -3.0), vec2(3.0, 0.0), vec2(1.0, -3.0), vec2(-2.0, -3.0)];
/// Ponta da seta "redo" do ribbon.
const REDO_HEAD: [Vec2; 3] = [vec2(0.0, -3.0), vec2(-6.0, -7.0), vec2(-5.0, 1.0)];
/// Polilinha da seta "undo" do ribbon.
const UNDO_PATH: [Vec2; 4] = [vec2(-2.0, -3.0), vec2(-3.0, 0.0), vec2(-1.0, -3.0), vec2(2.0, -3.0)];
/// Ponta da seta "undo" do ribbon.
const UNDO_HEAD: [Vec2; 3] = [vec2(0.0, -3.0), vec2(5.0, 1.0), vec2(6.0, -7.0)];
/// Deslocamento dos traços do "×" que fecha uma aba de figura.
const DOC_CLOSE_INSET: Vec2 = vec2(3.0, 3.0);
/// Deslocamento espelhado do mesmo "×" (canto superior direito).
const DOC_CLOSE_MIRROR_A: Vec2 = vec2(-3.0, 3.0);
/// Deslocamento espelhado do mesmo "×" (canto inferior esquerdo).
const DOC_CLOSE_MIRROR_B: Vec2 = vec2(3.0, -3.0);

// Traços, raios e corpos de letra do desenho.

/// Traço fino (1 px) dos ícones, bordas e separadores da janela Figures.
const HAIRLINE: f32 = 1.0;
/// Traço de detalhe (1,2 px) dos traços e raios dentro dos ícones.
const HAIRLINE_DETAIL: f32 = 1.2;
/// Traço (1,3 px) da recta de ajuste no ícone do Basic Fitting.
const HAIRLINE_FIT: f32 = 1.3;
/// Traço (1,4 px) do elo no ícone de Data Linking.
const HAIRLINE_LINK: f32 = 1.4;
/// Traço de ênfase (1,5 px) dos contornos, do ponto da dica e dos resíduos.
const HAIRLINE_EMPHASIS: f32 = 1.5;
/// Traço (1,6 px) da marca de verificação e das setas de desfazer/refazer.
const HAIRLINE_TICK: f32 = 1.6;
/// Traço (2 px) da curva no ícone de seta.
const HAIRLINE_CURVE: f32 = 2.0;
/// Traço (0,6 px) da linha do zero no gráfico de resíduos.
const HAIRLINE_ZERO: f32 = 0.6;
/// Raio dos cantos dos botões e dos ícones do ribbon.
const BUTTON_RADIUS: f32 = 3.0;
/// Raio dos cantos dos botões pequenos e das amostras de cor.
const CHIP_RADIUS: f32 = 2.0;
/// Raio dos cantos do desenho dos ícones.
const ICON_RADIUS: f32 = 1.0;
/// Corpo pequeno (11,5 px) dos rótulos do ribbon, das abas e do painel de código.
const RIBBON_LABEL_PT: f32 = 11.5;
/// Corpo dos rótulos secundários (glifo de ajuda, nome do mosaico).
const SMALL_LABEL_PT: f32 = 11.0;
/// Corpo do texto corrido (abas de figura, dica de dados, código).
const BODY_PT: f32 = 12.0;
/// Corpo dos avisos desenhados no canvas.
const CANVAS_PT: f32 = 13.0;
/// Corpo do campo de edição inline de título e rótulos.
const EDITOR_PT: f32 = 14.0;
/// Corpo do glifo "≡" do editor de espessura de linha.
const GLYPH_PT: f32 = 16.0;

// Respiros e espaçamentos do desenho.

/// Folga de 8 px (barra do renderizador).
const GAP_8: f32 = 8.0;
/// Folga de 6 px entre blocos de conteúdo (ribbon e janelas de ferramentas).
const GAP_6: f32 = 6.0;
/// Folga de 4 px entre o cabeçalho e o conteúdo de um painel.
const GAP_4: f32 = 4.0;
/// Espaçamento entre as linhas de um grupo do ribbon.
const RIBBON_ROW_SPACING: Vec2 = vec2(4.0, 4.0);
/// Espaçamento do grupo "Text" do ribbon (linhas mais altas).
const RIBBON_TEXT_SPACING: Vec2 = vec2(4.0, 6.0);
/// Espaçamento entre os botões dentro do ribbon.
const RIBBON_ITEM_SPACING: Vec2 = vec2(2.0, 2.0);
/// Espaçamento da grelha de amostras do popup de cores.
const COLOUR_POPUP_SPACING: Vec2 = vec2(6.0, 6.0);
/// Espaçamento entre os campos da janela Basic Fitting.
const TOOL_SPACING: Vec2 = vec2(6.0, 6.0);
/// Espaçamento da grelha de tipos de ajuste.
const FIT_TYPES_SPACING: Vec2 = vec2(30.0, 4.0);
/// Espaçamento da grelha de resultados do ajuste.
const FIT_RESULTS_SPACING: Vec2 = vec2(16.0, 6.0);
/// Espaçamento da grelha de estatísticas.
const STATS_GRID_SPACING: Vec2 = vec2(18.0, 5.0);
/// Respiro do painel lateral das janelas auxiliares.
const SIDE_PANEL_PAD: i8 = 10;
/// Respiro do popup de cores.
const COLOUR_POPUP_PAD: i8 = 10;
/// Respiro do menu "Save As".
const MENU_PAD: i8 = 2;
/// Respiro das molduras do Basic Fitting.
const FIT_FRAME_PAD: i8 = 6;
/// Respiro da moldura da tabela do Data Statistics.
const STATS_FRAME_PAD: i8 = 8;
/// Respiro horizontal do Object Browser no inspector.
const BROWSER_PAD_X: i8 = 8;
/// Respiro vertical do Object Browser no inspector.
const BROWSER_PAD_Y: i8 = 6;

fn image_rect(rect: Rect, size: [usize; 2]) -> Rect {
    if size[0] == 0 || size[1] == 0 {
        return Rect::NOTHING;
    }
    let scale = (rect.width() / size[0] as f32).min(rect.height() / size[1] as f32);
    Rect::from_center_size(rect.center(), vec2(size[0] as f32 * scale, size[1] as f32 * scale))
}

fn plot_area_rect(image: Rect, area: [f32; 4]) -> Rect {
    let [x, y, width, height] = area;
    Rect::from_min_size(
        pos2(image.left() + image.width() * x, image.top() + image.height() * y),
        vec2(image.width() * width, image.height() * height),
    )
}

fn paint_rendered_image(painter: &Painter, texture: &egui::TextureHandle, size: [usize; 2], rect: Rect) {
    let rect = image_rect(rect, size);
    if rect.is_positive() {
        painter.image(texture.id(), rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    }
}

/// Cores-padrão do seletor (7 × 4) e os seus valores [r g b] de 0 a 1.
const STANDARD_COLORS: [[u8; 3]; 28] = [
    [0x10, 0x6e, 0xbe], [0xe0, 0x5a, 0x10], [0xee, 0xb1, 0x20], [0x8b, 0x22, 0xc8], [0x3e, 0xa8, 0x38], [0x2e, 0xbf, 0xf0], [0xc8, 0x10, 0x88],
    [0x28, 0x8c, 0xe0], [0xf5, 0x7c, 0x30], [0xf8, 0xe0, 0x60], [0xc0, 0x60, 0xf0], [0x4c, 0xd8, 0x40], [0x60, 0xe0, 0xf8], [0xf0, 0x60, 0xc0],
    [0xff, 0xff, 0xff], [0xf2, 0xf2, 0xf2], [0xe0, 0xe0, 0xe0], [0xd0, 0xd0, 0xd0], [0xa6, 0xa6, 0xa6], [0x78, 0x78, 0x78], [0x1f, 0x1f, 0x1f],
    [0xff, 0x00, 0x00], [0xff, 0x00, 0xff], [0xff, 0xff, 0x00], [0x00, 0xff, 0x00], [0x00, 0xff, 0xff], [0x00, 0x00, 0xff], [0x00, 0x00, 0x00],
];

fn rgb01(c: Color32) -> String {
    format!("[{:.2} {:.2} {:.2}]", c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0)
}

/// Botão grande da janela de figura com um pictograma desenhado na hora.
fn fig_button(ui: &mut egui::Ui, label: &str, enabled: bool, active: bool, draw: impl FnOnce(&Painter, Rect, bool)) -> egui::Response {
    let font = FontId::proportional(RIBBON_LABEL_PT);
    let lines: Vec<&str> = label.split('\n').collect();
    let tw = lines.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), crate::theme::text()).size().x).fold(0.0f32, f32::max);
    let w = (tw + 12.0).max(46.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, FIG_BUTTON_H), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if active {
        p.rect(rect, BUTTON_RADIUS, Color32::from_rgb(0xd6, 0xd6, 0xd6), Stroke::new(HAIRLINE, Color32::from_rgb(0xa8, 0xa8, 0xa8)), StrokeKind::Inside);
    } else if enabled && resp.hovered() {
        p.rect(rect, BUTTON_RADIUS, Color32::from_rgb(0xe6, 0xe6, 0xe6), Stroke::new(HAIRLINE, Color32::from_rgb(0xc4, 0xc4, 0xc4)), StrokeKind::Inside);
    }
    draw(p, Rect::from_center_size(pos2(rect.center().x, rect.top() + 18.0), ICON_SLOT), enabled);
    let tc = if enabled { crate::theme::text() } else { Color32::from_rgb(0xa8, 0xa8, 0xa8) };
    let mut y = rect.top() + 36.0;
    for l in &lines {
        p.text(pos2(rect.center().x, y), Align2::CENTER_TOP, *l, font.clone(), tc);
        y += 14.0;
    }
    if enabled { resp } else { resp.on_hover_text("Nenhuma figura ou seleção compatível para esta ação.") }
}

fn unavailable_button(ui: &mut egui::Ui, label: &str, reason: &str) {
    ui.add_enabled(false, egui::Button::new(label))
        .on_disabled_hover_text(reason);
}

fn small_fig_button(ui: &mut egui::Ui, label: &str, enabled: bool, draw: impl FnOnce(&Painter, Rect, bool)) -> egui::Response {
    let font = FontId::proportional(RIBBON_LABEL_PT);
    let g = ui.painter().layout_no_wrap(label.to_string(), font.clone(), crate::theme::text());
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + SMALL_BUTTON_EXTRA_W, SMALL_BUTTON_H), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect(rect, BUTTON_RADIUS, Color32::from_rgb(0xe6, 0xe6, 0xe6), Stroke::new(HAIRLINE, Color32::from_rgb(0xc4, 0xc4, 0xc4)), StrokeKind::Inside);
    }
    draw(p, Rect::from_min_size(pos2(rect.left() + 4.0, rect.center().y - 8.0), ICON_SMALL), enabled);
    p.text(pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, label, font, if enabled { crate::theme::text() } else { Color32::from_rgb(0xa8, 0xa8, 0xa8) });
    if enabled { resp } else { resp.on_hover_text("Nenhuma figura compatível para esta ação.") }
}

/// Botão de alinhamento: quatro traços alinhados à esquerda, ao centro ou à direita.
fn align_button(ui: &mut egui::Ui, al: TextAlign, active: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(ALIGN_BUTTON, Sense::click());
    let on = ui.is_enabled();
    if active || resp.hovered() {
        ui.painter().rect(r, CHIP_RADIUS, if active { Color32::from_rgb(0xd6, 0xe6, 0xf7) } else { Color32::from_rgb(0xe6, 0xe6, 0xe6) }, Stroke::new(HAIRLINE, Color32::from_rgb(0xb8, 0xb8, 0xb8)), StrokeKind::Inside);
    }
    let c = ink(on);
    for (k, w) in [12.0f32, 8.0, 12.0, 8.0].iter().enumerate() {
        let y = r.top() + 5.0 + k as f32 * 3.3;
        let (x0, x1) = match al {
            TextAlign::Left => (r.left() + 5.0, r.left() + 5.0 + w),
            TextAlign::Center => (r.center().x - w / 2.0, r.center().x + w / 2.0),
            TextAlign::Right => (r.right() - 5.0 - w, r.right() - 5.0),
        };
        ui.painter().line_segment([pos2(x0, y), pos2(x1, y)], Stroke::new(HAIRLINE_DETAIL, c));
    }
    resp
}

fn ink(on: bool) -> Color32 {
    if on { Color32::from_rgb(0x40, 0x40, 0x40) } else { Color32::from_rgb(0xb8, 0xb8, 0xb8) }
}

fn ic_copy(p: &Painter, r: Rect, on: bool) {
    let st = Stroke::new(HAIRLINE, ink(on));
    p.rect(Rect::from_min_size(r.min + COPY_BACK, COPY_SHEET), ICON_RADIUS, crate::theme::on_accent(), st, StrokeKind::Inside);
    p.rect(Rect::from_min_size(r.min + COPY_FRONT, COPY_SHEET), ICON_RADIUS, crate::theme::on_accent(), st, StrokeKind::Inside);
}

fn ic_print(p: &Painter, r: Rect, on: bool) {
    let st = Stroke::new(HAIRLINE, ink(on));
    p.rect(Rect::from_min_size(r.min + PRINT_TOP, PRINT_SHEET), 0.0, crate::theme::on_accent(), st, StrokeKind::Inside);
    p.rect(Rect::from_min_size(r.min + PRINT_BODY, PRINT_BODY_SIZE), ICON_RADIUS, Color32::from_rgb(0xdd, 0xdd, 0xdd), st, StrokeKind::Inside);
    p.rect(Rect::from_min_size(r.min + PRINT_OUT, PRINT_SHEET), 0.0, crate::theme::on_accent(), st, StrokeKind::Inside);
}

fn ic_check(p: &Painter, r: Rect, on: bool, checked: bool) {
    let b = Rect::from_center_size(r.center(), CHECK_BOX);
    p.rect(b, ICON_RADIUS, crate::theme::on_accent(), Stroke::new(HAIRLINE, ink(on)), StrokeKind::Inside);
    if checked {
        p.line(vec![b.left_center() + CHECK_TICK[0], b.center_bottom() + CHECK_TICK[1], b.right_top() + CHECK_TICK[2]], Stroke::new(HAIRLINE_TICK, SEL_BLUE));
    }
}

fn ic_cursor(p: &Painter, r: Rect, on: bool) {
    let c = if on { SEL_BLUE } else { ink(false) };
    p.extend(egui::Shape::dashed_line(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()], Stroke::new(HAIRLINE, c), 3.0, 2.0));
    let o = r.min + CURSOR_ORIGIN;
    p.add(egui::Shape::convex_polygon(vec![o, o + CURSOR_TAIL[0], o + CURSOR_TAIL[1], o + CURSOR_TAIL[2]], crate::theme::on_accent(), Stroke::new(HAIRLINE, ink(on))));
}

fn ic_sun(p: &Painter, r: Rect, on: bool) {
    let c = r.center() + SUN_DISC;
    let y = if on { Color32::from_rgb(0xf2, 0xb5, 0x1b) } else { ink(false) };
    p.circle_filled(c, 4.5, y);
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        p.line_segment([c + vec2(a.cos(), a.sin()) * 6.5, c + vec2(a.cos(), a.sin()) * 9.0], Stroke::new(HAIRLINE_DETAIL, y));
    }
    p.circle(r.center() + SUN_GLINT, 4.0, if on { Color32::from_rgb(0x4d, 0x9b, 0xe6) } else { ink(false) }, Stroke::new(HAIRLINE, ink(on)));
}

fn ic_window(p: &Painter, r: Rect, on: bool, wave: bool) {
    let st = Stroke::new(HAIRLINE, if on { Color32::from_rgb(0x4d, 0x7b, 0xb5) } else { ink(false) });
    p.rect(r.shrink(1.0), ICON_RADIUS, crate::theme::on_accent(), st, StrokeKind::Inside);
    p.line_segment([pos2(r.left() + 1.0, r.top() + 5.0), pos2(r.right() - 1.0, r.top() + 5.0)], st);
    if wave {
        let pts: Vec<Pos2> = (0..=12).map(|i| pos2(r.left() + 4.0 + i as f32, r.top() + 13.0 - 4.0 * (i as f32 * 0.6).sin())).collect();
        p.line(pts, st);
        for k in 0..3 {
            p.line_segment([pos2(r.right() - 7.0, r.top() + 9.0 + k as f32 * 4.0), pos2(r.right() - 3.0, r.top() + 9.0 + k as f32 * 4.0)], st);
        }
    }
}

fn ic_tiles(p: &Painter, r: Rect, on: bool, grid: bool) {
    let st = Stroke::new(HAIRLINE, ink(on));
    p.rect(r.shrink(1.0), ICON_RADIUS, Color32::from_rgb(0xee, 0xf3, 0xf9), st, StrokeKind::Inside);
    p.line_segment([pos2(r.left() + 1.0, r.top() + 6.0), pos2(r.right() - 1.0, r.top() + 6.0)], st);
    if grid {
        p.line_segment([pos2(r.center().x, r.top() + 6.0), pos2(r.center().x, r.bottom() - 1.0)], st);
        p.line_segment([pos2(r.left() + 1.0, r.center().y + 3.0), pos2(r.right() - 1.0, r.center().y + 3.0)], st);
    }
}

fn ic_fitting(p: &Painter, r: Rect, on: bool) {
    let st = Stroke::new(HAIRLINE, ink(on));
    p.rect(r.shrink(1.0), CHIP_RADIUS, crate::theme::on_accent(), st, StrokeKind::Inside);
    let c = if on { SEL_BLUE } else { ink(false) };
    p.line_segment([r.left_bottom() + FIT_LINE[0], r.right_top() + FIT_LINE[1]], Stroke::new(HAIRLINE_FIT, c));
    for (x, y) in [(6.0, 15.0), (10.0, 13.0), (14.0, 9.0), (18.0, 8.0)] {
        p.circle_stroke(r.min + vec2(x, y), 1.6, Stroke::new(HAIRLINE, c));
    }
}

fn ic_stats(p: &Painter, r: Rect, on: bool) {
    let st = Stroke::new(HAIRLINE, ink(on));
    for (i, h) in [8.0f32, 14.0, 10.0].iter().enumerate() {
        let x = r.left() + 2.0 + i as f32 * 5.0;
        p.rect_filled(Rect::from_min_max(pos2(x, r.bottom() - 4.0 - h), pos2(x + 4.0, r.bottom() - 4.0)), 0.0, if on { [SEL_BLUE, Color32::from_rgb(0xd9, 0x53, 0x19), SEL_BLUE][i] } else { ink(false) });
    }
    let t = Rect::from_min_size(pos2(r.center().x + 1.0, r.top() + 8.0), STATS_SHEET);
    p.rect(t, ICON_RADIUS, crate::theme::on_accent(), st, StrokeKind::Inside);
    for k in 0..3 {
        p.line_segment([pos2(t.left() + 2.0, t.top() + 4.0 + k as f32 * 3.5), pos2(t.right() - 2.0, t.top() + 4.0 + k as f32 * 3.5)], st);
    }
}

fn ic_link(p: &Painter, r: Rect, on: bool) {
    ic_window(p, r, on, true);
    let st = Stroke::new(HAIRLINE_LINK, ink(on));
    p.circle_stroke(r.right_bottom() + LINK_RINGS[0], 3.0, st);
    p.circle_stroke(r.right_bottom() + LINK_RINGS[1], 3.0, st);
}

fn ic_camera(p: &Painter, r: Rect, on: bool) {
    p.circle(r.center(), 9.0, Color32::from_gray(if on { 0x9a } else { 0xd0 }), Stroke::new(HAIRLINE, ink(on)));
    p.circle_filled(r.center() + CAMERA_GLINT, 3.0, Color32::from_gray(if on { 0xe0 } else { 0xee }));
}

fn ic_colormap(p: &Painter, r: Rect, on: bool) {
    let b = r.shrink(2.0);
    for i in 0..8 {
        let t = i as f64 / 7.0;
        let rr = Rect::from_min_max(pos2(b.left() + b.width() * i as f32 / 8.0, b.top()), pos2(b.left() + b.width() * (i + 1) as f32 / 8.0, b.bottom()));
        let c = if on { Colormap::Jet.at(t) } else { Color32::from_gray(190 + (i * 6) as u8) };
        p.rect_filled(rr, 0.0, c);
    }
    p.rect_stroke(b, ICON_RADIUS, Stroke::new(HAIRLINE, ink(on)), StrokeKind::Outside);
}

fn ic_arrow(p: &Painter, r: Rect, on: bool) {
    let c = if on { Color32::from_rgb(0x2e, 0x9e, 0x44) } else { ink(false) };
    let pts: Vec<Pos2> = (0..=10).map(|i| { let t = i as f32 / 10.0; pos2(r.left() + 3.0 + t * 12.0, r.bottom() - 3.0 - 10.0 * (t * 1.57).sin()) }).collect();
    p.line(pts, Stroke::new(HAIRLINE_CURVE, c));
    let tip = pos2(r.right() - 2.0, r.top() + 8.0);
    p.add(egui::Shape::convex_polygon(vec![tip, tip + ARROW_HEAD[0], tip + ARROW_HEAD[1]], c, Stroke::NONE));
}

fn ic_save(p: &Painter, r: Rect, on: bool) {
    icons::paint(p, r, Icon::Save, if on { Color32::from_rgb(0x4a, 0x5b, 0x70) } else { ink(false) });
}

impl MATCraft {
    /// Abre a janela Figures e a desenha (ou, para conferir com --screenshot, dentro da janela principal).
    pub(super) fn figures_window(&mut self, ctx: &egui::Context) {
        if !self.figwin.open {
            return;
        }
        if self.figwin.embedded {
            // Sem janelas nativas (navegador, capturas): a Figures é uma janela do egui dentro da
            // página, com fechar, mover e redimensionar do próprio egui.
            let mut open = true;
            egui::Window::new("Figures").id(egui::Id::new("matcraft-figures-window"))
                .open(&mut open)
                .default_size([760.0, 620.0])
                .min_size([520.0, 420.0])
                .resizable(true)
                .frame(egui::Frame::window(&ctx.global_style()).inner_margin(0))
                .show(ctx, |ui| {
                    ui.set_min_size(FIGURE_MIN_SIZE);
                    self.figure_ui(ui);
                });
            if !open {
                self.figwin.open = false;
            }
            self.figure_dialogs_embedded(ctx);
            return;
        }
        let vid = egui::ViewportId::from_hash_of("matcraft-figures");
        let builder = egui::ViewportBuilder::default().with_title(super::interactive_view::figures_title()).with_inner_size([780.0, 660.0]).with_min_inner_size([520.0, 420.0]);
        ctx.show_viewport_immediate(vid, builder, |ctx, class| {
            self.figwin.collect_capture_screenshot(ctx);
            if ctx.input(|i| i.viewport().close_requested()) {
                self.figwin.clear_all();
                // Keep the job ID until ExecDone so late PNGs cannot become script figures.
                if self.plot_job.as_ref().is_some_and(|job| job.interactive) {
                    self.plot_job = None;
                }
                self.fig_jobs.clear();
                self.figure_render_targets.clear();
                return;
            }
            if class == egui::ViewportClass::EmbeddedWindow {
                let mut open = true;
                egui::Window::new("Figures").open(&mut open).default_size([760.0, 620.0]).frame(egui::Frame::window(&ctx.global_style()).inner_margin(0)).show(ctx, |ui| {
                    ui.set_min_size(FIGURE_MIN_SIZE);
                    self.figure_ui(ui);
                });
                if !open {
                    self.figwin.open = false;
                }
            } else {
                egui::CentralPanel::default().frame(egui::Frame::new().fill(crate::theme::panel())).show(ctx, |ui| self.figure_ui(ui));
            }
            self.figure_dialogs(ctx);
        });
        if self.figwin.fitting_open {
            let id = egui::ViewportId::from_hash_of("matcraft-basic-fitting");
            let title = format!("{}: Basic Fitting", self.figwin.fig().map(|f| f.name()).unwrap_or_default());
            ctx.show_viewport_immediate(id, egui::ViewportBuilder::default().with_title(title.clone()).with_inner_size([470.0, 600.0]), |ui, class| {
                let ctx = ui.ctx().clone();
                self.figwin.collect_capture_screenshot(&ctx);
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.figwin.fitting_open = false;
                    return;
                }
                self.in_side_viewport(ui, class, &title, |s, ui| s.basic_fitting_ui(ui));
            });
        }
        if self.figwin.stats_open {
            let id = egui::ViewportId::from_hash_of("matcraft-data-statistics");
            let title = format!("{}: Data Statistics", self.figwin.fig().map(|f| f.name()).unwrap_or_default());
            ctx.show_viewport_immediate(id, egui::ViewportBuilder::default().with_title(title.clone()).with_inner_size([460.0, 330.0]), |ui, class| {
                let ctx = ui.ctx().clone();
                self.figwin.collect_capture_screenshot(&ctx);
                if ctx.input(|i| i.viewport().close_requested()) {
                    self.figwin.stats_open = false;
                    return;
                }
                self.in_side_viewport(ui, class, &title, |s, ui| s.data_stats_ui(ui));
            });
        }
    }

    fn in_side_viewport(&mut self, ui: &mut egui::Ui, class: egui::ViewportClass, title: &str, body: impl FnOnce(&mut Self, &mut egui::Ui)) {
        if class == egui::ViewportClass::EmbeddedWindow {
            egui::Window::new(title).default_size([440.0, 520.0]).show(ui.ctx(), |ui| body(self, ui));
        } else {
            egui::CentralPanel::default().frame(egui::Frame::new().fill(crate::theme::panel()).inner_margin(SIDE_PANEL_PAD)).show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| body(self, ui));
            });
        }
    }

    pub(super) fn kernel_figure_renderer(&self) -> Option<(String, crate::lang::Lang, FigureRenderer)> {
        let active = self.active.as_ref().filter(|name| {
            self.kernels.iter().any(|kernel| kernel.name == **name && kernel.available) && self.lang_of(name) != crate::lang::Lang::Other
        });
        let kernel = active.cloned().or_else(|| self.default_kernel())?;
        let lang = self.lang_of(&kernel);
        let renderer = self.figwin.fig().map_or_else(|| FigureRenderer::from_lang(lang), |fig| FigureRenderer::for_kind(lang, fig.kind));
        (renderer != FigureRenderer::Kernel).then_some((kernel, lang, renderer))
    }

    fn select_figure_renderer(&mut self, use_kernel: bool) {
        let Some((number, current_renderer)) = self.figwin.fig().map(|fig| (fig.number, fig.renderer)) else {
            return;
        };
        if use_kernel {
            let Some((kernel, lang, renderer)) = self.kernel_figure_renderer() else {
                self.info("Não há kernel compatível disponível para renderizar esta figura.");
                return;
            };
            let same_target = self.figure_render_targets.get(&number) == Some(&(kernel.clone(), lang));
            let failed = self
                .figwin
                .figs
                .iter()
                .find(|fig| fig.number == number)
                .is_some_and(|fig| matches!(&fig.render_state, crate::figure::FigureRenderState::Failed { .. }));
            if current_renderer == renderer && same_target && !failed {
                return;
            }
            self.figwin.checkpoint();
            self.figure_render_targets.insert(number, (kernel, lang));
            self.figwin.select_renderer(number, renderer);
            self.info(&format!("Figure {number}: renderização por {} selecionada.", renderer.label()));
        } else {
            if current_renderer == FigureRenderer::Rust {
                self.figwin.remove_render_request(number);
                return;
            }
            self.figwin.checkpoint();
            self.figwin.select_renderer(number, FigureRenderer::Rust);
            self.info(&format!("Figure {number}: renderizador interno Rust selecionado."));
        }
    }

    /// A janela inteira: abas, ribbon, abas das figuras e a figura.
    pub(super) fn figure_ui(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        let camera_available = self.figwin.fig().is_some_and(|fig| !fig.external && fig.kind.is_3d());
        if !camera_available && self.figwin.tab == FigTab::Camera {
            self.figwin.tab = FigTab::Tools;
        }
        self.figure_tabs_bar(ui, camera_available);
        if self.figwin.show_ribbon {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), RIBBON_H), Sense::hover());
            ui.painter().rect_filled(rect, 0.0, crate::theme::panel());
            // Faixa dos nomes dos grupos: separa o ribbon do resto e da o ar do MATLAB.
            let strip = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 18.0), rect.right_bottom());
            ui.painter().rect_filled(strip, 0.0, crate::theme::panel());
            ui.painter().line_segment([strip.left_top(), strip.right_top()], Stroke::new(HAIRLINE, Color32::from_rgb(0xc0, 0xc0, 0xc0)));
            ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(HAIRLINE, Color32::from_rgb(0xb4, 0xb4, 0xb4)));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(RIBBON_INSET)).layout(Layout::left_to_right(Align::Min)));
            child.spacing_mut().item_spacing = RIBBON_ITEM_SPACING;
            match self.figwin.tab {
                FigTab::Figure => self.fig_ribbon_figure(&mut child),
                FigTab::Format => self.fig_ribbon_format(&mut child),
                FigTab::Tools => self.fig_ribbon_tools(&mut child),
                FigTab::Layout => self.fig_ribbon_layout(&mut child),
                FigTab::Camera => self.fig_ribbon_camera(&mut child),
            }
            // botão para recolher o ribbon (canto inferior direito)
            let tr = Rect::from_center_size(pos2(rect.right() - 14.0, rect.bottom() - 12.0), RIBBON_COLLAPSE);
            let r = ui.interact(tr, ui.id().with("fig_ribbon_collapse"), Sense::click());
            let c = Color32::from_gray(0x55);
            ui.painter().line_segment([tr.left_top() + CHEVRON_STROKE[0], tr.right_top() + CHEVRON_STROKE[1]], Stroke::new(HAIRLINE_DETAIL, c));
            ui.painter().add(egui::Shape::convex_polygon(vec![tr.center() + CHEVRON_TIP[0], tr.center() + CHEVRON_TIP[1], tr.center() + vec2(0.0, -1.0)], c, Stroke::NONE));
            if r.on_hover_text("Collapse Toolstrip").clicked() {
                self.figwin.show_ribbon = false;
            }
        }
        self.figure_doc_tabs(ui);
        if let Some((number, renderer, failure)) = self.figwin.fig().filter(|fig| !fig.external).map(|fig| {
            let failure = match &fig.render_state {
                crate::figure::FigureRenderState::Failed { message, install_package, .. } => {
                    Some((message.clone(), install_package.clone()))
                }
                _ => None,
            };
            (fig.number, fig.renderer, failure)
        }) {
            let kernel_option = self.kernel_figure_renderer();
            let selected_text = if renderer == FigureRenderer::Rust {
                "Rust (interno)".to_string()
            } else {
                format!("Kernel ({})", renderer.label())
            };
            ui.horizontal(|ui| {
                ui.add_space(GAP_8);
                ui.label(RichText::new("Renderizador:").small().color(crate::theme::muted()));
                egui::ComboBox::from_id_salt(("figure_renderer", number))
                    .width(210.0)
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(renderer == FigureRenderer::Rust, "Rust (interno)").clicked() {
                            self.select_figure_renderer(false);
                        }
                        if let Some((_, _, kernel_renderer)) = kernel_option {
                            if ui.selectable_label(renderer == kernel_renderer, format!("Kernel ({})", kernel_renderer.label())).clicked() {
                                self.select_figure_renderer(true);
                            }
                        } else {
                            ui.add_enabled(false, egui::Button::new("Kernel (indisponível)"));
                        }
                    });
                if renderer != FigureRenderer::WGLMakie {
                    let julia = kernel_option.as_ref().is_some_and(|(_, lang, _)| *lang == crate::lang::Lang::Julia);
                    if ui
                        .add_enabled(julia, egui::Button::new("Interativo (Plotly)"))
                        .on_hover_text("Abre uma visualização interativa opcional. Requer Plots.jl no kernel Julia e internet para carregar o Plotly.js.")
                        .clicked()
                    {
                        self.request_interactive(number);
                    }
                }
            });
            if let Some((message, install_package)) = failure {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(Color32::from_rgb(0xb0, 0x33, 0x33), format!("Falha no renderer: {message}"));
                    if ui.small_button("Usar Rust").clicked() {
                        self.select_figure_renderer(false);
                    }
                });
                if let Some(package) = install_package {
                    let target = self.figure_render_targets.get(&number).cloned();
                    let kernel_ready = target.as_ref().is_some_and(|(kernel, lang)| {
                        renderer.code_lang() == Some(*lang)
                            && self.status(kernel) == KStatus::Idle
                            && !self.busy(kernel)
                    });
                    let installing = self.figure_package_runs.values().any(|request| request.figure_number == number)
                        || self.figure_package_pending.as_ref().is_some_and(|request| request.figure_number == number);
                    ui.horizontal(|ui| {
                        if installing {
                            ui.spinner();
                            ui.label(format!("Instalando {package}…"));
                        } else if ui.add_enabled(kernel_ready, egui::Button::new(format!("Instalar {package}"))).clicked() {
                            if let Some((kernel, _)) = target {
                                self.figure_package_pending = Some(FigurePackageInstall {
                                    figure_number: number,
                                    kernel,
                                    package: package.clone(),
                                    renderer,
                                });
                            }
                        }
                        if !kernel_ready && !installing {
                            ui.label("Inicie e aguarde o kernel para instalar.");
                        }
                    });
                }
            }
        }
        let rest = ui.available_rect_before_wrap();
        ui.allocate_rect(rest, Sense::hover());
        let (rest, inspector_rect) = if self.figwin.props_open && self.figwin.fig().is_some() {
            let width = (rest.width() * 0.46).min(340.0);
            let split = pos2(rest.right() - width, rest.top());
            (Rect::from_min_max(rest.min, pos2(split.x, rest.bottom())),
             Some(Rect::from_min_max(split, rest.max)))
        } else {
            (rest, None)
        };
        let (canvas, code_rect) = if self.figwin.show_code && !self.figwin.figs.is_empty() {
            let w = (rest.width() * 0.36).min(380.0);
            (Rect::from_min_max(rest.min, pos2(rest.right() - w, rest.bottom())), Some(Rect::from_min_max(pos2(rest.right() - w, rest.top()), rest.max)))
        } else {
            (rest, None)
        };
        if self.figwin.tiled && self.figwin.figs.len() > 1
            && !matches!(self.figwin.capture, Some(Capture::Export { .. }))
        {
            self.figure_tiles(ui, canvas);
        } else {
            self.figure_canvas(ui, canvas);
        }
        if let Some(rect) = inspector_rect {
            ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(rect));
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(0xf5, 0xf5, 0xf5))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(rect.height());
                        self.property_inspector(ui);
                    });
                ui.painter().line_segment(
                    [rect.left_top(), rect.left_bottom()],
                    Stroke::new(HAIRLINE, crate::theme::border()),
                );
            });
        }
        if let Some(r) = code_rect {
            self.code_panel(ui, r);
        }
        self.figure_capture(ui, canvas);
    }

    fn figure_tabs_bar(&mut self, ui: &mut egui::Ui, camera_available: bool) {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), TABS_BAR_H), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(bar, 0.0, FIG_HEADER);
        let tabs = [(FigTab::Figure, "FIGURE"), (FigTab::Format, "FORMAT"), (FigTab::Tools, "TOOLS"), (FigTab::Layout, "LAYOUT"), (FigTab::Camera, "CAMERA")];
        let count = if self.figwin.camera && camera_available { tabs.len() } else { tabs.len() - 1 };
        let tw = ((bar.width() - 168.0) / count as f32).clamp(52.0, 105.0);
        p.rect_filled(Rect::from_min_size(bar.min, vec2(tw * count as f32, bar.height())), 0.0, FIG_TABS);
        let tabs: Vec<_> = tabs.iter().take(count).enumerate().map(|(i, (tab, label))| {
            let rect = Rect::from_min_size(pos2(bar.left() + tw * i as f32, bar.top()), vec2(tw, bar.height()));
            let response = ui.interact(rect, ui.id().with(("figtab", i)), Sense::click());
            (*tab, *label, response)
        }).collect();
        // Resolve a seleção antes de pintar qualquer aba, para o destaque acompanhar o ribbon.
        if let Some((tab, _, _)) = tabs.iter().find(|(_, _, response)| response.clicked()) {
            self.figwin.tab = *tab;
            self.figwin.show_ribbon = true;
            self.figwin.color_popup = None;
        }
        for (t, label, resp) in tabs {
            let r = resp.rect;
            let active = self.figwin.tab == t && self.figwin.show_ribbon;
            if active {
                p.rect_filled(r.shrink2(vec2(1.0, 0.0)), 0.0, crate::theme::panel());
                p.line_segment([r.left_bottom(), r.right_bottom()], ui.visuals().selection.stroke);
            } else if resp.hovered() {
                p.rect_filled(r, 0.0, Color32::from_rgb(0x2b, 0x80, 0xd4));
            }
            p.text(r.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, label, FontId::proportional(RIBBON_LABEL_PT), if active { crate::theme::text() } else { crate::theme::on_accent() });
        }
        // ícones à direita: salvar, desfazer, refazer, ajuda, recolher
        let mut x = bar.right() - 12.0;
        let mut icon = |key: &str, tip: &str, enabled: bool, draw: &dyn Fn(&Painter, Rect, Color32)| -> bool {
            let r = Rect::from_center_size(pos2(x - 9.0, bar.center().y), RIBBON_ICON);
            x -= 26.0;
            let resp = ui.interact(r, ui.id().with(("figicon", key)), if enabled { Sense::click() } else { Sense::hover() });
            if resp.hovered() && enabled {
                p.rect_filled(r, BUTTON_RADIUS, Color32::from_rgb(0x1d, 0x5c, 0x95));
            }
            let c = if enabled { Color32::from_rgb(0xd8, 0xe4, 0xf0) } else { Color32::from_rgb(0x5d, 0x7a, 0x99) };
            draw(&p, r.shrink(3.0), c);
            resp.on_hover_text(tip).clicked()
        };
        let collapse = icon("collapse", if self.figwin.show_ribbon { "Recolher o ribbon" } else { "Mostrar o ribbon" }, true, &|p, r, c| {
            p.circle_filled(r.center(), 6.0, Color32::from_rgb(0x5d, 0x7a, 0x99));
            widgets::caret(p, r.center(), c);
        });
        let help = icon("help", "Ajuda", true, &|p, r, c| {
            p.circle_filled(r.center(), 7.0, crate::theme::on_accent());
            p.text(r.center(), Align2::CENTER_CENTER, "?", FontId::proportional(SMALL_LABEL_PT), FIG_HEADER);
            let _ = c;
        });
        let can_redo = !self.figwin.redo.is_empty();
        let can_undo = !self.figwin.undo.is_empty();
        let redo = icon("redo", "Refazer", can_redo, &|p, r, c| {
            let g = if c == Color32::from_rgb(0x5d, 0x7a, 0x99) { c } else { Color32::from_rgb(0x8e, 0xd0, 0x8e) };
            p.line(vec![r.left_bottom() + REDO_PATH[0], r.left_center() + REDO_PATH[1], r.center() + REDO_PATH[2], r.right_center() + REDO_PATH[3]], Stroke::new(HAIRLINE_TICK, g));
            p.add(egui::Shape::convex_polygon(vec![r.right_center() + REDO_HEAD[0], r.right_center() + REDO_HEAD[1], r.right_center() + REDO_HEAD[2]], g, Stroke::NONE));
        });
        let undo = icon("undo", "Desfazer", can_undo, &|p, r, c| {
            let g = if c == Color32::from_rgb(0x5d, 0x7a, 0x99) { c } else { Color32::from_rgb(0xf0, 0xe0, 0x8a) };
            p.line(vec![r.right_bottom() + UNDO_PATH[0], r.right_center() + UNDO_PATH[1], r.center() + UNDO_PATH[2], r.left_center() + UNDO_PATH[3]], Stroke::new(HAIRLINE_TICK, g));
            p.add(egui::Shape::convex_polygon(vec![r.left_center() + UNDO_HEAD[0], r.left_center() + UNDO_HEAD[1], r.left_center() + UNDO_HEAD[2]], g, Stroke::NONE));
        });
        let has = !self.figwin.figs.is_empty();
        let save = icon("save", "Save As FIG", has, &|p, r, c| icons::paint(p, r, Icon::Save, c));
        if icon("inspector", "Object Browser / Property Inspector", has, &|p, r, c| {
            let stroke = Stroke::new(HAIRLINE_EMPHASIS, c);
            p.rect_stroke(r.shrink(1.0), ICON_RADIUS, stroke, StrokeKind::Inside);
            p.line_segment([pos2(r.center().x, r.top() + 2.0), pos2(r.center().x, r.bottom() - 2.0)], stroke);
        }) {
            self.figwin.props_open = !self.figwin.props_open;
        }
        if collapse {
            self.figwin.show_ribbon = !self.figwin.show_ribbon;
        }
        if help {
            self.figwin.props_open = false;
            self.toast("Figures: escolha um tipo no PLOTS; FIGURE põe título/rótulos/legenda, FORMAT muda cores e linhas (ligue 'Select & plot edit' e clique na figura), TOOLS tem Basic Fitting e Data Statistics.".into());
        }
        if undo {
            self.figwin.undo_step(true);
        }
        if redo {
            self.figwin.undo_step(false);
        }
        if save {
            self.fig_save_fig();
        }
        ui.input(|i| {
            if i.modifiers.command && i.key_pressed(Key::Z) {
                Some(!i.modifiers.shift)
            } else if i.modifiers.command && i.key_pressed(Key::Y) {
                Some(false)
            } else {
                None
            }
        })
        .filter(|_| !ui.ctx().egui_wants_keyboard_input())
        .map(|back| self.figwin.undo_step(back));
    }

    fn fig_ribbon_figure(&mut self, ui: &mut egui::Ui) {
        let has = !self.figwin.figs.is_empty();
        let editable = self.figwin.fig().is_some_and(|fig| fig.editable());
        let mut save_resp = None;
        widgets::ribbon_group(ui, "File", |ui| {
            let r = fig_button(ui, "Save As", editable, self.figwin.save_menu, ic_save);
            widgets::caret(ui.painter(), pos2(r.rect.center().x, r.rect.bottom() - 6.0), if has { crate::theme::text() } else { crate::theme::disabled() });
            if r.clicked() {
                self.figwin.save_menu = !self.figwin.save_menu;
            }
            save_resp = Some(r);
            widgets::stack(ui, |ui| {
                if small_fig_button(ui, "Copy Figure", has, ic_copy).on_hover_text("Copia a imagem da figura para a área de transferência").clicked() {
                    self.figwin.capture = Some(Capture::Clipboard);
                }
                if small_fig_button(ui, "Print", has, ic_print).on_hover_text("Gera um PDF para imprimir").clicked() {
                    self.figwin.capture = Some(Capture::Print);
                }
                let checked = self.figwin.show_code;
                if small_fig_button(ui, "Show Code", editable, |p, r, on| ic_check(p, r, on, checked)).on_hover_text("Mostra o código que refaz esta figura no kernel").clicked() {
                    self.figwin.show_code = !self.figwin.show_code;
                }
            });
            ui.add_enabled_ui(has, |ui| {
                ui.menu_button("Export", |ui| {
                    for (label, format) in [("PNG", ExportFormat::Png), ("PDF", ExportFormat::Pdf)] {
                        if ui.button(label).clicked() {
                            self.fig_export_dialog();
                            if let Some((_, setup)) = &mut self.figwin.export_setup {
                                setup.format = format;
                            }
                            ui.close();
                        }
                    }
                    if ui.add_enabled(editable, egui::Button::new("Save As FIG"))
                        .on_disabled_hover_text("Esta figura não tem dados editáveis para salvar em FIG.")
                        .clicked()
                    {
                        self.fig_save_fig();
                        ui.close();
                    }
                    if ui.button("Export to…").clicked() {
                        self.fig_export_dialog();
                        ui.close();
                    }
                });
            }).response.on_disabled_hover_text("Abra uma figura para exportar.");
        });
        if self.figwin.save_menu {
            if let Some(r) = save_resp {
                let mut close = false;
                let area = egui::Area::new(ui.id().with("fig_save_menu")).order(egui::Order::Foreground).fixed_pos(r.rect.left_bottom()).show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).inner_margin(MENU_PAD).show(ui, |ui| {
                        ui.set_width(150.0);
                        let editable = self.figwin.fig().is_some_and(|fig| !fig.external);
                        if widgets::menu_item(ui, "Save As FIG", "", false, editable, None).clicked() {
                            close = true;
                            self.fig_save_fig();
                        }
                        ui.separator();
                        if widgets::menu_item(ui, "Export Setup…", "", false, true, None).clicked() {
                            close = true;
                            self.fig_export_dialog();
                        }
                    });
                });
                let clicked_out = ui.input(|i| i.pointer.any_click()) && !area.response.hovered() && !r.hovered();
                if close || clicked_out {
                    self.figwin.save_menu = false;
                }
            }
        }

        widgets::ribbon_group(ui, "Labels and Annotations", |ui| {
            let buttons = [
                ("Title", Annot::Title),
                ("Subtitle", Annot::Subtitle),
                ("X-Label", Annot::XLabel),
                ("Y-Label", Annot::YLabel),
                ("Z-Label", Annot::ZLabel),
                ("Legend", Annot::Legend),
                ("Colorbar", Annot::Colorbar),
                ("Grid", Annot::Grid),
                ("X-Grid", Annot::XGrid),
                ("Y-Grid", Annot::YGrid),
            ];
            for (label, action) in buttons {
                let reason = self.annot_disabled_reason(action, None);
                let active = self.annot_is_active(action);
                let mut resp = fig_button(ui, label, reason.is_none(), active, |p, r, on| {
                    figure::paint_annot(p, r, action, on);
                });
                if let Some(r) = reason {
                    resp = resp.on_hover_text(r);
                }
                if resp.clicked() {
                    self.annot_click(action);
                }
            }
            ui.menu_button("▾", |ui| {
                for action in [Annot::ZGrid, Annot::MinorGrid, Annot::Box] {
                    self.annotation_menu_item(ui, action.label(), action, None);
                }
                ui.separator();
                self.annotation_menu_item(ui, "Remove Legend", Annot::Legend, Some(false));
                self.annotation_menu_item(ui, "Remove Colorbar", Annot::Colorbar, Some(false));
                self.annotation_menu_item(ui, "Remove Grid", Annot::Grid, Some(false));
                ui.separator();
                for name in ["R-Label", "Theta-Label", "Latitude Label", "Longitude Label", "R-Grid", "Theta-Grid", "Latitude Grid", "Longitude Grid"] {
                    unavailable_button(ui, name, "O modelo não oferece esta propriedade para esses eixos.");
                }
                ui.separator();
                for name in ["Line", "Arrow", "Text Arrow", "Double Arrow", "Textbox", "Rectangle", "Ellipse"] {
                    unavailable_button(ui, name, "O modelo de figuras não oferece objetos de anotação.");
                }
            }).response.on_hover_text("Mais rótulos, grades e anotações");
        });
    }

    fn annot_is_active(&self, action: Annot) -> bool {
        let Some(fig) = self.figwin.fig() else { return false };
        match action {
            Annot::Title => !fig.title.is_empty(),
            Annot::Subtitle => !fig.subtitle.is_empty(),
            Annot::XLabel => !fig.xlabel.is_empty(),
            Annot::YLabel => !fig.ylabel.is_empty(),
            Annot::ZLabel => !fig.zlabel.is_empty(),
            Annot::Legend => fig.legend,
            Annot::Colorbar => fig.colorbar,
            Annot::Grid => fig.xgrid && fig.ygrid && (!fig.kind.is_3d() || fig.zgrid),
            Annot::XGrid => fig.xgrid,
            Annot::YGrid => fig.ygrid,
            Annot::ZGrid => fig.zgrid,
            Annot::MinorGrid => fig.minor_grid,
            Annot::Box => fig.box_on,
        }
    }

    fn annot_disabled_reason(&self, action: Annot, set: Option<bool>) -> Option<&'static str> {
        match self.figwin.fig() {
            None => Some("Abra uma figura."),
            Some(fig) if !fig.editable() => Some("A imagem não possui objetos editáveis."),
            Some(fig) if (fig.kind.is_polar() || fig.kind.is_pie())
                && matches!(action, Annot::XLabel | Annot::YLabel | Annot::XGrid | Annot::YGrid | Annot::Box | Annot::MinorGrid) =>
                Some("Disponível para gráficos cartesianos."),
            Some(fig) if matches!(action, Annot::ZLabel | Annot::ZGrid) && !fig.kind.is_3d() =>
                Some("Disponível para gráficos tridimensionais."),
            Some(fig) if fig.renderer.is_makie() && !figure::cairo_supports_annotation(fig.kind, action) =>
                Some("O renderizador atual não aplica esta propriedade."),
            Some(fig) if action == Annot::Colorbar && !fig.kind.plotly_colorscale() && !fig.renderer.is_makie() =>
                Some("Este tipo de gráfico não usa uma escala de cores."),
            Some(fig) if set.is_some() => {
                let present = match action {
                    Annot::Legend => fig.legend,
                    Annot::Colorbar => fig.colorbar,
                    Annot::Grid => fig.xgrid || fig.ygrid || fig.zgrid,
                    _ => false,
                };
                (!present).then_some("A figura não tem este elemento.")
            }
            _ => None,
        }
    }

    fn annotation_menu_item(&mut self, ui: &mut egui::Ui, label: &str, action: Annot, set: Option<bool>) {
        let reason = self.annot_disabled_reason(action, set);
        let mut button = ui.add_enabled(reason.is_none(), egui::Button::new(label));
        if let Some(reason) = reason {
            button = button.on_disabled_hover_text(reason);
        }
        if button.clicked() {
            if action == Annot::Grid && set == Some(false) {
                self.figwin.checkpoint();
                if let Some(fig) = self.figwin.fig_mut() {
                    fig.xgrid = false;
                    fig.ygrid = false;
                    fig.zgrid = false;
                }
            } else {
                self.annot_click(action);
            }
            ui.close();
        }
    }

    fn annot_click(&mut self, a: Annot) {
        let Some(f) = self.figwin.fig().cloned() else { return };
        match a {
            Annot::Title | Annot::Subtitle | Annot::XLabel | Annot::YLabel | Annot::ZLabel => {
                let cur = match a {
                    Annot::Title => &f.title,
                    Annot::Subtitle => &f.subtitle,
                    Annot::XLabel => &f.xlabel,
                    Annot::ZLabel => &f.zlabel,
                    _ => &f.ylabel,
                };
                self.figwin.editing = Some((a, cur.clone(), true));
            }
            _ => {
                self.figwin.checkpoint();
                if let Some(f) = self.figwin.fig_mut() {
                    match a {
                        Annot::Legend => f.legend = !f.legend,
                        Annot::Colorbar => f.colorbar = !f.colorbar,
                        Annot::Grid => {
                            let three_d = f.kind.is_3d();
                            let on = !(f.xgrid && f.ygrid && (!three_d || f.zgrid));
                            f.xgrid = on;
                            f.ygrid = on;
                            if three_d {
                                f.zgrid = on;
                            }
                        }
                        Annot::ZGrid => f.zgrid = !f.zgrid,
                        Annot::XGrid => f.xgrid = !f.xgrid,
                        Annot::YGrid => f.ygrid = !f.ygrid,
                        Annot::MinorGrid => f.minor_grid = !f.minor_grid,
                        Annot::Box => f.box_on = !f.box_on,
                        _ => {}
                    }
                }
            }
        }
    }

    fn fig_ribbon_format(&mut self, ui: &mut egui::Ui) {
        let has = self.figwin.fig().is_some_and(|fig| fig.editable());
        let pick = self.figwin.pick;
        widgets::ribbon_group(ui, "Enable", |ui| {
            let on = self.figwin.plot_edit;
            if fig_button(ui, "Select &\nplot edit", has, on, |p, r, e| ic_cursor(p, r, e)).on_hover_text("Clique na figura para escolher os eixos, o título ou uma linha e mudar o seu formato").clicked() {
                self.figwin.plot_edit = !on;
                if on {
                    self.figwin.pick = None;
                } else if self.figwin.pick.is_none() {
                    self.figwin.pick = Some(Pick::Axes);
                }
            }
        });
        let text_on = has && matches!(pick, Some(Pick::Axes | Pick::Title));
        widgets::ribbon_group(ui, "Text", |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = RIBBON_TEXT_SPACING;
                ui.add_space(GAP_6);
                ui.add_enabled_ui(text_on, |ui| {
                    ui.horizontal(|ui| {
                        let mut name = self.figwin.fig().map(|f| f.font_name.clone()).unwrap_or_else(|| "Helvetica".into());
                        let before = name.clone();
                        egui::ComboBox::from_id_salt("fig_font").width(82.0).selected_text(&name).show_ui(ui, |ui| {
                            for n in ["Helvetica", "Arial", "Times", "Courier"] {
                                ui.selectable_value(&mut name, n.to_string(), n);
                            }
                        });
                        let mut size = self.figwin.fig().map(|f| f.font_size).unwrap_or(10.0);
                        let size0 = size;
                        ui.add(egui::DragValue::new(&mut size).range(6.0..=28.0).speed(0.2).max_decimals(0));
                        let grow = ui.small_button("A+").on_hover_text("Aumentar a letra").clicked();
                        let shrink = ui.small_button("A-").on_hover_text("Diminuir a letra").clicked();
                        if grow {
                            size += 1.0;
                        }
                        if shrink {
                            size -= 1.0;
                        }
                        if name != before || size != size0 {
                            self.figwin.checkpoint();
                            if let Some(f) = self.figwin.fig_mut() {
                                f.font_name = name;
                                f.font_size = size.clamp(6.0, 28.0);
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        let (bold, italic, align) = self.figwin.fig().map(|f| (f.title_bold, f.title_italic, f.title_align)).unwrap_or((true, false, TextAlign::Center));
                        let b = ui.selectable_label(bold, RichText::new(" B ").strong()).on_hover_text("Negrito (título)");
                        let i = ui.selectable_label(italic, RichText::new(" I ").italics()).on_hover_text("Itálico (título)");
                        let mut new_align = align;
                        for al in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
                            if align_button(ui, al, align == al).on_hover_text("Alinhamento do título").clicked() {
                                new_align = al;
                            }
                        }
                        if b.clicked() || i.clicked() || new_align != align {
                            self.figwin.checkpoint();
                            if let Some(f) = self.figwin.fig_mut() {
                                if b.clicked() {
                                    f.title_bold = !bold;
                                }
                                if i.clicked() {
                                    f.title_italic = !italic;
                                }
                                f.title_align = new_align;
                            }
                        }
                    });
                }).response.on_disabled_hover_text("Selecione os eixos ou o título para formatar o texto.");
                unavailable_button(ui, "Font Color", "O modelo não armazena cor de fonte independente.");
            });
        });
        let color_on = has && pick.is_some();
        widgets::ribbon_group(ui, "Color", |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = RIBBON_ROW_SPACING;
                ui.add_space(GAP_6);
                let (fill, edge) = match (self.figwin.fig(), pick) {
                    (Some(f), Some(Pick::Line(i))) => (f.axes_color, f.lines.get(i).map(|l| l.color).unwrap_or(f.edge_color)),
                    (Some(f), _) => (f.axes_color, f.edge_color),
                    _ => (Color32::WHITE, Color32::BLACK),
                };
                for (target, label, col) in [(ColorTarget::Fill, "Fill Color", fill), (ColorTarget::Edge, "Edge Color", edge)] {
                    let enabled = color_on && !(target == ColorTarget::Fill && matches!(pick, Some(Pick::Line(_) | Pick::Title)));
                    let open = self.figwin.color_popup == Some(target);
                    let (r, resp) = ui.allocate_exact_size(COLOUR_CHIP, if enabled { Sense::click() } else { Sense::hover() });
                    let p = ui.painter();
                    if open || (enabled && resp.hovered()) {
                        p.rect(r, CHIP_RADIUS, Color32::from_rgb(0xe6, 0xe6, 0xe6), Stroke::new(HAIRLINE, Color32::from_rgb(0xb8, 0xb8, 0xb8)), StrokeKind::Inside);
                    }
                    let sw = Rect::from_min_size(pos2(r.left() + 4.0, r.bottom() - 7.0), COLOUR_CHIP_BAR);
                    p.rect_filled(sw, 0.0, if enabled { col } else { Color32::from_rgb(0xf0, 0xa0, 0xa0) });
                    let pr = Rect::from_min_size(pos2(r.left() + 5.0, r.top() + 4.0), COLOUR_CHIP_PAPER);
                    p.rect_stroke(pr, ICON_RADIUS, Stroke::new(HAIRLINE, ink(enabled)), StrokeKind::Inside);
                    p.text(pos2(r.left() + 24.0, r.center().y), Align2::LEFT_CENTER, label, FontId::proportional(RIBBON_LABEL_PT), if enabled { crate::theme::text() } else { crate::theme::disabled() });
                    widgets::caret(p, pos2(r.right() - 9.0, r.center().y), if enabled { crate::theme::text() } else { crate::theme::disabled() });
                    if !enabled {
                        resp.clone().on_hover_text("Selecione um objeto compatível no gráfico.");
                    }
                    if resp.clicked() {
                        self.figwin.color_popup = if open { None } else { Some(target) };
                    }
                    if open {
                        self.color_popup(ui, r, target);
                    }
                }
            });
        });
        let line_on = has && pick.is_some() && pick != Some(Pick::Title);
        widgets::ribbon_group(ui, "Line", |ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = RIBBON_ROW_SPACING;
                ui.add_space(GAP_4);
                ui.add_enabled_ui(line_on, |ui| {
                    let (mut width, mut dash, mut mark, is_line) = match (self.figwin.fig(), pick) {
                        (Some(f), Some(Pick::Line(i))) => f.lines.get(i).map(|l| (l.width, l.dash, l.marker, true)).unwrap_or((0.5, Dash::Solid, Marker::None, true)),
                        (Some(f), _) => (f.axes_width, Dash::Solid, Marker::None, false),
                        _ => (0.5, Dash::Solid, Marker::None, false),
                    };
                    let (w0, d0, m0) = (width, dash, mark);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("≡").size(GLYPH_PT).color(crate::theme::muted()));
                        ui.add(egui::DragValue::new(&mut width).range(0.1..=10.0).speed(0.05).max_decimals(1)).on_hover_text("Line width");
                    });
                    ui.add_enabled_ui(is_line, |ui| {
                        egui::ComboBox::from_id_salt("fig_dash").width(96.0).selected_text(format!("Style  {}", dash.spec())).show_ui(ui, |ui| {
                            for d in Dash::ALL {
                                ui.selectable_value(&mut dash, d, d.label());
                            }
                        });
                        egui::ComboBox::from_id_salt("fig_marker").width(96.0).selected_text(format!("Marker  {}", if mark == Marker::None { "none" } else { mark.spec() })).show_ui(ui, |ui| {
                            for m in Marker::ALL {
                                ui.selectable_value(&mut mark, m, m.label());
                            }
                        });
                    }).response.on_disabled_hover_text("Selecione uma série para editar traço e marcador.");
                    if width != w0 || dash != d0 || mark != m0 {
                        self.figwin.checkpoint();
                        if let Some(f) = self.figwin.fig_mut() {
                            match pick {
                                Some(Pick::Line(i)) => {
                                    if let Some(l) = f.lines.get_mut(i) {
                                        l.width = width;
                                        l.dash = dash;
                                        l.marker = mark;
                                    }
                                }
                                _ => f.axes_width = width,
                            }
                        }
                    }
                }).response.on_disabled_hover_text("Selecione os eixos ou uma série.");
            });
        });
        let mut theme_rect = None;
        widgets::ribbon_group(ui, "Themes", |ui| {
            let r = fig_button(ui, "Theme", has, self.figwin.theme_menu, |p, r, on| ic_sun(p, r, on));
            widgets::caret(ui.painter(), pos2(r.rect.center().x, r.rect.bottom() - 10.0), if has { crate::theme::text() } else { crate::theme::disabled() });
            if r.clicked() {
                self.figwin.theme_menu = !self.figwin.theme_menu;
            }
            theme_rect = Some(r);
        });
        if self.figwin.theme_menu {
            if let Some(r) = theme_rect {
                let mut pick_dark = None;
                let dark = self.figwin.fig().is_some_and(|f| f.dark);
                let area = egui::Area::new(ui.id().with("fig_theme_menu")).order(egui::Order::Foreground).fixed_pos(r.rect.left_bottom()).show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.set_width(130.0);
                        if widgets::menu_item(ui, "Light Theme", "", !dark, true, None).clicked() {
                            pick_dark = Some(false);
                        }
                        if widgets::menu_item(ui, "Dark Theme", "", dark, true, None).clicked() {
                            pick_dark = Some(true);
                        }
                        unavailable_button(ui, "Auto", "O modelo salva apenas temas claro e escuro.");
                    });
                });
                if let Some(d) = pick_dark {
                    self.figwin.checkpoint();
                    if let Some(f) = self.figwin.fig_mut() {
                        f.dark = d;
                    }
                    self.figwin.theme_menu = false;
                } else if ui.input(|i| i.pointer.any_click()) && !area.response.hovered() && !r.hovered() {
                    self.figwin.theme_menu = false;
                }
            }
        }
        widgets::ribbon_group(ui, "Inspect", |ui| {
            if fig_button(ui, "More\nProperties", self.figwin.fig().is_some(), self.figwin.props_open, |p, r, e| ic_window(p, r, e, true)).clicked() {
                self.figwin.props_open = !self.figwin.props_open;
                if self.figwin.props_open && has {
                    self.figwin.plot_edit = true;
                    if self.figwin.pick.is_none() {
                        self.figwin.pick = Some(Pick::Axes);
                    }
                }
            }
        });
    }

    fn color_popup(&mut self, ui: &mut egui::Ui, anchor: Rect, target: ColorTarget) {
        let mut chosen = None;
        let area = egui::Area::new(ui.id().with(("fig_color_popup", target as u8))).order(egui::Order::Foreground).fixed_pos(anchor.left_bottom() + MENU_DROP).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).fill(crate::theme::panel()).inner_margin(COLOUR_POPUP_PAD).show(ui, |ui| {
                ui.spacing_mut().item_spacing = COLOUR_POPUP_SPACING;
                ui.label(RichText::new("Standard Colors").strong().color(crate::theme::text()));
                for row in STANDARD_COLORS.chunks(7) {
                    ui.horizontal(|ui| {
                        for c in row {
                            let col = Color32::from_rgb(c[0], c[1], c[2]);
                            let (r, resp) = ui.allocate_exact_size(COLOUR_SWATCH, Sense::click());
                            ui.painter().rect_filled(r, 0.0, col);
                            ui.painter().rect_stroke(r, 0.0, Stroke::new(if resp.hovered() { 2.0_f32 } else { 1.0 }, if resp.hovered() { Color32::from_rgb(0x40, 0x40, 0x40) } else { Color32::from_gray(0xb0) }), StrokeKind::Inside);
                            if resp.on_hover_text(rgb01(col)).clicked() {
                                chosen = Some(col);
                            }
                        }
                    });
                }
                if !self.figwin.recent.is_empty() {
                    ui.label(RichText::new("Recent Colors").strong().color(crate::theme::text()));
                    ui.horizontal(|ui| {
                        for col in self.figwin.recent.clone() {
                            let (r, resp) = ui.allocate_exact_size(COLOUR_SWATCH, Sense::click());
                            ui.painter().rect_filled(r, 0.0, col);
                            ui.painter().rect_stroke(r, 0.0, Stroke::new(HAIRLINE, Color32::from_gray(0xb0)), StrokeKind::Inside);
                            if resp.on_hover_text(rgb01(col)).clicked() {
                                chosen = Some(col);
                            }
                        }
                    });
                }
                ui.label(RichText::new("Custom").strong().color(crate::theme::text()));
                let mut cur = match (self.figwin.fig(), target, self.figwin.pick) {
                    (Some(f), ColorTarget::Edge, Some(Pick::Line(i))) => f.lines.get(i).map(|l| l.color).unwrap_or(f.edge_color),
                    (Some(f), ColorTarget::Edge, _) => f.edge_color,
                    (Some(f), ColorTarget::Fill, _) => f.axes_color,
                    _ => Color32::WHITE,
                };
                if ui.color_edit_button_srgba(&mut cur).changed() {
                    chosen = Some(cur);
                }
                ui.label(RichText::new("Preview").strong().color(crate::theme::text()));
                let (r, _) = ui.allocate_exact_size(COLOUR_PREVIEW, Sense::hover());
                ui.painter().rect_filled(r, 0.0, cur);
                ui.painter().rect_stroke(r, 0.0, Stroke::new(HAIRLINE, Color32::from_gray(0x90)), StrokeKind::Inside);
            });
        });
        if let Some(col) = chosen {
            self.figwin.checkpoint();
            let pick = self.figwin.pick;
            if let Some(f) = self.figwin.fig_mut() {
                match (target, pick) {
                    (ColorTarget::Fill, _) => f.axes_color = col,
                    (ColorTarget::Edge, Some(Pick::Line(i))) => {
                        if let Some(l) = f.lines.get_mut(i) {
                            l.color = col;
                        }
                    }
                    (ColorTarget::Edge, _) => f.edge_color = col,
                }
            }
            self.figwin.recent.retain(|c| *c != col);
            self.figwin.recent.insert(0, col);
            self.figwin.recent.truncate(7);
        } else if ui.input(|i| i.pointer.any_click()) && !area.response.hovered() && !ui.rect_contains_pointer(anchor) {
            self.figwin.color_popup = None;
        }
    }

    fn fig_ribbon_tools(&mut self, ui: &mut egui::Ui) {
        let f = self.figwin.fig();
        let has = f.is_some_and(|f| !f.external);
        let xy = f.is_some_and(|f| !f.external && f.kind.xy());
        let surf = f.is_some_and(|f| !f.external && f.kind.is_3d());
        let linked = f.is_some_and(|f| f.linked);
        let grid = f.is_some_and(|f| f.kind.plotly_colorscale() || f.kind.is_pie());
        widgets::ribbon_group(ui, "Exploration", |ui| {
            if fig_button(ui, "Basic\nFitting", xy, self.figwin.fitting_open, ic_fitting).on_hover_text(if xy { "Ajustar retas, polinómios e interpolantes aos dados" } else { "O ajuste requer uma figura editável com dados X/Y." }).clicked() {
                self.figwin.fitting_open = !self.figwin.fitting_open;
            }
            if fig_button(ui, "Data\nStatistics", has, self.figwin.stats_open, ic_stats).on_hover_text("Mínimo, máximo, média, mediana, moda, desvio e amplitude").clicked() {
                self.figwin.stats_open = !self.figwin.stats_open;
            }
            if fig_button(ui, "Data\nLinking", has, linked, ic_link).on_hover_text("Atualizar a figura quando a variável muda no Workspace").clicked() {
                self.figwin.checkpoint();
                if let Some(f) = self.figwin.fig_mut() {
                    f.linked = !f.linked;
                }
            }
        });
        widgets::ribbon_group(ui, "Camera", |ui| {
            if fig_button(ui, "Camera\nTools", surf, self.figwin.camera, ic_camera).on_hover_text(if surf { "Ative para arrastar e girar a figura" } else { "Disponível para gráficos tridimensionais editáveis." }).clicked() {
                self.figwin.camera = !self.figwin.camera;
                if self.figwin.camera {
                    self.figwin.plot_edit = false;
                    self.figwin.tab = FigTab::Camera;
                }
            }
        });
        widgets::ribbon_group(ui, "Color", |ui| {
            if fig_button(ui, "Colormap\nEditor", has && grid, self.figwin.colormap_open, ic_colormap).on_hover_text(if grid { "Editar mapa de cores" } else { "Este tipo de gráfico não usa um mapa de cores." }).clicked() {
                self.figwin.colormap_open = !self.figwin.colormap_open;
            }
        });
        widgets::ribbon_group(ui, "Export", |ui| {
            if fig_button(ui, "Generate\nFunction", has, false, ic_arrow).on_hover_text("Escreve uma função que refaz esta figura").clicked() {
                if let Some(f) = self.figwin.fig() {
                    let lang = f.renderer.code_lang().unwrap_or_else(|| self.active_lang().plot_lang());
                    self.figwin.generated = Some(figure::code(f, lang, true));
                }
            }
        });
    }

    fn fig_ribbon_camera(&mut self, ui: &mut egui::Ui) {
        widgets::ribbon_group(ui, "Camera", |ui| {
            if fig_button(ui, "Rotate 3D", true, !self.figwin.plot_edit, ic_camera)
                .on_hover_text("Arraste o gráfico para girar a câmera.")
                .clicked()
            {
                self.figwin.plot_edit = false;
            }
            if fig_button(ui, "Restore View", true, false, ic_arrow).clicked() {
                self.restore_figure_view();
            }
            if fig_button(ui, "Close Camera", true, false, |p, r, on| ic_window(p, r, on, false)).clicked() {
                self.figwin.camera = false;
                self.figwin.tab = FigTab::Tools;
            }
        });
    }

    fn fig_ribbon_layout(&mut self, ui: &mut egui::Ui) {
        let many = self.figwin.figs.len() > 1;
        widgets::ribbon_group(ui, "Display", |ui| {
            if fig_button(ui, "Tab All", many, many && !self.figwin.tiled, |p, r, on| ic_tiles(p, r, on, false)).clicked() {
                self.figwin.tiled = false;
            }
            if fig_button(ui, "Tile All", many, many && self.figwin.tiled, |p, r, on| ic_tiles(p, r, on, true)).clicked() {
                self.figwin.tiled = true;
            }
        });
    }

    fn figure_doc_tabs(&mut self, ui: &mut egui::Ui) {
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), DOC_TABS_H), Sense::hover());
        let p = ui.painter().clone();
        p.rect_filled(bar, 0.0, crate::theme::panel());
        p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(HAIRLINE, Color32::from_rgb(0xc8, 0xc8, 0xc8)));
        // pega (seis pontos)
        for k in 0..3 {
            p.circle_filled(pos2(bar.left() + 6.0, bar.top() + 7.0 + k as f32 * 4.0), 0.8, crate::theme::muted());
        }
        let mut x = bar.left() + 14.0;
        let mut close = None;
        let mut select = None;
        for (i, f) in self.figwin.figs.iter().enumerate() {
            let name = f.name();
            let w = p.layout_no_wrap(name.clone(), FontId::proportional(BODY_PT), crate::theme::text()).size().x + 30.0;
            let r = Rect::from_min_size(pos2(x, bar.top() + 1.0), vec2(w, bar.height() - 1.0));
            let resp = ui.interact(r, ui.id().with(("figdoc", f.number)), Sense::click());
            let active = i == self.figwin.cur && !self.figwin.tiled;
            if active {
                p.rect_filled(r, 0.0, crate::theme::panel());
                p.rect_filled(Rect::from_min_size(r.min, vec2(r.width(), TAB_MARK_H)), 0.0, SEL_BLUE);
            } else if resp.hovered() {
                p.rect_filled(r, 0.0, crate::theme::hover());
            }
            p.line_segment([r.right_top(), r.right_bottom()], Stroke::new(HAIRLINE, Color32::from_rgb(0xd8, 0xd8, 0xd8)));
            p.text(pos2(r.left() + 8.0, r.center().y + 1.0), Align2::LEFT_CENTER, &name, FontId::proportional(BODY_PT), crate::theme::text());
            let cr = Rect::from_center_size(pos2(r.right() - 11.0, r.center().y + 1.0), DOC_CLOSE_BOX);
            let cresp = ui.interact(cr, ui.id().with(("figdoc_close", f.number)), Sense::click());
            let cc = if cresp.hovered() { RED } else { Color32::from_gray(0x55) };
            p.line_segment([cr.left_top() + DOC_CLOSE_INSET, cr.right_bottom() - DOC_CLOSE_INSET], Stroke::new(HAIRLINE, cc));
            p.line_segment([cr.right_top() + DOC_CLOSE_MIRROR_A, cr.left_bottom() + DOC_CLOSE_MIRROR_B], Stroke::new(HAIRLINE, cc));
            if cresp.clicked() {
                close = Some(i);
            } else if resp.clicked() {
                select = Some(i);
            }
            x += w;
        }
        // menu "⋮"
        let mr = Rect::from_center_size(pos2(bar.right() - 14.0, bar.center().y), DOC_MENU_DOTS);
        for k in 0..3 {
            p.circle_filled(pos2(mr.center().x, mr.top() + 4.0 + k as f32 * 5.0), 1.2, crate::theme::text());
        }
        let mresp = ui.interact(mr, ui.id().with("figdoc_menu"), Sense::click());
        mresp.context_menu(|ui| self.fig_doc_menu(ui));
        if mresp.clicked() {
            self.figwin.dots_menu = !self.figwin.dots_menu;
        }
        if self.figwin.dots_menu {
            let area = egui::Area::new(ui.id().with("figdoc_menu_area")).order(egui::Order::Foreground).fixed_pos(mr.left_bottom() + MENU_DROP_LEFT).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(170.0);
                    self.fig_doc_menu(ui);
                });
            });
            if ui.input(|i| i.pointer.any_click()) && !area.response.hovered() && !mresp.hovered() {
                self.figwin.dots_menu = false;
            }
        }
        if let Some(i) = select {
            self.figwin.cur = i;
            self.figwin.pick = None;
            self.figwin.editing = None;
        }
        if let Some(i) = close {
            self.figwin.close(i);
        }
    }

    fn fig_doc_menu(&mut self, ui: &mut egui::Ui) {
        let has = !self.figwin.figs.is_empty();
        if widgets::menu_item(ui, "Close Figure", "", false, has, None).clicked() {
            let i = self.figwin.cur;
            self.figwin.close(i);
            self.figwin.dots_menu = false;
        }
        if widgets::menu_item(ui, "Close All Figures", "", false, has, None).clicked() {
            while !self.figwin.figs.is_empty() {
                self.figwin.close(0);
            }
            self.figwin.dots_menu = false;
        }
        ui.separator();
        let many = self.figwin.figs.len() > 1;
        if widgets::menu_item(ui, "Tab All", "", !self.figwin.tiled, many, None).clicked() {
            self.figwin.tiled = false;
            self.figwin.dots_menu = false;
        }
        if widgets::menu_item(ui, "Tile All", "", self.figwin.tiled, many, None).clicked() {
            self.figwin.tiled = true;
            self.figwin.dots_menu = false;
        }
    }

    fn figure_tiles(&mut self, ui: &mut egui::Ui, area: Rect) {
        let n = self.figwin.figs.len();
        let cols = (n as f32).sqrt().ceil() as usize;
        let rows = n.div_ceil(cols);
        let (w, h) = (area.width() / cols as f32, area.height() / rows as f32);
        for i in 0..n {
            let r = Rect::from_min_size(pos2(area.left() + w * (i % cols) as f32, area.top() + h * (i / cols) as f32), vec2(w, h)).shrink(2.0);
            let mut fig = self.figwin.figs[i].clone();
            let pick = if i == self.figwin.cur { self.figwin.pick } else { None };
            let columns = self.figwin.project_browser(&mut fig);
            figure::paint(&fig, ui.painter(), r, plot_browser::drawn_pick(pick, columns.as_deref()));
            if let Some((texture, size)) = self.figwin.render_texture_in(ui.ctx(), &fig, Some(r)) {
                paint_rendered_image(ui.painter(), &texture, size, r);
            }
            ui.painter().rect_stroke(r, 0.0, Stroke::new(if i == self.figwin.cur { 2.0_f32 } else { 1.0 }, if i == self.figwin.cur { SEL_BLUE } else { crate::theme::border() }), StrokeKind::Inside);
            ui.painter().text(r.left_top() + TILE_LABEL, Align2::LEFT_TOP, self.figwin.figs[i].name(), FontId::proportional(SMALL_LABEL_PT), crate::theme::muted());
            let response = ui.interact(r, ui.id().with(("tile", i)), Sense::click());
            let inspect = Self::inspector_menu(&response);
            if response.clicked() || inspect {
                self.figwin.cur = i;
                self.figwin.pick = None;
                self.figwin.props_open |= inspect;
            }
        }
    }

    /// Canvas de uma figura que é só uma imagem do código do usuário: mostra a imagem ajustada à área.
    fn external_canvas(&mut self, ui: &mut egui::Ui, canvas: Rect, fig: &Fig) {
        ui.painter().rect_filled(canvas, 0.0, crate::theme::canvas());
        let image_area = Rect::from_min_max(canvas.min, pos2(canvas.right(), canvas.bottom() - 22.0));
        if let Some((texture, size)) = self.figwin.render_texture_in(ui.ctx(), fig, Some(image_area)) {
            paint_rendered_image(ui.painter(), &texture, size, image_area);
            ui.painter().text(
                pos2(canvas.center().x, canvas.bottom() - 11.0),
                Align2::CENTER_CENTER,
                format!("Imagem gerada pelo código · {}×{} px · edite o script e rode de novo para mudá-la", size[0], size[1]),
                FontId::proportional(RIBBON_LABEL_PT),
                crate::theme::muted(),
            );
        }
    }

    fn inspector_menu(response: &egui::Response) -> bool {
        let mut open = false;
        response.context_menu(|ui| {
            if ui.button("Property Inspector").clicked() {
                open = true;
                ui.close();
            }
        });
        open
    }

    fn figure_canvas(&mut self, ui: &mut egui::Ui, canvas: Rect) {
        let Some(mut fig) = self.figwin.fig().cloned() else {
            ui.painter().rect_filled(canvas, 0.0, Color32::from_rgb(0xf5, 0xf5, 0xf5));
            ui.painter().text(canvas.center(), Align2::CENTER_CENTER, "Sem figuras. Escolha uma variável no Workspace e um tipo de gráfico no PLOTS.", FontId::proportional(CANVAS_PT), crate::theme::muted());
            return;
        };
        if self.figwin.interactive.contains_key(&fig.number) {
            let toolbar = Rect::from_min_size(canvas.min, vec2(canvas.width(), CANVAS_TOOLBAR_H));
            let response = ui.interact(toolbar, ui.id().with(("interactive_inspector", fig.number)), Sense::click());
            self.figwin.props_open |= Self::inspector_menu(&response);
            self.interactive_canvas(ui, canvas, fig.number);
            return;
        }
        if !fig.editable() {
            self.external_canvas(ui, canvas, &fig);
            let response = ui.interact(canvas, ui.id().with(("external_inspector", fig.number)), Sense::click());
            self.figwin.props_open |= Self::inspector_menu(&response);
            return;
        }
        let columns = self.figwin.project_browser(&mut fig);
        let capturing = self.figwin.capture.is_some();
        let pick = if capturing { None } else { self.figwin.pick };
        let mut external_image = false;
        let mut lay;
        if fig.renderer == FigureRenderer::Rust {
            let export_background = match self.figwin.capture {
                Some(Capture::Export { number, setup, .. }) if number == fig.number => {
                    Some(setup.background().unwrap_or_else(|| {
                        if self.figwin.export_black.is_some() { Color32::WHITE } else { Color32::BLACK }
                    }))
                }
                _ => None,
            };
            lay = if let Some(background) = export_background {
                fig.paint_for_export(ui.painter(), canvas, background)
            } else {
                figure::paint(&fig, ui.painter(), canvas, plot_browser::drawn_pick(pick, columns.as_deref()))
            };
        } else {
            lay = figure::interaction_layout(&fig, ui.painter(), canvas);
            ui.painter().rect_filled(canvas, 0.0, fig.bg());
            if let Some((texture, size)) = self.figwin.render_texture_in(ui.ctx(), &fig, Some(canvas)) {
                external_image = true;
                let image = image_rect(canvas, size);
                paint_rendered_image(ui.painter(), &texture, size, canvas);
                if let Some(area) = fig.last_render.as_ref().and_then(|render| render.plot_area) {
                    lay.align_axes(plot_area_rect(image, area));
                    lay.dots = Rect::from_center_size(pos2(lay.axes.right() - 8.0, lay.axes.top() - 12.0), AXES_DOTS);
                }
            } else {
                let message = match &fig.render_state {
                    crate::figure::FigureRenderState::Rendering { .. } => format!("Renderizando com {}…", fig.renderer.label()),
                    crate::figure::FigureRenderState::Failed { .. } => "A renderização falhou; consulte o aviso acima.".to_owned(),
                    _ => format!("Aguardando renderização com {}…", fig.renderer.label()),
                };
                let color = if fig.dark { Color32::LIGHT_GRAY } else { crate::theme::muted() };
                ui.painter().text(canvas.center(), Align2::CENTER_CENTER, message, FontId::proportional(CANVAS_PT), color);
            }
        }
        if external_image {
            match pick {
                Some(Pick::Axes) => {
                    ui.painter().rect_stroke(lay.axes, 0.0, Stroke::new(HAIRLINE_EMPHASIS, SEL_BLUE), StrokeKind::Outside);
                }
                Some(Pick::Title) => {
                    ui.painter().rect_stroke(lay.title, 0.0, Stroke::new(HAIRLINE_EMPHASIS, SEL_BLUE), StrokeKind::Outside);
                }
                Some(Pick::Line(index)) => {
                    if let Some(points) = lay.lines.get(index) {
                        for point in points.iter().step_by((points.len() / 12).max(1)) {
                            ui.painter().rect_filled(Rect::from_center_size(*point, LINE_POINT), 0.0, SEL_BLUE);
                        }
                    }
                }
                None => {}
            }
        }
        // Alças de redimensionar: só aparecem com o ponteiro na borda dos eixos, para não
        // parecer uma moldura permanente em volta do gráfico (pedido do dono).
        if self.figwin.plot_edit && self.figwin.pick == Some(Pick::Axes) {
            if let Some(pos) = ui.ctx().pointer_latest_pos() {
                let near = lay.axes.expand(8.0).contains(pos)
                    && !lay.axes.shrink(8.0).contains(pos);
                if near {
                    let p = ui.painter();
                    for q in [lay.axes.left_top(), lay.axes.center_top(), lay.axes.right_top(), lay.axes.left_center(), lay.axes.right_center(), lay.axes.left_bottom(), lay.axes.center_bottom(), lay.axes.right_bottom()] {
                        let r = Rect::from_center_size(q, RESIZE_HANDLE);
                        p.rect_filled(r, 0.0, crate::theme::canvas());
                        p.rect_stroke(r, 0.0, Stroke::new(HAIRLINE, SEL_BLUE), StrokeKind::Inside);
                    }
                }
            }
        }
        let resp = ui.interact(canvas, ui.id().with(("figcanvas", fig.number)), Sense::click_and_drag());

        if !capturing {
            if let Some(pos) = resp.interact_pointer_pos().filter(|_| resp.secondary_clicked()) {
                self.figwin.browser_selection = None;
                self.figwin.pick = if lay.title.contains(pos) && !fig.title.is_empty() {
                    Some(Pick::Title)
                } else {
                    plot_browser::hit_series(&mut lay, pos, columns.as_deref()).or(Some(Pick::Axes))
                };
            }
            self.figwin.props_open |= Self::inspector_menu(&resp);
        }

        // "..." da barra de ferramentas dos eixos
        let hover_axes = resp.hover_pos().is_some_and(|p| lay.axes.expand(24.0).contains(p));
        if !capturing && (hover_axes || self.figwin.dots_menu) {
            for k in 0..3 {
                ui.painter().circle_filled(pos2(lay.dots.center().x - 5.0 + k as f32 * 5.0, lay.dots.center().y), 1.3, Color32::from_gray(0x40));
            }
        }
        let dots = ui.interact(lay.dots, ui.id().with("figdots"), Sense::click());
        if dots.clicked() {
            self.figwin.axes_menu = !self.figwin.axes_menu;
        }
        if !capturing && self.figwin.axes_menu {
            let area = egui::Area::new(ui.id().with("fig_axes_toolbar")).order(egui::Order::Foreground).fixed_pos(lay.dots.left_bottom() + MENU_DROP_LEFT).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(170.0);
                    self.axes_toolbar_menu(ui);
                });
            });
            if ui.input(|i| i.pointer.any_click()) && !area.response.hovered() && !dots.hovered() {
                self.figwin.axes_menu = false;
            }
        }

        // editar título / rótulos
        if let Some((what, mut text, focus)) = self.figwin.editing.clone().filter(|_| !capturing) {
            let r = match what {
                Annot::Title => lay.title,
                Annot::Subtitle => lay.subtitle,
                Annot::XLabel => lay.xlabel,
                _ => Rect::from_center_size(pos2(lay.axes.left() - 40.0, lay.axes.center().y), LABEL_EDIT_DEFAULT),
            };
            let r = Rect::from_center_size(r.center(), vec2(r.width().max(LABEL_EDIT.x), LABEL_EDIT.y));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
            let te = child.add(
                egui::TextEdit::singleline(&mut text)
                    .desired_width(r.width())
                    .horizontal_align(Align::Center)
                    .font(FontId::proportional(EDITOR_PT))
                    .text_color(crate::theme::text())
                    .background_color(crate::theme::sunken()),
            );
            child.painter().rect_stroke(r, 0.0, Stroke::new(HAIRLINE, SEL_BLUE), StrokeKind::Outside);
            if focus {
                te.request_focus();
            }
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            let esc = ui.input(|i| i.key_pressed(Key::Escape));
            if esc {
                self.figwin.editing = None;
            } else if (te.lost_focus() && !focus) || enter {
                self.figwin.checkpoint();
                if let Some(f) = self.figwin.fig_mut() {
                    match what {
                        Annot::Title => f.title = text,
                        Annot::Subtitle => f.subtitle = text,
                        Annot::XLabel => f.xlabel = text,
                        Annot::ZLabel => f.zlabel = text,
                        _ => f.ylabel = text,
                    }
                }
                self.figwin.editing = None;
            } else {
                self.figwin.editing = Some((what, text, false));
            }
        }

        // cliques: escolher (plot edit), editar com duplo clique, pan/zoom/rotação
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.double_clicked() {
                let what = if lay.title.contains(pos) {
                    Some(Annot::Title)
                } else if lay.xlabel.contains(pos) {
                    Some(Annot::XLabel)
                } else if lay.ylabel.contains(pos) {
                    Some(Annot::YLabel)
                } else {
                    None
                };
                if let Some(a) = what {
                    self.annot_click(a);
                }
            } else if resp.clicked() && self.figwin.editing.is_none() && !dots.hovered() {
                if self.figwin.plot_edit {
                    self.figwin.browser_selection = None;
                    self.figwin.pick = if lay.title.contains(pos) && !fig.title.is_empty() {
                        Some(Pick::Title)
                    } else {
                        plot_browser::hit_series(&mut lay, pos, columns.as_deref())
                            .or_else(|| lay.axes.contains(pos).then_some(Pick::Axes))
                    };
                    self.figwin.color_popup = None;
                }
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) {
            self.figwin.drag_last = resp.interact_pointer_pos();
            if !self.figwin.plot_edit && (!fig.kind.is_3d() || self.figwin.camera) {
                self.figwin.checkpoint();
            }
        }
        if resp.dragged_by(egui::PointerButton::Primary) && !self.figwin.plot_edit {
            if let (Some(last), Some(now)) = (self.figwin.drag_last, resp.interact_pointer_pos()) {
                if fig.kind.is_3d() && self.figwin.camera {
                    if let Some(f) = self.figwin.fig_mut() {
                        f.az -= (now.x - last.x) * 0.5;
                        f.el = (f.el + (now.y - last.y) * 0.5).clamp(-90.0, 90.0);
                    }
                } else if !fig.kind.is_3d() {
                    if let (Some(a), Some(b)) = (lay.to_data(last), lay.to_data(now)) {
                        let ([x0, x1, y0, y1], lx, ly) = fig.limits();
                        if !lx && !ly {
                            let (dx, dy) = (a.0 - b.0, a.1 - b.1);
                            if let Some(f) = self.figwin.fig_mut() {
                                f.view = Some([x0 + dx, x1 + dx, y0 + dy, y1 + dy]);
                            }
                        }
                    }
                }
                self.figwin.drag_last = Some(now);
            }
        }
        if resp.drag_stopped() {
            self.figwin.drag_last = None;
        }
        if resp.hovered() && lay.map.is_some() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 && !fig.limits().1 && !fig.limits().2 {
                if let (Some(p), Some(f)) = (resp.hover_pos(), self.figwin.fig_mut()) {
                    if let Some((cx, cy)) = lay.to_data(p) {
                        let ([x0, x1, y0, y1], _, _) = f.limits();
                        let k = (1.0 - scroll as f64 * 0.002).clamp(0.5, 2.0);
                        f.view = Some([cx - (cx - x0) * k, cx + (x1 - cx) * k, cy - (cy - y0) * k, cy + (y1 - cy) * k]);
                    }
                }
            }
            // dica de dados (datatip) ao passar sobre um ponto
            if let Some(p) = resp.hover_pos() {
                let mut best: Option<(f32, usize, usize)> = None;
                for (si, pts) in lay.lines.iter().enumerate() {
                    for (k, q) in pts.iter().enumerate() {
                        let d = q.distance(p);
                        if d < 7.0 && best.is_none_or(|b| d < b.0) {
                            best = Some((d, si, k));
                        }
                    }
                }
                if let Some((_, si, k)) = best {
                    let point = lay.lines[si][k];
                    let values = if fig.kind.xy() || fig.kind == FigKind::Histogram {
                        lay.to_data(point)
                    } else {
                        let (xs, ys) = fig.xy(si);
                        xs.get(k).zip(ys.get(k)).map(|(x, y)| (*x, *y))
                    };
                    if let Some((x, y)) = values {
                        ui.painter().circle(point, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 200), Stroke::new(HAIRLINE_EMPHASIS, Color32::BLACK));
                        let text = format!("X {}\nY {}", figure::fmt_g(x, 5), figure::fmt_g(y, 5));
                        let g = ui.painter().layout_no_wrap(text, FontId::proportional(BODY_PT), Color32::BLACK);
                        let tr = Rect::from_min_size(point + vec2(DATATIP_DX, -g.size().y - DATATIP_DY), g.size() + DATATIP_PAD);
                        ui.painter().rect(tr, 0.0, Color32::from_rgb(0xff, 0xff, 0xe8), Stroke::new(HAIRLINE, Color32::from_gray(0x60)), StrokeKind::Inside);
                        ui.painter().galley(tr.min + DATATIP_TEXT, g, Color32::BLACK);
                    }
                }
            }
        }
        if ui.input(|i| i.key_pressed(Key::Delete)) && self.figwin.plot_edit && self.figwin.editing.is_none() {
            if let Some(Pick::Title) = self.figwin.pick {
                self.figwin.checkpoint();
                if let Some(f) = self.figwin.fig_mut() {
                    f.title.clear();
                }
                self.figwin.pick = Some(Pick::Axes);
            }
        }
        self.figwin.layout = if let Some(columns) = columns {
            let count = self.figwin.fig().map_or(0, |f| f.lines.len());
            plot_browser::source_layout(lay, &columns, count)
        } else {
            lay
        };
    }

    fn restore_figure_view(&mut self) {
        self.figwin.checkpoint();
        if let Some(fig) = self.figwin.fig_mut() {
            fig.view = None;
            fig.az = -37.5;
            fig.el = 30.0;
        }
    }

    fn axes_toolbar_menu(&mut self, ui: &mut egui::Ui) {
        let has_axes = self.figwin.fig().is_some_and(|f| !(f.kind.is_pie() || f.kind.is_3d() || f.kind.is_polar()));
        if widgets::menu_item(ui, "Zoom In", "", false, has_axes, None).clicked() {
            self.figwin.checkpoint();
            if let Some(f) = self.figwin.fig_mut() {
                f.zoom(0.5);
            }
            self.figwin.axes_menu = false;
        }
        if widgets::menu_item(ui, "Zoom Out", "", false, has_axes, None).clicked() {
            self.figwin.checkpoint();
            if let Some(f) = self.figwin.fig_mut() {
                f.zoom(2.0);
            }
            self.figwin.axes_menu = false;
        }
        if widgets::menu_item(ui, "Restore View", "", false, true, None).clicked() {
            self.restore_figure_view();
            self.figwin.axes_menu = false;
        }
        ui.separator();
        if widgets::menu_item(ui, "Export Setup…", "", false, true, None).clicked() {
            self.fig_export_dialog();
            self.figwin.axes_menu = false;
        }
        if widgets::menu_item(ui, "Copy as Image", "", false, true, None).clicked() {
            self.figwin.capture = Some(Capture::Clipboard);
            self.figwin.axes_menu = false;
        }
    }

    fn code_panel(&mut self, ui: &mut egui::Ui, r: Rect) {
        let Some(f) = self.figwin.fig() else { return };
        let lang = f.renderer.code_lang().unwrap_or_else(|| self.active_lang().plot_lang());
        let code = figure::code(f, lang, false);
        ui.painter().rect_filled(r, 0.0, crate::theme::panel());
        ui.painter().line_segment([r.left_top(), r.left_bottom()], Stroke::new(HAIRLINE, crate::theme::border()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(8.0)));
        child.horizontal(|ui| {
            ui.label(RichText::new("Código da figura").strong().color(crate::theme::text()));
            if ui.small_button("Copiar").clicked() {
                self.platform.copy_text(ui.ctx(), &code);
            }
            if ui.small_button("Novo script").on_hover_text("Abre o código num script novo").clicked() {
                self.actions.push(Action::NewScriptWith(code.clone()));
            }
        });
        child.add_space(GAP_4);
        egui::ScrollArea::both().id_salt("fig_code").auto_shrink([false, false]).show(&mut child, |ui| {
            ui.add(egui::Label::new(RichText::new(&code).monospace().size(RIBBON_LABEL_PT).color(crate::theme::text())).wrap_mode(egui::TextWrapMode::Extend));
        });
    }

    /// Janelas pequenas dentro da janela Figures: Colormap Editor, More Properties, Generate Function.
    fn figure_dialogs(&mut self, ctx: &egui::Context) {
        self.show_export_setup(ctx);
        if self.figwin.colormap_open {
            let mut open = true;
            egui::Window::new("Colormap Editor").open(&mut open).resizable(false).default_width(300.0).show(ctx, |ui| {
                let cur = self.figwin.fig().map(|f| f.colormap).unwrap_or(Colormap::Parula);
                for cm in Colormap::ALL {
                    ui.horizontal(|ui| {
                        let (r, resp) = ui.allocate_exact_size(COLORMAP_ROW, Sense::click());
                        for i in 0..60 {
                            let rr = Rect::from_min_max(pos2(r.left() + r.width() * i as f32 / 60.0, r.top()), pos2(r.left() + r.width() * (i + 1) as f32 / 60.0 + 0.5, r.bottom()));
                            ui.painter().rect_filled(rr, 0.0, cm.at(i as f64 / 59.0));
                        }
                        ui.painter().rect_stroke(r, 0.0, Stroke::new(if cm == cur { 2.0_f32 } else { 1.0 }, if cm == cur { SEL_BLUE } else { crate::theme::border() }), StrokeKind::Outside);
                        let l = ui.selectable_label(cm == cur, cm.label());
                        if resp.clicked() || l.clicked() {
                            self.figwin.checkpoint();
                            if let Some(f) = self.figwin.fig_mut() {
                                f.colormap = cm;
                            }
                        }
                    });
                }
            });
            self.figwin.colormap_open = open;
        }
        if let Some(code) = self.figwin.generated.clone() {
            let mut open = true;
            egui::Window::new("Generate Function").open(&mut open).default_size([520.0, 380.0]).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Copiar").clicked() {
                        self.platform.copy_text(ui.ctx(), &code);
                    }
                    if ui.button("Abrir como script").clicked() {
                        self.actions.push(Action::NewScriptWith(code.clone()));
                    }
                });
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(&code).monospace().size(BODY_PT)).wrap_mode(egui::TextWrapMode::Extend));
                });
            });
            if !open {
                self.figwin.generated = None;
            }
        }
        if let Some(request) = self.figure_package_pending.take() {
            let mut keep = true;
            egui::Modal::new(egui::Id::new("figure_package_install")).show(ctx, |ui| {
                ui.heading(format!("Instalar {}?", request.package));
                ui.label(self.display_name(&request.kernel));
                ui.label("Isso altera o ambiente associado ao kernel. Após a instalação, tentaremos renderizar esta figura novamente.");
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        keep = false;
                    }
                    if ui.button("Instalar e renderizar").clicked() {
                        self.actions.push(Action::InstallFigurePackage(request.clone()));
                        keep = false;
                    }
                });
            });
            if keep {
                self.figure_package_pending = Some(request);
            }
        }
    }

    fn property_inspector(&mut self, ui: &mut egui::Ui) {
        let Some(current) = self.figwin.fig_mut() else { return };
        current.ensure_series_ids();
        let mut fig = current.clone();
        let mut objects = self.figwin.browser.get(&fig.number).cloned().unwrap_or_default();
        let mut selected = match self.figwin.pick {
            Some(Pick::Axes) => BrowserKey::Axes,
            Some(Pick::Title) => BrowserKey::Text,
            Some(Pick::Line(i)) => fig.lines.get(i).map_or(BrowserKey::Axes, |line| BrowserKey::Series(line.id)),
            None => self.figwin.browser_selection.filter(|(number, _)| *number == fig.number)
                .map_or(BrowserKey::Figure, |(_, key)| key),
        };
        let interactive = self.figwin.interactive.get(&fig.number).map(|(renderer, _)| *renderer);
        let browser_action = egui::Frame::new()
            .fill(crate::theme::panel())
            .inner_margin(egui::Margin::symmetric(BROWSER_PAD_X, BROWSER_PAD_Y))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = ui.ctx().global_style().spacing.item_spacing;
                plot_browser::show(ui, &fig, &objects, interactive, selected)
            })
            .inner;
        if let Some(action) = browser_action {
            match action {
                BrowserAction::Select(key) => {
                    self.figwin.pick = key.pick(&fig);
                    self.figwin.browser_selection = Some((fig.number, key));
                    selected = key;
                    plot_browser::focus_inspector(ui, &fig, key);
                }
                action => {
                    let deleted = matches!(action, BrowserAction::Delete(_));
                    if plot_browser::edit(action, &mut fig, &mut objects) {
                        self.figwin.checkpoint();
                        self.figwin.browser.insert(fig.number, objects);
                        *self.figwin.fig_mut().expect("current figure") = fig.clone();
                        if deleted {
                            self.figwin.pick = Some(Pick::Axes);
                            selected = BrowserKey::Axes;
                        }
                        ui.ctx().request_repaint();
                    }
                }
            }
        }
        let before = fig.render_inputs();
        let kernel_available = self.kernel_figure_renderer().is_some();
        let renderer = super::inspector::show(ui, &mut fig, Some(selected), interactive, kernel_available);
        if let Some(current) = self.figwin.fig() {
            if fig.render_inputs() != before || fig.inspector != current.inspector {
                self.figwin.checkpoint();
                if let Some(slot) = self.figwin.fig_mut() {
                    *slot = fig;
                }
            }
        }
        if let Some(use_kernel) = renderer {
            self.select_figure_renderer(use_kernel);
        }
    }

    fn basic_fitting_ui(&mut self, ui: &mut egui::Ui) {
        let Some(fig) = self.figwin.fig().cloned() else {
            ui.label("Sem figura.");
            return;
        };
        if !fig.kind.xy() {
            ui.label(RichText::new("Basic Fitting funciona com gráficos de linha (plot, area, scatter, stairs, stem, semilog).").color(crate::theme::muted()));
            return;
        }
        let mut f = fig.clone();
        ui.spacing_mut().item_spacing = TOOL_SPACING;
        ui.horizontal(|ui| {
            ui.label("Data:");
            let n = f.data.series().len();
            egui::ComboBox::from_id_salt("bf_data").width(200.0).selected_text(format!("data{}", f.fit_series + 1)).show_ui(ui, |ui| {
                for i in 0..n {
                    ui.selectable_value(&mut f.fit_series, i, format!("data{}", i + 1));
                }
            });
            ui.checkbox(&mut f.fit_center, "Center and scale x-axis data");
        });
        egui::CollapsingHeader::new(RichText::new("TYPES OF FIT").strong()).default_open(true).show(ui, |ui| {
            egui::Frame::new().fill(crate::theme::panel()).stroke(Stroke::new(HAIRLINE, crate::theme::border())).inner_margin(FIT_FRAME_PAD).show(ui, |ui| {
                egui::Grid::new("bf_types").num_columns(2).spacing(FIT_TYPES_SPACING).show(ui, |ui| {
                    for (k, kind) in FitKind::ALL.iter().enumerate() {
                        let mut on = f.fits.contains(kind);
                        if ui.checkbox(&mut on, kind.label()).changed() {
                            if on {
                                f.fits.push(*kind);
                                self.figwin.fit_tab = f.fits.len() - 1;
                            } else {
                                f.fits.retain(|x| x != kind);
                            }
                        }
                        if k % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
            });
        });
        let fits = f.computed_fits();
        egui::CollapsingHeader::new(RichText::new("FIT RESULTS").strong()).default_open(true).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Significant digits:");
                egui::ComboBox::from_id_salt("bf_digits").width(50.0).selected_text(f.fit_digits.to_string()).show_ui(ui, |ui| {
                    for d in 2..=8 {
                        ui.selectable_value(&mut f.fit_digits, d, d.to_string());
                    }
                });
            });
            egui::Frame::new().fill(crate::theme::panel()).stroke(Stroke::new(HAIRLINE, crate::theme::border())).inner_margin(FIT_FRAME_PAD).show(ui, |ui| {
                ui.set_min_height(110.0);
                if fits.is_empty() {
                    ui.label(RichText::new("Marque um tipo de ajuste acima.").color(crate::theme::muted()));
                    return;
                }
                let tab = self.figwin.fit_tab.min(fits.len() - 1);
                ui.horizontal(|ui| {
                    for (i, ft) in fits.iter().enumerate() {
                        if ui.selectable_label(i == tab, ft.kind.label()).clicked() {
                            self.figwin.fit_tab = i;
                        }
                    }
                });
                ui.separator();
                let ft = &fits[tab];
                egui::Grid::new("bf_res").num_columns(2).spacing(FIT_RESULTS_SPACING).show(ui, |ui| {
                    ui.checkbox(&mut f.show_eq, "Equation");
                    ui.label(RichText::new(ft.equation(f.fit_digits)).italics());
                    ui.end_row();
                    ui.checkbox(&mut f.show_r2, "R²");
                    ui.label(figure::fmt_g(ft.r2, f.fit_digits));
                    ui.end_row();
                    ui.checkbox(&mut f.show_norm, "Norm of residuals");
                    ui.label(figure::fmt_g(ft.norm_resid, f.fit_digits));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    if ui.button("Copiar coeficientes").clicked() {
                        let values = ft.coef.iter().map(|c| format!("{c}")).collect::<Vec<_>>().join(", ");
                        self.platform.copy_text(ui.ctx(), &values);
                    }
                    let can_export = matches!(ft.kind, FitKind::Poly(_)) && self.active.is_some();
                    if ui.add_enabled(can_export, egui::Button::new("Export to Workspace")).on_hover_text("Cria uma variável com os coeficientes no kernel").clicked() {
                        let name = format!("fit_{}", ft.kind.legend().replace(' ', "_").replace("th_degree", "deg"));
                        let lang = self.active_lang();
                        let list = ft.coef.iter().map(|c| format!("{c:e}")).collect::<Vec<_>>().join(", ");
                        let code = match lang.plot_lang() {
                            Lang::R => format!("{name} <- c({list})"),
                            _ => format!("{name} = [{list}]"),
                        };
                        self.run_active(&code, Some(code.clone()));
                        self.actions.push(Action::RefreshWorkspace);
                    }
                });
            });
        });
        egui::CollapsingHeader::new(RichText::new("ERROR ESTIMATION (RESIDUALS)").strong()).default_open(false).show(ui, |ui| {
            let (x, y) = f.xy(f.fit_series);
            for ft in &fits {
                let res: Vec<f64> = x.iter().zip(&y).map(|(a, b)| b - ft.eval(*a)).collect();
                let max = res.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                ui.label(format!("{} — maior resíduo {}, norma {}", ft.kind.label(), figure::fmt_g(max, f.fit_digits), figure::fmt_g(ft.norm_resid, f.fit_digits)));
                let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(RESIDUAL_PLOT_MAX_W), RESIDUAL_PLOT_H), Sense::hover());
                ui.painter().rect(r, 0.0, crate::theme::canvas(), Stroke::new(HAIRLINE, crate::theme::border()), StrokeKind::Inside);
                ui.painter().line_segment([r.left_center(), r.right_center()], Stroke::new(HAIRLINE_ZERO, crate::theme::muted()));
                let n = res.len().max(1);
                for (i, v) in res.iter().enumerate() {
                    let xx = r.left() + 4.0 + (r.width() - 8.0) * (i as f32 + 0.5) / n as f32;
                    let h = if max > 0.0 { (*v / max) as f32 * (r.height() / 2.0 - 4.0) } else { 0.0 };
                    ui.painter().line_segment([pos2(xx, r.center().y), pos2(xx, r.center().y - h)], Stroke::new(HAIRLINE_EMPHASIS, figure::ORDER[0]));
                }
            }
        });
        egui::CollapsingHeader::new(RichText::new("INTERPOLATE / EXTRAPOLATE DATA").strong()).default_open(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("X =");
                ui.add(egui::TextEdit::singleline(&mut self.figwin.interp).hint_text("ex.: 45, 50  ou  41:2:49").desired_width(200.0));
            });
            let xs = parse_numbers(&self.figwin.interp);
            if !xs.is_empty() && !fits.is_empty() {
                egui::Grid::new("bf_interp").striped(true).show(ui, |ui| {
                    ui.label(RichText::new("X").strong());
                    for ft in &fits {
                        ui.label(RichText::new(ft.kind.legend()).strong());
                    }
                    ui.end_row();
                    for x in xs.iter().take(50) {
                        ui.label(figure::fmt_g(*x, f.fit_digits));
                        for ft in &fits {
                            ui.label(figure::fmt_g(ft.eval(*x), f.fit_digits));
                        }
                        ui.end_row();
                    }
                });
            }
        });
        if figure::to_json(&f) != figure::to_json(&fig) || f.fit_series != fig.fit_series || f.fit_center != fig.fit_center {
            self.figwin.checkpoint();
            if !f.fits.is_empty() && !fig.legend && fig.fits.is_empty() {
                f.legend = true;
            }
            if let Some(slot) = self.figwin.fig_mut() {
                *slot = f;
            }
        }
    }

    fn data_stats_ui(&mut self, ui: &mut egui::Ui) {
        let Some(fig) = self.figwin.fig().cloned() else {
            ui.label("Sem figura.");
            return;
        };
        let n = fig.data.series().len();
        let mut f = fig.clone();
        ui.horizontal(|ui| {
            ui.label("Statistics for");
            egui::ComboBox::from_id_salt("ds_series").selected_text(format!("data{}", f.fit_series + 1)).show_ui(ui, |ui| {
                for i in 0..n {
                    ui.selectable_value(&mut f.fit_series, i, format!("data{}", i + 1));
                }
            });
        });
        ui.add_space(GAP_6);
        let (x, y) = if fig.kind.xy() || fig.kind.is_bar_like() { f.xy(f.fit_series) } else { (vec![], fig.data.values()) };
        let sx = figure::stats(&x);
        let sy = figure::stats(&y);
        let mut lines = f.stat_lines.clone();
        egui::Frame::new().fill(crate::theme::panel()).stroke(Stroke::new(HAIRLINE, crate::theme::border())).inner_margin(STATS_FRAME_PAD).show(ui, |ui| {
            egui::Grid::new("ds_grid").num_columns(4).striped(true).spacing(STATS_GRID_SPACING).show(ui, |ui| {
                ui.label("");
                ui.label(RichText::new("X").strong());
                ui.label(RichText::new("Y").strong());
                ui.label(RichText::new("Plot Y").strong());
                ui.end_row();
                for (i, name) in figure::STAT_NAMES.iter().enumerate() {
                    ui.label(*name);
                    ui.label(if x.is_empty() { "—".into() } else { figure::fmt_g(sx[i], 5) });
                    ui.label(figure::fmt_g(sy[i], 5));
                    if i < 6 && fig.kind.xy() {
                        let mut on = lines.contains(&i);
                        if ui.checkbox(&mut on, "").changed() {
                            if on {
                                lines.push(i);
                            } else {
                                lines.retain(|k| *k != i);
                            }
                        }
                    } else {
                        ui.label("");
                    }
                    ui.end_row();
                }
            });
        });
        ui.add_space(GAP_6);
        if ui.button("Copiar tabela").clicked() {
            let mut s = String::from("stat\tX\tY\n");
            for (i, name) in figure::STAT_NAMES.iter().enumerate() {
                s.push_str(&format!("{name}\t{}\t{}\n", sx[i], sy[i]));
            }
            self.platform.copy_text(ui.ctx(), &s);
        }
        if lines != fig.stat_lines || f.fit_series != fig.fit_series {
            self.figwin.checkpoint();
            f.stat_lines = lines;
            if let Some(slot) = self.figwin.fig_mut() {
                *slot = f;
            }
        }
    }

    // ───────────── salvar / exportar ─────────────

    fn fig_save_fig(&mut self) {
        let Some(f) = self.figwin.fig() else { return };
        let number = f.number;
        let bytes = serde_json::to_vec_pretty(&figure::to_json(f)).unwrap_or_default();
        let name = format!("figure{number}.fig");
        if self.platform.is_web() {
            self.download(&name, "application/json", &bytes);
            return;
        }
        // O diálogo é o mesmo seletor dos outros arquivos (nativo no desktop, página na web).
        let request = DialogRequest::save()
            .directory(self.cwd.clone())
            .file_name(name)
            .filter("Figura (FIG)", &["fig"]);
        let payload = String::from_utf8_lossy(&bytes).into_owned();
        self.file_dialog(request, move |app, p| {
            let saved = p.clone();
            app.write_text_async(p, payload, move |app| {
                app.info(&format!("Figura guardada em {}", saved.display()));
                app.refresh_files();
            });
        });
    }

    /// No navegador o arquivo sai pela pasta de downloads do usuário, não pelo disco do servidor.
    fn download(&mut self, name: &str, mime: &str, bytes: &[u8]) {
        match crate::platform::download(name, mime, bytes) {
            Ok(()) => {
                self.info(&format!("Exportação iniciada: {name}"));
                self.toast(format!("Baixando {name}"));
            }
            Err(error) => {
                self.err(&format!("Exportar: {error}"));
                self.toast("Falha ao exportar a figura.".into());
            }
        }
    }

    fn fig_export_dialog(&mut self) {
        let Some(fig) = self.figwin.fig() else { return };
        self.figwin.export_setup = Some((fig.number, ExportSetup {
            width: 1200,
            height: 900,
            dpi: 150,
            format: ExportFormat::Png,
            background: fig.bg(),
            transparent: false,
        }));
    }

    fn show_export_setup(&mut self, ctx: &egui::Context) {
        let Some((number, mut setup)) = self.figwin.export_setup.take() else { return };
        let Some(fig) = self.figwin.figs.iter().find(|fig| fig.number == number) else { return };
        let mut open = true;
        let mut export = false;
        let mut cancel = false;
        egui::Window::new("Export Setup")
            .open(&mut open)
            .resizable(false)
            .default_width(320.0)
            .show(ctx, |ui| {
                egui::Grid::new("figure_export_fields").show(ui, |ui| {
                    ui.label("Largura (px)");
                    ui.add(egui::DragValue::new(&mut setup.width).range(1..=8192));
                    ui.end_row();
                    ui.label("Altura (px)");
                    ui.add(egui::DragValue::new(&mut setup.height).range(1..=8192));
                    ui.end_row();
                    ui.label("Resolução (DPI)");
                    ui.add(egui::DragValue::new(&mut setup.dpi).range(1..=2400));
                    ui.end_row();
                    ui.label("Formato");
                    ui.vertical(|ui| {
                        for format in ExportFormat::ALL {
                            let unavailable = format.unavailable(fig);
                            let response = ui.add_enabled(unavailable.is_none(), egui::RadioButton::new(
                                setup.format == format, format.label(),
                            ));
                            if let Some(reason) = unavailable {
                                response.on_disabled_hover_text(reason);
                            } else if response.clicked() {
                                setup.format = format;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("Fundo");
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(setup.background().is_some(), |ui| {
                            let mut rgb = [setup.background.r(), setup.background.g(), setup.background.b()];
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                setup.background = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            }
                        });
                        let transparency = ui.add_enabled(
                            setup.format != ExportFormat::Jpeg,
                            egui::Checkbox::new(&mut setup.transparent, "Transparente"),
                        );
                        transparency.on_disabled_hover_text("JPEG exige um fundo opaco.");
                    });
                    ui.end_row();
                });
                ui.label(format!("{}×{} px a {} dpi", setup.width, setup.height, setup.dpi));
                if fig.current_render().is_some() {
                    ui.label("O fundo escolhido preenche as áreas transparentes do render.");
                }
                let reason = setup.format.unavailable(fig);
                if let Some(reason) = reason {
                    ui.label(reason);
                }
                ui.horizontal(|ui| {
                    export = ui.add_enabled(reason.is_none(), egui::Button::new("Exportar…")).clicked();
                    cancel = ui.button("Cancelar").clicked();
                });
            });
        if export {
            let fig = fig.clone();
            let name = export_file_name(number, setup);
            if self.platform.is_web() {
                self.start_figure_export(fig, setup, None);
            } else {
                let request = DialogRequest::save()
                    .directory(self.cwd.clone())
                    .file_name(name)
                    .filter(setup.format.label(), &[setup.format.extension()]);
                self.file_dialog(request, move |app, path| {
                    let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default();
                    if !(ext.eq_ignore_ascii_case(setup.format.extension())
                        || setup.format == ExportFormat::Jpeg && ext.eq_ignore_ascii_case("jpeg"))
                    {
                        app.err(&format!("Use a extensão .{} para exportar neste formato.", setup.format.extension()));
                        app.figwin.export_setup = Some((number, setup));
                        return;
                    }
                    app.start_figure_export(fig, setup, Some(path));
                });
            }
        } else if open && !cancel && !ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.figwin.export_setup = Some((number, setup));
        }
    }

    fn start_figure_export(&mut self, fig: Fig, setup: ExportSetup, path: Option<PathBuf>) {
        let number = fig.number;
        let size = [setup.width as usize, setup.height as usize];
        let result = if setup.format == ExportFormat::Svg {
            fig.export_svg(size, setup.dpi, setup.background())
        } else if fig.current_render().is_some() {
            finish_raster(setup, fig.export_raster(size), None)
        } else if fig.renderer == FigureRenderer::Rust && self.figwin.fig().is_some_and(|f| f.number == number) {
            self.figwin.reset_capture_request();
            self.figwin.export_black = None;
            self.figwin.capture = Some(Capture::Export { number, setup, path });
            return;
        } else {
            Err("A figura selecionada não está pronta para exportação.".into())
        };
        self.write_figure_export(number, setup, path, result);
    }

    fn write_figure_export(&mut self, number: usize, setup: ExportSetup, path: Option<PathBuf>, result: Result<Vec<u8>, String>) {
        let write = result.and_then(|bytes| {
            if let Some(path) = path {
                std::fs::write(&path, bytes).map_err(|error| error.to_string())?;
                self.info(&format!("Figura exportada para {}", path.display()));
                self.refresh_files();
            } else {
                self.download(&export_file_name(number, setup), setup.format.mime(), &bytes);
            }
            Ok(())
        });
        if let Err(error) = write {
            self.err(&format!("Exportar {}: {error}", setup.format.label()));
            self.toast("Falha ao exportar a figura.".into());
        }
    }

    /// Captura o canvas do render Rust para exportar, copiar ou imprimir.
    fn figure_capture(&mut self, ui: &mut egui::Ui, canvas: Rect) {
        let Some(goal) = self.figwin.capture.clone() else { return };
        let ctx = ui.ctx().clone();
        self.figwin.collect_capture_screenshot(&ctx);
        if let Capture::Export { number, setup, path } = &goal {
            if !self.figwin.fig().is_some_and(|fig| fig.number == *number && fig.renderer == FigureRenderer::Rust) {
                self.figwin.capture = None;
                self.figwin.export_black = None;
                self.figwin.reset_capture_request();
                self.write_figure_export(*number, *setup, path.clone(), Err("A figura ou o renderizador mudou durante a captura.".into()));
                return;
            }
        }
        if self.figwin.fig().is_some_and(|fig| fig.renderer == FigureRenderer::WGLMakie) {
            self.figwin.capture = None;
            self.figwin.reset_capture_request();
            self.info("Para exportar uma imagem do 3D, selecione Rust no menu de renderizadores.");
            return;
        }
        let render_status = self.figwin.fig().and_then(|fig| {
            if fig.renderer == FigureRenderer::Rust || fig.current_render().is_some() {
                None
            } else {
                let failure = match &fig.render_state {
                    crate::figure::FigureRenderState::Failed { message, .. } => Some(message.clone()),
                    _ => None,
                };
                Some((fig.renderer.label(), failure))
            }
        });
        if let Some((renderer, failure)) = render_status {
            self.figwin.reset_capture_request();
            if let Some(message) = failure {
                self.figwin.capture = None;
                self.err(&format!("Não foi possível exportar: a renderização por {renderer} falhou: {message}"));
                self.toast("Falha ao exportar a figura.".into());
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            return;
        }
        if !self.figwin.capture_sent {
            let slot: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>> = std::sync::Arc::new(std::sync::Mutex::new(None));
            let written = slot.clone();
            self.figwin.capture_slot = Some(slot);
            self.figwin.capture_image = None;
            self.figwin.capture_started = Some(Instant::now());
            self.figwin.capture_sent = true;
            if !matches!(goal, Capture::Export { .. }) {
                self.toast("Capturando figura…".into());
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(
                move |image| {
                    if let Ok(mut guard) = written.lock() {
                        *guard = Some(image);
                    }
                },
            )));
            ctx.request_repaint();
            return;
        }
        let Some(img) = self.figwin.capture_image.take() else {
            let timed_out = self.figwin.capture_started.is_some_and(|started| started.elapsed() > std::time::Duration::from_secs(10));
            if timed_out {
                self.figwin.capture = None;
                self.figwin.export_black = None;
                self.figwin.reset_capture_request();
                self.err("Não foi possível receber a captura da janela Figures; tente exportar novamente.");
                self.toast("Falha ao capturar a figura.".into());
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        };
        self.figwin.capture = None;
        self.figwin.reset_capture_request();
        let ppp = ctx.pixels_per_point();
        let [iw, ih] = img.size;
        let x0 = ((canvas.left() * ppp).round().max(0.0) as usize).min(iw);
        let y0 = ((canvas.top() * ppp).round().max(0.0) as usize).min(ih);
        let x1 = ((canvas.right() * ppp).round() as usize).clamp(x0, iw);
        let y1 = ((canvas.bottom() * ppp).round() as usize).clamp(y0, ih);
        let (w, h) = (x1 - x0, y1 - y0);
        if w == 0 || h == 0 {
            self.figwin.export_black = None;
            self.err("Exportar: a figura não está visível.");
            self.toast("A figura não está visível para exportação.".into());
            return;
        }
        if let Capture::Export { number, setup, path } = goal {
            let crop = image::RgbaImage::from_fn(w as u32, h as u32, |x, y| {
                let p = img.pixels[(y0 + y as usize) * iw + x0 + x as usize];
                image::Rgba([p.r(), p.g(), p.b(), 255])
            });
            let black = self.figwin.export_black.take();
            if setup.background().is_none() && black.is_none() {
                self.figwin.export_black = Some(crop);
                self.figwin.capture = Some(Capture::Export { number, setup, path });
                ctx.request_repaint();
                return;
            }
            let result = finish_raster(setup, Ok(crop), black);
            self.write_figure_export(number, setup, path, result);
            return;
        }
        let mut rgb = Vec::with_capacity(w * h * 3);
        let mut rgba = Vec::with_capacity(w * h);
        for y in y0..y1 {
            for x in x0..x1 {
                let p = img.pixels[y * iw + x];
                rgb.extend_from_slice(&[p.r(), p.g(), p.b()]);
                rgba.push(Color32::from_rgb(p.r(), p.g(), p.b()));
            }
        }
        match goal {
            Capture::Export { .. } => unreachable!(),
            Capture::Clipboard => {
                self.platform.copy_image(&ctx, egui::ColorImage::new([w, h], rgba));
                self.toast("Figura copiada para a área de transferência.".into());
            }
            Capture::Print => {
                let pdf = figure::pdf_from_rgb(&rgb, w, h);
                if self.platform.is_web() {
                    self.download("figure.pdf", "application/pdf", &pdf);
                } else {
                    let path = std::env::temp_dir().join(format!("matcraft-figure-{}.pdf", std::process::id()));
                    match std::fs::write(&path, pdf) {
                        Ok(()) => self.open_file_external(&path, false),
                        Err(e) => self.err(&format!("Imprimir: {e}")),
                    }
                }
            }
        }
    }
}

fn finish_raster(
    setup: ExportSetup,
    source: Result<image::RgbaImage, String>,
    black: Option<image::RgbaImage>,
) -> Result<Vec<u8>, String> {
    use image::Pixel;

    let mut pixels = source?;
    if let Some(black) = black {
        if pixels.dimensions() != black.dimensions() {
            return Err("O tamanho da figura mudou durante a captura transparente.".into());
        }
        // The difference between the white and black mattes gives the background contribution.
        for (white, black) in pixels.pixels_mut().zip(black.pixels()) {
            let channels = [0, 1, 2];
            let difference: u16 = channels.iter().map(|&c| u16::from(white[c].saturating_sub(black[c]))).sum();
            let alpha = 255 - (difference + 1) / 3;
            *white = image::Rgba([0, 0, 0, alpha as u8]);
            if alpha > 0 {
                for c in channels {
                    white[c] = ((u16::from(black[c]) * 255 / alpha).min(255)) as u8;
                }
            }
        }
    }
    if pixels.dimensions() != (setup.width, setup.height) {
        pixels = image::imageops::resize(&pixels, setup.width, setup.height, image::imageops::FilterType::Triangle);
    }
    if let Some(color) = setup.background() {
        for pixel in pixels.pixels_mut() {
            let mut background = image::Rgba([color.r(), color.g(), color.b(), 255]);
            background.blend(pixel);
            *pixel = background;
        }
    }

    match setup.format {
        ExportFormat::Png => Fig::encode_export_png(&pixels, setup.dpi),
        ExportFormat::Jpeg => {
            let mut output = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(pixels).into_rgb8()
                .write_to(&mut output, image::ImageFormat::Jpeg)
                .map_err(|error| error.to_string())?;
            let mut bytes = output.into_inner();
            // The image encoder writes a JFIF APP0 header as the first segment.
            if !bytes.starts_with(b"\xff\xd8\xff\xe0\x00\x10JFIF\0") || bytes.len() < 20 {
                return Err("Cabeçalho JFIF ausente no JPEG.".into());
            }
            bytes[13] = 1; // dots per inch
            bytes[14..16].copy_from_slice(&setup.dpi.to_be_bytes());
            bytes[16..18].copy_from_slice(&setup.dpi.to_be_bytes());
            Ok(bytes)
        }
        _ => Err("O formato selecionado exige um render vetorial.".into()),
    }
}

#[cfg(test)]
mod export_setup_tests {
    use super::{export_file_name, finish_raster, ExportFormat, ExportSetup};
    use eframe::egui::Color32;

    fn setup(format: ExportFormat) -> ExportSetup {
        ExportSetup {
            width: 12,
            height: 9,
            dpi: 150,
            format,
            background: Color32::WHITE,
            transparent: true,
        }
    }

    #[test]
    fn export_setup_names_follow_the_selected_format() {
        for (format, expected) in [
            (ExportFormat::Png, "figure7.png"),
            (ExportFormat::Jpeg, "figure7.jpg"),
            (ExportFormat::Svg, "figure7.svg"),
            (ExportFormat::Pdf, "figure7.pdf"),
        ] {
            assert_eq!(export_file_name(7, setup(format)), expected);
        }
    }

    #[test]
    fn export_setup_rust_capture_recovers_transparency() {
        let white = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 127, 127, 255]));
        let black = image::RgbaImage::from_pixel(1, 1, image::Rgba([128, 0, 0, 255]));
        let png = finish_raster(setup(ExportFormat::Png), Ok(white), Some(black)).unwrap();
        let decoded = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(decoded[(0, 0)].0, [255, 0, 0, 128]);
    }

    #[test]
    fn export_setup_raster_encodes_dimensions_density_and_background() {
        let source = || image::RgbaImage::from_pixel(2, 2, image::Rgba([0, 0, 0, 0]));
        let png = finish_raster(setup(ExportFormat::Png), Ok(source()), None).unwrap();
        let decoded = image::load_from_memory(&png).unwrap().into_rgba8();
        assert_eq!(decoded.dimensions(), (12, 9));
        assert_eq!(decoded[(0, 0)][3], 0);
        assert_eq!(&png[37..50], b"pHYs\x00\x00\x17\x12\x00\x00\x17\x12\x01");

        if image::ImageFormat::Jpeg.writing_enabled() {
            let jpeg = finish_raster(setup(ExportFormat::Jpeg), Ok(source()), None).unwrap();
            let decoded = image::load_from_memory(&jpeg).unwrap().into_rgb8();
            assert_eq!(decoded.dimensions(), (12, 9));
            assert_eq!(decoded[(0, 0)].0, [255, 255, 255]);
            assert_eq!(&jpeg[13..18], &[1, 0, 150, 0, 150]);
        }
    }
}

impl MATCraft {
    /// Janelas auxiliares quando a janela Figures é desenhada dentro da principal (conferência).
    pub(super) fn figure_dialogs_embedded(&mut self, ctx: &egui::Context) {
        self.figure_dialogs(ctx);
        if self.figwin.fitting_open {
            let title = format!("{}: Basic Fitting", self.figwin.fig().map(|f| f.name()).unwrap_or_default());
            let mut open = true;
            egui::Window::new(title).open(&mut open).default_pos([330.0, 190.0]).default_width(440.0).show(ctx, |ui| self.basic_fitting_ui(ui));
            self.figwin.fitting_open = open;
        }
        if self.figwin.stats_open {
            let title = format!("{}: Data Statistics", self.figwin.fig().map(|f| f.name()).unwrap_or_default());
            let mut open = true;
            egui::Window::new(title).open(&mut open).default_pos([360.0, 220.0]).show(ctx, |ui| self.data_stats_ui(ui));
            self.figwin.stats_open = open;
        }
    }

    /// `MATCRAFT_DEMO=plots|figure[:title,format,fill,tools,layout,fit,stats,surf,heatmap,save,code,inspector,embedded]`: variáveis de
    /// exemplo no Workspace (sem kernel) e, com `figure`, a janela Figures desenhada dentro da janela principal,
    /// para conferir o visual com --screenshot.
    pub(super) fn demo_setup(&mut self) {
        let Ok(demo) = crate::app_env::var("MATCRAFT_DEMO") else { return };
        let (head, opts) = demo.split_once(':').unwrap_or((demo.as_str(), ""));
        let opts: Vec<&str> = opts.split(',').map(str::trim).collect();
        let x: Vec<f64> = (0..40).map(|i| 5.0 + 5.0 * i as f64 / 39.0).collect();
        let m: Vec<Vec<Option<f64>>> = (0..25)
            .map(|r| {
                (0..25)
                    .map(|c| {
                        let (u, v) = (c as f64 / 4.0 - 3.0, r as f64 / 4.0 - 3.0);
                        Some(3.0 * (1.0 - u).powi(2) * (-u * u - (v + 1.0).powi(2)).exp() - 10.0 * (u / 5.0 - u.powi(3) - v.powi(5)) * (-u * u - v * v).exp() - (-(u + 1.0).powi(2) - v * v).exp() / 3.0)
                    })
                    .collect()
            })
            .collect();
        self.demo_data.insert("x".into(), FigData::from_vec(&x));
        self.demo_data.insert("M".into(), FigData { grid: m });
        let helix: Vec<Vec<Option<f64>>> = (0..80).map(|i| { let t = i as f64 / 6.0; vec![Some(t.cos() * (1.0 + t / 20.0)), Some(t.sin() * (1.0 + t / 20.0)), Some(t / 4.0)] }).collect();
        self.demo_data.insert("T".into(), FigData { grid: helix });
        let var = |name: &str, t: &str, shape: Option<Vec<u64>>, kind: wire::Kind, summary: &str| Variable { name: name.into(), type_name: t.into(), size_bytes: 320, summary: summary.into(), shape, kind };
        self.vars = vec![
            var("M", "numpy.ndarray", Some(vec![25, 25]), wire::Kind::Matrix, "[[ 0.  0. ...]]"),
            var("nome", "str", Some(vec![5]), wire::Kind::Scalar, "'teste'"),
            var("x", "numpy.ndarray", Some(vec![40]), wire::Kind::Vector, "[ 5.  5.128 ...  9.872 10. ]"),
            var("T", "numpy.ndarray", Some(vec![80, 3]), wire::Kind::Matrix, "[[ 1.  0.  0.]...]"),
        ];
        self.sync_var_ids();
        if head != "plots-none" {
            self.var_sel = Some(if opts.contains(&"surf") || opts.contains(&"heatmap") { "M".into() } else { "x".into() });
        }
        self.tab = Tab::Plots;
        self.plots_gallery = opts.contains(&"gallery");
        if let Some(q) = opts.iter().find_map(|o| o.strip_prefix("search=")) {
            self.plots_search = q.to_string();
        }
        if head == "figure" {
            // `kind=<rótulo>` (com `_` no lugar de espaço) desenha esse tipo: matriz se ele só existe para matrizes
            let wanted = opts.iter().find_map(|o| o.strip_prefix("kind=")).and_then(|l| FigKind::from_label(&l.replace('_', " ")));
            let (name, kind) = if let Some(kind) = wanted {
                (match kind.data_shape() { figure::DataShape::Matrix => "M", figure::DataShape::Xyz => "T", figure::DataShape::Vector => "x" }, kind)
            } else if opts.contains(&"surf") {
                ("M", FigKind::Surf)
            } else if opts.contains(&"heatmap") {
                ("M", FigKind::Heatmap)
            } else {
                ("x", FigKind::Plot)
            };
            let data = self.demo_data[name].clone();
            self.figwin.place(name, kind, data, None);
            self.figwin.open = true;
            self.figwin.embedded |= opts.contains(&"embedded") || self.screenshot.is_some() || crate::app_env::var_os("MATCRAFT_DEMO_EMBED").is_some();
            let f = self.figwin.fig_mut().expect("figura de demonstração");
            if opts.contains(&"title") || opts.contains(&"fit") || opts.contains(&"fill") {
                f.title = "Posso colocar titulo aqui".into();
            }
            if opts.contains(&"fit") || opts.contains(&"fill") {
                f.fits = vec![FitKind::Poly(1)];
                f.legend = true;
            }
            if opts.contains(&"fill") {
                f.axes_color = Color32::from_rgb(0x2e, 0xbf, 0xf0);
            }
            self.figwin.fitting_open = opts.contains(&"fit");
            self.figwin.props_open = opts.contains(&"inspector");
            if self.figwin.props_open {
                self.figwin.pick = Some(Pick::Axes);
            }
            if opts.contains(&"fill") {
                self.figwin.tab = FigTab::Format;
                self.figwin.plot_edit = true;
                self.figwin.pick = Some(Pick::Axes);
                self.figwin.color_popup = Some(ColorTarget::Fill);
            }
            if opts.contains(&"format") {
                self.figwin.tab = FigTab::Format;
            }
            if opts.contains(&"tools") {
                self.figwin.tab = FigTab::Tools;
            }
            if opts.contains(&"layout") {
                self.figwin.tab = FigTab::Layout;
            }
            if opts.contains(&"stats") {
                self.figwin.stats_open = true;
            }
            if opts.contains(&"save") {
                self.figwin.save_menu = true;
            }
            if opts.contains(&"code") {
                self.figwin.show_code = true;
            }
        }
    }
}

/// "45, 50", "1 2 3", "41:49" e "41:2:49" viram listas de números (no máximo 1000).
pub(super) fn parse_numbers(s: &str) -> Vec<f64> {
    let mut out = vec![];
    for part in s.split([',', ';', ' ']).filter(|p| !p.trim().is_empty()) {
        let nums: Vec<f64> = part.split(':').filter_map(|t| t.trim().parse::<f64>().ok()).collect();
        match nums.as_slice() {
            [a] => out.push(*a),
            [a, b] if b >= a => {
                let mut v = *a;
                while v <= *b + 1e-9 && out.len() < 1000 {
                    out.push(v);
                    v += 1.0;
                }
            }
            [a, st, b] if *st != 0.0 && (b - a) / st >= 0.0 => {
                let mut v = *a;
                while ((*st > 0.0 && v <= *b + 1e-9) || (*st < 0.0 && v >= *b - 1e-9)) && out.len() < 1000 {
                    out.push(v);
                    v += st;
                }
            }
            _ => {}
        }
        if out.len() >= 1000 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_screenshot_arrives_through_the_slot() {
        // No fork 0.37 a captura chega por `ScreenshotCallback`; o teste guarda a imagem no
        // slot, como o callback faz, e confere que nada é aplicado antes de ela chegar.
        let ctx = egui::Context::default();
        let mut w = FigWin::default();
        let image = std::sync::Arc::new(egui::ColorImage::new([2, 1], vec![Color32::WHITE; 2]));
        let slot: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        w.capture_slot = Some(slot.clone());

        w.collect_capture_screenshot(&ctx);
        assert!(w.capture_image.is_none());

        slot.lock().expect("slot").replace(image);
        w.collect_capture_screenshot(&ctx);
        assert_eq!(w.capture_image.as_ref().map(|image| image.size), Some([2, 1]));
    }

    #[test]
    fn rust_renderer_draws_figures_without_kernel_render_jobs() {
        let mut w = FigWin::default();
        let index = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 3.0, 2.0]), None);
        let number = w.figs[index].number;
        assert_eq!(w.figs[index].renderer, FigureRenderer::Rust);

        w.figs[index].title = "Local Rust rendering".into();
        w.detect_render_changes();
        assert!(w.take_render_requests().is_empty());

        let figure = w.figs[index].clone();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 480.0));
        let ctx = egui::Context::default();
        let output = crate::test_run_frame(&ctx, 
            egui::RawInput { screen_rect: Some(rect), ..Default::default() },
            |ui| {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("rust_figure")));
                crate::figure::paint(&figure, &painter, rect, None);
                assert!(w.render_texture(ui.ctx(), &figure).is_none());
            },
        );
        assert!(!output.shapes.is_empty());
        assert_eq!(w.figs[index].number, number);
        assert_eq!(w.figs[index].renderer, FigureRenderer::Rust);
    }

    #[test]
    fn interpolation_input() {
        assert_eq!(parse_numbers("45, 50"), vec![45.0, 50.0]);
        assert_eq!(parse_numbers("1:3"), vec![1.0, 2.0, 3.0]);
        assert_eq!(parse_numbers("0:0.5:1"), vec![0.0, 0.5, 1.0]);
        assert!(parse_numbers("abc").is_empty());
    }

    #[test]
    fn kernel_image_is_cached_and_fitted_without_distortion() {
        let mut w = FigWin::default();
        let index = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]), None);
        let revision = w.figs[index].begin_render(FigureRenderer::PlotsJl);
        let png = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255])));
        let mut bytes = std::io::Cursor::new(Vec::new());
        png.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        assert_eq!(w.figs[index].complete_render(revision, bytes.into_inner()), Ok(true));

        let fig = w.figs[index].clone();
        let ctx = egui::Context::default();
        let (texture, size) = w.render_texture(&ctx, &fig).unwrap();
        assert_eq!(size, [4, 3]);
        let (cached, cached_size) = w.render_texture(&ctx, &fig).unwrap();
        assert_eq!(cached.id(), texture.id());
        assert_eq!(cached_size, size);

        let fitted = image_rect(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0)), size);
        assert!((fitted.width() / fitted.height() - 4.0 / 3.0).abs() < 0.001);
        assert!(fitted.width() <= 400.0 && fitted.height() <= 200.0);
    }

    #[test]
    fn kernel_plot_area_is_mapped_to_the_fitted_image_rect() {
        let image = image_rect(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0)), [4, 3]);
        let axes = plot_area_rect(image, [0.1, 0.2, 0.7, 0.6]);
        assert!((axes.left() - 93.3333).abs() < 0.01);
        assert!((axes.top() - 40.0).abs() < 0.01);
        assert!((axes.right() - 280.0).abs() < 0.01);
        assert!((axes.bottom() - 160.0).abs() < 0.01);
    }

    #[test]
    fn render_changes_are_detected_once_and_coalesced_per_figure() {
        let mut w = FigWin::default();
        let index = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]), None);
        let number = w.figs[index].number;

        w.figs[index].title = "Internal only".into();
        w.detect_render_changes();
        assert!(w.take_render_requests().is_empty());

        w.figs[index].renderer = FigureRenderer::PlotsJl;
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);

        let in_flight = w.figs[index].begin_render(FigureRenderer::PlotsJl);
        w.figs[index].title = "Title".into();
        w.figs[index].xlabel = "time".into();
        w.detect_render_changes();
        assert_eq!(w.figs[index].complete_render(in_flight, vec![]), Ok(false));
        w.figs[index].legend = true;
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);
        w.detect_render_changes();
        assert!(w.take_render_requests().is_empty());

        w.figs[index].set_data("y", FigKind::Plot, FigData::from_vec(&[3.0, 4.0]));
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);

        w.figs[index].title = "Debounced".into();
        w.detect_render_changes();
        assert_eq!(w.ready_render_request(Instant::now(), Duration::from_secs(1)), None);
        assert_eq!(
            w.ready_render_request(Instant::now() + Duration::from_secs(1), Duration::from_secs(1)),
            Some(number)
        );
        assert_eq!(w.take_render_requests(), vec![number]);

    }

    #[test]
    fn surface_camera_changes_and_undo_redo_enqueue_kernel_renders() {
        let mut w = FigWin::default();
        let index = w.place(
            "z",
            FigKind::Surf,
            FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] },
            None,
        );
        let number = w.figs[index].number;
        w.select_renderer(number, FigureRenderer::PlotsJl);
        assert_eq!(w.take_render_requests(), vec![number]);

        w.checkpoint();
        w.figs[index].az += 12.0;
        w.figs[index].el -= 4.0;
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);

        w.undo_step(true);
        assert_eq!((w.figs[index].az, w.figs[index].el), (-37.5, 30.0));
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);

        w.undo_step(false);
        assert_eq!((w.figs[index].az, w.figs[index].el), (-25.5, 26.0));
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);
    }

    #[test]
    fn explicitly_switching_renderers_queues_kernel_and_invalidates_old_jobs() {
        let mut w = FigWin::default();
        let index = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0, 3.0]), None);
        let number = w.figs[index].number;

        w.checkpoint();
        w.select_renderer(number, FigureRenderer::PlotsJl);
        assert_eq!(w.figs[index].renderer, FigureRenderer::PlotsJl);
        assert_eq!(w.take_render_requests(), vec![number]);
        let in_flight = w.figs[index].begin_render(FigureRenderer::PlotsJl);

        w.checkpoint();
        w.select_renderer(number, FigureRenderer::Rust);
        assert_eq!(w.figs[index].renderer, FigureRenderer::Rust);
        assert_eq!(w.figs[index].complete_render(in_flight, vec![]), Ok(false));
        assert!(w.take_render_requests().is_empty());

        w.undo_step(true);
        assert_eq!(w.figs[index].renderer, FigureRenderer::PlotsJl);
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);
        w.undo_step(false);
        assert_eq!(w.figs[index].renderer, FigureRenderer::Rust);
        w.detect_render_changes();
        assert!(w.take_render_requests().is_empty());

        w.select_renderer(number, FigureRenderer::Matplotlib);
        assert_eq!(w.figs[index].renderer, FigureRenderer::Matplotlib);
        assert_eq!(w.take_render_requests(), vec![number]);
    }

    #[test]
    fn reuse_and_new_figure() {
        let mut w = FigWin::default();
        let i = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]), None);
        assert_eq!(w.figs[i].number, 1);
        assert_eq!(w.plot_target(), Some(1));
        w.figs[i].title = "mantido".into();
        // Reuse Figure: mesmos números, formatação mantida, dados trocados
        let j = w.place("y", FigKind::Bar, FigData::from_vec(&[3.0, 4.0, 5.0]), w.plot_target());
        assert_eq!((i, j, w.figs.len()), (0, 0, 1));
        assert_eq!(w.figs[0].title, "mantido");
        assert_eq!(w.figs[0].var, "y");
        // New Figure
        w.reuse = false;
        assert_eq!(w.plot_target(), None);
        let k = w.place("y", FigKind::Plot, FigData::from_vec(&[3.0, 4.0]), w.plot_target());
        assert_eq!((k, w.figs[k].number), (1, 2));
        // desfazer a troca de dados devolve "x"
        w.cur = 0;
        w.undo_step(true);
        assert_eq!(w.figs[0].var, "x");
        w.close(0);
        w.close(0);
        assert!(!w.open && w.figs.is_empty());
    }

    #[test]
    fn an_image_only_figure_is_not_reused_for_a_new_plot() {
        let png = {
            let pixel = image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]));
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(pixel).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            bytes.into_inner()
        };
        let mut w = FigWin::default();
        let number = w.add_image("imagem do kernel", png).unwrap();
        assert_eq!(w.figs[0].number, number);
        assert!(w.figs[0].external && !w.figs[0].editable());
        assert_eq!(w.plot_target(), None);
        // a figura nova é do renderizador interno, não a imagem antiga reaproveitada
        let j = w.place("sinal", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]), w.plot_target());
        assert_eq!(j, 1);
        assert_eq!(w.figs[j].number, number + 1);
        assert!(!w.figs[j].external && w.figs[j].renderer == FigureRenderer::Rust);
    }

    #[test]
    fn reusing_a_kernel_rendered_figure_queues_a_new_render() {
        let mut w = FigWin::default();
        let i = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]), None);
        let number = w.figs[i].number;
        w.select_renderer(number, FigureRenderer::Matplotlib);
        let _ = w.take_render_requests();
        w.detect_render_changes();
        w.place("x", FigKind::Bar, FigData::from_vec(&[1.0, 2.0]), w.plot_target());
        w.detect_render_changes();
        assert_eq!(w.take_render_requests(), vec![number]);
    }

    #[test]
    fn a_reopened_figure_with_a_recycled_number_never_shares_revisions_with_the_old_one() {
        let mut w = FigWin::default();
        let i = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]), None);
        let old = w.figs[i].begin_render(FigureRenderer::Matplotlib);
        w.clear_all();
        assert!(w.figs.is_empty() && w.undo.is_empty() && !w.open);
        let j = w.place("x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]), None);
        assert_eq!(w.figs[j].number, 1);
        let new = w.figs[j].begin_render(FigureRenderer::Matplotlib);
        assert_ne!(old, new);
    }

    #[test]
    fn code_images_are_added_numbered_selected_and_never_re_rendered() {
        let png = {
            let pixel = image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]));
            let mut bytes = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgba8(pixel).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
            bytes.into_inner()
        };
        let mut w = FigWin::default();
        let first = w.add_image("imagem do kernel", png.clone()).unwrap();
        let second = w.add_image("imagem do kernel", png).unwrap();
        assert_eq!((first, second), (1, 2));
        assert!(w.open && w.figs.len() == 2 && w.cur == 1);
        // mudar propriedades de uma imagem não enfileira renderização no kernel
        w.figs[0].title = "novo".into();
        w.detect_render_changes();
        assert!(w.take_render_requests().is_empty());
        // o link do Command Window seleciona a figura; uma fechada avisa
        w.open = false;
        assert!(w.show_number(1) && w.cur == 0 && w.open);
        w.close(0);
        assert!(!w.show_number(1));
        assert!(add_image_rejects_bad_png());
    }

    fn add_image_rejects_bad_png() -> bool {
        FigWin::default().add_image("x", vec![0, 1, 2]).is_err()
    }
}
