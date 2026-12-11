// SPDX-License-Identifier: AGPL-3.0-or-later

use super::model::{Colormap, FigKind};
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

// ───────────────────────────── dimensões do desenho ─────────────────────────────
// Medidas do próprio pictograma: não há token de tema para o desenho de uma miniatura.

/// Raio dos cantos da moldura da miniatura (desenho do componente).
const THUMB_RADIUS: f32 = 1.0;
/// Raio dos cantos da moldura do pictograma de anotação.
const ANNOT_RADIUS: f32 = 2.0;
/// Traço de 1 px: molduras, hastes e contornos finos dos pictogramas.
const HAIRLINE: f32 = 1.0;
/// Traço de 1,3 px da série desenhada na miniatura.
const SERIES_STROKE: f32 = 1.3;
/// Traço de 0,6 px da grade e das arestas finas das miniaturas.
const FINE_STROKE: f32 = 0.6;
/// Traço de 0,4 px das arestas das células preenchidas (surf, bar3, pcolor).
const CELL_EDGE_STROKE: f32 = 0.4;
/// Traço de 0,8 px do arame do mesh, do contorno das bolhas e das linhas dos pictogramas.
const WIRE_STROKE: f32 = 0.8;
/// Traço de 0,7 px dos anéis polares e dos círculos de contorno.
const RING_STROKE: f32 = 0.7;
/// Traço de 0,5 px dos raios do gráfico polar.
const SPOKE_STROKE: f32 = 0.5;
/// Traço de 3 px das barras do histograma polar.
const POLAR_BAR_STROKE: f32 = 3.0;
/// Traço de 0,9 px das linhas de nível e das hastes do stem3.
const LEVEL_STROKE: f32 = 0.9;
/// Traço de 1,1 px da curva do waterfall.
const CURVE_STROKE: f32 = 1.1;
/// Traço de 1,2 px da linha acumulada do pareto.
const ACCUM_STROKE: f32 = 1.2;
/// Traço de 2 px das barras de título e de eixo dos pictogramas.
const BAR_STROKE: f32 = 2.0;
/// Tamanho da caixa da amostra da legenda no pictograma.
const LEGEND_BOX: egui::Vec2 = vec2(14.0, 15.0);
/// Deslocamento da primeira amostra de cor dentro da caixa da legenda.
const LEGEND_ROW_1: egui::Vec2 = vec2(2.0, 3.0);
/// Deslocamento da segunda amostra de cor dentro da caixa da legenda.
const LEGEND_ROW_2: egui::Vec2 = vec2(2.0, 9.0);
/// Tamanho de cada amostra de cor da legenda.
const LEGEND_SWATCH: egui::Vec2 = vec2(4.0, 3.0);

// ───────────────────────────── ícones da galeria ─────────────────────────────

