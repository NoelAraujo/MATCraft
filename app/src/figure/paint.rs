// SPDX-License-Identifier: AGPL-3.0-or-later

use super::axes::{nice_ticks, tick_label, tick_values};
use super::paint_3d::paint_3d;
use super::analysis::{fmt_g, histogram, stats, STAT_NAMES};
use super::model::{Dash, Fig, FigKind, Marker, TextAlign, ORDER};
use egui::epaint::TextShape;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

// ───────────────────────────── desenho ─────────────────────────────

/// Onde ficou cada parte, para clicar e editar.
#[derive(Clone, Debug)]
pub struct FigLayout {
    pub axes: Rect,
    pub title: Rect,
    pub subtitle: Rect,
    pub xlabel: Rect,
    pub ylabel: Rect,
    pub legend: Option<Rect>,
    pub dots: Rect,
    /// pontos de cada série na tela (para escolher a linha com o clique)
    pub lines: Vec<Vec<Pos2>>,
    pub map: Option<([f64; 4], bool, bool)>,
}

impl Default for FigLayout {
    fn default() -> Self {
        FigLayout {
            axes: Rect::NOTHING,
            title: Rect::NOTHING,
            subtitle: Rect::NOTHING,
            xlabel: Rect::NOTHING,
            ylabel: Rect::NOTHING,
            legend: None,
            dots: Rect::NOTHING,
            lines: vec![],
            map: None,
        }
    }
}

impl FigLayout {
    pub fn align_axes(&mut self, axes: Rect) {
        let previous = self.axes;
        if previous.width() <= 0.0 || previous.height() <= 0.0 || axes.width() <= 0.0 || axes.height() <= 0.0 {
            return;
        }

        let map_pos = |point: Pos2| {
            pos2(
                axes.left() + (point.x - previous.left()) * axes.width() / previous.width(),
                axes.top() + (point.y - previous.top()) * axes.height() / previous.height(),
            )
        };
        let map_rect = |rect: Rect| Rect::from_min_max(map_pos(rect.min), map_pos(rect.max));
        self.title = map_rect(self.title);
        self.subtitle = map_rect(self.subtitle);
        self.xlabel = map_rect(self.xlabel);
        self.ylabel = map_rect(self.ylabel);
        self.dots = map_rect(self.dots);
        self.legend = self.legend.map(map_rect);
        for points in &mut self.lines {
            for point in points {
                *point = map_pos(*point);
            }
        }
        self.axes = axes;
    }

    /// Valor (x, y) dos dados sob um ponto da tela.
    pub fn to_data(&self, p: Pos2) -> Option<(f64, f64)> {
        let ([x0, x1, y0, y1], lx, ly) = self.map?;
        let a = self.axes;
        let fx = ((p.x - a.left()) / a.width()) as f64;
        let fy = ((a.bottom() - p.y) / a.height()) as f64;
        let inv = |f: f64, lo: f64, hi: f64, log: bool| if log { 10f64.powf(lo.log10() + f * (hi.log10() - lo.log10())) } else { lo + f * (hi - lo) };
        Some((inv(fx, x0, x1, lx), inv(fy, y0, y1, ly)))
    }

    /// Índice da série mais perto do ponto (até 6 px).
    pub fn line_at(&self, p: Pos2) -> Option<usize> {
        let mut best = None;
        let mut dmin = 6.0f32;
        for (i, pts) in self.lines.iter().enumerate() {
            for w in pts.windows(2) {
                let d = seg_dist(p, w[0], w[1]);
                if d < dmin {
                    dmin = d;
                    best = Some(i);
                }
            }
            if pts.len() == 1 && pts[0].distance(p) < dmin {
                best = Some(i);
            }
        }
        best
    }
}

