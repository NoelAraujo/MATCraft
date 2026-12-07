// SPDX-License-Identifier: AGPL-3.0-or-later

use super::model::{Fig, FigData, FigKind};
use super::paint::grid_range;
use egui::{pos2, Color32, Painter, Pos2, Rect, Shape, Stroke};

/// Cena 3D compartilhada: projeção ortográfica (azimute/elevação da figura) do cubo [-1,1]² × [-0.7,0.7].
struct Scene3d {
    az: f64,
    el: f64,
    scale: f32,
    center: Pos2,
}

impl Scene3d {
    fn new(fig: &Fig, axes: Rect) -> Self {
        Scene3d { az: (fig.az as f64).to_radians(), el: (fig.el as f64).to_radians(), scale: axes.width().min(axes.height()) * 0.36, center: axes.center() }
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
    let gray = Stroke::new(0.6_f32, Color32::from_gray(150));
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
    let rows: Vec<[f64; 3]> = (0..nr).filter_map(|r| Some([fig.data.at(r, 0)?, fig.data.at(r, 1)?, fig.data.at(r, 2)?])).collect();
    if rows.len() < 2 {
        return;
    }
    let range = |k: usize| padded(rows.iter().fold(f64::INFINITY, |a, r| a.min(r[k])), rows.iter().fold(f64::NEG_INFINITY, |a, r| a.max(r[k])));
    let (rx, ry, rz) = (range(0), range(1), range(2));
    let norm = |v: f64, (lo, hi): (f64, f64), span: f64| (v - lo) / (hi - lo) * 2.0 * span - span;
    let pts: Vec<[f64; 3]> = rows.iter().map(|r| [norm(r[0], rx, 1.0), norm(r[1], ry, 1.0), norm(r[2], rz, 0.7)]).collect();
    let lp = &fig.lines[0];
    match fig.kind {
        FigKind::Plot3 => {
            let line: Vec<Pos2> = pts.iter().map(|q| sc.pt(q[0], q[1], q[2])).collect();
            p.add(Shape::line(line, Stroke::new(lp.width.max(0.5) * 1.33, lp.color)));
        }
        _ => {
            let mut order: Vec<&[f64; 3]> = pts.iter().collect();
            order.sort_by(|a, b| sc.depth(a[0], a[1], a[2]).total_cmp(&sc.depth(b[0], b[1], b[2])));
            for q in order {
                let top = sc.pt(q[0], q[1], q[2]);
                if fig.kind == FigKind::Stem3 {
                    p.line_segment([sc.pt(q[0], q[1], -0.7), top], Stroke::new(1.0_f32, lp.color));
                    p.circle_stroke(top, 3.0, Stroke::new(1.2_f32, lp.color));
                } else {
                    p.circle_filled(top, 3.4, lp.color);
                }
            }
        }
    }
}

fn paint_grid3d(fig: &Fig, p: &Painter, sc: &Scene3d) {
    let (nr, nc) = (fig.data.nrows(), fig.data.ncols());
    if nr < 2 || nc < 2 {
        return;
    }
    let (lo, hi) = grid_range(fig);
    let t = |v: f64| (v - lo) / (hi - lo);
    let nz = |v: f64| t(v) * 1.4 - 0.7;
    let nx = |u: f64| u / (nc - 1) as f64 * 2.0 - 1.0;
    let ny = |v: f64| v / (nr - 1) as f64 * 2.0 - 1.0;
    let (step_x, step_y) = (2.0 / (nc - 1) as f64, 2.0 / (nr - 1) as f64);
    let at = |r: usize, c: usize| fig.data.at(r, c);
    let edge = Stroke::new(0.4_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 160));
    let poly = |q: &[Pos2], col: Color32, stroke: Stroke| {
        let mut mesh = egui::Mesh::default();
        for v in q {
            mesh.colored_vertex(*v, col);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(Shape::mesh(mesh));
        for k in 0..4 {
            p.line_segment([q[k], q[(k + 1) % 4]], stroke);
        }
    };
    match fig.kind {
        FigKind::Contour3 => {
            for k in 1..10 {
                let lv = lo + (hi - lo) * k as f64 / 10.0;
                let st = Stroke::new(1.3_f32, fig.colormap.at(t(lv)));
                for (a, b) in contour_segments(&fig.data, lv) {
                    p.line_segment([sc.pt(nx(a[0]), ny(a[1]), nz(lv)), sc.pt(nx(b[0]), ny(b[1]), nz(lv))], st);
                }
            }
        }
        FigKind::Bar3 => {
            let (blo, bhi) = padded(lo.min(0.0), hi.max(0.0));
            let bz = |v: f64| (v - blo) / (bhi - blo) * 1.4 - 0.7;
            let (hx, hy) = (step_x * 0.35, step_y * 0.35);
            let mut faces: Vec<(f64, [Pos2; 4], Color32)> = vec![];
            for r in 0..nr {
                for c in 0..nc {
                    let Some(v) = at(r, c) else { continue };
                    let (cx, cy) = (nx(c as f64), ny(r as f64));
                    let (z0, z1) = (bz(0.0), bz(v));
                    let col = fig.colormap.at(t(v));
                    let corner = |dx: f64, dy: f64, z: f64| sc.pt(cx + dx * hx, cy + dy * hy, z);
                    let quads = [
                        ([(-1.0, -1.0, z1), (1.0, -1.0, z1), (1.0, 1.0, z1), (-1.0, 1.0, z1)], 1.0),
                        ([(-1.0, -1.0, z0), (1.0, -1.0, z0), (1.0, -1.0, z1), (-1.0, -1.0, z1)], 0.8),
                        ([(1.0, -1.0, z0), (1.0, 1.0, z0), (1.0, 1.0, z1), (1.0, -1.0, z1)], 0.65),
                        ([(1.0, 1.0, z0), (-1.0, 1.0, z0), (-1.0, 1.0, z1), (1.0, 1.0, z1)], 0.8),
                        ([(-1.0, 1.0, z0), (-1.0, -1.0, z0), (-1.0, -1.0, z1), (-1.0, 1.0, z1)], 0.65),
                    ];
                    for (corners, f) in quads {
                        let depth = corners.iter().map(|(dx, dy, z)| sc.depth(cx + dx * hx, cy + dy * hy, *z)).sum::<f64>() / 4.0;
                        faces.push((depth, [corner(corners[0].0, corners[0].1, corners[0].2), corner(corners[1].0, corners[1].1, corners[1].2), corner(corners[2].0, corners[2].1, corners[2].2), corner(corners[3].0, corners[3].1, corners[3].2)], shade(col, f)));
                    }
                }
            }
            faces.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, q, col) in faces {
                poly(&q, col, edge);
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
                    let q = [sc.pt(xa, y, nz(a)), sc.pt(xb, y, nz(b)), sc.pt(xb, y, -0.7), sc.pt(xa, y, -0.7)];
                    poly(&q, fig.axes_fill(), Stroke::NONE);
                    sum += a + b;
                    n += 2.0;
                }
                let col = fig.colormap.at(t(if n > 0.0 { sum / n } else { lo }));
                let line: Vec<Pos2> = (0..nc).filter_map(|c| at(r, c).map(|v| sc.pt(nx(c as f64), ny(r as f64), nz(v)))).collect();
                p.add(Shape::line(line, Stroke::new(1.3_f32, col)));
            }
        }
        FigKind::Ribbon => {
            // cada coluna é uma fita de largura fixa que acompanha os valores ao longo das linhas
            let half = step_x * 0.32;
            let mut quads = vec![];
            for c in 0..nc {
                for r in 0..nr - 1 {
                    let (Some(a), Some(b)) = (at(r, c), at(r + 1, c)) else { continue };
                    let (x, y0, y1) = (nx(c as f64), ny(r as f64), ny(r as f64 + 1.0));
                    let q = [sc.pt(x - half, y0, nz(a)), sc.pt(x + half, y0, nz(a)), sc.pt(x + half, y1, nz(b)), sc.pt(x - half, y1, nz(b))];
                    quads.push((sc.depth(x, (y0 + y1) / 2.0, (nz(a) + nz(b)) / 2.0), q, fig.colormap.at(c as f64 / (nc - 1) as f64)));
                }
            }
            quads.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, q, col) in quads {
                poly(&q, col, edge);
            }
        }
        _ => {
            // surf, mesh e surfc
            if fig.kind == FigKind::Surfc {
                for k in 1..10 {
                    let lv = lo + (hi - lo) * k as f64 / 10.0;
                    let st = Stroke::new(1.1_f32, fig.colormap.at(t(lv)));
                    for (a, b) in contour_segments(&fig.data, lv) {
                        p.line_segment([sc.pt(nx(a[0]), ny(a[1]), -0.7), sc.pt(nx(b[0]), ny(b[1]), -0.7)], st);
                    }
                }
            }
            let mut quads = vec![];
            for r in 0..nr - 1 {
                for c in 0..nc - 1 {
                    let (Some(a), Some(b), Some(d), Some(e)) = (at(r, c), at(r, c + 1), at(r + 1, c + 1), at(r + 1, c)) else { continue };
                    let (x0, x1, y0, y1) = (nx(c as f64), nx(c as f64 + 1.0), ny(r as f64), ny(r as f64 + 1.0));
                    let depth = (sc.depth(x0, y0, nz(a)) + sc.depth(x1, y0, nz(b)) + sc.depth(x1, y1, nz(d)) + sc.depth(x0, y1, nz(e))) / 4.0;
                    quads.push((depth, [sc.pt(x0, y0, nz(a)), sc.pt(x1, y0, nz(b)), sc.pt(x1, y1, nz(d)), sc.pt(x0, y1, nz(e))], (a + b + d + e) / 4.0));
                }
            }
            quads.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, q, mean) in quads {
                let col = fig.colormap.at(t(mean));
                if fig.kind == FigKind::Mesh {
                    // arame: a face tem a cor do fundo (esconde o que está atrás) e as arestas levam a cor da altura
                    p.add(Shape::convex_polygon(q.to_vec(), fig.axes_fill(), Stroke::NONE));
                    for k in 0..4 {
                        p.line_segment([q[k], q[(k + 1) % 4]], Stroke::new(0.9_f32, col));
                    }
                } else {
                    poly(&q, col, edge);
                }
            }
        }
    }
}
