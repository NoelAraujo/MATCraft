// SPDX-License-Identifier: AGPL-3.0-or-later

use super::axes::{log_limits, nice_ticks, Axis};
use super::analysis::{fit, histogram, Fit, FitKind};
use egui::Color32;
use serde::{Deserialize, Serialize};
use wire::{Kind, VarSlice, Variable};
use std::sync::Arc;

// ───────────────────────────── tipos de gráfico ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FigKind {
    Plot,
    Area,
    Bar,
    Scatter,
    Pie,
    Histogram,
    Stairs,
    Stem,
    Semilogx,
    Semilogy,
    Loglog,
    Heatmap,
    Contour,
    Surf,
    Barh,
    BarStacked,
    BarhStacked,
    Pareto,
    Bubblechart,
    Spy,
    Donut,
    Polarplot,
    Polarscatter,
    Polarhistogram,
    Contourf,
    Image,
    Imagesc,
    Pcolor,
    Mesh,
    Plot3,
    Scatter3,
    Stem3,
    Bar3,
    Surfc,
    Contour3,
    Waterfall,
    Ribbon,
}

/// Formato de variável que um tipo de gráfico espera.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DataShape {
    Vector,
    Matrix,
    /// n × 3: colunas x, y, z
    Xyz,
}

/// Identifica a figura do matplotlib que vive num kernel Python (registrada por `figure_hook.py`).
#[derive(Clone, Debug, PartialEq)]
pub struct KernelFigure {
    pub kernel: String,
    pub id: u64,
}

/// Categorias da galeria "todos os tipos" (como as divisórias do seletor de gráficos do MATLAB).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Category {
    Line,
    StemStair,
    Bar,
    Scatter,
    Pie,
    Histogram,
    Polar,
    Contour,
    Image,
    Surface,
}

impl Category {
    pub const ALL: [Category; 10] = [
        Category::Line, Category::StemStair, Category::Bar, Category::Scatter, Category::Pie,
        Category::Histogram, Category::Polar, Category::Contour, Category::Image, Category::Surface,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Category::Line => "LINE PLOTS",
            Category::StemStair => "STEM AND STAIR PLOTS",
            Category::Bar => "BAR PLOTS",
            Category::Scatter => "SCATTER PLOTS",
            Category::Pie => "PIE CHARTS",
            Category::Histogram => "HISTOGRAMS",
            Category::Polar => "POLAR PLOTS",
            Category::Contour => "CONTOUR PLOTS",
            Category::Image => "IMAGE PLOTS",
            Category::Surface => "3-D SURFACES",
        }
    }
}

impl FigKind {
    /// Ordem do ribbon do PLOTS (os tipos novos vêm depois, para não mexer nos atalhos existentes).
    pub const ALL: [FigKind; 37] = [
        FigKind::Plot, FigKind::Area, FigKind::Bar, FigKind::Scatter, FigKind::Pie, FigKind::Histogram,
        FigKind::Stairs, FigKind::Stem, FigKind::Semilogx, FigKind::Semilogy, FigKind::Loglog,
        FigKind::Heatmap, FigKind::Contour, FigKind::Surf,
        FigKind::Barh, FigKind::BarStacked, FigKind::BarhStacked, FigKind::Pareto, FigKind::Bubblechart,
        FigKind::Spy, FigKind::Donut, FigKind::Polarplot, FigKind::Polarscatter, FigKind::Polarhistogram,
        FigKind::Contourf, FigKind::Image, FigKind::Imagesc, FigKind::Pcolor, FigKind::Mesh,
        FigKind::Plot3, FigKind::Scatter3, FigKind::Stem3, FigKind::Bar3, FigKind::Surfc, FigKind::Contour3,
        FigKind::Waterfall, FigKind::Ribbon,
    ];

    pub fn category(self) -> Category {
        match self {
            FigKind::Plot | FigKind::Area | FigKind::Semilogx | FigKind::Semilogy | FigKind::Loglog | FigKind::Plot3 => Category::Line,
            FigKind::Stem | FigKind::Stairs | FigKind::Stem3 => Category::StemStair,
            FigKind::Bar | FigKind::Barh | FigKind::BarStacked | FigKind::BarhStacked | FigKind::Pareto | FigKind::Bar3 => Category::Bar,
            FigKind::Scatter | FigKind::Bubblechart | FigKind::Spy | FigKind::Scatter3 => Category::Scatter,
            FigKind::Pie | FigKind::Donut => Category::Pie,
            FigKind::Histogram => Category::Histogram,
            FigKind::Polarplot | FigKind::Polarscatter | FigKind::Polarhistogram => Category::Polar,
            FigKind::Contour | FigKind::Contourf | FigKind::Contour3 => Category::Contour,
            FigKind::Heatmap | FigKind::Image | FigKind::Imagesc | FigKind::Pcolor => Category::Image,
            FigKind::Surf | FigKind::Mesh | FigKind::Surfc | FigKind::Waterfall | FigKind::Ribbon => Category::Surface,
        }
    }

    /// Tipos de uma categoria, na ordem da galeria.
    pub fn in_category(category: Category) -> Vec<FigKind> {
        FigKind::ALL.into_iter().filter(|k| k.category() == category).collect()
    }

    pub fn is_pie(self) -> bool {
        matches!(self, FigKind::Pie | FigKind::Donut)
    }

    pub fn is_polar(self) -> bool {
        matches!(self, FigKind::Polarplot | FigKind::Polarscatter | FigKind::Polarhistogram)
    }

    pub fn is_3d(self) -> bool {
        matches!(
            self,
            FigKind::Surf | FigKind::Mesh | FigKind::Plot3 | FigKind::Scatter3 | FigKind::Stem3 | FigKind::Bar3 | FigKind::Surfc | FigKind::Contour3 | FigKind::Waterfall | FigKind::Ribbon
        )
    }