/// Calcula as geometrias de interação sem desenhar a figura.
pub fn interaction_layout(fig: &Fig, p: &Painter, rect: Rect) -> FigLayout {
    let mut lay = FigLayout::default();
    let ink = if fig.dark { Color32::from_rgb(0xe0, 0xe0, 0xe0) } else { fig.edge_color };
    let tick_font = font(fig, 1.0);
    let title_font = font(fig, 1.1);
    let mut axes = Rect::from_min_size(
        pos2(rect.left() + rect.width() * 0.13, rect.top() + rect.height() * (1.0 - 0.11 - 0.815)),
        vec2(rect.width() * 0.775, rect.height() * 0.815),
    );
    if fig.colorbar {
        axes.max.x -= 50.0;
    }
    if !fig.subtitle.is_empty() {
        axes.min.y += 16.0;
    }
    lay.axes = axes;
    lay.dots = Rect::from_center_size(pos2(axes.right() - 8.0, axes.top() - 12.0), vec2(22.0, 14.0));

    let tx = match fig.title_align {
        TextAlign::Left => (axes.left(), Align2::LEFT_BOTTOM),
        TextAlign::Center => (axes.center().x, Align2::CENTER_BOTTOM),
        TextAlign::Right => (axes.right(), Align2::RIGHT_BOTTOM),
    };
    let sub_h = if fig.subtitle.is_empty() { 0.0 } else { 16.0 };
    let ty = axes.top() - 3.0 - sub_h;
    lay.title = if fig.title.is_empty() {
        Rect::from_center_size(pos2(axes.center().x, ty - 9.0), vec2(220.0, 20.0))
    } else {
        let size = p.layout_no_wrap(fig.title.clone(), title_font, ink).size();
        tx.1.anchor_size(pos2(tx.0, ty), size).expand(2.0)
    };
    lay.subtitle = if fig.subtitle.is_empty() {
        Rect::from_center_size(pos2(axes.center().x, axes.top() - 12.0), vec2(220.0, 18.0))
    } else {
        let size = p.layout_no_wrap(fig.subtitle.clone(), tick_font.clone(), ink).size();
        tx.1.anchor_size(pos2(tx.0, axes.top() - 3.0), size).expand(2.0)
    };
    lay.xlabel = Rect::from_center_size(pos2(axes.center().x, axes.bottom() + 34.0), vec2(200.0, 18.0));
    lay.ylabel = Rect::from_center_size(pos2(axes.left() - 48.0, axes.center().y), vec2(18.0, 200.0));

    let label_font = font(fig, 1.1);
    if !fig.xlabel.is_empty() {
        let size = p.layout_no_wrap(fig.xlabel.clone(), label_font.clone(), ink).size();
        lay.xlabel = Align2::CENTER_TOP.anchor_size(pos2(axes.center().x, axes.bottom() + 24.0), size).expand(2.0);
    }
    if !fig.ylabel.is_empty() {
        let size = p.layout_no_wrap(fig.ylabel.clone(), label_font, ink).size();
        lay.ylabel = Rect::from_center_size(pos2(axes.left() - 48.0, axes.center().y), vec2(size.y, size.x)).expand(2.0);
    }

    if fig.kind.is_pie() || fig.kind.is_3d() || fig.kind.is_polar() {
        return lay;
    }

    let (lim, lx, ly) = fig.limits();
    let [x0, x1, y0, y1] = lim;
    lay.map = Some((lim, lx, ly));
    let mx = |x: f64| {
        let f = if lx { (x.max(1e-300).log10() - x0.log10()) / (x1.log10() - x0.log10()) } else { (x - x0) / (x1 - x0) };
        axes.left() + axes.width() * f as f32
    };
    let my = |y: f64| {
        let f = if ly { (y.max(1e-300).log10() - y0.log10()) / (y1.log10() - y0.log10()) } else { (y - y0) / (y1 - y0) };
        axes.bottom() - axes.height() * f as f32
    };

    match fig.kind {
        FigKind::Histogram => {
            let (edges, counts) = histogram(&fig.data.values());
            lay.lines.push(
                counts
                    .iter()
                    .enumerate()
                    .map(|(i, count)| {
                        let r = Rect::from_min_max(pos2(mx(edges[i]), my(*count)), pos2(mx(edges[i + 1]), my(0.0)));
                        r.center_top()
                    })
                    .collect(),
            );
        }
        FigKind::Bar => {
            let series = fig.data.series();
            let ns = series.len().max(1);
            let group = 0.8f64;
            let bw = group / ns as f64;
            for (si, values) in series.iter().enumerate() {
                let points = values
                    .iter()
                    .enumerate()
                    .filter_map(|(i, value)| {
                        value.map(|value| {
                            let cx = i as f64 + 1.0 - group / 2.0 + bw * (si as f64 + 0.5);
                            Rect::from_two_pos(pos2(mx(cx - bw / 2.0), my(value)), pos2(mx(cx + bw / 2.0), my(0.0))).center_top()
                        })
                    })
                    .collect();
                lay.lines.push(points);
            }
        }
        FigKind::Heatmap | FigKind::Contour => {}
        _ => {
            for series in fig.data.series() {
                let points = series
                    .iter()
                    .enumerate()
                    .filter_map(|(i, value)| value.map(|value| (i as f64 + 1.0, value)))
                    .filter(|(x, y)| (!lx || *x > 0.0) && (!ly || *y > 0.0))
                    .map(|(x, y)| pos2(mx(x), my(y)))
                    .collect();
                lay.lines.push(points);
            }
        }
    }
    lay
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

/// O que está selecionado no modo "Select & plot edit".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Axes,
    Title,
    Line(usize),
}

pub fn font(fig: &Fig, scale: f32) -> FontId {
    let px = fig.font_size * 1.3 * scale;
    if fig.font_name.starts_with("Courier") { FontId::monospace(px) } else { FontId::proportional(px) }
}

/// Texto "negrito": o mesmo texto duas vezes, meio pixel ao lado (a fonte embutida não tem negrito).
/// Itálico: o texto desenhado em faixas horizontais deslocadas (inclinação simulada).
#[allow(clippy::too_many_arguments)]
pub fn styled_text(p: &Painter, pos: Pos2, align: Align2, text: &str, f: FontId, c: Color32, bold: bool, italic: bool) -> Rect {
    let g = p.layout_no_wrap(text.to_string(), f, c);
    let r = align.anchor_size(pos, g.size());
    let rows = if italic { 6 } else { 1 };
    for k in 0..rows {
        let y0 = r.top() + r.height() * k as f32 / rows as f32;
        let y1 = r.top() + r.height() * (k + 1) as f32 / rows as f32;
        let dx = if italic { (rows - k) as f32 * 0.45 } else { 0.0 };
        let clip = p.with_clip_rect(Rect::from_min_max(pos2(r.left() - 4.0, y0), pos2(r.right() + 6.0, y1)).intersect(p.clip_rect()));
        clip.add(Shape::Text(TextShape::new(r.min + vec2(dx, 0.0), g.clone(), c)));
        if bold {
            clip.add(Shape::Text(TextShape::new(r.min + vec2(dx + 0.6, 0.0), g.clone(), c)));
        }
    }
    r
}

fn dashed(p: &Painter, pts: &[Pos2], st: Stroke, dash: Dash) {
    if pts.len() < 2 {
        return;
    }
    match dash {
        Dash::Solid => {
            p.add(Shape::line(pts.to_vec(), st));
        }
        Dash::Dashed => {
            p.extend(Shape::dashed_line(pts, st, 7.0, 4.0));
        }
        Dash::Dotted => {
            p.extend(Shape::dashed_line(pts, st, 1.5, 3.0));
        }
        Dash::DashDot => {
            p.extend(Shape::dashed_line_with_offset(pts, st, &[7.0, 1.5], &[3.0, 3.0], 0.0));
        }
    }
}

fn marker(p: &Painter, c: Pos2, m: Marker, col: Color32, w: f32) {
    let r = 3.5;
    let st = Stroke::new(w.max(0.8), col);
    match m {
        Marker::None => {}
        Marker::Circle => {
            p.circle_stroke(c, r, st);
        }
        Marker::Plus => {
            p.line_segment([c + vec2(-r, 0.0), c + vec2(r, 0.0)], st);
            p.line_segment([c + vec2(0.0, -r), c + vec2(0.0, r)], st);
        }
        Marker::Cross => {
            p.line_segment([c + vec2(-r, -r), c + vec2(r, r)], st);
            p.line_segment([c + vec2(-r, r), c + vec2(r, -r)], st);
        }
        Marker::Star => {
            marker(p, c, Marker::Plus, col, w);
            marker(p, c, Marker::Cross, col, w);
        }
        Marker::Square => {
            p.rect_stroke(Rect::from_center_size(c, vec2(2.0 * r, 2.0 * r)), 0.0, st, StrokeKind::Middle);
        }
    }
}

