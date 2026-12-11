// SPDX-License-Identifier: AGPL-3.0-or-later

use super::axes::Axis;
use super::model::{Fig, FigData, FigKind};
use super::paint::{font, grid_range, paint_tick_label};
use egui::{pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Shape, Stroke};

// ───────────────────────────── dimensões do desenho ─────────────────────────────
// Medidas da cena 3D desenhada (e não do chrome): o tema não tem token para elas.

/// Traço de 0,6 px das marcas dos eixos e da caixa da cena.
const HAIRLINE: f32 = 0.6;
/// Traço de 1 px das hastes do stem3.
const STEM_STROKE: f32 = 1.0;
/// Traço de 1,2 px dos anéis dos marcadores do stem3.
const MARKER_STROKE: f32 = 1.2;
/// Traço de 0,4 px das arestas das faces das barras e das fitas.
const CELL_EDGE_STROKE: f32 = 0.4;
/// Traço de 1,3 px das linhas de nível e das curvas do waterfall.
const LEVEL_STROKE: f32 = 1.3;
/// Traço de 1,1 px das linhas de nível desenhadas no piso (surfc).
const FLOOR_LEVEL_STROKE: f32 = 1.1;
/// Traço de 0,9 px das arestas do arame do mesh.
const WIRE_STROKE: f32 = 0.9;
/// Deslocamento do rótulo das marcas do eixo X.
const TICK_OFFSET_X: egui::Vec2 = vec2(4.0, 4.0);
/// Deslocamento do rótulo das marcas do eixo Y.
const TICK_OFFSET_Y: egui::Vec2 = vec2(-4.0, 4.0);
/// Deslocamento do rótulo das marcas do eixo Z.
const TICK_OFFSET_Z: egui::Vec2 = vec2(-4.0, 0.0);

/// Cena 3D compartilhada: projeção ortográfica (azimute/elevação da figura) do cubo [-1,1]² × [-0.7,0.7].
struct Scene3d {
    az: f64,
    el: f64,
    scale: f32,
    center: Pos2,
    clip: [bool; 3],
}

impl Scene3d {
    fn new(fig: &Fig, axes: Rect) -> Self {
        Scene3d { az: (fig.az as f64).to_radians(), el: (fig.el as f64).to_radians(), scale: axes.width().min(axes.height()) * 0.36, center: axes.center(),
            clip: [&fig.inspector.x_axis, &fig.inspector.y_axis, &fig.inspector.z_axis]
                .map(|props| props.limits.is_some()),
        }
    }

    /// (x e y na tela, proximidade): maior = mais perto de quem olha; desenhe em ordem crescente.
    fn proj(&self, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
        let (sa, ca) = (self.az.sin(), self.az.cos());
        let (se, ce) = (self.el.sin(), self.el.cos());
        let d = -sa * x + ca * y;
        (ca * x + sa * y, -se * d + ce * z, ce * d + se * z)
    }

    fn pt(&self, x: f64, y: f64, z: f64) -> Pos2 {
        let q = self.proj(x, y, z);
        pos2(self.center.x + q.0 as f32 * self.scale, self.center.y - q.1 as f32 * self.scale)
    }

    fn project(&self, point: [f64; 3]) -> Pos2 {
        self.pt(point[0], point[1], point[2])
    }

    fn contains(&self, point: [f64; 3]) -> bool {
        let spans = [1.0, 1.0, 0.7];
        (0..3).all(|i| !self.clip[i] || point[i].abs() <= spans[i] + 1e-9)
    }

    fn clip_points(&self, mut points: Vec<[f64; 3]>, closed: bool) -> Vec<[f64; 3]> {
        for (i, span) in [1.0, 1.0, 0.7].into_iter().enumerate() {
            if !self.clip[i] { continue; }
            for edge in [-span, span] {
                let inside = |q: [f64; 3]| (q[i] - edge) * edge <= 1e-9;
                let mut clipped = Vec::new();
                let Some(&last) = points.last() else { return points };
                let mut prev = if closed { last } else { points[0] };
                if !closed && inside(prev) {
                    clipped.push(prev);
                }
                for &next in points.iter().skip(usize::from(!closed)) {
                    if inside(prev) != inside(next) {
                        let t = (edge - prev[i]) / (next[i] - prev[i]);
                        clipped.push(std::array::from_fn(|j| prev[j] + t * (next[j] - prev[j])));
                    }
                    if inside(next) { clipped.push(next); }
                    prev = next;
                }
                points = clipped;
            }
        }
        points
    }