    /// Gráficos 3D de uma trajetória: a variável tem 3 colunas (x, y, z).
    pub fn is_xyz(self) -> bool {
        matches!(self, FigKind::Plot3 | FigKind::Scatter3 | FigKind::Stem3)
    }

    /// Gráficos desenhados célula a célula sobre uma grade de linhas × colunas.
    pub fn cell_grid(self) -> bool {
        matches!(self, FigKind::Heatmap | FigKind::Contour | FigKind::Contourf | FigKind::Image | FigKind::Imagesc | FigKind::Pcolor | FigKind::Spy)
    }

    /// Eixos com uma marca por linha/coluna (1, 2, 3…).
    pub fn int_ticks(self) -> bool {
        matches!(self, FigKind::Heatmap | FigKind::Image | FigKind::Imagesc | FigKind::Pcolor | FigKind::Spy)
    }

    pub fn is_bar_like(self) -> bool {
        matches!(self, FigKind::Bar | FigKind::Barh | FigKind::BarStacked | FigKind::BarhStacked | FigKind::Pareto)
    }

    pub fn label(self) -> &'static str {
        match self {
            FigKind::Plot => "plot",
            FigKind::Area => "area",
            FigKind::Bar => "bar",
            FigKind::Scatter => "scatter",
            FigKind::Pie => "piechart",
            FigKind::Histogram => "histogram",
            FigKind::Stairs => "stairs",
            FigKind::Stem => "stem",
            FigKind::Semilogx => "semilogx",
            FigKind::Semilogy => "semilogy",
            FigKind::Loglog => "loglog",
            FigKind::Heatmap => "heatmap",
            FigKind::Contour => "contour",
            FigKind::Surf => "surf",
            FigKind::Barh => "barh",
            FigKind::BarStacked => "bar (stacked)",
            FigKind::BarhStacked => "barh (stacked)",
            FigKind::Pareto => "pareto",
            FigKind::Bubblechart => "bubblechart",
            FigKind::Spy => "spy",
            FigKind::Donut => "donutchart",
            FigKind::Polarplot => "polarplot",
            FigKind::Polarscatter => "polarscatter",
            FigKind::Polarhistogram => "polarhistogram",
            FigKind::Contourf => "contourf",
            FigKind::Image => "image",
            FigKind::Imagesc => "imagesc",
            FigKind::Pcolor => "pcolor",
            FigKind::Mesh => "mesh",
            FigKind::Plot3 => "plot3",
            FigKind::Scatter3 => "scatter3",
            FigKind::Stem3 => "stem3",
            FigKind::Bar3 => "bar3",
            FigKind::Surfc => "surfc",
            FigKind::Contour3 => "contour3",
            FigKind::Waterfall => "waterfall",
            FigKind::Ribbon => "ribbon",
        }
    }

    /// Formato de dados que o tipo espera (para escolher variáveis de teste e demonstração).
    pub fn data_shape(self) -> DataShape {
        if FigKind::available(40, 3).contains(&self) && !FigKind::available(1, 40).contains(&self) && !FigKind::available(20, 20).contains(&self) {
            DataShape::Xyz
        } else if FigKind::available(20, 20).contains(&self) && !FigKind::available(1, 40).contains(&self) {
            DataShape::Matrix
        } else {
            DataShape::Vector
        }
    }

    /// O que a galeria oferece para uma variável deste formato: vetores têm gráficos de uma série,
    /// matrizes (mais de uma linha e mais de uma coluna) também os de superfície.
    pub fn available(rows: u64, cols: u64) -> Vec<FigKind> {
        let vector = rows <= 1 || cols <= 1;
        FigKind::ALL
            .into_iter()
            .filter(|k| match k {
                FigKind::Pie | FigKind::Scatter | FigKind::Semilogx | FigKind::Loglog => vector,
                FigKind::Donut | FigKind::Pareto | FigKind::Bubblechart => vector,
                FigKind::Polarplot | FigKind::Polarscatter | FigKind::Polarhistogram => vector,
                FigKind::Heatmap | FigKind::Contour | FigKind::Surf => !vector,
                FigKind::Contourf | FigKind::Image | FigKind::Imagesc | FigKind::Pcolor | FigKind::Mesh | FigKind::Spy => !vector,
                FigKind::BarStacked | FigKind::BarhStacked => !vector,
                FigKind::Bar3 | FigKind::Surfc | FigKind::Contour3 | FigKind::Waterfall | FigKind::Ribbon => !vector,
                FigKind::Plot3 | FigKind::Scatter3 | FigKind::Stem3 => cols == 3 && rows >= 2,
                _ => true,
            })
            .collect()
    }

    /// Gráficos com eixos x/y e séries: aceitam Basic Fitting, legenda por série, estilo de linha.
    pub fn xy(self) -> bool {
        matches!(
            self,
            FigKind::Plot | FigKind::Area | FigKind::Scatter | FigKind::Stairs | FigKind::Stem | FigKind::Semilogx | FigKind::Semilogy | FigKind::Loglog
        )
    }

    /// Tipos cujo traço do Plotly tem escala de cores (aceitam `showscale`), mesmo que o colorbar não venha ligado por padrão.
    pub fn plotly_colorscale(self) -> bool {
        self.uses_grid() || matches!(self, FigKind::Image | FigKind::Mesh | FigKind::Bar3 | FigKind::Waterfall | FigKind::Ribbon)
    }

    /// Gráficos que mapeiam valores em cores (ganham colorbar por padrão).
    pub fn uses_grid(self) -> bool {
        matches!(self, FigKind::Heatmap | FigKind::Contour | FigKind::Surf | FigKind::Contourf | FigKind::Imagesc | FigKind::Pcolor | FigKind::Surfc | FigKind::Contour3)
    }

    pub fn from_label(s: &str) -> Option<FigKind> {
        FigKind::ALL.into_iter().find(|k| k.label() == s)
    }
}