/// Desenha a figura inteira em `rect` (fundo, eixos, séries, textos, legenda, barra de cores).
pub fn paint(fig: &Fig, p: &Painter, rect: Rect, pick: Option<Pick>) -> FigLayout {
    let mut lay = FigLayout::default();
    let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
    p.rect_filled(rect, 0.0, fig.bg());
    let ink = fig.ink();
    let tick_font = font(fig, 1.0);
    let title_font = font(fig, 1.1);
    // posição padrão dos eixos: [0.13 0.11 0.775 0.815] da figura
    let mut axes = Rect::from_min_size(
        pos2(rect.left() + rect.width() * 0.13, rect.top() + rect.height() * (1.0 - 0.11 - 0.815)),
        vec2(rect.width() * 0.775, rect.height() * 0.815),
    );
    if fig.colorbar {
        axes.max.x -= 50.0;
    }
    if !fig.subtitle.is_empty() {
        axes.min.y += 16.0;
    }
    lay.axes = axes;
    lay.dots = Rect::from_center_size(pos2(axes.right() - 8.0, axes.top() - 12.0), vec2(22.0, 14.0));

    let tx = match fig.title_align {
        TextAlign::Left => (axes.left(), Align2::LEFT_BOTTOM),
        TextAlign::Center => (axes.center().x, Align2::CENTER_BOTTOM),
        TextAlign::Right => (axes.right(), Align2::RIGHT_BOTTOM),
    };
    let sub_h = if fig.subtitle.is_empty() { 0.0 } else { 16.0 };
    let ty = axes.top() - 3.0 - sub_h;
    lay.title = if fig.title.is_empty() {
        Rect::from_center_size(pos2(axes.center().x, ty - 9.0), vec2(220.0, 20.0))
    } else {
        styled_text(p, pos2(tx.0, ty), tx.1, &fig.title, title_font.clone(), ink, fig.title_bold, fig.title_italic).expand(2.0)
    };
    lay.subtitle = if fig.subtitle.is_empty() {
        Rect::from_center_size(pos2(axes.center().x, axes.top() - 12.0), vec2(220.0, 18.0))
    } else {
        p.text(pos2(tx.0, axes.top() - 3.0), tx.1, &fig.subtitle, tick_font.clone(), ink).expand(2.0)
    };
    lay.xlabel = Rect::from_center_size(pos2(axes.center().x, axes.bottom() + 34.0), vec2(200.0, 18.0));
    lay.ylabel = Rect::from_center_size(pos2(axes.left() - 48.0, axes.center().y), vec2(18.0, 200.0));

    if fig.kind.is_pie() {
        paint_pie(fig, p, axes, &mut lay);
        return lay;
    }
    if fig.kind.is_polar() {
        paint_polar(fig, p, axes);
        return lay;
    }
    if fig.kind.is_3d() {
        paint_3d(fig, p, axes);
        if fig.colorbar {
            paint_colorbar(fig, p, axes, &tick_font, ink);
        }
        return lay;
    }

    p.rect_filled(axes, 0.0, fig.axes_fill());
    let (lim, lx, ly) = fig.limits();
    let [x0, x1, y0, y1] = lim;
    lay.map = Some((lim, lx, ly));
    let mx = |x: f64| -> f32 {
        let f = if lx { (x.max(1e-300).log10() - x0.log10()) / (x1.log10() - x0.log10()) } else { (x - x0) / (x1 - x0) };
        axes.left() + axes.width() * f as f32
    };
    let my = |y: f64| -> f32 {
        let f = if ly { (y.max(1e-300).log10() - y0.log10()) / (y1.log10() - y0.log10()) } else { (y - y0) / (y1 - y0) };
        axes.bottom() - axes.height() * f as f32
    };
    let xt = if fig.kind.int_ticks() { (1..=fig.data.ncols()).map(|v| v as f64).collect() } else { tick_values(x0, x1, lx) };
    let yt = if fig.kind.int_ticks() { (1..=fig.data.nrows()).map(|v| v as f64).collect() } else { tick_values(y0, y1, ly) };
    let grid_c = if fig.dark { Color32::from_rgba_unmultiplied(255, 255, 255, 40) } else { Color32::from_rgb(0xdf, 0xdf, 0xdf) };
    let minor_c = if fig.dark { Color32::from_rgba_unmultiplied(255, 255, 255, 20) } else { Color32::from_rgb(0xee, 0xee, 0xee) };
    if fig.minor_grid {
        for w in xt.windows(2) {
            for k in 1..5 {
                let x = mx(w[0] + (w[1] - w[0]) * k as f64 / 5.0);
                p.line_segment([pos2(x, axes.top()), pos2(x, axes.bottom())], Stroke::new(0.5_f32, minor_c));
            }
        }
        for w in yt.windows(2) {
            for k in 1..5 {
                let y = my(w[0] + (w[1] - w[0]) * k as f64 / 5.0);
                p.line_segment([pos2(axes.left(), y), pos2(axes.right(), y)], Stroke::new(0.5_f32, minor_c));
            }
        }
    }
    if fig.xgrid {
        for v in &xt {
            let x = mx(*v);
            p.line_segment([pos2(x, axes.top()), pos2(x, axes.bottom())], Stroke::new(0.8_f32, grid_c));
        }
    }
    if fig.ygrid {
        for v in &yt {
            let y = my(*v);
            p.line_segment([pos2(axes.left(), y), pos2(axes.right(), y)], Stroke::new(0.8_f32, grid_c));
        }
    }

    // conteúdo, recortado aos eixos
    let pc = p.with_clip_rect(axes.intersect(p.clip_rect()));
    match fig.kind {
        k if k.cell_grid() => paint_grid_kind(fig, &pc, &mx, &my),
        FigKind::Barh | FigKind::BarStacked | FigKind::BarhStacked | FigKind::Pareto => paint_bars(fig, &pc, &mx, &my, ink, &mut lay),
        FigKind::Histogram => {
            let vals = fig.data.values();
            let (edges, counts) = histogram(&vals);
            let lp = &fig.lines[0];
            let fill = Color32::from_rgba_unmultiplied(lp.color.r(), lp.color.g(), lp.color.b(), 150);
            let mut pts = vec![];
            for (i, c) in counts.iter().enumerate() {
                let r = Rect::from_min_max(pos2(mx(edges[i]), my(*c)), pos2(mx(edges[i + 1]), my(0.0)));
                pc.rect_filled(r, 0.0, fill);
                pc.rect_stroke(r, 0.0, Stroke::new(lp.width.max(0.5), ink), StrokeKind::Middle);
                pts.push(r.center_top());
            }
            lay.lines.push(pts);
        }
        FigKind::Bar => {
            let series = fig.data.series();
            let ns = series.len().max(1);
            let group = 0.8f64;
            let bw = group / ns as f64;
            for (si, s) in series.iter().enumerate() {
                let lp = &fig.lines[si.min(fig.lines.len() - 1)];
                let mut pts = vec![];
                for (i, v) in s.iter().enumerate() {
                    if let Some(v) = v {
                        let cx = i as f64 + 1.0 - group / 2.0 + bw * (si as f64 + 0.5);
                        let r = Rect::from_two_pos(pos2(mx(cx - bw / 2.0), my(*v)), pos2(mx(cx + bw / 2.0), my(0.0)));
                        pc.rect_filled(r, 0.0, lp.color);
                        pc.rect_stroke(r, 0.0, Stroke::new(0.5_f32, ink), StrokeKind::Middle);
                        pts.push(r.center_top());
                    }
                }
                lay.lines.push(pts);
            }
        }
        _ => {
            let (bubble_lo, bubble_hi) = fig.data.values().iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
            for (si, s) in fig.data.series().iter().enumerate() {
                let lp = &fig.lines[si.min(fig.lines.len() - 1)];
                let st = Stroke::new(lp.width.max(0.5) * 1.33, lp.color);
                let pts: Vec<(f64, f64)> = s
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| v.map(|v| (i as f64 + 1.0, v)))
                    .filter(|(x, y)| (!lx || *x > 0.0) && (!ly || *y > 0.0))
                    .collect();
                let scr: Vec<Pos2> = pts.iter().map(|(x, y)| pos2(mx(*x), my(*y))).collect();
                match fig.kind {
                    FigKind::Area => {
                        let base = my(0.0f64.clamp(y0, y1));
                        for w in scr.windows(2) {
                            pc.add(Shape::convex_polygon(vec![w[0], w[1], pos2(w[1].x, base), pos2(w[0].x, base)], lp.color, Stroke::NONE));
                        }
                        dashed(&pc, &scr, Stroke::new(0.8_f32, ink), lp.dash);
                    }
                    FigKind::Scatter => {
                        for q in &scr {
                            pc.circle_stroke(*q, 3.5, Stroke::new(lp.width.max(0.8), lp.color));
                        }
                    }
                    FigKind::Bubblechart => {
                        for (q, (_, v)) in scr.iter().zip(pts.iter()) {
                            let t = if bubble_hi > bubble_lo { ((*v - bubble_lo) / (bubble_hi - bubble_lo)) as f32 } else { 0.5 };
                            let radius = 4.0 + 12.0 * t;
                            pc.circle_filled(*q, radius, Color32::from_rgba_unmultiplied(lp.color.r(), lp.color.g(), lp.color.b(), 130));
                            pc.circle_stroke(*q, radius, Stroke::new(0.8_f32, lp.color));
                        }
                    }
                    FigKind::Stairs => {
                        let mut st_pts = vec![];
                        for w in scr.windows(2) {
                            st_pts.push(w[0]);
                            st_pts.push(pos2(w[1].x, w[0].y));
                        }
                        if let Some(l) = scr.last() {
                            st_pts.push(*l);
                        }
                        dashed(&pc, &st_pts, st, lp.dash);
                    }
                    FigKind::Stem => {
                        let base = my(0.0f64.clamp(y0, y1));
                        for q in &scr {
                            pc.line_segment([pos2(q.x, base), *q], st);
                            pc.circle_stroke(*q, 3.0, st);
                        }
                    }
                    _ => dashed(&pc, &scr, st, lp.dash),
                }
                if lp.marker != Marker::None && !matches!(fig.kind, FigKind::Scatter | FigKind::Bubblechart) {
                    for q in &scr {
                        marker(&pc, *q, lp.marker, lp.color, lp.width);
                    }
                }
                if pick == Some(Pick::Line(si)) {
                    for q in scr.iter().step_by((scr.len() / 12).max(1)) {
                        pc.rect_filled(Rect::from_center_size(*q, vec2(5.0, 5.0)), 0.0, Color32::from_rgb(0x00, 0x72, 0xbd));
                    }
                }
                lay.lines.push(scr);
            }
            // ajustes de curva
            let fits = fig.computed_fits();
            for (k, f) in fits.iter().enumerate() {
                let col = ORDER[(k + 2) % ORDER.len()];
                let n = 240;
                let pts: Vec<Pos2> = (0..=n)
                    .map(|i| {
                        let x = x0 + (x1 - x0) * i as f64 / n as f64;
                        pos2(mx(x), my(f.eval(x)))
                    })
                    .filter(|q| q.y.is_finite())
                    .collect();
                pc.add(Shape::line(pts, Stroke::new(0.9_f32, col)));
            }
            if !fig.stat_lines.is_empty() {
                let (_, ys) = fig.xy(fig.fit_series);
                let st = stats(&ys);
                for (k, i) in fig.stat_lines.iter().enumerate() {
                    if *i >= 6 {
                        continue;
                    }
                    let col = ORDER[(k + 3) % ORDER.len()];
                    let yy = my(st[*i]);
                    pc.extend(Shape::dashed_line(&[pos2(axes.left(), yy), pos2(axes.right(), yy)], Stroke::new(1.0_f32, col), 6.0, 3.0));
                    pc.text(pos2(axes.right() - 4.0, yy - 2.0), Align2::RIGHT_BOTTOM, format!("y {}", STAT_NAMES[*i]), tick_font.clone(), col);
                }
            }
            let mut y = axes.top() + 30.0;
            for f in &fits {
                let mut lines = vec![];
                if fig.show_eq {
                    lines.push(format!("{}:  {}", f.kind.label(), f.equation(fig.fit_digits)));
                }
                if fig.show_r2 {
                    lines.push(format!("R² = {}", fmt_g(f.r2, fig.fit_digits)));
                }
                if fig.show_norm {
                    lines.push(format!("Norm of residuals = {}", fmt_g(f.norm_resid, fig.fit_digits)));
                }
                for l in lines {
                    pc.text(pos2(axes.left() + 30.0, y), Align2::LEFT_CENTER, l, tick_font.clone(), ink);
                    y += 18.0;
                }
            }
        }
    }

    // caixa e marcas
    let st = Stroke::new((fig.axes_width * 1.6).max(0.8), ink);
    let tl = (axes.width().max(axes.height()) * 0.01).max(4.0);
    for v in &xt {
        let x = mx(*v);
        if x < axes.left() - 0.5 || x > axes.right() + 0.5 {
            continue;
        }
        p.line_segment([pos2(x, axes.bottom()), pos2(x, axes.bottom() - tl)], st);
        if fig.box_on {
            p.line_segment([pos2(x, axes.top()), pos2(x, axes.top() + tl)], st);
        }
        paint_tick_label(p, pos2(x, axes.bottom() + 4.0), Align2::CENTER_TOP, *v, lx, &tick_font, ink);
    }
    for v in &yt {
        let y = my(*v);
        if y < axes.top() - 0.5 || y > axes.bottom() + 0.5 {
            continue;
        }
        p.line_segment([pos2(axes.left(), y), pos2(axes.left() + tl, y)], st);
        if fig.box_on {
            p.line_segment([pos2(axes.right(), y), pos2(axes.right() - tl, y)], st);
        }
        paint_tick_label(p, pos2(axes.left() - 5.0, y), Align2::RIGHT_CENTER, *v, ly, &tick_font, ink);
    }
    if fig.box_on {
        p.rect_stroke(axes, 0.0, st, StrokeKind::Middle);
    } else {
        p.line_segment([axes.left_bottom(), axes.right_bottom()], st);
        p.line_segment([axes.left_bottom(), axes.left_top()], st);
    }

    if fig.kind == FigKind::Pareto {
        for k in 0..=5 {
            let y = my(y1 * k as f64 / 5.0);
            p.line_segment([pos2(axes.right() - tl, y), pos2(axes.right(), y)], st);
            p.text(pos2(axes.right() + 5.0, y), Align2::LEFT_CENTER, format!("{}%", k * 20), tick_font.clone(), ink);
        }
    }

    // rótulos dos eixos
    let label_font = font(fig, 1.1);
    if !fig.xlabel.is_empty() {
        lay.xlabel = p.text(pos2(axes.center().x, axes.bottom() + 24.0), Align2::CENTER_TOP, &fig.xlabel, label_font.clone(), ink).expand(2.0);
    }
    if !fig.ylabel.is_empty() {
        let yl_x = axes.left() - 48.0;
        let g = p.layout_no_wrap(fig.ylabel.clone(), label_font, ink);
        let size = g.size();
        let pos = pos2(yl_x - size.y / 2.0, axes.center().y + size.x / 2.0);
        p.add(Shape::Text(TextShape::new(pos, g, ink).with_angle(-std::f32::consts::FRAC_PI_2)));
        lay.ylabel = Rect::from_center_size(pos2(yl_x, axes.center().y), vec2(size.y, size.x)).expand(2.0);
    }

    if fig.colorbar {
        paint_colorbar(fig, p, axes, &tick_font, ink);
    }
    if fig.legend {
        lay.legend = Some(paint_legend(fig, p, axes, &tick_font, ink));
    }
    if pick == Some(Pick::Axes) {
        for q in [axes.left_top(), axes.center_top(), axes.right_top(), axes.left_center(), axes.right_center(), axes.left_bottom(), axes.center_bottom(), axes.right_bottom()] {
            let r = Rect::from_center_size(q, vec2(7.0, 7.0));
            p.rect_filled(r, 0.0, Color32::WHITE);
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0x5f, 0xb8)), StrokeKind::Inside);
        }
    }
    if pick == Some(Pick::Title) {
        p.rect_stroke(lay.title, 0.0, Stroke::new(1.0_f32, Color32::from_rgb(0x00, 0x72, 0xbd)), StrokeKind::Outside);
    }
    lay
}

