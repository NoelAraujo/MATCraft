// SPDX-License-Identifier: AGPL-3.0-or-later
//! Renderizador interno de gráficos: desenha a figura em Rust e devolve um PNG.
//!
//! Existe por causa de uma limitação do ambiente: o kernel Python desta máquina não tem
//! matplotlib, então `plt.plot(...)` falha. Em vez de deixar a ação "plot" sem resposta, a
//! interface busca os valores da variável (fatia do workspace) e desenha o gráfico aqui.
//! O resultado entra no mesmo visualizador de figuras das imagens que o kernel produz.
//!
//! Regras (ver MECHANICS.md, seção "Gráficos"): tamanho 840×630 como uma figura do MATLAB,
//! paleta de 7 cores, 5 marcas por eixo com números "redondos", fonte 5×7 para os números.

use crate::lang::PlotKind;

pub const WIDTH: u32 = 840;
pub const HEIGHT: u32 = 630;

type Rgb = [u8; 3];
const BG: Rgb = [255, 255, 255];
const AXIS: Rgb = [0x8c, 0x93, 0x9b];
const GRID: Rgb = [0xee, 0xf1, 0xf4];
const TEXT: Rgb = [0x33, 0x3a, 0x42];
/// Azul padrão das linhas do MATLAB (`#0072BD`; estimado: convenção da ferramenta).
const SERIES: Rgb = [0x00, 0x72, 0xbd];
/// Paleta de 7 cores do MATLAB (`lines`), estimada pela mesma convenção.
pub const PALETTE: [Rgb; 7] = [
    [0x00, 0x72, 0xbd],
    [0xd9, 0x53, 0x19],
    [0xed, 0xb1, 0x20],
    [0x7e, 0x2f, 0x8e],
    [0x77, 0xac, 0x30],
    [0x4d, 0xbe, 0xee],
    [0xa2, 0x14, 0x2f],
];

/// Valores de uma variável, já convertidos para números (`None` = ausente, NaN ou texto).
pub struct ChartData {
    pub shape: [usize; 2],
    /// grade de valores: linhas da fatia × colunas da fatia
    grid: Vec<Vec<Option<f64>>>,
}

impl ChartData {
    /// Converte as linhas da fatia do workspace. Números viram valores; "NaN", "Inf" e textos
    /// viram buracos (`None`), como o MATLAB deixa espaços no traço.
    pub fn from_rows(_name: &str, shape: [u64; 2], rows: &[Vec<serde_json::Value>]) -> ChartData {
        let grid: Vec<Vec<Option<f64>>> = rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|v| match v {
                        serde_json::Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
                        serde_json::Value::String(s) => s.parse::<f64>().ok().filter(|f| f.is_finite()),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        ChartData { shape: [shape[0] as usize, shape[1] as usize], grid }
    }

    fn nrows(&self) -> usize {
        self.grid.len()
    }

    fn ncols(&self) -> usize {
        self.grid.iter().map(Vec::len).max().unwrap_or(0)
    }

    fn at(&self, i: usize, j: usize) -> Option<f64> {
        self.grid.get(i).and_then(|r| r.get(j)).copied().flatten()
    }

    /// Uma coluna como série (o eixo x é o índice, começando em 1 como no MATLAB).
    fn column(&self, j: usize) -> Vec<Option<f64>> {
        (0..self.nrows()).map(|i| self.at(i, j)).collect()
    }

    fn any(&self) -> bool {
        self.grid.iter().any(|r| r.iter().any(Option::is_some))
    }
}

/// Desenha a figura pedida e devolve os bytes de um PNG. `None` quando não há números.
pub fn render(kind: PlotKind, data: &ChartData) -> Option<Vec<u8>> {
    if !data.any() {
        return None;
    }
    let canvas = match kind {
        PlotKind::Line => line_plot(data, false),
        PlotKind::Area => line_plot(data, true),
        PlotKind::Bar => bar_plot(data),
        PlotKind::Scatter => scatter_plot(data),
        PlotKind::Histogram => histogram_plot(data),
        PlotKind::Pie => pie_plot(data),
        PlotKind::Heatmap => heatmap_plot(data, false),
        PlotKind::Contour => heatmap_plot(data, true),
        PlotKind::Surf => surf_plot(data),
    };
    Some(canvas.to_png())
}

// ───────────────────────────── eixos ─────────────────────────────

struct Axes {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    l: f32,
    t: f32,
    r: f32,
    b: f32,
}

impl Axes {
    fn sx(&self, x: f64) -> f32 {
        map_f32(x, self.x0, self.x1, self.l, self.r)
    }