/// Miniatura de um tipo de gráfico (moldura branca com o desenho), como os da galeria PLOTS.
pub fn paint_thumb(p: &Painter, r: Rect, kind: FigKind, on: bool) {
    let frame = if on { Color32::from_rgb(0x8a, 0x8a, 0x8a) } else { Color32::from_rgb(0xc8, 0xc8, 0xc8) };
    p.rect_filled(r, THUMB_RADIUS, crate::theme::canvas());
    p.rect_stroke(r, THUMB_RADIUS, Stroke::new(HAIRLINE, frame), StrokeKind::Inside);
    let fade = |c: Color32| if on { c } else { Color32::from_rgb(((c.r() as u32 + 2 * 205) / 3) as u8, ((c.g() as u32 + 2 * 218) / 3) as u8, ((c.b() as u32 + 2 * 232) / 3) as u8) };
    let blue = fade(Color32::from_rgb(0x00, 0x72, 0xbd));
    let orange = fade(Color32::from_rgb(0xd9, 0x53, 0x19));
    let inner = r.shrink(4.0);
    let at = |fx: f32, fy: f32| pos2(inner.left() + inner.width() * fx, inner.top() + inner.height() * fy);
    let wave = |phase: f32| -> Vec<Pos2> {
        (0..=40)
            .map(|i| {
                let t = i as f32 / 40.0;
                at(t, 0.5 - 0.38 * (t * std::f32::consts::TAU * 1.5 + phase).sin())
            })
            .collect()
    };
    match kind {
        FigKind::Plot => {
            p.add(Shape::line(wave(0.0), Stroke::new(SERIES_STROKE, blue)));
        }
        FigKind::Stairs => {
            let mut pts = vec![];
            for i in 0..8 {
                let y = 0.85 - 0.1 * i as f32 - 0.05 * ((i % 3) as f32);
                pts.push(at(i as f32 / 8.0, y));
                pts.push(at((i + 1) as f32 / 8.0, y));
            }
            p.add(Shape::line(pts, Stroke::new(SERIES_STROKE, blue)));
        }
        FigKind::Area => {
            let pts = wave(0.6);
            for w in pts.windows(2) {
                p.add(Shape::convex_polygon(vec![w[0], w[1], pos2(w[1].x, inner.bottom()), pos2(w[0].x, inner.bottom())], blue, Stroke::NONE));
            }
        }
        FigKind::Bar => {
            let hs = [0.25, 0.4, 0.3, 0.55, 0.45, 0.7, 0.6, 0.9];
            for (i, h) in hs.iter().enumerate() {
                let x = inner.left() + inner.width() * (i as f32 + 0.15) / 8.0;
                let rr = Rect::from_min_max(pos2(x, inner.bottom() - inner.height() * h), pos2(x + inner.width() / 8.0 * 0.6, inner.bottom()));
                p.rect_filled(rr, 0.0, if i % 2 == 0 { orange } else { blue });
            }
        }
        FigKind::Scatter => {
            let pts = [(0.1, 0.3), (0.2, 0.7), (0.3, 0.45), (0.38, 0.2), (0.5, 0.6), (0.55, 0.35), (0.65, 0.8), (0.72, 0.5), (0.8, 0.25), (0.9, 0.65), (0.45, 0.85), (0.25, 0.15)];
            for (x, y) in pts {
                p.circle_filled(at(x, y), 1.4, blue);
            }
        }
        FigKind::Pie => {
            let c = inner.center();
            let rad = inner.width().min(inner.height()) / 2.0;
            let cols = [
                Color32::from_rgb(0x2e, 0x5f, 0xd0), Color32::from_rgb(0x1f, 0xa8, 0xc9), Color32::from_rgb(0x6c, 0xc0, 0x6a),
                Color32::from_rgb(0xf2, 0xd2, 0x3c), Color32::from_rgb(0xf0, 0x8a, 0x2c), Color32::from_rgb(0x5b, 0x3c, 0xbf),
            ];
            let mut a = -1.57f32;
            for col in cols {
                let b = a + std::f32::consts::TAU / 6.0;
                let mut pts = vec![c];
                for k in 0..=10 {
                    let t = a + (b - a) * k as f32 / 10.0;
                    pts.push(c + vec2(t.cos(), t.sin()) * rad);
                }
                for k in 1..pts.len() - 1 {
                    p.add(Shape::convex_polygon(vec![c, pts[k], pts[k + 1]], fade(col), Stroke::NONE));
                }
                a = b;
            }
        }
        FigKind::Histogram => {
            let hs = [0.15, 0.3, 0.55, 0.8, 0.95, 0.7, 0.45, 0.25, 0.1];
            let w = inner.width() / hs.len() as f32;
            for (i, h) in hs.iter().enumerate() {
                let rr = Rect::from_min_max(pos2(inner.left() + w * i as f32, inner.bottom() - inner.height() * h), pos2(inner.left() + w * (i + 1) as f32, inner.bottom()));
                p.rect_filled(rr, 0.0, fade(Color32::from_rgb(0x7f, 0xb4, 0xe6)));
                p.rect_stroke(rr, 0.0, Stroke::new(FINE_STROKE, blue), StrokeKind::Inside);
            }
        }
        FigKind::Stem => {
            for i in 0..9 {
                let x = 0.05 + i as f32 * 0.11;
                let y = 0.5 - 0.4 * (i as f32 * 0.8).sin();
                p.line_segment([at(x, 0.95), at(x, y)], Stroke::new(HAIRLINE, blue));
                p.circle_stroke(at(x, y), 1.8, Stroke::new(HAIRLINE, blue));
            }
        }
        FigKind::Semilogx | FigKind::Semilogy | FigKind::Loglog => {
            let grid = fade(Color32::from_rgb(0xcf, 0xd8, 0xe3));
            for f in [0.0, 0.5, 0.75, 0.88] {
                if kind != FigKind::Semilogy {
                    p.line_segment([at(f, 0.0), at(f, 1.0)], Stroke::new(FINE_STROKE, grid));
                }
                if kind != FigKind::Semilogx {
                    p.line_segment([at(0.0, 1.0 - f), at(1.0, 1.0 - f)], Stroke::new(FINE_STROKE, grid));
                }
            }
            let pw = if kind == FigKind::Semilogy { 2.5 } else { 0.4 };
            let pts: Vec<Pos2> = (0..=30).map(|i| { let t = i as f32 / 30.0; at(t, 0.9 - 0.8 * t.powf(pw)) }).collect();
            p.add(Shape::line(pts, Stroke::new(SERIES_STROKE, blue)));
        }
        FigKind::Heatmap => {
            for y in 0..4 {
                for x in 0..5 {
                    let t = ((x * 3 + y * 5) % 7) as f64 / 6.0;
                    let rr = Rect::from_min_size(pos2(inner.left() + inner.width() * x as f32 / 5.0, inner.top() + inner.height() * y as f32 / 4.0), vec2(inner.width() / 5.0, inner.height() / 4.0));
                    p.rect_filled(rr, 0.0, fade(Colormap::Parula.at(t)));
                }
            }
        }
        FigKind::Contour => {
            for (k, rad) in [0.45f32, 0.33, 0.21, 0.1].iter().enumerate() {
                p.circle_stroke(inner.center(), inner.height() * rad, Stroke::new(HAIRLINE, fade(Colormap::Parula.at(k as f64 / 3.0))));
            }
        }
        FigKind::Surf | FigKind::Mesh => {
            for j in 0..4 {
                for i in 0..5 {
                    let x0 = inner.left() + inner.width() * (0.02 + i as f32 * 0.16 + j as f32 * 0.04);
                    let y0 = inner.top() + inner.height() * (0.5 + j as f32 * 0.1 - 0.25 * (i as f32 * 0.9).sin());
                    let rr = Rect::from_min_size(pos2(x0, y0), vec2(inner.width() * 0.16, inner.height() * 0.12));
                    let col = fade(Colormap::Parula.at((i + j) as f64 / 7.0));
                    if kind == FigKind::Mesh {
                        p.rect_filled(rr, 0.0, crate::theme::canvas());
                        p.rect_stroke(rr, 0.0, Stroke::new(WIRE_STROKE, col), StrokeKind::Inside);
                    } else {
                        p.rect_filled(rr, 0.0, col);
                        p.rect_stroke(rr, 0.0, Stroke::new(CELL_EDGE_STROKE, Color32::from_gray(90)), StrokeKind::Inside);
                    }
                }
            }
        }
        FigKind::Barh => {
            let ws = [0.9, 0.7, 0.55, 0.4, 0.3];
            for (i, w) in ws.iter().enumerate() {
                let y = inner.top() + inner.height() * (i as f32 + 0.15) / 5.0;
                let rr = Rect::from_min_max(pos2(inner.left(), y), pos2(inner.left() + inner.width() * w, y + inner.height() / 5.0 * 0.65));
                p.rect_filled(rr, 0.0, if i % 2 == 0 { orange } else { blue });
            }
        }
        FigKind::BarStacked | FigKind::BarhStacked => {
            let parts = [(0.5, 0.3), (0.35, 0.4), (0.6, 0.25), (0.3, 0.5), (0.45, 0.35), (0.55, 0.3)];
            for (i, (a, b)) in parts.iter().enumerate() {
                if kind == FigKind::BarStacked {
                    let x = inner.left() + inner.width() * (i as f32 + 0.15) / 6.0;
                    let w = inner.width() / 6.0 * 0.65;
                    let base = inner.bottom();
                    p.rect_filled(Rect::from_min_max(pos2(x, base - inner.height() * a), pos2(x + w, base)), 0.0, blue);
                    p.rect_filled(Rect::from_min_max(pos2(x, base - inner.height() * (a + b)), pos2(x + w, base - inner.height() * a)), 0.0, orange);
                } else {
                    let y = inner.top() + inner.height() * (i as f32 + 0.15) / 6.0;
                    let h = inner.height() / 6.0 * 0.65;
                    p.rect_filled(Rect::from_min_max(pos2(inner.left(), y), pos2(inner.left() + inner.width() * a, y + h)), 0.0, blue);
                    p.rect_filled(Rect::from_min_max(pos2(inner.left() + inner.width() * a, y), pos2(inner.left() + inner.width() * (a + b), y + h)), 0.0, orange);
                }
            }
        }
        FigKind::Pareto => {
            let hs = [0.8, 0.55, 0.4, 0.25, 0.15, 0.08];
            for (i, h) in hs.iter().enumerate() {
                let x = inner.left() + inner.width() * (i as f32 + 0.1) / 6.0;
                p.rect_filled(Rect::from_min_max(pos2(x, inner.bottom() - inner.height() * h), pos2(x + inner.width() / 6.0 * 0.8, inner.bottom())), 0.0, blue);
            }
            let pts: Vec<Pos2> = [0.0, 0.5, 0.75, 0.88, 0.96, 1.0].iter().enumerate().map(|(i, f)| at((i as f32 + 0.5) / 6.0, 0.95 - 0.85 * f)).collect();
            p.add(Shape::line(pts, Stroke::new(ACCUM_STROKE, orange)));
        }
        FigKind::Bubblechart => {
            for (x, y, r) in [(0.2, 0.7, 4.5), (0.4, 0.4, 7.0), (0.65, 0.6, 3.5), (0.8, 0.3, 6.0), (0.5, 0.8, 2.5)] {
                p.circle_filled(at(x, y), r, Color32::from_rgba_unmultiplied(blue.r(), blue.g(), blue.b(), 150));
                p.circle_stroke(at(x, y), r, Stroke::new(WIRE_STROKE, blue));
            }
        }
        FigKind::Spy => {
            for y in 0..6 {
                for x in 0..6 {
                    if x == y || (x + 2 * y) % 5 == 0 {
                        p.circle_filled(at(0.1 + x as f32 * 0.16, 0.1 + y as f32 * 0.16), 1.6, blue);
                    }
                }
            }
        }
        FigKind::Donut => {
            let c = inner.center();
            let rad = inner.width().min(inner.height()) / 2.0;
            let cols = [
                Color32::from_rgb(0x2e, 0x5f, 0xd0), Color32::from_rgb(0x1f, 0xa8, 0xc9), Color32::from_rgb(0x6c, 0xc0, 0x6a),
                Color32::from_rgb(0xf2, 0xd2, 0x3c), Color32::from_rgb(0xf0, 0x8a, 0x2c), Color32::from_rgb(0x5b, 0x3c, 0xbf),
            ];
            let mut a = -1.57f32;
            for col in cols {
                let b = a + std::f32::consts::TAU / 6.0;
                let mut pts = vec![c];
                for k in 0..=10 {
                    let t = a + (b - a) * k as f32 / 10.0;
                    pts.push(c + vec2(t.cos(), t.sin()) * rad);
                }
                for k in 1..pts.len() - 1 {
                    p.add(Shape::convex_polygon(vec![c, pts[k], pts[k + 1]], fade(col), Stroke::NONE));
                }
                a = b;
            }
            p.circle_filled(c, rad * 0.5, crate::theme::canvas());
        }
        FigKind::Polarplot | FigKind::Polarscatter | FigKind::Polarhistogram => {
            let c = inner.center();
            let rad = inner.width().min(inner.height()) / 2.0;
            let grid = fade(Color32::from_rgb(0xcf, 0xd8, 0xe3));
            for f in [0.5, 1.0] {
                p.circle_stroke(c, rad * f, Stroke::new(RING_STROKE, grid));
            }
            for k in 0..4 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                p.line_segment([c - vec2(a.cos(), a.sin()) * rad, c + vec2(a.cos(), a.sin()) * rad], Stroke::new(SPOKE_STROKE, grid));
            }
            match kind {
                FigKind::Polarhistogram => {
                    for k in 0..10 {
                        let a = k as f32 * std::f32::consts::TAU / 10.0;
                        let r = rad * (0.25 + 0.6 * ((k as f32 * 0.9).sin().abs()));
                        p.add(Shape::line(vec![c, c + vec2(a.cos(), a.sin()) * r], Stroke::new(POLAR_BAR_STROKE, fade(Color32::from_rgb(0x7f, 0xb4, 0xe6)))));
                    }
                }
                _ => {
                    let pts: Vec<Pos2> = (0..=40).map(|i| { let t = i as f32 / 40.0 * std::f32::consts::TAU; c + vec2(t.cos(), -t.sin()) * rad * (0.3 + 0.6 * (t * 2.0).sin().abs()) }).collect();
                    if kind == FigKind::Polarplot {
                        p.add(Shape::line(pts, Stroke::new(SERIES_STROKE, blue)));
                    } else {
                        for q in pts.iter().step_by(3) {
                            p.circle_filled(*q, 1.4, blue);
                        }
                    }
                }
            }
        }
        FigKind::Plot3 | FigKind::Scatter3 | FigKind::Stem3 => {
            let gray = fade(Color32::from_rgb(0xb8, 0xc4, 0xd2));
            p.add(Shape::closed_line(vec![at(0.1, 0.8), at(0.7, 0.8), at(0.95, 0.6), at(0.35, 0.6)], Stroke::new(FINE_STROKE, gray)));
            p.line_segment([at(0.1, 0.8), at(0.1, 0.1)], Stroke::new(FINE_STROKE, gray));
            let pts: Vec<Pos2> = (0..=24).map(|i| { let t = i as f32 / 24.0; at(0.2 + 0.55 * t, 0.7 - 0.55 * t + 0.12 * (t * 14.0).sin()) }).collect();
            match kind {
                FigKind::Plot3 => {
                    p.add(Shape::line(pts, Stroke::new(SERIES_STROKE, blue)));
                }
                FigKind::Scatter3 => {
                    for q in pts.iter().step_by(2) {
                        p.circle_filled(*q, 1.5, blue);
                    }
                }
                _ => {
                    for q in pts.iter().step_by(3) {
                        p.line_segment([pos2(q.x, q.y + 0.2 * inner.height()), *q], Stroke::new(LEVEL_STROKE, blue));
                        p.circle_stroke(*q, 1.6, Stroke::new(LEVEL_STROKE, blue));
                    }
                }
            }
        }
        FigKind::Bar3 => {
            for j in 0..3 {
                for i in 0..4 {
                    let h = 0.15 + 0.5 * (((i * 5 + j * 3) % 7) as f32 / 6.0);
                    let x = inner.left() + inner.width() * (0.05 + i as f32 * 0.2 + j as f32 * 0.05);
                    let base = inner.top() + inner.height() * (0.5 + j as f32 * 0.17);
                    let rr = Rect::from_min_max(pos2(x, base - inner.height() * h), pos2(x + inner.width() * 0.14, base));
                    p.rect_filled(rr, 0.0, fade(Colormap::Parula.at(((i + j) % 6) as f64 / 5.0)));
                    p.rect_stroke(rr, 0.0, Stroke::new(CELL_EDGE_STROKE, Color32::from_gray(90)), StrokeKind::Inside);
                }
            }
        }
        FigKind::Surfc | FigKind::Contour3 | FigKind::Waterfall | FigKind::Ribbon => {
            match kind {
                FigKind::Waterfall => {
                    for j in 0..5 {
                        let pts: Vec<Pos2> = (0..=20).map(|i| { let t = i as f32 / 20.0; at(0.05 + 0.6 * t + j as f32 * 0.07, 0.35 + j as f32 * 0.13 - 0.22 * (t * 6.0 + j as f32).sin().abs()) }).collect();
                        p.add(Shape::convex_polygon(vec![pts[0], pts[20], pos2(pts[20].x, pts[20].y + 0.1 * inner.height()), pos2(pts[0].x, pts[0].y + 0.1 * inner.height())], crate::theme::canvas(), Stroke::NONE));
                        p.add(Shape::line(pts, Stroke::new(CURVE_STROKE, fade(Colormap::Parula.at(j as f64 / 4.0)))));
                    }
                }
                FigKind::Ribbon => {
                    for j in 0..4 {
                        let x0 = inner.left() + inner.width() * (0.08 + j as f32 * 0.2);
                        for i in 0..5 {
                            let y0 = inner.top() + inner.height() * (0.15 + i as f32 * 0.14 + 0.06 * ((i + j) as f32).sin());
                            let rr = Rect::from_min_size(pos2(x0 + i as f32 * 1.5, y0), vec2(inner.width() * 0.14, inner.height() * 0.15));
                            p.rect_filled(rr, 0.0, fade(Colormap::Parula.at(j as f64 / 3.0)));
                        }
                    }
                }
                _ => {
                    for j in 0..4 {
                        for i in 0..5 {
                            let x0 = inner.left() + inner.width() * (0.02 + i as f32 * 0.16 + j as f32 * 0.04);
                            let y0 = inner.top() + inner.height() * (0.4 + j as f32 * 0.1 - 0.22 * (i as f32 * 0.9).sin());
                            let rr = Rect::from_min_size(pos2(x0, y0), vec2(inner.width() * 0.16, inner.height() * 0.12));
                            if kind == FigKind::Surfc {
                                p.rect_filled(rr, 0.0, fade(Colormap::Parula.at((i + j) as f64 / 7.0)));
                            } else {
                                p.rect_stroke(rr, 0.0, Stroke::new(LEVEL_STROKE, fade(Colormap::Parula.at((i + j) as f64 / 7.0))), StrokeKind::Inside);
                            }
                        }
                    }
                    if kind == FigKind::Surfc {
                        for k in 0..3 {
                            p.circle_stroke(at(0.5, 0.88), inner.height() * (0.05 + 0.04 * k as f32), Stroke::new(RING_STROKE, blue));
                        }
                    }
                }
            }
        }
        FigKind::Contourf => {
            for (k, rad) in [0.46f32, 0.36, 0.26, 0.16, 0.07].iter().enumerate() {
                p.circle_filled(inner.center(), inner.height() * rad, fade(Colormap::Parula.at(k as f64 / 4.0)));
            }
        }
        FigKind::Image | FigKind::Imagesc | FigKind::Pcolor => {
            for y in 0..5 {
                for x in 0..6 {
                    let t = (((x * 5 + y * 3) % 11) as f64 / 10.0 * 0.7) + (x as f64 / 6.0) * 0.3;
                    let rr = Rect::from_min_size(pos2(inner.left() + inner.width() * x as f32 / 6.0, inner.top() + inner.height() * y as f32 / 5.0), vec2(inner.width() / 6.0, inner.height() / 5.0));
                    let col = if kind == FigKind::Image { fade(Colormap::Parula.at(t)) } else { fade(Colormap::Parula.at(1.0 - t)) };
                    p.rect_filled(rr, 0.0, col);
                    if kind == FigKind::Pcolor {
                        p.rect_stroke(rr, 0.0, Stroke::new(CELL_EDGE_STROKE, Color32::from_gray(120)), StrokeKind::Inside);
                    }
                }
            }
        }
    }
}