fn paint_tick_label(p: &Painter, at: Pos2, align: Align2, v: f64, log: bool, f: &FontId, c: Color32) {
    if log {
        let k = v.log10().round() as i32;
        let base = p.layout_no_wrap("10".into(), f.clone(), c);
        let sup = p.layout_no_wrap(k.to_string(), FontId::new(f.size * 0.72, f.family.clone()), c);
        let w = base.size().x + sup.size().x;
        let r = align.anchor_size(at + vec2(0.0, 3.0), vec2(w, base.size().y));
        let bw = base.size().x;
        p.galley(r.min, base, c);
        p.galley(pos2(r.min.x + bw, r.min.y - 5.0), sup, c);
    } else {
        p.text(at, align, tick_label(v), f.clone(), c);
    }
}

fn paint_legend(fig: &Fig, p: &Painter, axes: Rect, f: &FontId, ink: Color32) -> Rect {
    let mut entries: Vec<(String, Color32, Dash)> = vec![];
    match fig.kind {
        FigKind::Pie => {
            let n = fig.data.values().len();
            for i in 0..n.min(12) {
                entries.push((format!("{}", i + 1), fig.colormap.at(i as f64 / (n.max(2) - 1) as f64), Dash::Solid));
            }
        }
        _ => {
            for (i, l) in fig.lines.iter().enumerate().take(fig.data.series().len()) {
                entries.push((format!("data{}", i + 1), l.color, l.dash));
            }
            if fig.kind.xy() {
                for (k, fk) in fig.fits.iter().enumerate() {
                    entries.push((fk.legend(), ORDER[(k + 2) % ORDER.len()], Dash::Solid));
                }
            }
        }
    }
    let tw = entries.iter().map(|(t, ..)| p.layout_no_wrap(t.clone(), f.clone(), ink).size().x).fold(0.0, f32::max);
    let row = f.size + 3.0;
    let size = vec2(tw + 52.0, entries.len() as f32 * row + 6.0);
    let r = Rect::from_min_size(pos2(axes.right() - size.x - 8.0, axes.top() + 8.0), size);
    p.rect_filled(r, 0.0, fig.axes_fill());
    p.rect_stroke(r, 0.0, Stroke::new(0.8_f32, ink), StrokeKind::Inside);
    for (i, (t, c, d)) in entries.iter().enumerate() {
        let y = r.top() + 3.0 + row * (i as f32 + 0.5);
        if fig.kind.is_pie() {
            p.rect_filled(Rect::from_center_size(pos2(r.left() + 18.0, y), vec2(14.0, 9.0)), 0.0, *c);
        } else {
            dashed(p, &[pos2(r.left() + 6.0, y), pos2(r.left() + 36.0, y)], Stroke::new(1.0_f32, *c), *d);
        }
        p.text(pos2(r.right() - 6.0, y), Align2::RIGHT_CENTER, t, f.clone(), ink);
    }
    r
}