    fn sy(&self, y: f64) -> f32 {
        map_f32(y, self.y0, self.y1, self.b, self.t)
    }
}

/// Área do gráfico (margens fixas, como numa figura do MATLAB), grades e números das marcas.
fn begin(xlo: f64, xhi: f64, ylo: f64, yhi: f64) -> (Axes, Canvas) {
    let mut c = Canvas::new(WIDTH as usize, HEIGHT as usize, BG);
    let l = 74.0;
    let t = 26.0;
    let r = WIDTH as f32 - 26.0;
    let b = HEIGHT as f32 - 52.0;
    let (y0, y1, ystep) = nice(ylo, yhi, 5);
    let (x0, x1, xstep) = nice(xlo, xhi, 5);
    let ax = Axes { x0, x1, y0, y1, l, t, r, b };
    for y in steps(y0, y1, ystep) {
        let py = ax.sy(y);
        c.hline(l, r, py, GRID);
        c.text_right(l - 8.0, py - 7.0, &fmt_num(y), TEXT);
    }
    for x in steps(x0, x1, xstep) {
        let px = ax.sx(x);
        c.vline(px, t, b, GRID);
        c.text_center(px, b + 8.0, &fmt_num(x), TEXT);
    }
    (ax, c)
}

fn map_f32(v: f64, lo: f64, hi: f64, a: f32, b: f32) -> f32 {
    if (hi - lo).abs() < f64::EPSILON {
        return (a + b) / 2.0;
    }
    a + ((v - lo) / (hi - lo)) as f32 * (b - a)
}

/// Intervalo e passo "redondos" (1, 2 ou 5 × potência de 10), como os eixos automáticos do MATLAB.
fn nice(min: f64, max: f64, count: usize) -> (f64, f64, f64) {
    if !min.is_finite() || !max.is_finite() {
        return (0.0, 1.0, 0.2);
    }
    if (max - min).abs() < 1e-12 {
        let d = if min.abs() > 1e-12 { min.abs() * 0.2 } else { 1.0 };
        return nice(min - d, max + d, count);
    }
    let raw = (max - min) / count as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let norm = raw / mag;
    let step = mag * if norm <= 1.0 { 1.0 } else if norm <= 2.0 { 2.0 } else if norm <= 5.0 { 5.0 } else { 10.0 };
    ((min / step).floor() * step, (max / step).ceil() * step, step)
}

fn steps(lo: f64, hi: f64, step: f64) -> Vec<f64> {
    let mut v = vec![];
    let mut x = lo;
    let mut guard = 0;
    while x <= hi + step * 0.001 && guard < 64 {
        v.push(if x.abs() < step * 1e-9 { 0.0 } else { x });
        x += step;
        guard += 1;
    }
    v
}

/// Número curto para uma marca do eixo: até 4 decimais, ou notação com expoente nos extremos.
fn fmt_num(v: f64) -> String {
    let a = v.abs();
    if a != 0.0 && (a >= 100_000.0 || a < 0.001) {
        let s = format!("{v:.1e}");
        if let Some(i) = s.find('e') {
            let (m, e) = s.split_at(i);
            let e = e[1..].trim_start_matches('+').parse::<i32>().unwrap_or(0);
            return format!("{}e{}", m.trim_end_matches(".0"), e);
        }
        return s;
    }
    let mut s = format!("{v:.4}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_string();
    }
    s
}

// ───────────────────────────── tipos de gráfico ─────────────────────────────

fn series_columns(data: &ChartData) -> Vec<Vec<Option<f64>>> {
    let n = data.ncols().clamp(1, 4);
    (0..n).map(|j| data.column(j)).collect()
}

fn bounds(series: &[Vec<Option<f64>>]) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for s in series {
        for v in s.iter().flatten() {
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return (0.0, 1.0);
    }
    (lo, hi)
}

fn line_plot(data: &ChartData, area: bool) -> Canvas {
    let series = series_columns(data);
    let n = series.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let (lo, hi) = bounds(&series);
    let (ax, mut c) = begin(1.0, n as f64, lo, hi);
    for (k, s) in series.iter().enumerate() {
        let col = if k == 0 { SERIES } else { PALETTE[k % PALETTE.len()] };
        let pts: Vec<(f32, f32)> = s
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|v| (ax.sx((i + 1) as f64), ax.sy(v))))
            .collect();
        if area && pts.len() > 1 {
            let base = ax.sy(0.0f64.clamp(ax.y0, ax.y1));
            let mut poly = pts.clone();
            poly.push((pts[pts.len() - 1].0, base));
            poly.push((pts[0].0, base));
            c.fill_poly(&poly, mix(col, BG, 0.62));
        }
        for w in pts.windows(2) {
            c.line(w[0], w[1], col, 2);
        }
        if pts.len() == 1 {
            c.circle(pts[0], 3.0, col);
        }
    }
    c.frame(ax.l, ax.t, ax.r, ax.b);
    c
}