    fn segment(&self, p: &Painter, a: [f64; 3], b: [f64; 3], stroke: Stroke) {
        if !self.clip.into_iter().any(|clip| clip) {
            p.line_segment([self.project(a), self.project(b)], stroke);
        } else if let [a, b] = self.clip_points(vec![a, b], false).as_slice() {
            p.line_segment([self.project(*a), self.project(*b)], stroke);
        }
    }

    fn path(&self, p: &Painter, points: impl IntoIterator<Item = [f64; 3]>, stroke: Stroke) {
        if self.clip.into_iter().any(|clip| clip) {
            let mut points = points.into_iter();
            if let Some(mut prev) = points.next() {
                for next in points {
                    self.segment(p, prev, next, stroke);
                    prev = next;
                }
            }
        } else {
            let line: Vec<_> = points.into_iter().map(|pt| self.project(pt)).collect();
            if line.len() > 1 { p.add(Shape::line(line, stroke)); }
        }
    }

    fn ticks(&self, fig: &Fig, p: &Painter, axes: [Axis; 3]) {
        let props = [&fig.inspector.x_axis, &fig.inspector.y_axis, &fig.inspector.z_axis];
        let ink = fig.ink();
        let font = font(fig, 0.9);
        for (i, (axis, props)) in axes.into_iter().zip(props).enumerate() {
            // A cena original não desenhava marcas 3D nos eixos lineares automáticos.
            if !axis.log && props.ticks.is_none() { continue; }
            for v in axis.ticks(props.ticks.as_deref(), || axis.auto_ticks()) {
                let t = axis.fraction(v);
                let q = match i {
                    0 => self.pt(t * 2.0 - 1.0, -1.0, -0.7),
                    1 => self.pt(-1.0, t * 2.0 - 1.0, -0.7),
                    _ => self.pt(-1.0, -1.0, t * 1.4 - 0.7),
                };
                let (delta, align) = if i == 2 { (TICK_OFFSET_Z, Align2::RIGHT_CENTER) }
                    else if i == 1 { (TICK_OFFSET_Y, Align2::RIGHT_TOP) }
                    else { (TICK_OFFSET_X, Align2::LEFT_TOP) };
                p.line_segment([q, q + delta], Stroke::new(HAIRLINE, ink));
                paint_tick_label(p, q + delta, align, v, axis.log, &font, ink);
            }
        }
    }

    fn depth(&self, x: f64, y: f64, z: f64) -> f64 {
        self.proj(x, y, z).2
    }
}

/// Segmentos da linha de nível `lv` (marching squares) em coordenadas de grade: (coluna, linha) fracionárias.
fn contour_segments(data: &FigData, lv: f64) -> Vec<([f64; 2], [f64; 2])> {
    let (nr, nc) = (data.nrows(), data.ncols());
    let mut out = vec![];
    for r in 0..nr.saturating_sub(1) {
        for c in 0..nc.saturating_sub(1) {
            let (Some(a), Some(b), Some(cc), Some(d)) = (data.at(r, c), data.at(r, c + 1), data.at(r + 1, c + 1), data.at(r + 1, c)) else { continue };
            let corners = [(c as f64, r as f64, a), (c as f64 + 1.0, r as f64, b), (c as f64 + 1.0, r as f64 + 1.0, cc), (c as f64, r as f64 + 1.0, d)];
            let mut cross = vec![];
            for k in 0..4 {
                let (xa, ya, va) = corners[k];
                let (xb, yb, vb) = corners[(k + 1) % 4];
                if (va - lv) * (vb - lv) < 0.0 {
                    let f = (lv - va) / (vb - va);
                    cross.push([xa + (xb - xa) * f, ya + (yb - ya) * f]);
                }
            }
            if cross.len() >= 2 {
                out.push((cross[0], cross[1]));
            }
            if cross.len() == 4 {
                out.push((cross[2], cross[3]));
            }
        }
    }
    out
}

fn shade(c: Color32, f: f32) -> Color32 {
    Color32::from_rgb((c.r() as f32 * f) as u8, (c.g() as f32 * f) as u8, (c.b() as f32 * f) as u8)
}

fn padded(lo: f64, hi: f64) -> (f64, f64) {
    if hi > lo { (lo, hi) } else { (lo - 0.5, lo + 0.5) }
}

/// surf, mesh, surfc, contour3, bar3, waterfall, ribbon (matriz) e plot3, scatter3, stem3 (n × 3).
pub(super) fn paint_3d(fig: &Fig, p: &Painter, axes: Rect) {
    let sc = Scene3d::new(fig, axes);
    let gray = Stroke::new(HAIRLINE, Color32::from_gray(150));
    let floor: Vec<Pos2> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(x, y)| sc.pt(*x, *y, -0.7)).collect();
    p.add(Shape::closed_line(floor, gray));
    p.line_segment([sc.pt(-1.0, -1.0, -0.7), sc.pt(-1.0, -1.0, 0.7)], gray);
    if fig.kind.is_xyz() {
        paint_xyz(fig, p, &sc);
    } else {
        paint_grid3d(fig, p, &sc);
    }
}