pub(super) fn grid_range(fig: &Fig) -> (f64, f64) {
    let v = fig.data.values();
    let (lo, hi) = v.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(*x), b.max(*x)));
    if lo.is_finite() { (lo, if hi > lo { hi } else { lo + 1.0 }) } else { (0.0, 1.0) }
}

fn paint_colorbar(fig: &Fig, p: &Painter, axes: Rect, f: &FontId, ink: Color32) {
    let bar = Rect::from_min_max(pos2(axes.right() + 14.0, axes.top()), pos2(axes.right() + 28.0, axes.bottom()));
    let n = 64;
    for i in 0..n {
        let t0 = i as f32 / n as f32;
        let r = Rect::from_min_max(pos2(bar.left(), bar.bottom() - bar.height() * (t0 + 1.0 / n as f32)), pos2(bar.right(), bar.bottom() - bar.height() * t0 + 0.5));
        p.rect_filled(r, 0.0, fig.colormap.at(t0 as f64));
    }
    p.rect_stroke(bar, 0.0, Stroke::new(0.8_f32, ink), StrokeKind::Middle);
    let (lo, hi) = if fig.kind.uses_grid() { grid_range(fig) } else { (0.0, 1.0) };
    for v in tick_values(lo, hi, false) {
        let y = bar.bottom() - bar.height() * ((v - lo) / (hi - lo)) as f32;
        p.line_segment([pos2(bar.right() - 3.0, y), pos2(bar.right(), y)], Stroke::new(0.8_f32, ink));
        p.text(pos2(bar.right() + 4.0, y), Align2::LEFT_CENTER, tick_label(v), f.clone(), ink);
    }
}