/// Só variáveis numéricas com mais de um valor liberam a galeria (como no MATLAB, que mostra
/// "Select variable to plot" para o resto).
pub fn plottable(v: &Variable) -> bool {
    let t = v.type_name.to_ascii_lowercase();
    let texty = ["str", "char", "bytes", "dict", "set", "symbol", "function"].iter().any(|w| t.contains(w));
    let count: u64 = v.shape.as_ref().map(|s| s.iter().product()).unwrap_or(1);
    matches!(v.kind, Kind::Vector | Kind::Matrix | Kind::Table) && !texty && count >= 2
}

/// Linhas × colunas de uma variável do Workspace (vetor 1-D conta como 1 × n).
pub fn var_shape(v: &Variable) -> (u64, u64) {
    match v.shape.as_deref() {
        Some([n]) => (1, *n),
        Some([r, c, ..]) => (*r, *c),
        _ => (1, 1),
    }
}

// ───────────────────────────── dados ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FigData {
    /// grid[linha][coluna]
    pub grid: Vec<Vec<Option<f64>>>,
}

impl FigData {
    pub fn from_slice(sl: &VarSlice) -> FigData {
        FigData::from_rows(&sl.rows)
    }

    pub fn from_rows(rows: &[Vec<serde_json::Value>]) -> FigData {
        let grid = rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| match v {
                        serde_json::Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
                        serde_json::Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
                        serde_json::Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        FigData { grid }
    }

    pub fn from_vec(y: &[f64]) -> FigData {
        FigData { grid: y.iter().map(|v| vec![Some(*v)]).collect() }
    }

    pub fn nrows(&self) -> usize {
        self.grid.len()
    }

    pub fn ncols(&self) -> usize {
        self.grid.iter().map(Vec::len).max().unwrap_or(0)
    }

    pub fn is_vector(&self) -> bool {
        self.nrows() <= 1 || self.ncols() <= 1
    }

    pub fn has_numbers(&self) -> bool {
        self.grid.iter().any(|r| r.iter().any(Option::is_some))
    }

    pub fn at(&self, r: usize, c: usize) -> Option<f64> {
        self.grid.get(r).and_then(|x| x.get(c)).copied().flatten()
    }

    /// Séries como o MATLAB: um vetor é uma série; numa matriz, cada coluna é uma série.
    pub fn series(&self) -> Vec<Vec<Option<f64>>> {
        if self.is_vector() {
            vec![self.grid.iter().flat_map(|r| r.iter().copied()).collect()]
        } else {
            (0..self.ncols()).map(|c| (0..self.nrows()).map(|r| self.at(r, c)).collect()).collect()
        }
    }

    pub fn values(&self) -> Vec<f64> {
        self.grid.iter().flat_map(|r| r.iter().flatten().copied()).collect()
    }
}

// ───────────────────────────── propriedades ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dash {
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

impl Dash {
    pub const ALL: [Dash; 4] = [Dash::Solid, Dash::Dashed, Dash::Dotted, Dash::DashDot];
    pub fn label(self) -> &'static str {
        match self {
            Dash::Solid => "Solid  ( - )",
            Dash::Dashed => "Dashed  ( -- )",
            Dash::Dotted => "Dotted  ( : )",
            Dash::DashDot => "Dash-dot  ( -. )",
        }
    }
    pub fn spec(self) -> &'static str {
        match self {
            Dash::Solid => "-",
            Dash::Dashed => "--",
            Dash::Dotted => ":",
            Dash::DashDot => "-.",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Marker {
    None,
    Circle,
    Plus,
    Star,
    Cross,
    Square,
}

impl Marker {
    pub const ALL: [Marker; 6] = [Marker::None, Marker::Circle, Marker::Plus, Marker::Star, Marker::Cross, Marker::Square];
    pub fn label(self) -> &'static str {
        match self {
            Marker::None => "none",
            Marker::Circle => "o  circle",
            Marker::Plus => "+  plus",
            Marker::Star => "*  asterisk",
            Marker::Cross => "x  cross",
            Marker::Square => "s  square",
        }
    }
    pub fn spec(self) -> &'static str {
        match self {
            Marker::None => "",
            Marker::Circle => "o",
            Marker::Plus => "+",
            Marker::Star => "*",
            Marker::Cross => "x",
            Marker::Square => "s",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Colormap {
    Parula,
    Viridis,
    Jet,
    Hot,
    Gray,
    Cool,
}

impl Colormap {
    pub const ALL: [Colormap; 6] = [Colormap::Parula, Colormap::Viridis, Colormap::Jet, Colormap::Hot, Colormap::Gray, Colormap::Cool];
    pub fn label(self) -> &'static str {
        match self {
            Colormap::Parula => "parula",
            Colormap::Viridis => "viridis",
            Colormap::Jet => "jet",
            Colormap::Hot => "hot",
            Colormap::Gray => "gray",
            Colormap::Cool => "cool",
        }
    }
    pub fn at(self, t: f64) -> Color32 {
        let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
        let stops: &[[f32; 3]] = match self {
            // aproximação do mapa padrão (azul-escuro → ciano → amarelo); estimado
            Colormap::Parula => &[[0.208, 0.166, 0.529], [0.059, 0.360, 0.868], [0.078, 0.522, 0.831], [0.110, 0.675, 0.680], [0.473, 0.740, 0.420], [0.840, 0.733, 0.256], [0.976, 0.983, 0.054]],
            Colormap::Viridis => &[[0.267, 0.005, 0.329], [0.229, 0.322, 0.546], [0.128, 0.567, 0.551], [0.369, 0.789, 0.383], [0.993, 0.906, 0.144]],
            Colormap::Jet => &[[0.0, 0.0, 0.5], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [1.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.5, 0.0, 0.0]],
            Colormap::Hot => &[[0.04, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0]],
            Colormap::Gray => &[[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
            Colormap::Cool => &[[0.0, 1.0, 1.0], [1.0, 0.0, 1.0]],
        };
        let f = t as f32 * (stops.len() - 1) as f32;
        let i = (f.floor() as usize).min(stops.len() - 2);
        let k = f - i as f32;
        let c: Vec<u8> = (0..3).map(|j| ((stops[i][j] * (1.0 - k) + stops[i + 1][j] * k) * 255.0).round() as u8).collect();
        Color32::from_rgb(c[0], c[1], c[2])
    }
}

/// Ordem de cores das linhas (`lines`): azul, laranja, amarelo, roxo, verde, ciano, vinho.
pub const ORDER: [Color32; 7] = [
    Color32::from_rgb(0x00, 0x72, 0xbd),
    Color32::from_rgb(0xd9, 0x53, 0x19),
    Color32::from_rgb(0xed, 0xb1, 0x20),
    Color32::from_rgb(0x7e, 0x2f, 0x8e),
    Color32::from_rgb(0x77, 0xac, 0x30),
    Color32::from_rgb(0x4d, 0xbe, 0xee),
    Color32::from_rgb(0xa2, 0x14, 0x2f),
];

/// O primeiro id de série (`0` significa "sem id").
pub(crate) const fn first_series_id() -> u64 {
    1
}

#[derive(Clone, Debug, PartialEq)]
pub struct LineProps {
    /// Identidade estável da série: sobrevive a reordenar, esconder e renomear (o Plot Browser
    /// precisa disto; a posição não serve, porque muda). `0` é "ainda sem id" — ver
    /// [`Fig::ensure_series_ids`].
    pub id: u64,
    pub color: Color32,
    pub width: f32,
    pub dash: Dash,
    pub marker: Marker,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FigureRenderer {
    Rust,
    Matplotlib,
    PlotsJl,
    CairoMakie,
    WGLMakie,
    RGraphics,
    Kernel,
}

impl FigureRenderer {
    pub fn from_lang(lang: crate::lang::Lang) -> Self {
        match lang {
            crate::lang::Lang::Python => FigureRenderer::Matplotlib,
            crate::lang::Lang::Julia => FigureRenderer::CairoMakie,
            crate::lang::Lang::R => FigureRenderer::RGraphics,
            crate::lang::Lang::Matlab | crate::lang::Lang::Other => FigureRenderer::Kernel,
        }
    }

    pub fn for_kind(lang: crate::lang::Lang, kind: FigKind) -> Self {
        if lang == crate::lang::Lang::Julia && kind.is_3d() {
            Self::WGLMakie
        } else {
            Self::from_lang(lang)
        }
    }

    pub(crate) fn is_makie(self) -> bool {
        matches!(self, Self::CairoMakie | Self::WGLMakie)
    }

    pub fn code_lang(self) -> Option<crate::lang::Lang> {
        match self {
            FigureRenderer::Rust => None,
            FigureRenderer::Matplotlib | FigureRenderer::Kernel => Some(crate::lang::Lang::Python),
            FigureRenderer::PlotsJl | FigureRenderer::CairoMakie | FigureRenderer::WGLMakie => Some(crate::lang::Lang::Julia),
            FigureRenderer::RGraphics => Some(crate::lang::Lang::R),
        }
    }

    pub fn install_package(self) -> Option<(&'static str, crate::lang::Lang)> {
        match self {
            FigureRenderer::Matplotlib => Some(("matplotlib", crate::lang::Lang::Python)),
            FigureRenderer::WGLMakie => Some(("WGLMakie", crate::lang::Lang::Julia)),
            FigureRenderer::CairoMakie => Some(("CairoMakie", crate::lang::Lang::Julia)),
            FigureRenderer::PlotsJl => Some(("Plots", crate::lang::Lang::Julia)),
            FigureRenderer::Rust | FigureRenderer::RGraphics | FigureRenderer::Kernel => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FigureRenderer::Rust => "Renderizador interno do MATCraft (Rust)",
            FigureRenderer::Matplotlib => "Matplotlib",
            FigureRenderer::CairoMakie => "CairoMakie.jl",
            FigureRenderer::WGLMakie => "WGLMakie.jl",
            FigureRenderer::PlotsJl => "Plots.jl (backend do ambiente)",
            FigureRenderer::RGraphics => "R graphics",
            FigureRenderer::Kernel => "Biblioteca do kernel",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FigureRenderState {
    Idle,
    Rendering { revision: u64 },
    Ready { revision: u64 },
    Failed { revision: u64, message: String, install_package: Option<String> },
}

#[derive(Clone, Debug)]
pub struct RenderedImage {
    pub png: Arc<Vec<u8>>,
    pub svg: Option<Arc<super::svg::SvgImage>>,
    pub rgba: Arc<Vec<u8>>,
    pub size: [usize; 2],
    pub plot_area: Option<[f32; 4]>,
    pub renderer: FigureRenderer,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AxisScale {
    Linear,
    Log,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AxisProps {
    /// Sem override, a escala vem do tipo de gráfico (plot, semilog, loglog etc.).
    pub scale: Option<AxisScale>,
    /// Limites em coordenadas dos dados. `None` mantém o ajuste automático.
    pub limits: Option<[f64; 2]>,
    /// `None` gera ticks automaticamente. Uma lista vazia oculta as marcas.
    pub ticks: Option<Vec<f64>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegendLocation {
    #[default]
    Northeast,
    North,
    Northwest,
    East,
    West,
    Southeast,
    South,
    Southwest,
    NortheastOutside,
    NorthOutside,
    NorthwestOutside,
    EastOutside,
    WestOutside,
    SoutheastOutside,
    SouthOutside,
    SouthwestOutside,
    Best,
    BestOutside,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegendOrientation {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LegendProps {
    pub location: LegendLocation,
    pub orientation: LegendOrientation,
    /// Rótulos indexados como `Fig::lines`. Uma entrada ausente usa o texto automático.
    pub labels: Vec<Option<String>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorbarLocation {
    North,
    South,
    East,
    West,
    NorthOutside,
    SouthOutside,
    #[default]
    EastOutside,
    WestOutside,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorbarProps {
    pub location: ColorbarLocation,
    /// `None` gera ticks automaticamente. Uma lista vazia oculta as marcas.
    pub ticks: Option<Vec<f64>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InspectorProps {
    pub x_axis: AxisProps,
    pub y_axis: AxisProps,
    pub z_axis: AxisProps,
    pub legend: LegendProps,
    pub colorbar: ColorbarProps,
}

#[derive(Clone, Debug)]
pub struct Fig {
    pub number: usize,
    pub var: String,
    pub kind: FigKind,
    pub data: FigData,
    pub renderer: FigureRenderer,
    /// a figura é uma imagem produzida pelo código do usuário (REPL ou editor): não há modelo para editar nem para renderizar de novo
    pub external: bool,
    /// figura que vive no kernel (matplotlib): a janela edita o objeto de lá e recebe a imagem de volta
    pub kernel_ref: Option<KernelFigure>,
    /// o que já foi enviado ao kernel (para mandar só o que mudou)
    pub kernel_sent: serde_json::Map<String, serde_json::Value>,
    pub render_state: FigureRenderState,
    pub last_render: Option<RenderedImage>,
    render_revision: u64,
    render_data_revision: u64,
    pub title: String,
    pub subtitle: String,
    pub xlabel: String,
    /// rótulo do eixo Z (só os gráficos 3D)
    pub zlabel: String,
    pub ylabel: String,
    pub legend: bool,
    pub colorbar: bool,
    pub inspector: InspectorProps,
    pub xgrid: bool,
    pub zgrid: bool,
    pub ygrid: bool,
    pub minor_grid: bool,
    pub box_on: bool,
    pub axes_color: Color32,
    pub edge_color: Color32,
    pub axes_width: f32,
    pub font_size: f32,
    pub font_name: String,
    pub title_bold: bool,
    pub title_italic: bool,
    pub title_align: TextAlign,
    pub lines: Vec<LineProps>,
    /// O próximo id de série. Guardado para um id nunca ser reaproveitado (nem depois de apagar).
    pub next_series_id: u64,
    pub dark: bool,
    pub colormap: Colormap,
    /// limites mostrados depois de zoom/pan: [x0, x1, y0, y1]
    pub view: Option<[f64; 4]>,
    pub linked: bool,
    /// azimute/elevação do surf (graus), padrão -37.5 / 30
    pub az: f32,
    pub el: f32,
    pub fits: Vec<FitKind>,
    pub fit_series: usize,
    pub fit_center: bool,
    pub fit_digits: usize,
    pub show_eq: bool,
    pub show_r2: bool,
    pub show_norm: bool,
    /// estatísticas de y desenhadas como linhas horizontais (índices de `STAT_NAMES`)
    pub stat_lines: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FigureRenderInputs {
    var: String,
    kind: FigKind,
    renderer: FigureRenderer,
    data_revision: u64,
    title: String,
    subtitle: String,
    xlabel: String,
    zlabel: String,
    ylabel: String,
    legend: bool,
    colorbar: bool,
    xgrid: bool,
    zgrid: bool,
    ygrid: bool,
    minor_grid: bool,
    box_on: bool,
    axes_color: Color32,
    edge_color: Color32,
    axes_width: f32,
    font_size: f32,
    font_name: String,
    title_bold: bool,
    title_italic: bool,
    title_align: TextAlign,
    lines: Vec<LineProps>,
    dark: bool,
    colormap: Colormap,
    view: Option<[f64; 4]>,
    az: f32,
    el: f32,
    fits: Vec<FitKind>,
    fit_series: usize,
    fit_center: bool,
    fit_digits: usize,
    show_eq: bool,
    show_r2: bool,
    show_norm: bool,
    stat_lines: Vec<usize>,
}

impl FigureRenderInputs {
    /// A entrada sem o que o Plotly aplica ao vivo (título, rótulos, legenda, colorbar, grades, colormap, fonte)
    /// e sem o que não o afeta (motor de renderização, câmera, que o usuário gira no próprio gráfico).
    /// Se isso mudar, a figura interativa precisa ser gerada de novo; se só o resto mudar, basta o script ao vivo.
    pub(crate) fn without_live(&self) -> Self {
        let mut s = self.clone();
        s.renderer = FigureRenderer::Rust;
        s.title.clear();
        s.subtitle.clear();
        s.xlabel.clear();
        s.zlabel.clear();
        s.zgrid = false;
        s.ylabel.clear();
        s.legend = false;
        s.colorbar = false;
        s.xgrid = false;
        s.ygrid = false;
        s.minor_grid = false;
        s.colormap = Colormap::Parula;
        s.font_size = 0.0;
        s.axes_color = Color32::WHITE;
        s.dark = false;
        s.az = 0.0;
        s.el = 0.0;
        s
    }
}

impl Fig {
    /// Figura que só mostra uma imagem PNG vinda do código do usuário.
    #[cfg(test)]
    pub fn from_image(number: usize, label: &str, png: Vec<u8>) -> Result<Fig, String> {
        Self::from_image_output(number, label, png, false)
    }

    pub(crate) fn from_image_output(number: usize, label: &str, bytes: Vec<u8>, svg: bool) -> Result<Fig, String> {
        let mut fig = Fig::new(number, label, FigKind::Plot, FigData::default());
        fig.external = true;
        let revision = fig.begin_render(FigureRenderer::Kernel);
        fig.complete_image_output(revision, bytes, svg, None)?;
        Ok(fig)
    }

    /// Dá id a toda série que ainda não tem um (`id == 0`), na ordem atual.
    ///
    /// É o que faz um `.fig` antigo (sem ids) e a chegada de séries do kernel continuarem válidos:
    /// o id nasce uma vez e não muda mais; a ordem pode mudar sem mexer nele.
    pub fn ensure_series_ids(&mut self) {
        if self.next_series_id == 0 {
            self.next_series_id = first_series_id();
        }
        for line in &mut self.lines {
            if line.id == 0 {
                line.id = self.next_series_id;
                self.next_series_id += 1;
            }
        }
    }

    pub fn new(number: usize, var: &str, kind: FigKind, data: FigData) -> Fig {
        let n = data.series().len().max(1);
        let mut f = Fig {
            number,
            var: var.to_string(),
            kind,
            data,
            renderer: FigureRenderer::Rust,
            external: false,
            kernel_ref: None,
            kernel_sent: serde_json::Map::new(),
            render_state: FigureRenderState::Idle,
            last_render: None,
            render_revision: next_revision_base(),
            render_data_revision: 0,
            title: String::new(),
            subtitle: String::new(),
            xlabel: String::new(),
            zlabel: String::new(),
            ylabel: String::new(),
            legend: false,
            colorbar: kind.uses_grid(),
            inspector: InspectorProps::default(),
            xgrid: false,
            zgrid: false,
            ygrid: false,
            minor_grid: false,
            box_on: true,
            axes_color: Color32::WHITE,
            edge_color: Color32::from_rgb(0x26, 0x26, 0x26),
            axes_width: 0.5,
            font_size: 10.0,
            font_name: "Helvetica".into(),
            title_bold: true,
            title_italic: false,
            title_align: TextAlign::Center,
            lines: vec![],
            next_series_id: first_series_id(),
            dark: false,
            colormap: Colormap::Parula,
            view: None,
            linked: false,
            az: -37.5,
            el: 30.0,
            fits: vec![],
            fit_series: 0,
            fit_center: false,
            fit_digits: 4,
            show_eq: true,
            show_r2: false,
            show_norm: false,
            stat_lines: vec![],
        };
        f.lines = (0..n).map(|i| LineProps { id: 0, color: ORDER[i % ORDER.len()], width: 0.5, dash: Dash::Solid, marker: Marker::None }).collect();
        f.ensure_series_ids();
        f
    }

    /// Resumo de uma linha para o log de diagnóstico.
    #[allow(dead_code)]
    pub fn debug_line(&self) -> String {
        let lr = self.last_render.as_ref().map(|r| format!("rev{}/{:?}/{}x{}/png{}", r.revision, r.renderer, r.size[0], r.size[1], crate::plotlog::hash(&r.png))).unwrap_or_else(|| "none".into());
        format!(
            "fig#{} var={} kind={:?} renderer={:?} state={:?} render_rev={} data_rev={} data={}x{} last_render={}",
            self.number, self.var, self.kind, self.renderer, self.render_state, self.render_revision, self.render_data_revision,
            self.data.nrows(), self.data.ncols(), lr
        )
    }

    pub fn begin_render(&mut self, renderer: FigureRenderer) -> u64 {
        self.render_revision += 1;
        self.renderer = renderer;
        self.render_state = FigureRenderState::Rendering { revision: self.render_revision };
        self.render_revision
    }

    pub fn invalidate_render(&mut self) {
        self.render_revision = self.render_revision.wrapping_add(1);
        self.render_state = FigureRenderState::Idle;
    }

    pub fn complete_render(&mut self, revision: u64, png: Vec<u8>) -> Result<bool, String> {
        self.complete_render_with_plot_area(revision, png, None)
    }

    pub fn complete_render_with_plot_area(
        &mut self,
        revision: u64,
        png: Vec<u8>,
        plot_area: Option<[f32; 4]>,
    ) -> Result<bool, String> {
        self.complete_image_output(revision, png, false, plot_area)
    }

    pub(crate) fn complete_image_output(
        &mut self, revision: u64, bytes: Vec<u8>, is_svg: bool, plot_area: Option<[f32; 4]>,
    ) -> Result<bool, String> {
        if !matches!(&self.render_state, FigureRenderState::Rendering { revision: current } if *current == revision) {
            return Ok(false);
        }
        let (png, rgba, size, svg) = if is_svg {
            let svg = super::svg::SvgImage::parse(bytes)?;
            let size = svg.fit_size([1600.0, 1600.0]);
            let pixels = svg.render(size).ok_or("SVG grande demais para rasterizar")?;
            let png = pixels.encode_png().map_err(|error| error.to_string())?;
            (png, Vec::new(), size, Some(Arc::new(svg)))
        } else {
            let image = image::load_from_memory(&bytes).map_err(|error| format!("PNG de renderização inválido: {error}"))?.to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            (bytes, image.into_raw(), size, None)
        };
        self.last_render = Some(RenderedImage {
            png: Arc::new(png),
            rgba: Arc::new(rgba),
            size,
            svg,
            plot_area,
            renderer: self.renderer,
            revision,
        });
        self.render_state = FigureRenderState::Ready { revision };
        Ok(true)
    }

    pub(crate) fn complete_interactive_render(&mut self, revision: u64) -> bool {
        if self.renderer != FigureRenderer::WGLMakie
            || self.render_state != (FigureRenderState::Rendering { revision })
        {
            return false;
        }
        self.last_render = None;
        self.render_state = FigureRenderState::Ready { revision };
        true
    }

    pub fn fail_render(&mut self, revision: u64, message: String) -> bool {
        self.fail_render_with_package(revision, message, None)
    }

    pub fn fail_render_missing_package(&mut self, revision: u64, message: String, package: String) -> bool {
        self.fail_render_with_package(revision, message, Some(package))
    }

    fn fail_render_with_package(&mut self, revision: u64, message: String, install_package: Option<String>) -> bool {
        if !matches!(&self.render_state, FigureRenderState::Rendering { revision: current } if *current == revision) {
            return false;
        }
        self.render_state = FigureRenderState::Failed { revision, message, install_package };
        true
    }

    pub fn current_render(&self) -> Option<&RenderedImage> {
        let FigureRenderState::Ready { revision } = &self.render_state else {
            return None;
        };
        self.last_render
            .as_ref()
            .filter(|render| render.revision == *revision && render.renderer == self.renderer)
    }

    /// Troca os dados mantendo a formatação (Reuse Figure e Data Linking).
    pub fn set_data(&mut self, var: &str, kind: FigKind, data: FigData) {
        let n = data.series().len().max(1);
        while self.lines.len() < n {
            let i = self.lines.len();
            self.lines.push(LineProps { id: 0, color: ORDER[i % ORDER.len()], width: 0.5, dash: Dash::Solid, marker: Marker::None });
            self.ensure_series_ids();
        }
        if self.kind != kind {
            self.last_render = None;
            self.colorbar = kind.uses_grid();
            self.view = None;
        }
        self.var = var.to_string();
        self.kind = kind;
        self.data = data;
        self.render_data_revision = self.render_data_revision.wrapping_add(1);
        self.fit_series = self.fit_series.min(n - 1);
    }

    pub(crate) fn render_inputs(&self) -> FigureRenderInputs {
        FigureRenderInputs {
            var: self.var.clone(),
            kind: self.kind,
            renderer: self.renderer,
            data_revision: self.render_data_revision,
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            xlabel: self.xlabel.clone(),
            zlabel: self.zlabel.clone(),
            ylabel: self.ylabel.clone(),
            legend: self.legend,
            colorbar: self.colorbar,
            xgrid: self.xgrid,
            zgrid: self.zgrid,
            ygrid: self.ygrid,
            minor_grid: self.minor_grid,
            box_on: self.box_on,
            axes_color: self.axes_color,
            edge_color: self.edge_color,
            axes_width: self.axes_width,
            font_size: self.font_size,
            font_name: self.font_name.clone(),
            title_bold: self.title_bold,
            title_italic: self.title_italic,
            title_align: self.title_align,
            lines: self.lines.clone(),
            dark: self.dark,
            colormap: self.colormap,
            view: self.view,
            az: self.az,
            el: self.el,
            fits: self.fits.clone(),
            fit_series: self.fit_series,
            fit_center: self.fit_center,
            fit_digits: self.fit_digits,
            show_eq: self.show_eq,
            show_r2: self.show_r2,
            show_norm: self.show_norm,
            stat_lines: self.stat_lines.clone(),
        }
    }

    pub fn name(&self) -> String {
        format!("Figure {}", self.number)
    }

    /// Pontos (x, y) de uma série, com x = 1..n como `plot(y)`.
    pub fn xy(&self, series: usize) -> (Vec<f64>, Vec<f64>) {
        let s = self.data.series();
        let mut xs = vec![];
        let mut ys = vec![];
        if let Some(col) = s.get(series) {
            for (i, v) in col.iter().enumerate() {
                if let Some(v) = v {
                    xs.push(i as f64 + 1.0);
                    ys.push(*v);
                }
            }
        }
        (xs, ys)
    }

    pub fn computed_fits(&self) -> Vec<Fit> {
        if !self.kind.xy() {
            return vec![];
        }
        let (x, y) = self.xy(self.fit_series);
        self.fits.iter().filter_map(|k| fit(*k, &x, &y, self.fit_center)).collect()
    }

    pub fn bg(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0x1f, 0x1f, 0x1f) } else { Color32::from_rgb(0xf5, 0xf5, 0xf5) }
    }

    pub(super) fn ink(&self) -> Color32 {
        if self.dark { Color32::from_rgb(0xe0, 0xe0, 0xe0) } else { self.edge_color }
    }

    pub(super) fn axes_fill(&self) -> Color32 {
        if self.dark && self.axes_color == Color32::WHITE { Color32::from_rgb(0x26, 0x26, 0x26) } else { self.axes_color }
    }

    /// Limites automáticos (x0, x1, y0, y1) e se cada eixo é logarítmico.
    pub fn auto_limits(&self) -> ([f64; 4], bool, bool) {
        let (lx, ly) = match self.kind {
            FigKind::Semilogx => (true, false),
            FigKind::Semilogy => (false, true),
            FigKind::Loglog => (true, true),
            _ => (false, false),
        };
        let series = self.data.series();
        let n = series.iter().map(Vec::len).max().unwrap_or(1).max(1) as f64;
        let vals: Vec<f64> = series.iter().flatten().flatten().copied().filter(|v| !ly || *v > 0.0).collect();
        let (mut ymin, mut ymax) = vals.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
        if !ymin.is_finite() {
            ymin = 0.0;
            ymax = 1.0;
        }
        let lim = match self.kind {
            FigKind::Bar => {
                let (a, b, _) = nice_ticks(ymin.min(0.0), ymax.max(0.0));
                [0.0, n + 1.0, a, b]
            }
            FigKind::Barh => {
                let (a, b, _) = nice_ticks(ymin.min(0.0), ymax.max(0.0));
                [a, b, 0.0, n + 1.0]
            }
            FigKind::BarStacked | FigKind::BarhStacked => {
                let (lo, hi) = stack_extent(&series);
                let (a, b, _) = nice_ticks(lo, hi);
                if self.kind == FigKind::BarStacked { [0.0, n + 1.0, a, b] } else { [a, b, 0.0, n + 1.0] }
            }
            FigKind::Pareto => {
                let top = vals.iter().fold(0.0f64, |a, v| a.max(v.abs()));
                let (_, b, _) = nice_ticks(0.0, top.max(1e-12));
                [0.0, vals.len() as f64 + 1.0, 0.0, b]
            }
            FigKind::Area | FigKind::Stem => {
                let (a, b, _) = nice_ticks(ymin.min(0.0), ymax.max(0.0));
                let (c, d, _) = nice_ticks(1.0, n);
                [c, d, a, b]
            }
            FigKind::Histogram => {
                let (edges, counts) = histogram(&vals);
                let top = counts.iter().copied().fold(0.0, f64::max);
                let (c, d, _) = nice_ticks(edges[0], *edges.last().unwrap_or(&1.0));
                let (_, b, _) = nice_ticks(0.0, top.max(1.0));
                [c, d, 0.0, b]
            }
            k if k.cell_grid() => [0.5, self.data.ncols() as f64 + 0.5, 0.5, self.data.nrows() as f64 + 0.5],
            _ => {
                let (c, d) = if lx { log_limits(1.0, n) } else { let t = nice_ticks(1.0, n); (t.0, t.1) };
                let (a, b) = if ly { log_limits(ymin, ymax) } else { let t = nice_ticks(ymin, ymax); (t.0, t.1) };
                [c, d, a, b]
            }
        };
        (lim, lx, ly)
    }

    pub fn limits(&self) -> ([f64; 4], bool, bool) {
        let (auto, lx, ly) = self.auto_limits();
        (self.view.unwrap_or(auto), lx, ly)
    }

    /// Marcas que o desenho mostra no eixo `axis` (0 = X, 1 = Y, 2 = Z) para os limites dados:
    /// as manuais, ou as automáticas.
    pub fn shown_ticks(&self, axis: usize, limits: [f64; 2], log: bool) -> Vec<f64> {
        let (props, count) = match axis {
            0 => (&self.inspector.x_axis, self.data.ncols()),
            1 => (&self.inspector.y_axis, self.data.nrows()),
            _ => (&self.inspector.z_axis, 0),
        };
        let ruler = Axis { limits, log };
        ruler.ticks(props.ticks.as_deref(), || {
            if axis < 2 && self.kind.int_ticks() && !log {
                (1..=count).map(|v| v as f64).collect()
            } else {
                ruler.auto_ticks()
            }
        })
    }

    /// Zoom em volta do centro (fator < 1 aproxima).
    pub fn zoom(&mut self, factor: f64) {
        let ([x0, x1, y0, y1], _, _) = self.limits();
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (hx, hy) = ((x1 - x0) / 2.0 * factor, (y1 - y0) / 2.0 * factor);
        self.view = Some([cx - hx, cx + hx, cy - hy, cy + hy]);
    }
}

/// Menor e maior altura de barras empilhadas (somas positivas e negativas por posição).
fn stack_extent(series: &[Vec<Option<f64>>]) -> (f64, f64) {
    let n = series.iter().map(Vec::len).max().unwrap_or(0);
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for i in 0..n {
        let (mut neg, mut pos) = (0.0, 0.0);
        for s in series {
            if let Some(Some(v)) = s.get(i) {
                if *v < 0.0 { neg += v } else { pos += v }
            }
        }
        lo = lo.min(neg);
        hi = hi.max(pos);
    }
    (lo, if hi > lo { hi } else { lo + 1.0 })
}

/// Cada figura começa numa faixa de revisões própria: assim, uma imagem ou job atrasado de uma figura
/// já fechada nunca coincide com a revisão de uma figura nova que reaproveitou o mesmo número.
fn next_revision_base() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    NEXT.fetch_add(1 << 32, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod series_id_tests {
    use super::{first_series_id, Fig, FigData, FigKind};

    fn fig() -> Fig {
        Fig::new(1, "y", FigKind::Plot, FigData { grid: vec![vec![Some(1.0)], vec![Some(2.0)]] })
    }

    fn with_series(count: usize) -> Fig {
        let mut f = fig();
        while f.lines.len() < count {
            f.lines.push(super::LineProps { id: 0, color: super::ORDER[0], width: 0.5, dash: super::Dash::Solid, marker: super::Marker::None });
            f.ensure_series_ids();
        }
        f
    }

    #[test]
    fn every_series_starts_with_a_stable_id() {
        let f = with_series(2);
        assert_eq!(f.lines.len(), 2);
        let ids: Vec<u64> = f.lines.iter().map(|line| line.id).collect();
        assert_eq!(ids, vec![first_series_id(), first_series_id() + 1]);
        assert_eq!(f.next_series_id, first_series_id() + 2);
    }

    #[test]
    fn ids_survive_reordering_and_grow_but_never_come_back() {
        let mut f = with_series(2);
        let (a, b) = (f.lines[0].id, f.lines[1].id);
        f.lines.swap(0, 1);
        f.ensure_series_ids();
        assert_eq!(f.lines[0].id, b);
        assert_eq!(f.lines[1].id, a, "reordenar não troca ids");
        // uma série sem id (chegada do kernel) ganha um novo, sem repetir os antigos
        f.lines.push(super::LineProps { id: 0, color: super::ORDER[0], width: 0.5, dash: super::Dash::Solid, marker: super::Marker::None });
        f.ensure_series_ids();
        let new = f.lines.last().expect("série nova").id;
        assert_ne!(new, a);
        assert_ne!(new, b);
        assert_eq!(new, first_series_id() + 2);
    }
}