fn paint_xyz(fig: &Fig, p: &Painter, sc: &Scene3d) {
    let (nr, nc) = (fig.data.nrows(), fig.data.ncols());
    if nr < 2 || nc < 3 {
        return;
    }
    let rows: Vec<Option<[f64; 3]>> = (0..nr).map(|r| {
        Some([fig.data.at(r, 0)?, fig.data.at(r, 1)?, fig.data.at(r, 2)?])
    }).collect();
    let axis = |k, props| {
        let values = || rows.iter().flatten().map(move |r| r[k]);
        let (lo, hi) = values().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let (lo, hi) = if lo.is_finite() { padded(lo, hi) } else { (0.0, 1.0) };
        Axis::new(props, false, [lo, hi], None, values())
    };
    let x = axis(0, &fig.inspector.x_axis);
    let y = axis(1, &fig.inspector.y_axis);
    let z = axis(2, &fig.inspector.z_axis);
    let pts: Vec<Option<[f64; 3]>> = rows.iter().map(|r| {
        let [a, b, c] = (*r)?;
        let t = [x.fraction(a), y.fraction(b), z.fraction(c)];
        t.iter().all(|v| v.is_finite()).then(|| [t[0] * 2.0 - 1.0, t[1] * 2.0 - 1.0, t[2] * 1.4 - 0.7])
    }).collect();
    let lp = &fig.lines[0];
    match fig.kind {
        FigKind::Plot3 => {
            for run in pts.split(Option::is_none) {
                sc.path(p, run.iter().flatten().copied(), Stroke::new(lp.width.max(0.5) * 1.33, lp.color));
            }
        }
        _ => {
            let mut order: Vec<&[f64; 3]> = pts.iter().flatten().collect();
            order.sort_by(|a, b| sc.depth(a[0], a[1], a[2]).total_cmp(&sc.depth(b[0], b[1], b[2])));
            for q in order {
                let top = sc.project(*q);
                if fig.kind == FigKind::Stem3 {
                    sc.segment(p, [q[0], q[1], -0.7], *q, Stroke::new(STEM_STROKE, lp.color));
                    if sc.contains(*q) { p.circle_stroke(top, 3.0, Stroke::new(MARKER_STROKE, lp.color)); }
                } else if sc.contains(*q) {
                    p.circle_filled(top, 3.4, lp.color);
                }
            }
        }
    }
    sc.ticks(fig, p, [x, y, z]);
}