fn paint_grid_kind(fig: &Fig, p: &Painter, mx: &dyn Fn(f64) -> f32, my: &dyn Fn(f64) -> f32) {
    let (lo, hi) = grid_range(fig);
    let (nr, nc) = (fig.data.nrows(), fig.data.ncols());
    let t = |v: f64| (v - lo) / (hi - lo);
    let cell = |r: usize, c: usize| Rect::from_two_pos(pos2(mx(c as f64 + 0.5), my(r as f64 + 0.5)), pos2(mx(c as f64 + 1.5), my(r as f64 + 1.5)));
    match fig.kind {
        FigKind::Image | FigKind::Imagesc | FigKind::Pcolor => {
            for r in 0..nr {
                for c in 0..nc {
                    let rect = cell(r, c);
                    match fig.data.at(r, c) {
                        Some(v) => p.rect_filled(rect, 0.0, fig.colormap.at(t(v))),
                        None => p.rect_filled(rect, 0.0, Color32::from_gray(230)),
                    };
                    if fig.kind == FigKind::Pcolor {
                        p.rect_stroke(rect, 0.0, Stroke::new(0.4_f32, Color32::from_gray(120)), StrokeKind::Inside);
                    }
                }
            }
            return;
        }
        FigKind::Spy => {
            let col = fig.lines.first().map(|l| l.color).unwrap_or(ORDER[0]);
            for r in 0..nr {
                for c in 0..nc {
                    if fig.data.at(r, c).is_some_and(|v| v != 0.0) {
                        p.circle_filled(pos2(mx(c as f64 + 1.0), my(r as f64 + 1.0)), 2.6, col);
                    }
                }
            }
            return;
        }
        FigKind::Contourf => {
            // faixas de cor (10 níveis): cada quadrado de 4 vértices é subdividido e interpolado, para as bordas não ficarem serrilhadas
            const SUB: usize = 5;
            for r in 0..nr.saturating_sub(1) {
                for c in 0..nc.saturating_sub(1) {
                    let (Some(a), Some(b), Some(d), Some(e)) = (fig.data.at(r, c), fig.data.at(r, c + 1), fig.data.at(r + 1, c), fig.data.at(r + 1, c + 1)) else { continue };
                    for j in 0..SUB {
                        for i in 0..SUB {
                            let (u, v) = ((i as f64 + 0.5) / SUB as f64, (j as f64 + 0.5) / SUB as f64);
                            let val = a * (1.0 - u) * (1.0 - v) + b * u * (1.0 - v) + d * (1.0 - u) * v + e * u * v;
                            let band = (t(val) * 10.0).floor().clamp(0.0, 9.0);
                            let (x0, y0) = (c as f64 + 1.0 + i as f64 / SUB as f64, r as f64 + 1.0 + j as f64 / SUB as f64);
                            let rect = Rect::from_two_pos(pos2(mx(x0), my(y0)), pos2(mx(x0 + 1.0 / SUB as f64), my(y0 + 1.0 / SUB as f64)));
                            p.rect_filled(rect.expand(0.4), 0.0, fig.colormap.at((band + 0.5) / 10.0));
                        }
                    }
                }
            }
            return;
        }
        _ => {}
    }
    if fig.kind == FigKind::Heatmap {
        let roomy = (mx(2.0) - mx(1.0)).abs() > 34.0 && (my(1.0) - my(2.0)).abs() > 16.0;
        for r in 0..nr {
            for c in 0..nc {
                let rect = Rect::from_two_pos(pos2(mx(c as f64 + 0.5), my(r as f64 + 0.5)), pos2(mx(c as f64 + 1.5), my(r as f64 + 1.5)));
                match fig.data.at(r, c) {
                    Some(v) => {
                        let col = fig.colormap.at(t(v));
                        p.rect_filled(rect, 0.0, col);
                        if roomy {
                            let light = (col.r() as u32 + col.g() as u32 + col.b() as u32) > 380;
                            p.text(rect.center(), Align2::CENTER_CENTER, fmt_g(v, 4), FontId::proportional(11.0), if light { Color32::BLACK } else { Color32::WHITE });
                        }
                    }
                    None => {
                        p.rect_filled(rect, 0.0, Color32::from_gray(230));
                    }
                }
            }
        }
        return;
    }
    // contour: linhas de nível por "marching squares", 9 níveis entre o mínimo e o máximo
    for k in 1..10 {
        let lv = lo + (hi - lo) * k as f64 / 10.0;
        let st = Stroke::new(1.2_f32, fig.colormap.at(t(lv)));
        for r in 0..nr.saturating_sub(1) {
            for c in 0..nc.saturating_sub(1) {
                let (Some(a), Some(b), Some(cc), Some(d)) = (fig.data.at(r, c), fig.data.at(r, c + 1), fig.data.at(r + 1, c + 1), fig.data.at(r + 1, c)) else { continue };
                let corners = [(c as f64 + 1.0, r as f64 + 1.0, a), (c as f64 + 2.0, r as f64 + 1.0, b), (c as f64 + 2.0, r as f64 + 2.0, cc), (c as f64 + 1.0, r as f64 + 2.0, d)];
                let mut cross = vec![];
                for k in 0..4 {
                    let (xa, ya, va) = corners[k];
                    let (xb, yb, vb) = corners[(k + 1) % 4];
                    if (va - lv) * (vb - lv) < 0.0 {
                        let f = (lv - va) / (vb - va);
                        cross.push(pos2(mx(xa + (xb - xa) * f), my(ya + (yb - ya) * f)));
                    }
                }
                if cross.len() >= 2 {
                    p.line_segment([cross[0], cross[1]], st);
                }
                if cross.len() == 4 {
                    p.line_segment([cross[2], cross[3]], st);
                }
            }
        }
    }
}