fn bar_plot(data: &ChartData) -> Canvas {
    let series = series_columns(data);
    let n = series.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let (mut lo, mut hi) = bounds(&series);
    lo = lo.min(0.0);
    hi = hi.max(0.0);
    let (ax, mut c) = begin(1.0, n as f64, lo, hi);
    let base = ax.sy(0.0f64.clamp(ax.y0, ax.y1));
    let slot = (ax.sx(2.0) - ax.sx(1.0)).max(2.0);
    let bw = (slot * 0.8 / series.len() as f32).max(1.0);
    for (k, s) in series.iter().enumerate() {
        let col = if k == 0 { SERIES } else { PALETTE[k % PALETTE.len()] };
        for (i, v) in s.iter().enumerate() {
            let Some(v) = v else { continue };
            let x0 = ax.sx((i + 1) as f64) - slot * 0.4 + bw * k as f32;
            let y = ax.sy(*v);
            c.fill_rect(x0, y.min(base), x0 + bw - 1.0, y.max(base), col);
        }
    }
    c.frame(ax.l, ax.t, ax.r, ax.b);
    c
}

fn scatter_plot(data: &ChartData) -> Canvas {
    let series = series_columns(data);
    let n = series.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let (lo, hi) = bounds(&series);
    let (ax, mut c) = begin(1.0, n as f64, lo, hi);
    for (k, s) in series.iter().enumerate() {
        let col = if k == 0 { SERIES } else { PALETTE[k % PALETTE.len()] };
        for (i, v) in s.iter().enumerate() {
            if let Some(v) = v {
                c.circle((ax.sx((i + 1) as f64), ax.sy(*v)), 3.5, col);
            }
        }
    }
    c.frame(ax.l, ax.t, ax.r, ax.b);
    c
}