/// Itens da galeria LABELS AND ANNOTATIONS.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Annot {
    Title,
    Subtitle,
    XLabel,
    YLabel,
    ZLabel,
    Legend,
    Colorbar,
    Grid,
    XGrid,
    YGrid,
    ZGrid,
    MinorGrid,
    Box,
}

impl Annot {
    pub const MAIN: [Annot; 8] = [Annot::Title, Annot::Subtitle, Annot::XLabel, Annot::YLabel, Annot::Legend, Annot::Colorbar, Annot::Grid, Annot::XGrid];
    pub const MORE: [Annot; 3] = [Annot::YGrid, Annot::MinorGrid, Annot::Box];

    /// Itens da galeria: nos gráficos 3D entra o rótulo Z (e a legenda desce para "mais").
    pub fn main_for(is_3d: bool) -> Vec<Annot> {
        if is_3d {
            vec![Annot::Title, Annot::Subtitle, Annot::XLabel, Annot::YLabel, Annot::ZLabel, Annot::Colorbar, Annot::Grid, Annot::XGrid]
        } else {
            Annot::MAIN.to_vec()
        }
    }

    pub fn more_for(is_3d: bool) -> Vec<Annot> {
        if is_3d {
            vec![Annot::Legend, Annot::YGrid, Annot::ZGrid, Annot::MinorGrid, Annot::Box]
        } else {
            Annot::MORE.to_vec()
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Annot::Title => "Title",
            Annot::Subtitle => "Subtitle",
            Annot::XLabel => "X-Label",
            Annot::YLabel => "Y-Label",
            Annot::ZLabel => "Z-Label",
            Annot::Legend => "Legend",
            Annot::Colorbar => "Colorbar",
            Annot::Grid => "Grid",
            Annot::XGrid => "X-Grid",
            Annot::YGrid => "Y-Grid",
            Annot::ZGrid => "Z-Grid",
            Annot::MinorGrid => "Minor Grid",
            Annot::Box => "Box",
        }
    }
}