fn paint_grid3d(fig: &Fig, p: &Painter, sc: &Scene3d) {
    let (nr, nc) = (fig.data.nrows(), fig.data.ncols());
    if nr < 2 || nc < 2 {
        return;
    }
    let (lo, hi) = grid_range(fig);
    let t = |v: f64| (v - lo) / (hi - lo);
    let x = Axis::new(&fig.inspector.x_axis, false, [1.0, nc as f64], None, [1.0, nc as f64]);
    let y = Axis::new(&fig.inspector.y_axis, false, [1.0, nr as f64], None, [1.0, nr as f64]);
    let bar = fig.kind == FigKind::Bar3;
    let z_auto = if bar { [lo.min(0.0), hi.max(0.0)] } else { [lo, hi] };
    let z = Axis::new(&fig.inspector.z_axis, false, z_auto, None, fig.data.values());
    let nz = |v: f64| z.fraction(v) * 1.4 - 0.7;
    let nx = |u: f64| x.fraction(u + 1.0) * 2.0 - 1.0;
    let ny = |v: f64| y.fraction(v + 1.0) * 2.0 - 1.0;
    let at = |r: usize, c: usize| fig.data.at(r, c).filter(|v| z.accepts(*v));
    let edge = Stroke::new(CELL_EDGE_STROKE, Color32::from_rgba_unmultiplied(0, 0, 0, 160));
    let poly = |points: [[f64; 3]; 4], col: Color32, stroke: Stroke| {
        let points = sc.clip_points(points.to_vec(), true);
        if points.len() < 3 { return; }
        let q: Vec<_> = points.into_iter().map(|point| sc.project(point)).collect();
        let mut mesh = egui::Mesh::default();
        for v in &q {
            mesh.colored_vertex(*v, col);
        }
        for i in 1..q.len() - 1 {
            mesh.add_triangle(0, i as u32, i as u32 + 1);
        }
        p.add(Shape::mesh(mesh));
        for k in 0..q.len() {
            p.line_segment([q[k], q[(k + 1) % q.len()]], stroke);
        }
    };
    match fig.kind {
        FigKind::Contour3 => {
            for k in 1..10 {
                let lv = lo + (hi - lo) * k as f64 / 10.0;
                if !z.accepts(lv) { continue; }
                let st = Stroke::new(LEVEL_STROKE, fig.colormap.at(t(lv)));
                for (a, b) in contour_segments(&fig.data, lv) {
                    sc.segment(p, [nx(a[0]), ny(a[1]), nz(lv)], [nx(b[0]), ny(b[1]), nz(lv)], st);
                }
            }
        }
        FigKind::Bar3 => {
            let zero = if z.log { 0.0f64.clamp(z.limits[0], z.limits[1]) } else { 0.0 };
            let mut faces: Vec<(f64, [[f64; 3]; 4], Color32)> = vec![];
            for r in 0..nr {
                for c in 0..nc {
                    let Some(v) = at(r, c) else { continue };
                    let (cx, cy) = (nx(c as f64), ny(r as f64));
                    let (hx, hy) = ((nx(c as f64 + 0.35) - cx), (ny(r as f64 + 0.35) - cy));
                    let (z0, z1) = (nz(zero), nz(v));
                    let col = fig.colormap.at(t(v));
                    let corner = |dx: f64, dy: f64, z: f64| [cx + dx * hx, cy + dy * hy, z];
                    let quads = [
                        ([(-1.0, -1.0, z1), (1.0, -1.0, z1), (1.0, 1.0, z1), (-1.0, 1.0, z1)], 1.0),
                        ([(-1.0, -1.0, z0), (1.0, -1.0, z0), (1.0, -1.0, z1), (-1.0, -1.0, z1)], 0.8),
                        ([(1.0, -1.0, z0), (1.0, 1.0, z0), (1.0, 1.0, z1), (1.0, -1.0, z1)], 0.65),
                        ([(1.0, 1.0, z0), (-1.0, 1.0, z0), (-1.0, 1.0, z1), (1.0, 1.0, z1)], 0.8),
                        ([(-1.0, 1.0, z0), (-1.0, -1.0, z0), (-1.0, -1.0, z1), (-1.0, 1.0, z1)], 0.65),
                    ];
                    for (corners, f) in quads {
                        let depth = corners.iter().map(|(dx, dy, z)| sc.depth(cx + dx * hx, cy + dy * hy, *z)).sum::<f64>() / 4.0;
                        faces.push((depth, corners.map(|(dx, dy, z)| corner(dx, dy, z)), shade(col, f)));
                    }
                }
            }
            faces.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, q, col) in faces {
                poly(q, col, edge);
            }
        }
        FigKind::Waterfall => {
            // cada linha da matriz é uma curva; as de trás são tapadas pela área abaixo das da frente
            let mut order: Vec<usize> = (0..nr).collect();
            order.sort_by(|a, b| sc.depth(0.0, ny(*a as f64), 0.0).total_cmp(&sc.depth(0.0, ny(*b as f64), 0.0)));
            for r in order {
                let mut sum = 0.0;
                let mut n = 0.0;
                for c in 0..nc - 1 {
                    let (Some(a), Some(b)) = (at(r, c), at(r, c + 1)) else { continue };
                    let (xa, xb, y) = (nx(c as f64), nx(c as f64 + 1.0), ny(r as f64));
                    let q = [[xa, y, nz(a)], [xb, y, nz(b)], [xb, y, -0.7], [xa, y, -0.7]];
                    poly(q, fig.axes_fill(), Stroke::NONE);
                    sum += a + b;
                    n += 2.0;
                }
                let col = fig.colormap.at(t(if n > 0.0 { sum / n } else { lo }));
                let points: Vec<_> = (0..nc).map(|c| at(r, c).map(|v| [nx(c as f64), ny(r as f64), nz(v)])).collect();
                for run in points.split(Option::is_none).filter(|run| run.len() > 1) {
                    sc.path(p, run.iter().flatten().copied(), Stroke::new(LEVEL_STROKE, col));
                }
            }
        }
        FigKind::Ribbon => {
            // cada coluna é uma fita de largura fixa que acompanha os valores ao longo das linhas
            let mut quads = vec![];
            for c in 0..nc {
                for r in 0..nr - 1 {
                    let (Some(a), Some(b)) = (at(r, c), at(r + 1, c)) else { continue };
                    let (x, y0, y1) = (nx(c as f64), ny(r as f64), ny(r as f64 + 1.0));
                    let half = nx(c as f64 + 0.32) - x;
                    let q = [[x - half, y0, nz(a)], [x + half, y0, nz(a)], [x + half, y1, nz(b)], [x - half, y1, nz(b)]];
                    quads.push((sc.depth(x, (y0 + y1) / 2.0, (nz(a) + nz(b)) / 2.0), q, fig.colormap.at(c as f64 / (nc - 1) as f64)));
                }
            }
            quads.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, q, col) in quads {
                poly(q, col, edge);
            }
        }
        _ => {
            // surf, mesh e surfc
            if fig.kind == FigKind::Surfc {
                for k in 1..10 {
                    let lv = lo + (hi - lo) * k as f64 / 10.0;
                    let st = Stroke::new(FLOOR_LEVEL_STROKE, fig.colormap.at(t(lv)));
                    for (a, b) in contour_segments(&fig.data, lv) {
                        sc.segment(p, [nx(a[0]), ny(a[1]), -0.7], [nx(b[0]), ny(b[1]), -0.7], st);
                    }
                }
            }
            let mut quads = vec![];
            for r in 0..nr - 1 {
                for c in 0..nc - 1 {
                    let (Some(a), Some(b), Some(d), Some(e)) = (at(r, c), at(r, c + 1), at(r + 1, c + 1), at(r + 1, c)) else { continue };
                    let (x0, x1, y0, y1) = (nx(c as f64), nx(c as f64 + 1.0), ny(r as f64), ny(r as f64 + 1.0));
                    let depth = (sc.depth(x0, y0, nz(a)) + sc.depth(x1, y0, nz(b)) + sc.depth(x1, y1, nz(d)) + sc.depth(x0, y1, nz(e))) / 4.0;
                    quads.push((depth, [[x0, y0, nz(a)], [x1, y0, nz(b)], [x1, y1, nz(d)], [x0, y1, nz(e)]], (a + b + d + e) / 4.0));
                }
            }
            quads.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, q, mean) in quads {
                let col = fig.colormap.at(t(mean));
                if fig.kind == FigKind::Mesh {
                    // arame: a face tem a cor do fundo (esconde o que está atrás) e as arestas levam a cor da altura
                    poly(q, fig.axes_fill(), Stroke::NONE);
                    for k in 0..4 {
                        sc.segment(p, q[k], q[(k + 1) % 4], Stroke::new(WIRE_STROKE, col));
                    }
                } else {
                    poly(q, col, edge);
                }
            }
        }
    }
    sc.ticks(fig, p, [x, y, z]);
}