/// barh, bar/barh empilhados e pareto.
fn paint_bars(fig: &Fig, pc: &Painter, mx: &dyn Fn(f64) -> f32, my: &dyn Fn(f64) -> f32, ink: Color32, lay: &mut FigLayout) {
    let series = fig.data.series();
    let ns = series.len().max(1);
    let horizontal = matches!(fig.kind, FigKind::Barh | FigKind::BarhStacked);
    let color = |si: usize| fig.lines[si.min(fig.lines.len() - 1)].color;
    // `cat` é a posição da barra (1, 2, 3…), `half` a meia-largura em unidades da categoria, `a..b` o intervalo do valor
    let rect = |cat: f64, half: f64, a: f64, b: f64| {
        if horizontal {
            Rect::from_two_pos(pos2(mx(a), my(cat - half)), pos2(mx(b), my(cat + half)))
        } else {
            Rect::from_two_pos(pos2(mx(cat - half), my(a)), pos2(mx(cat + half), my(b)))
        }
    };
    let tip = |r: Rect| if horizontal { r.right_center() } else { r.center_top() };
    let draw = |r: Rect, col: Color32| {
        pc.rect_filled(r, 0.0, col);
        pc.rect_stroke(r, 0.0, Stroke::new(0.5_f32, ink), StrokeKind::Middle);
    };
    match fig.kind {
        FigKind::Barh => {
            let bw = 0.8 / ns as f64;
            for (si, s) in series.iter().enumerate() {
                let mut pts = vec![];
                for (i, v) in s.iter().enumerate() {
                    if let Some(v) = v {
                        let r = rect(i as f64 + 1.0 - 0.4 + bw * (si as f64 + 0.5), bw / 2.0, 0.0, *v);
                        draw(r, color(si));
                        pts.push(tip(r));
                    }
                }
                lay.lines.push(pts);
            }
        }
        FigKind::BarStacked | FigKind::BarhStacked => {
            let n = series.iter().map(Vec::len).max().unwrap_or(0);
            let mut tops: Vec<Vec<Pos2>> = vec![vec![]; ns];
            for i in 0..n {
                let (mut pos, mut neg) = (0.0f64, 0.0f64);
                for (si, s) in series.iter().enumerate() {
                    if let Some(Some(v)) = s.get(i) {
                        let (a, b) = if *v < 0.0 { (neg, neg + v) } else { (pos, pos + v) };
                        if *v < 0.0 { neg += v } else { pos += v }
                        let r = rect(i as f64 + 1.0, 0.4, a, b);
                        draw(r, color(si));
                        tops[si].push(tip(r));
                    }
                }
            }
            lay.lines.extend(tops);
        }
        _ => {
            // pareto: barras em ordem decrescente e a soma acumulada (100 % = topo do eixo) com o eixo da direita em %
            let mut vals: Vec<f64> = fig.data.values().into_iter().map(f64::abs).collect();
            vals.sort_by(|a, b| b.total_cmp(a));
            let mut pts = vec![];
            for (i, v) in vals.iter().enumerate() {
                let r = rect(i as f64 + 1.0, 0.4, 0.0, *v);
                draw(r, color(0));
                pts.push(tip(r));
            }
            let total: f64 = vals.iter().sum();
            let ([_, _, _, ytop], _, _) = fig.limits();
            let mut acc = 0.0;
            let line: Vec<Pos2> = vals
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    acc += v;
                    pos2(mx(i as f64 + 1.0), my(if total > 0.0 { ytop * acc / total } else { 0.0 }))
                })
                .collect();
            let orange = ORDER[1 % ORDER.len()];
            pc.add(Shape::line(line.clone(), Stroke::new(1.4_f32, orange)));
            for q in line {
                pc.circle_filled(q, 2.8, orange);
            }
            lay.lines.push(pts);
        }
    }
}