/// Pictograma de cada item: uma pequena janela de eixos com a parte que o botão acrescenta.
pub fn paint_annot(p: &Painter, r: Rect, a: Annot, on: bool) {
    let ink = if on { Color32::from_rgb(0x55, 0x55, 0x55) } else { Color32::from_rgb(0xb5, 0xb5, 0xb5) };
    let mut b = Rect::from_min_max(pos2(r.left() + 2.0, r.top() + 6.0), pos2(r.right() - 2.0, r.bottom() - 2.0));
    if a == Annot::Colorbar || a == Annot::Legend {
        b.max.x -= 4.0;
    }
    p.rect_filled(b, ANNOT_RADIUS, Color32::from_rgb(0xf4, 0xf4, 0xf4));
    p.rect_stroke(b, ANNOT_RADIUS, Stroke::new(HAIRLINE, ink), StrokeKind::Inside);
    let w = |fx: f32, fy: f32| pos2(b.left() + b.width() * fx, b.top() + b.height() * fy);
    p.add(Shape::line(vec![w(0.2, 0.6), w(0.33, 0.45), w(0.45, 0.6), w(0.58, 0.45), w(0.7, 0.6), w(0.8, 0.45)], Stroke::new(WIRE_STROKE, ink)));
    let bar = Stroke::new(BAR_STROKE, ink);
    match a {
        Annot::Title | Annot::Subtitle => {
            let y = r.top() + if a == Annot::Title { 2.0 } else { 3.0 };
            p.line_segment([pos2(r.center().x - 11.0, y), pos2(r.center().x + 11.0, y)], bar);
        }
        Annot::XLabel => {
            p.line_segment([pos2(r.center().x - 11.0, r.bottom() + 2.0), pos2(r.center().x + 11.0, r.bottom() + 2.0)], bar);
        }
        Annot::YLabel => {
            p.line_segment([pos2(r.left() - 3.0, b.center().y - 8.0), pos2(r.left() - 3.0, b.center().y + 8.0)], bar);
        }
        Annot::ZLabel => {
            p.line_segment([pos2(r.right() + 3.0, b.center().y - 8.0), pos2(r.right() + 3.0, b.center().y + 8.0)], bar);
        }
        Annot::Legend => {
            let lr = Rect::from_min_size(pos2(b.right() - 9.0, r.top() + 1.0), LEGEND_BOX);
            p.rect_filled(lr, 0.0, crate::theme::panel());
            p.rect_stroke(lr, 0.0, Stroke::new(WIRE_STROKE, ink), StrokeKind::Inside);
            p.rect_filled(Rect::from_min_size(lr.min + LEGEND_ROW_1, LEGEND_SWATCH), 0.0, if on { Color32::from_rgb(0x00, 0x72, 0xbd) } else { ink });
            p.rect_filled(Rect::from_min_size(lr.min + LEGEND_ROW_2, LEGEND_SWATCH), 0.0, if on { Color32::from_rgb(0xd9, 0x53, 0x19) } else { ink });
        }
        Annot::Colorbar => {
            let cr = Rect::from_min_max(pos2(b.right() + 1.0, r.top()), pos2(b.right() + 5.0, b.bottom()));
            for i in 0..10 {
                let t = i as f32 / 10.0;
                let rr = Rect::from_min_max(pos2(cr.left(), cr.bottom() - cr.height() * (t + 0.1)), pos2(cr.right(), cr.bottom() - cr.height() * t));
                p.rect_filled(rr, 0.0, if on { Colormap::Parula.at(t as f64) } else { Color32::from_gray(200 - (i * 6) as u8) });
            }
        }
        Annot::Grid | Annot::XGrid | Annot::YGrid | Annot::ZGrid | Annot::MinorGrid => {
            let g = Stroke::new(FINE_STROKE, ink);
            let n = if a == Annot::MinorGrid { 8 } else { 4 };
            for k in 1..n {
                let f = k as f32 / n as f32;
                if !matches!(a, Annot::XGrid | Annot::ZGrid) {
                    p.line_segment([w(f, 0.0), w(f, 1.0)], g);
                }
                if a != Annot::YGrid {
                    p.line_segment([w(0.0, f), w(1.0, f)], g);
                }
            }
        }
        Annot::Box => {
            p.rect_stroke(b.shrink(3.0), 0.0, Stroke::new(HAIRLINE, ink), StrokeKind::Inside);
        }
    }
}