#[cfg(test)]
mod tests {
    use super::{Scene3d, paint_3d};
    use crate::figure::model::{AxisScale, Fig, FigData, FigKind};
    use egui::{Id, LayerId, Order, Rect, Shape, pos2, vec2};

    #[test]
    fn scatter3_projects_log_axes_and_clips_at_manual_limits() {
        let mut fig = Fig::new(1, "xyz", FigKind::Scatter3, FigData {
            grid: vec![
                vec![Some(10.0), Some(100.0), Some(0.1)],
                vec![Some(10000.0), Some(100.0), Some(0.1)],
                vec![Some(10.0), Some(0.0), Some(0.1)],
                vec![Some(10.0), Some(100.0), Some(-1.0)],
            ],
        });
        fig.inspector.x_axis.scale = Some(AxisScale::Log);
        fig.inspector.x_axis.limits = Some([1.0, 100.0]);
        fig.inspector.y_axis.scale = Some(AxisScale::Log);
        fig.inspector.y_axis.limits = Some([10.0, 1000.0]);
        fig.inspector.z_axis.scale = Some(AxisScale::Log);
        fig.inspector.z_axis.limits = Some([0.01, 1.0]);
        fig.inspector.z_axis.ticks = Some(vec![0.2]);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 600.0));
        let scene = Scene3d::new(&fig, rect);
        let clipped = scene.clip_points(vec![[-2.0, 0.0, 0.0], [2.0, 0.0, 0.0]], false);
        assert_eq!(clipped, vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]);
        let ctx = egui::Context::default();
        let output = crate::test_run_frame(
            &ctx,
            egui::RawInput { screen_rect: Some(rect), ..Default::default() },
            |ui| {
                let painter = ui.ctx().layer_painter(LayerId::new(Order::Middle, Id::new("c2-3d")));
                paint_3d(&fig, &painter, rect);
            },
        );
        let circles: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Circle(circle) => Some(circle.center),
            _ => None,
        }).collect();
        assert_eq!(circles, vec![rect.center()]);
        assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Text(t) if t.galley.text() == "0.2")));
    }
}