fn histogram_plot(data: &ChartData) -> Canvas {
    let vals: Vec<f64> = data.column(0).into_iter().flatten().collect();
    if vals.is_empty() {
        return line_plot(data, false);
    }
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in &vals {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    if (hi - lo).abs() < 1e-12 {
        lo -= 0.5;
        hi += 0.5;
    }
    // regra de Sturges, presa entre 8 e 40 caixas (como o `histogram` automático do MATLAB)
    let bins = (((vals.len() as f64).log2().ceil() as usize) + 1).clamp(8, 40);
    let step = (hi - lo) / bins as f64;
    let mut counts = vec![0.0f64; bins];
    for v in &vals {
        let mut b = ((v - lo) / step) as usize;
        if b >= bins {
            b = bins - 1;
        }
        counts[b] += 1.0;
    }
    let top = counts.iter().cloned().fold(0.0f64, f64::max).max(1.0);
    let (ax, mut c) = begin(lo, hi, 0.0, top);
    let base = ax.sy(0.0f64.clamp(ax.y0, ax.y1));
    for (i, cnt) in counts.iter().enumerate() {
        let x0 = ax.sx(lo + i as f64 * step);
        let x1 = ax.sx(lo + (i + 1) as f64 * step);
        if *cnt > 0.0 {
            let y = ax.sy(*cnt);
            c.fill_rect(x0 + 0.5, y, x1 - 0.5, base, mix(SERIES, BG, 0.15));
            c.line((x0 + 0.5, y), (x1 - 0.5, y), SERIES, 1);
        }
    }
    c.frame(ax.l, ax.t, ax.r, ax.b);
    c
}

fn pie_plot(data: &ChartData) -> Canvas {
    let vals: Vec<f64> = data.column(0).into_iter().flatten().map(f64::abs).collect();
    let total: f64 = vals.iter().sum();
    let (cx, cy) = (WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0);
    let rad = (HEIGHT as f32 * 0.36).min(WIDTH as f32 * 0.32);
    let mut c = Canvas::new(WIDTH as usize, HEIGHT as usize, BG);
    if total <= 0.0 {
        c.circle((cx, cy), rad, [0xe6, 0xe9, 0xee]);
        c.circle_outline((cx, cy), rad, AXIS);
        return c;
    }
    let mut a0 = -std::f64::consts::FRAC_PI_2;
    for (k, v) in vals.iter().enumerate() {
        let a1 = a0 + (*v / total) * std::f64::consts::TAU;
        c.wedge((cx, cy), rad, a0 as f32, a1 as f32, PALETTE[k % PALETTE.len()]);
        a0 = a1;
    }
    c.circle_outline((cx, cy), rad, [0x88, 0x8f, 0x97]);
    c
}

/// Matriz em cores (mapa de calor) e, com `lines`, as linhas de nível (curvas de contorno).
fn heatmap_plot(data: &ChartData, lines: bool) -> Canvas {
    let (n, m) = (data.nrows(), data.ncols());
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        for j in 0..m {
            if let Some(v) = data.at(i, j) {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    let mut c = Canvas::new(WIDTH as usize, HEIGHT as usize, BG);
    if !lo.is_finite() || !hi.is_finite() || n == 0 || m == 0 {
        return c;
    }
    if (hi - lo).abs() < 1e-12 {
        hi = lo + 1.0;
    }
    let l = 74.0;
    let t = 26.0;
    let r = WIDTH as f32 - 70.0;
    let b = HEIGHT as f32 - 52.0;
    let cw = (r - l) / m as f32;
    let ch = (b - t) / n as f32;
    let level = |v: f64| ((v - lo) / (hi - lo) * 8.0).floor() as i32;
    for i in 0..n {
        for j in 0..m {
            let Some(v) = data.at(i, j) else { continue };
            let col = viridis((v - lo) / (hi - lo));
            let x0 = l + j as f32 * cw;
            let y0 = t + i as f32 * ch;
            let edge = lines
                && ((data.at(i, j + 1).is_some_and(|x| level(x) != level(v))) || (data.at(i + 1, j).is_some_and(|x| level(x) != level(v))));
            c.fill_rect(x0, y0, x0 + cw + 0.5, y0 + ch + 0.5, if edge { mix(col, [0, 0, 0], 0.55) } else { col });
        }
    }
    c.frame(l, t, r, b);
    // escala de cores à direita
    let (bx0, bx1) = (r + 12.0, r + 24.0);
    if bx1 < WIDTH as f32 - 20.0 {
        let n_steps = 64;
        for k in 0..n_steps {
            let y0 = b - (b - t) * (k as f32 + 1.0) / n_steps as f32;
            let y1 = b - (b - t) * k as f32 / n_steps as f32;
            c.fill_rect(bx0, y0, bx1, y1, viridis(k as f64 / (n_steps - 1) as f64));
        }
        c.frame(bx0, t, bx1, b);
        c.text_right(bx0 - 5.0, t - 12.0, &fmt_num(hi), TEXT);
        c.text_right(bx0 - 5.0, b + 2.0, &fmt_num(lo), TEXT);
    }
    c
}

/// Superfície em perspectiva (isométrica), pintada de trás para frente.
fn surf_plot(data: &ChartData) -> Canvas {
    let (n, m) = (data.nrows(), data.ncols());
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        for j in 0..m {
            if let Some(v) = data.at(i, j) {
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
    }
    if n < 2 || m < 2 || !lo.is_finite() || !hi.is_finite() || (hi - lo).abs() < 1e-12 {
        return heatmap_plot(data, false);
    }
    let mut c = Canvas::new(WIDTH as usize, HEIGHT as usize, BG);
    let cx = WIDTH as f32 / 2.0 - 10.0;
    let cy = HEIGHT as f32 * 0.60;
    let span = (WIDTH as f32 * 0.30) / (m.max(n) as f32).max(1.0);
    let zs = HEIGHT as f32 * 0.30 / (hi - lo) as f32;
    let proj = |i: usize, j: usize, v: f64| -> (f32, f32) {
        let x = cx + (j as f32 - i as f32) * span * 0.92;
        let y = cy + (i as f32 + j as f32) * span * 0.46 - (v - lo) as f32 * zs;
        (x, y)
    };
    for i in 0..n - 1 {
        for j in 0..m - 1 {
            let (Some(v), Some(vj), Some(vi), Some(vij)) = (data.at(i, j), data.at(i, j + 1), data.at(i + 1, j), data.at(i + 1, j + 1)) else { continue };
            let a = proj(i, j, v);
            let bb = proj(i, j + 1, vj);
            let cc = proj(i + 1, j + 1, vij);
            let d = proj(i + 1, j, vi);
            let shade = (0.45 + 0.55 * ((v - lo) / (hi - lo))) as f32;
            c.fill_poly(&[a, bb, cc, d], mix(viridis((v - lo) / (hi - lo)), BG, 1.0 - shade * 0.5));
        }
    }
    let corners = [proj(0, 0, lo), proj(0, m - 1, lo), proj(n - 1, m - 1, lo), proj(n - 1, 0, lo)];
    for k in 0..4 {
        c.line(corners[k], corners[(k + 1) % 4], AXIS, 1);
    }
    for k in 0..4 {
        let top = match k {
            0 => proj(0, 0, hi),
            1 => proj(0, m - 1, hi),
            2 => proj(n - 1, m - 1, hi),
            _ => proj(n - 1, 0, hi),
        };
        c.line(corners[k], top, [0xdd, 0xe2, 0xe8], 1);
    }
    c
}

fn viridis(t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0) as f32;
    const STOPS: [(f32, [f32; 3]); 5] = [
        (0.0, [0.267, 0.005, 0.329]),
        (0.25, [0.231, 0.322, 0.545]),
        (0.5, [0.129, 0.569, 0.549]),
        (0.75, [0.369, 0.788, 0.384]),
        (1.0, [0.993, 0.906, 0.144]),
    ];
    for w in STOPS.windows(2) {
        let (a, ca) = w[0];
        let (b, cb) = w[1];
        if t <= b {
            let f = (t - a) / (b - a);
            let mut o = [0u8; 3];
            for (k, slot) in o.iter_mut().enumerate() {
                *slot = ((ca[k] + (cb[k] - ca[k]) * f) * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            return o;
        }
    }
    [253, 231, 37]
}

fn mix(a: Rgb, b: Rgb, f: f32) -> Rgb {
    let f = f.clamp(0.0, 1.0);
    [
        (a[0] as f32 * (1.0 - f) + b[0] as f32 * f).round() as u8,
        (a[1] as f32 * (1.0 - f) + b[1] as f32 * f).round() as u8,
        (a[2] as f32 * (1.0 - f) + b[2] as f32 * f).round() as u8,
    ]
}

// ───────────────────────────── tela de desenho ─────────────────────────────

pub struct Canvas {
    w: usize,
    h: usize,
    /// RGBA, linha a linha
    px: Vec<u8>,
}

impl Canvas {
    fn new(w: usize, h: usize, bg: Rgb) -> Canvas {
        let mut px = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h {
            px.extend_from_slice(&[bg[0], bg[1], bg[2], 255]);
        }
        Canvas { w, h, px }
    }

    fn pset(&mut self, x: i32, y: i32, col: Rgb) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h {
            return;
        }
        let i = (y as usize * self.w + x as usize) * 4;
        self.px[i] = col[0];
        self.px[i + 1] = col[1];
        self.px[i + 2] = col[2];
        self.px[i + 3] = 255;
    }

    fn fill_rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, col: Rgb) {
        let (ax, bx) = (x0.min(x1).floor() as i32, x1.max(x0).ceil() as i32);
        let (ay, by) = (y0.min(y1).floor() as i32, y1.max(y0).ceil() as i32);
        for y in ay..by {
            for x in ax..bx {
                self.pset(x, y, col);
            }
        }
    }

    fn hline(&mut self, x0: f32, x1: f32, y: f32, col: Rgb) {
        self.fill_rect(x0, y, x1, y + 1.0, col);
    }

    fn vline(&mut self, x: f32, y0: f32, y1: f32, col: Rgb) {
        self.fill_rect(x, y0, x + 1.0, y1, col);
    }

    fn frame(&mut self, l: f32, t: f32, r: f32, b: f32) {
        self.hline(l, r + 1.0, t, AXIS);
        self.hline(l, r + 1.0, b, AXIS);
        self.vline(l, t, b + 1.0, AXIS);
        self.vline(r, t, b + 1.0, AXIS);
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), col: Rgb, width: usize) {
        let (x0, y0) = (a.0.round() as i32, a.1.round() as i32);
        let (x1, y1) = (b.0.round() as i32, b.1.round() as i32);
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        let w = width.max(1) as i32;
        let mut guard = 0;
        loop {
            for oy in 0..w {
                for ox in 0..w {
                    self.pset(x + ox - w / 2, y + oy - w / 2, col);
                }
            }
            if (x == x1 && y == y1) || guard > 4_000_000 {
                break;
            }
            guard += 1;
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    fn circle(&mut self, c: (f32, f32), r: f32, col: Rgb) {
        let (cx, cy, r) = (c.0, c.1, r.max(0.5));
        let ri = r.ceil() as i32;
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                if ((dx * dx + dy * dy) as f32).sqrt() <= r {
                    self.pset(cx as i32 + dx, cy as i32 + dy, col);
                }
            }
        }
    }

    fn circle_outline(&mut self, c: (f32, f32), r: f32, col: Rgb) {
        let count = ((r * 6.0) as usize).max(32);
        let mut prev = (c.0 + r, c.1);
        for k in 1..=count {
            let a = k as f32 / count as f32 * std::f32::consts::TAU;
            let p = (c.0 + r * a.cos(), c.1 + r * a.sin());
            self.line(prev, p, col, 1);
            prev = p;
        }
    }

    fn wedge(&mut self, c: (f32, f32), r: f32, a0: f32, a1: f32, col: Rgb) {
        let count = (((a1 - a0).abs() * r / 2.0) as usize).max(4);
        let mut poly = vec![c];
        for k in 0..=count {
            let a = a0 + (a1 - a0) * k as f32 / count as f32;
            poly.push((c.0 + r * a.cos(), c.1 + r * a.sin()));
        }
        self.fill_poly(&poly, col);
    }

    fn fill_poly(&mut self, pts: &[(f32, f32)], col: Rgb) {
        if pts.len() < 3 {
            return;
        }
        let ymin = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min).floor() as i32;
        let ymax = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max).ceil() as i32;
        for y in ymin..=ymax {
            let yf = y as f32 + 0.5;
            let mut xs: Vec<f32> = vec![];
            for k in 0..pts.len() {
                let a = pts[k];
                let b = pts[(k + 1) % pts.len()];
                if (a.1 <= yf && b.1 > yf) || (b.1 <= yf && a.1 > yf) {
                    let t = (yf - a.1) / (b.1 - a.1);
                    xs.push(a.0 + (b.0 - a.0) * t);
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for pair in xs.chunks(2) {
                if pair.len() == 2 {
                    self.fill_rect(pair[0], y as f32, pair[1], y as f32 + 1.0, col);
                }
            }
        }
    }

    fn text_center(&mut self, x: f32, y: f32, s: &str, col: Rgb) {
        let w = s.chars().count() as f32 * 6.0 * SCALE as f32;
        self.text(x - w / 2.0, y, s, col);
    }

    fn text_right(&mut self, x: f32, y: f32, s: &str, col: Rgb) {
        let w = s.chars().count() as f32 * 6.0 * SCALE as f32;
        self.text(x - w, y, s, col);
    }

    /// Texto com a fonte 5×7 embutida (só números e poucos sinais: é o que os eixos mostram).
    fn text(&mut self, x: f32, y: f32, s: &str, col: Rgb) {
        let mut px = x.round() as i32;
        let py = y.round() as i32;
        for ch in s.chars() {
            if let Some(g) = glyph(ch) {
                for (row, bits) in g.iter().enumerate() {
                    for bit in 0..5 {
                        if bits & (1 << (4 - bit)) != 0 {
                            for sy in 0..SCALE {
                                for sx in 0..SCALE {
                                    self.pset(px + bit as i32 * SCALE as i32 + sx as i32, py + row as i32 * SCALE as i32 + sy as i32, col);
                                }
                            }
                        }
                    }
                }
            }
            px += 6 * SCALE as i32;
        }
    }

    fn to_png(&self) -> Vec<u8> {
        let mut out: Vec<u8> = vec![];
        let enc = image::codecs::png::PngEncoder::new(&mut out);
        let _ = image::ImageEncoder::write_image(enc, &self.px, self.w as u32, self.h as u32, image::ExtendedColorType::Rgba8);
        out
    }
}

const SCALE: usize = 2;

fn glyph(c: char) -> Option<[u8; 7]> {
    Some(match c {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        'e' | 'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        '+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        ' ' => [0; 7],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sine(n: usize) -> ChartData {
        let rows: Vec<Vec<serde_json::Value>> = (0..n).map(|i| vec![json!((i as f64 / 8.0).sin())]).collect();
        ChartData::from_rows("y", [n as u64, 1], &rows)
    }

    fn grid(n: usize, m: usize) -> ChartData {
        let rows: Vec<Vec<serde_json::Value>> = (0..n).map(|i| (0..m).map(|j| json!(((i * m + j) as f64).sin())).collect()).collect();
        ChartData::from_rows("A", [n as u64, m as u64], &rows)
    }

    /// Uma figura de verdade tem tinta suficiente e mais de um tom (fundo, eixos, série).
    fn ink_stats(png: &[u8]) -> (usize, usize) {
        let img = image::load_from_memory(png).expect("png valido").to_rgba8();
        let mut seen = std::collections::HashSet::new();
        let mut ink = 0;
        for p in img.pixels() {
            seen.insert([p[0], p[1], p[2]]);
            if p[0] < 235 || p[1] < 235 || p[2] < 235 {
                ink += 1;
            }
        }
        (seen.len(), ink)
    }

    #[test]
    fn todo_tipo_desenha_uma_figura() {
        for (kind, data) in [
            (PlotKind::Line, sine(300)),
            (PlotKind::Area, sine(300)),
            (PlotKind::Bar, sine(40)),
            (PlotKind::Scatter, sine(120)),
            (PlotKind::Histogram, sine(400)),
            (PlotKind::Pie, sine(6)),
            (PlotKind::Heatmap, grid(30, 30)),
            (PlotKind::Contour, grid(30, 30)),
            (PlotKind::Surf, grid(24, 24)),
        ] {
            let png = render(kind, &data).unwrap_or_else(|| panic!("{kind:?} sem imagem"));
            let (tons, tinta) = ink_stats(&png);
            assert!(tons >= 4 && tinta > 500, "{kind:?} saiu quase vazio: {tons} tons, {tinta} pixels");
            let img = image::load_from_memory(&png).unwrap();
            assert_eq!((img.width(), img.height()), (WIDTH, HEIGHT));
        }
    }

    #[test]
    fn dados_vazios_nao_viram_figura() {
        let rows = vec![vec![json!("NaN")], vec![json!(null)]];
        let d = ChartData::from_rows("x", [2, 1], &rows);
        assert!(render(PlotKind::Line, &d).is_none());
    }

    #[test]
    fn marcas_do_eixo_sao_numeros_redondos() {
        let (lo, hi, step) = nice(0.13, 8.7, 5);
        assert_eq!((lo, hi, step), (0.0, 10.0, 2.0));
        assert_eq!(fmt_num(2.5), "2.5");
        assert_eq!(fmt_num(1.0), "1");
    }
}