/// polarplot, polarscatter e polarhistogram: eixos polares (0° à direita, sentido anti-horário).
/// As séries usam θ = linspace(0, 2π, n); no histograma os valores são ângulos em radianos.
fn paint_polar(fig: &Fig, p: &Painter, axes: Rect) {
    use std::f32::consts::TAU;
    let c = axes.center();
    let radius = axes.width().min(axes.height()) * 0.40;
    let ink = fig.ink();
    let grid = if fig.dark { Color32::from_gray(90) } else { Color32::from_gray(200) };
    let bins = 20usize;
    let series = fig.data.series();
    let mut counts = vec![0.0f64; bins];
    let top = if fig.kind == FigKind::Polarhistogram {
        for v in fig.data.values() {
            let a = v.rem_euclid(std::f64::consts::TAU);
            counts[((a / std::f64::consts::TAU * bins as f64) as usize).min(bins - 1)] += 1.0;
        }
        nice_ticks(0.0, counts.iter().copied().fold(1.0, f64::max)).1
    } else {
        let m = fig.data.values().iter().fold(0.0f64, |a, v| a.max(v.abs()));
        nice_ticks(0.0, if m > 0.0 { m } else { 1.0 }).1
    };
    let to = |theta: f32, value: f64| c + vec2(theta.cos(), -theta.sin()) * (radius * (value / top) as f32);
    p.circle_filled(c, radius, fig.axes_fill());
    for k in 1..=4 {
        p.circle_stroke(c, radius * k as f32 / 4.0, Stroke::new(0.8_f32, grid));
        p.text(to(TAU * 0.125, top * k as f64 / 4.0) + vec2(2.0, -2.0), Align2::LEFT_BOTTOM, tick_label(top * k as f64 / 4.0), font(fig, 0.9), ink);
    }
    for k in 0..12 {
        let theta = TAU * k as f32 / 12.0;
        p.line_segment([c, to(theta, top)], Stroke::new(0.8_f32, grid));
        p.text(to(theta, top * 1.12), Align2::CENTER_CENTER, format!("{}°", k * 30), font(fig, 1.0), ink);
    }
    p.circle_stroke(c, radius, Stroke::new(1.0_f32, ink));
    if fig.kind == FigKind::Polarhistogram {
        let lp = &fig.lines[0];
        let fill = Color32::from_rgba_unmultiplied(lp.color.r(), lp.color.g(), lp.color.b(), 150);
        for (k, n) in counts.iter().enumerate() {
            if *n <= 0.0 {
                continue;
            }
            let (a0, a1) = (TAU * k as f32 / bins as f32, TAU * (k + 1) as f32 / bins as f32);
            let mut pts = vec![c];
            for s in 0..=8 {
                pts.push(to(a0 + (a1 - a0) * s as f32 / 8.0, *n));
            }
            for j in 1..pts.len() - 1 {
                p.add(Shape::convex_polygon(vec![c, pts[j], pts[j + 1]], fill, Stroke::NONE));
            }
            p.add(Shape::closed_line(pts, Stroke::new(0.8_f32, lp.color)));
        }
        return;
    }
    for (si, s) in series.iter().enumerate() {
        let lp = &fig.lines[si.min(fig.lines.len() - 1)];
        let n = s.len();
        let pts: Vec<Pos2> = s
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.map(|v| to(if n > 1 { TAU * i as f32 / (n - 1) as f32 } else { 0.0 }, v.max(0.0))))
            .collect();
        if fig.kind == FigKind::Polarscatter {
            for q in pts {
                p.circle_filled(q, 3.2, lp.color);
            }
        } else {
            p.add(Shape::line(pts, Stroke::new(lp.width.max(0.5) * 1.33, lp.color)));
        }
    }
}

fn paint_pie(fig: &Fig, p: &Painter, axes: Rect, lay: &mut FigLayout) {
    let vals: Vec<f64> = fig.data.values().into_iter().map(f64::abs).collect();
    let total: f64 = vals.iter().sum();
    if total <= 0.0 {
        return;
    }
    let c = axes.center();
    let r = axes.width().min(axes.height()) * 0.42;
    let ink = fig.ink();
    let n = vals.len();
    let mut a0 = -std::f32::consts::FRAC_PI_2;
    for (i, v) in vals.iter().enumerate() {
        let frac = (*v / total) as f32;
        let a1 = a0 + frac * std::f32::consts::TAU;
        let col = fig.colormap.at(i as f64 / (n.max(2) - 1) as f64);
        let steps = ((frac * 90.0).ceil() as usize).max(1);
        let mut pts = vec![c];
        for k in 0..=steps {
            let a = a0 + (a1 - a0) * k as f32 / steps as f32;
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
        for k in 1..pts.len() - 1 {
            p.add(Shape::convex_polygon(vec![c, pts[k], pts[k + 1]], col, Stroke::NONE));
        }
        p.add(Shape::closed_line(pts, Stroke::new(0.8_f32, ink)));
        let am = (a0 + a1) / 2.0;
        if frac >= 0.01 {
            p.text(c + vec2(am.cos(), am.sin()) * (r + 16.0), Align2::CENTER_CENTER, format!("{}%", (frac * 100.0).round()), font(fig, 1.0), ink);
        }
        a0 = a1;
    }
    if fig.kind == FigKind::Donut {
        p.circle_filled(c, r * 0.5, fig.bg());
        p.circle_stroke(c, r * 0.5, Stroke::new(0.8_f32, ink));
    }
    if fig.legend {
        lay.legend = Some(paint_legend(fig, p, axes, &font(fig, 1.0), ink));
    }
}
