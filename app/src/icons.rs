// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ícones desenhados com formas simples (sem arquivos de imagem).

use egui::{epaint::PathStroke, pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

pub const BLUE: Color32 = Color32::from_rgb(0x26, 0x8c, 0xdd);
pub const ORANGE: Color32 = Color32::from_rgb(0xd9, 0x53, 0x19);
pub const AMBER: Color32 = Color32::from_rgb(0xd9, 0xa2, 0x1b);
pub const GREEN: Color32 = Color32::from_rgb(0x2e, 0x9e, 0x44);
pub const GRAY: Color32 = Color32::from_rgb(0x61, 0x61, 0x61);
pub const RED: Color32 = Color32::from_rgb(0xd6, 0x45, 0x45);
pub const TEAL: Color32 = Color32::from_rgb(0x0d, 0x94, 0x88);
const PALE_BLUE: Color32 = Color32::from_rgb(0xb4, 0xde, 0xff);
const FOLDER_YELLOW: Color32 = Color32::from_rgb(0xff, 0xf5, 0xbc);
const NEW_YELLOW: Color32 = Color32::from_rgb(0xff, 0xef, 0x91);
const FOLDER_OUTLINE: Color32 = Color32::from_rgb(0x67, 0x4c, 0x06);
const PALE_RED: Color32 = Color32::from_rgb(0xff, 0x9d, 0x9a);
const ICON_BLUE_OUTLINE: Color32 = Color32::from_rgb(0x16, 0x56, 0xa7);
const ICON_GREEN_OUTLINE: Color32 = Color32::from_rgb(0x00, 0x80, 0x13);
const ICON_RED_OUTLINE: Color32 = Color32::from_rgb(0xb7, 0x31, 0x2c);
const PALE_GREEN: Color32 = Color32::from_rgb(0xcb, 0xff, 0xbe);

pub const PURPLE: Color32 = Color32::from_rgb(0x7e, 0x2f, 0x8e);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    CommentLine,
    UncommentLine,
    WrapComment,
    SmartIndent,
    IndentMore,
    IndentLess,
    Script,
    NewFile,
    NewScript,
    NewLiveScript,
    GoToFile,
    FindFiles,
    ImportData,
    SaveWorkspace,
    CleanData,
    NewVariable,
    OpenVariable,
    ClearWorkspace,
    Favorites,
    ClearCommands,
    Parallel,
    Connections,
    SidebarFiles,
    SidebarWorkspace,
    SidebarHistory,
    SidebarAddOns,
    SidebarFindFiles,
    Star,
    Plus,
    RunTime,
    Folder,
    FolderOpen,
    FolderUp,
    FolderBrowse,
    FolderCloud,
    Save,
    Search,
    Print,
    GoTo,
    Bookmark,
    Refactor,
    Debugger,
    ClearBreakpoints,
    ToggleBreakpoint,
    EnableBreakpoint,
    RunSection,
    StepOver,
    Assistant,
    FixedPoint,
    Database,
    AddOns,
    Table,
    Play,
    PlayStep,
    PlayEnd,
    Stop,
    Layout,
    PathTree,
    Gear,
    Help,
    Cpu,
    LineChart,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    BarChart,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    Scatter,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    Pie,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    Histogram,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    Area,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    Mountain,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    Contour,
    /// pictograma de gráfico (a galeria do PLOTS desenha miniaturas próprias)
    #[allow(dead_code)]
    Heatmap,
    Section,
    Comment,
    Indent,
    ZoomIn,
    ZoomOut,
    Reset,
    LineNumbers,
    ArrowLeft,
    ArrowRight,
    /// Seta para baixo a entrar numa gaveta (instalar / obter mais). Fica disponível mesmo quando
    /// o ribbon usa outro pictograma, para não voltar a faltar.
    #[allow(dead_code)]
    Download,
    /// O "v" dos menus pendentes.
    #[allow(dead_code)]
    ChevronDown,
    Terminal,
    Clock,
}

fn s(w: f32, c: Color32) -> Stroke {
    Stroke::new(w, c)
}

fn line(p: &Painter, pts: &[Pos2], st: Stroke) {
    p.add(Shape::line(pts.to_vec(), PathStroke::from(st)));
}

/// Cor mais escura (para as bordas dos pictogramas).
fn shade(c: Color32, t: f32) -> Color32 {
    lerp(c, Color32::from_rgb(0x1b, 0x1f, 0x24), t)
}

/// Cor mais clara (para o brilho de cima dos pictogramas).
fn shine(c: Color32, t: f32) -> Color32 {
    lerp(c, Color32::WHITE, t)
}

/// Um bloco com relevo, como nos pictogramas do ribbon: cor cheia, faixa clara em cima e uma
/// borda mais escura por dentro. É o que dá o ar "desenhado" em vez de "chapado".
fn block(p: &Painter, r: Rect, radius: f32, c: Color32) {
    p.rect_filled(r, radius, c);
    let top = Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * 0.45));
    p.rect_filled(top, radius, shine(c, 0.18));
    p.rect_stroke(r, radius, Stroke::new(1.0_f32, shade(c, 0.35)), egui::StrokeKind::Inside);
}

/// Um triângulo (play) com a metade de cima mais clara e o contorno escuro.
fn triangle(p: &Painter, pts: [Pos2; 3], c: Color32) {
    p.add(Shape::convex_polygon(pts.to_vec(), c, Stroke::new(1.0_f32, shade(c, 0.4))));
    let mid_l = pts[0] + (pts[2] - pts[0]) * 0.5;
    p.add(Shape::convex_polygon(vec![pts[0], pts[1], mid_l], shine(c, 0.22), Stroke::NONE));
}

fn plus_badge(p: &Painter, center: Pos2, width: f32, color: Color32, outline: Color32) {
    let half = width / 2.0;
    let arm = width * 0.15;
    let points = [
        (-arm, -half), (arm, -half), (arm, -arm), (half, -arm),
        (half, arm), (arm, arm), (arm, half), (-arm, half),
        (-arm, arm), (-half, arm), (-half, -arm), (-arm, -arm),
    ];
    p.rect_filled(Rect::from_center_size(center, vec2(width, 2.0 * arm)), 0.0, color);
    p.rect_filled(Rect::from_center_size(center, vec2(2.0 * arm, width)), 0.0, color);
    p.add(Shape::closed_line(
        points.into_iter().map(|(x, y)| center + vec2(x, y)).collect(),
        s(0.8, outline),
    ));
}

fn variable_grid(p: &Painter, r: Rect, fill: Color32, border: Color32) {
    p.rect_filled(r, 0.7, fill);
    let stroke = s(0.8, border);
    p.rect_stroke(r, 0.7, stroke, egui::StrokeKind::Inside);
    line(p, &[r.left_center(), r.right_center()], stroke);
    line(p, &[r.center_top(), r.center_bottom()], stroke);
}

fn paint_clear_badge(p: &Painter, rect: Rect, fill: Color32, ink: Color32) {
    p.rect_filled(rect, 0.7, fill);
    p.rect_stroke(rect, 0.7, s(0.8, ink), egui::StrokeKind::Inside);
    let x = rect.shrink(rect.width() * 0.3);
    line(p, &[x.left_top(), x.right_bottom()], s(0.8, ink));
    line(p, &[x.right_top(), x.left_bottom()], s(0.8, ink));
}

/// Tipo de arquivo mostrado nas listas, escolhido pela extensão.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileKind {
    Pdf,
    Matlab,
    Julia,
    Python,
    R,
    Figure,
    MatData,
    Table,
    Image,
    Archive,
    Notebook,
    Markdown,
    Code,
    Shell,
    Audio,
    Video,
    Text,
}

impl FileKind {
    pub fn of(name: &str) -> Self {
        let extension = name.rsplit_once('.').map_or(String::new(), |(_, extension)| extension.to_lowercase());
        match extension.as_str() {
            "pdf" => Self::Pdf,
            "m" | "mlx" => Self::Matlab,
            "jl" => Self::Julia,
            "py" | "pyw" => Self::Python,
            "r" | "rmd" => Self::R,
            "fig" => Self::Figure,
            "mat" => Self::MatData,
            "csv" | "tsv" | "xls" | "xlsx" | "ods" | "parquet" => Self::Table,
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "svg" | "webp" | "tif" | "tiff" | "ico" => Self::Image,
            "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" => Self::Archive,
            "ipynb" => Self::Notebook,
            "md" | "markdown" => Self::Markdown,
            "json" | "toml" | "yaml" | "yml" | "xml" | "html" | "css" | "js" | "ts" | "rs" | "c" | "h" | "cpp" | "java" => Self::Code,
            "sh" | "bash" | "zsh" | "fish" | "bat" | "ps1" => Self::Shell,
            "wav" | "mp3" | "flac" | "ogg" | "m4a" => Self::Audio,
            "mp4" | "mkv" | "avi" | "mov" | "webm" => Self::Video,
            _ => Self::Text,
        }
    }
}

/// Ícone de um arquivo, pelo nome, ocupando `r` (quadrado).
pub fn file(p: &Painter, r: Rect, name: &str) {
    let u = r.width() / 16.0;
    let at = |x: f32, y: f32| pos2(r.left() + x * u, r.top() + y * u);
    let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let page = |ink: Color32| {
        let paper = rr(2.5, 1.0, 13.5, 15.0);
        p.rect_filled(paper, 0.8 * u, Color32::WHITE);
        p.rect_stroke(paper, 0.8 * u, s(0.9, ink), egui::StrokeKind::Inside);
    };
    // selo colorido com letras, para o PDF e as linguagens
    let badge = |fill: Color32, label: &str, size: f32| {
        p.rect_filled(rr(1.0, 1.5, 15.0, 14.5), 2.2 * u, fill);
        p.text(at(8.0, 8.1), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(size * u), Color32::WHITE);
    };
    let rows = |ink: Color32, ys: &[f32]| {
        for &y in ys {
            line(p, &[at(4.6, y), at(11.4, y)], s(0.9, ink));
        }
    };
    match FileKind::of(name) {
        FileKind::Pdf => badge(Color32::from_rgb(0xc4, 0x1e, 0x1e), "PDF", 6.2),
        FileKind::Matlab => badge(Color32::from_rgb(0xb0, 0x57, 0x24), "M", 9.5),
        FileKind::Julia => badge(Color32::from_rgb(0x95, 0x58, 0xb2), "JL", 8.0),
        FileKind::Python => badge(Color32::from_rgb(0x37, 0x76, 0xab), "PY", 8.0),
        FileKind::R => badge(Color32::from_rgb(0x20, 0x65, 0xb8), "R", 9.5),
        FileKind::Markdown => badge(GRAY, "MD", 7.5),
        FileKind::Notebook => badge(ORANGE, "NB", 7.5),
        FileKind::Figure => {
            page(GRAY);
            line(p, &[at(4.4, 11.8), at(6.4, 7.0), at(8.6, 9.6), at(11.6, 4.4)], s(1.2, BLUE));
        }
        FileKind::MatData | FileKind::Table => {
            let (fill, ink) = if FileKind::of(name) == FileKind::Table {
                (PALE_GREEN, ICON_GREEN_OUTLINE)
            } else {
                (NEW_YELLOW, FOLDER_OUTLINE)
            };
            variable_grid(p, rr(1.5, 2.5, 14.5, 13.5), fill, ink);
        }
        FileKind::Image => {
            let frame = rr(1.2, 2.5, 14.8, 13.5);
            p.rect_filled(frame, 1.0 * u, PALE_BLUE);
            p.add(Shape::convex_polygon(vec![at(2.2, 12.8), at(6.6, 7.2), at(10.8, 12.8)], ICON_GREEN_OUTLINE, Stroke::NONE));
            p.add(Shape::convex_polygon(vec![at(7.6, 12.8), at(11.0, 9.0), at(13.8, 12.8)], GREEN, Stroke::NONE));
            p.circle_filled(at(11.2, 5.4), 1.4 * u, AMBER);
            p.rect_stroke(frame, 1.0 * u, s(0.9, ICON_BLUE_OUTLINE), egui::StrokeKind::Inside);
        }
        FileKind::Archive => {
            page(FOLDER_OUTLINE);
            for (i, y) in [2.4_f32, 4.4, 6.4, 8.4].into_iter().enumerate() {
                let x = if i % 2 == 0 { 6.4 } else { 8.0 };
                p.rect_filled(rr(x, y, x + 1.6, y + 1.6), 0.0, FOLDER_OUTLINE);
            }
            p.rect_filled(rr(6.2, 10.4, 9.8, 13.2), 0.6 * u, AMBER);
        }
        FileKind::Code => {
            page(GRAY);
            line(p, &[at(6.4, 5.2), at(4.4, 8.0), at(6.4, 10.8)], s(1.1, TEAL));
            line(p, &[at(9.6, 5.2), at(11.6, 8.0), at(9.6, 10.8)], s(1.1, TEAL));
        }
        FileKind::Shell => {
            p.rect_filled(rr(1.0, 2.5, 15.0, 13.5), 1.6 * u, Color32::from_gray(0x30));
            line(p, &[at(3.6, 5.6), at(6.2, 8.0), at(3.6, 10.4)], s(1.1, Color32::WHITE));
            line(p, &[at(7.6, 10.6), at(11.8, 10.6)], s(1.1, Color32::WHITE));
        }
        FileKind::Audio => {
            page(GRAY);
            line(p, &[at(9.6, 4.2), at(9.6, 11.0)], s(1.1, PURPLE));
            line(p, &[at(9.6, 4.2), at(11.8, 5.8)], s(1.1, PURPLE));
            p.circle_filled(at(7.8, 11.0), 2.0 * u, PURPLE);
        }
        FileKind::Video => {
            page(GRAY);
            p.add(Shape::convex_polygon(vec![at(6.0, 5.0), at(11.4, 8.0), at(6.0, 11.0)], PURPLE, Stroke::NONE));
        }
        FileKind::Text => {
            page(GRAY);
            rows(GRAY, &[4.4, 6.8, 9.2, 11.6]);
        }
    }
}

/// Desenha o ícone ocupando `r` (quadrado).
pub fn paint(p: &Painter, r: Rect, icon: Icon, c: Color32) {
    let u = r.width() / 16.0;
    let at = |x: f32, y: f32| pos2(r.left() + x * u, r.top() + y * u);
    let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let w = (1.3 * u).max(1.0);
    let tone = |color: Color32| {
        if c == crate::theme::disabled() {
            let gray = (u16::from(color.r()) + u16::from(color.g()) + u16::from(color.b())) / 3;
            lerp(Color32::from_gray(gray as u8), Color32::WHITE, 0.37)
        } else {
            color
        }
    };
    match icon {
        Icon::NewScript | Icon::NewLiveScript | Icon::GoToFile => {
            let paper = rr(2.6, 1.2, 12.5, 13.6);
            let outline = s(0.8, tone(GRAY));
            p.rect_filled(paper, 0.7 * u, Color32::WHITE);
            p.rect_stroke(paper, 0.7 * u, outline, egui::StrokeKind::Inside);
            line(p, &[at(4.4, 3.6), at(8.7, 3.6)], outline);
            line(p, &[at(4.4, 5.6), at(10.6, 5.6)], outline);
            if icon == Icon::NewLiveScript {
                p.rect_filled(rr(4.3, 7.1, 10.8, 11.5), 0.0, tone(PALE_BLUE));
                p.rect_stroke(rr(4.3, 7.1, 10.8, 11.5), 0.0, s(0.7, tone(BLUE)), egui::StrokeKind::Inside);
            } else {
                line(p, &[at(4.4, 8.5), at(10.6, 8.5)], outline);
                line(p, &[at(4.4, 10.6), at(8.5, 10.6)], outline);
            }
            if icon == Icon::GoToFile {
                p.add(Shape::convex_polygon(vec![at(0.6, 6.0), at(4.4, 6.0), at(4.4, 4.3),
                    at(8.1, 8.0), at(4.4, 11.5), at(4.4, 9.7), at(0.6, 9.7)],
                    tone(PALE_BLUE), s(0.8, tone(ICON_BLUE_OUTLINE))));
            } else {
                plus_badge(p, at(11.8, 11.7), 7.8 * u, tone(NEW_YELLOW), tone(FOLDER_OUTLINE));
            }
        }
        Icon::FindFiles => {
            paint(p, rr(5.0, 0.0, 16.0, 11.0), Icon::Folder, c);
            p.circle_filled(at(6.0, 9.1), 3.7 * u, Color32::WHITE);
            p.circle_stroke(at(6.0, 9.1), 3.7 * u, s(0.9, tone(GRAY)));
            line(p, &[at(8.8, 11.9), at(13.0, 15.6)], s(1.2, tone(GRAY)));
        }
        Icon::ImportData => {
            let tray = rr(1.1, 9.3, 14.9, 14.6);
            p.rect_filled(tray, 0.7, Color32::WHITE);
            p.rect_stroke(tray, 0.7, s(0.8, tone(GRAY)), egui::StrokeKind::Inside);
            p.add(Shape::convex_polygon(vec![at(4.2, 7.2), at(11.8, 7.2), at(8.0, 12.0)],
                tone(PALE_GREEN), s(0.8, tone(ICON_GREEN_OUTLINE))));
            p.add(Shape::closed_line(vec![at(4.2, 7.2), at(6.0, 7.2), at(6.0, 5.7),
                at(4.8, 3.8), at(2.9, 2.3), at(5.8, 1.2), at(8.8, 2.9), at(9.9, 5.7),
                at(9.9, 7.2), at(11.8, 7.2), at(8.0, 12.0)], s(0.8, tone(ICON_GREEN_OUTLINE))));
            p.add(Shape::convex_polygon(vec![at(3.5, 2.5), at(5.7, 1.5), at(8.4, 3.3),
                at(9.5, 7.7), at(6.4, 7.7), at(6.1, 5.7)], tone(PALE_GREEN), Stroke::NONE));
            p.circle_filled(at(12.4, 12.2), 0.9 * u, tone(ICON_GREEN_OUTLINE));
        }
        Icon::CleanData => {
            let tile = rr(1.2, 1.2, 14.8, 14.8);
            p.rect_filled(tile, 1.5 * u, Color32::WHITE);
            p.rect_stroke(tile, 1.5 * u, s(0.85, tone(ICON_RED_OUTLINE)), egui::StrokeKind::Inside);
            line(p, &[at(2.7, 10.5), at(4.0, 6.9), at(5.0, 11.0), at(6.4, 5.8), at(7.6, 10.7)],
                s(0.85, tone(ICON_RED_OUTLINE)));
            line(p, &[at(7.6, 10.7), at(9.3, 4.2), at(10.7, 3.4), at(12.1, 10.2), at(13.3, 8.4)],
                s(0.85, tone(ICON_BLUE_OUTLINE)));
        }
        Icon::SaveWorkspace | Icon::NewVariable | Icon::OpenVariable | Icon::ClearWorkspace => {
            variable_grid(p, rr(1.1, 1.2, 11.7, 12.1), tone(FOLDER_YELLOW), tone(ICON_BLUE_OUTLINE));
            match icon {
                Icon::SaveWorkspace => {
                    let disk = rr(7.5, 7.1, 14.9, 14.9);
                    p.rect_filled(disk, 0.6, tone(Color32::from_gray(205)));
                    p.rect_stroke(disk, 0.6, s(0.8, tone(GRAY)), egui::StrokeKind::Inside);
                    p.rect_filled(rr(9.0, 7.7, 13.5, 10.0), 0.0, Color32::WHITE);
                    p.rect_filled(rr(9.2, 11.6, 13.3, 14.6), 0.0, Color32::WHITE);
                    line(p, &[at(11.8, 12.1), at(11.8, 14.1)], s(0.7, tone(GRAY)));
                }
                Icon::NewVariable => plus_badge(p, at(11.5, 11.3), 8.0 * u,
                    tone(NEW_YELLOW), tone(FOLDER_OUTLINE)),
                Icon::OpenVariable => {
                    p.add(Shape::convex_polygon(vec![at(7.1, 12.5), at(12.7, 6.9),
                        at(15.1, 9.2), at(9.4, 14.8), at(6.0, 15.3)], tone(NEW_YELLOW), s(0.8, tone(FOLDER_OUTLINE))));
                    line(p, &[at(12.6, 7.5), at(14.5, 9.4)], s(1.0, tone(ICON_RED_OUTLINE)));
                }
                _ => paint_clear_badge(p, rr(6.6, 6.7, 15.2, 15.3), tone(PALE_BLUE), tone(ICON_BLUE_OUTLINE)),
            }
        }
        Icon::Favorites | Icon::ClearCommands => {
            let page = rr(1.0, 1.0, 12.2, 12.7);
            p.rect_filled(page, 0.8, Color32::WHITE);
            p.rect_stroke(page, 0.8, s(0.8, tone(GRAY)), egui::StrokeKind::Inside);
            line(p, &[at(3.1, 3.1), at(5.1, 4.8), at(3.1, 6.5)], s(0.8, tone(GRAY)));
            line(p, &[at(5.8, 6.6), at(8.6, 6.6)], s(0.8, tone(GRAY)));
            let badge = rr(6.2, 6.2, 15.1, 15.1);
            if icon == Icon::ClearCommands {
                paint_clear_badge(p, badge, tone(PALE_BLUE), tone(ICON_BLUE_OUTLINE));
            } else {
                p.rect_filled(badge, 0.6, Color32::WHITE);
                p.rect_stroke(badge, 0.6, s(0.8, tone(ICON_BLUE_OUTLINE)), egui::StrokeKind::Inside);
                paint(p, badge.shrink(0.35), Icon::Star, tone(BLUE));
            }
        }
        Icon::Parallel => {
            for x in [1.1, 5.0, 8.9, 12.8] {
                p.rect_filled(rr(x, 1.2, x + 2.5, 14.8), 0.0, tone(BLUE));
            }
        }
        Icon::Connections => {
            let page = rr(1.2, 2.4, 14.8, 13.5);
            p.rect_filled(page, 0.6, Color32::WHITE);
            p.rect_stroke(page, 0.6, s(0.8, tone(GRAY)), egui::StrokeKind::Inside);
            for (y, left, right) in [(6.0, 4.0, 11.4), (9.6, 11.4, 4.0)] {
                let shoulder = right + (left - right) * 0.27;
                line(p, &[at(left, y), at(right, y)], s(0.9, tone(ICON_BLUE_OUTLINE)));
                line(p, &[at(shoulder, y - 1.4), at(right, y), at(shoulder, y + 1.4)], s(0.8, tone(ICON_BLUE_OUTLINE)));
            }
        }
        Icon::SidebarFiles | Icon::SidebarHistory | Icon::SidebarFindFiles => {
            let ink = s(0.85, c);
            if icon == Icon::SidebarHistory {
                let panel = rr(0.9, 1.7, 13.1, 11.1);
                p.rect_stroke(panel, 0.5, ink, egui::StrokeKind::Inside);
                line(p, &[at(1.1, 4.2), at(12.8, 4.2)], ink);
                line(p, &[at(3.0, 5.7), at(4.8, 7.0), at(3.0, 8.3)], ink);
                line(p, &[at(5.3, 8.3), at(6.8, 8.3)], ink);
            } else {
                if icon == Icon::SidebarFiles {
                    p.rect_stroke(rr(2.0, 3.0, 11.2, 15.0), 0.7, ink, egui::StrokeKind::Inside);
                    p.rect_stroke(rr(3.4, 2.0, 12.6, 14.0), 0.7, ink, egui::StrokeKind::Inside);
                }
                let paper = [at(4.7, 1.0), at(10.0, 1.0), at(13.8, 4.2), at(13.8, 12.4), at(4.7, 12.4)];
                p.add(Shape::convex_polygon(paper.to_vec(), Color32::WHITE, ink));
                line(p, &[at(10.0, 1.0), at(10.0, 4.2), at(13.8, 4.2)], ink);
                for y in [5.8, 7.7, 9.6] {
                    line(p, &[at(6.1, y), at(11.9, y)], ink);
                }
            }
            if icon == Icon::SidebarHistory {
                let center = at(11.0, 11.0);
                p.circle_filled(center, 4.1 * u, crate::theme::bg());
                p.circle_stroke(center, 4.1 * u, ink);
                line(p, &[at(11.0, 8.3), center, at(12.9, 12.2)], ink);
            }
            if icon == Icon::SidebarFindFiles {
                let center = at(11.9, 10.1);
                p.circle_filled(center, 3.6 * u, crate::theme::bg());
                p.circle_stroke(center, 3.6 * u, ink);
                line(p, &[at(9.4, 12.7), at(6.1, 15.5)], s(1.1, c));
            }
        }
        Icon::SidebarWorkspace => {
            variable_grid(p, rr(1.0, 1.0, 15.0, 15.0), Color32::WHITE, c);
        }
        Icon::SidebarAddOns => {
            let ink = s(0.8, c);
            let fill = crate::theme::bg();
            for (x, y) in [(0.5, 8.2), (8.2, 8.2), (4.35, 3.3)] {
                let top = [at(x, y), at(x + 3.65, y - 2.0), at(x + 7.3, y), at(x + 3.65, y + 2.0)];
                let lower = [at(x, y), at(x + 3.65, y + 2.0), at(x + 7.3, y),
                    at(x + 7.3, y + 4.2), at(x + 3.65, y + 6.2), at(x, y + 4.2)];
                // Split the two lower faces so the central seam stays visible at sidebar size.
                p.add(Shape::convex_polygon(vec![lower[0], lower[1], lower[4], lower[5]], fill, ink));
                p.add(Shape::convex_polygon(vec![lower[1], lower[2], lower[3], lower[4]], fill, ink));
                p.add(Shape::convex_polygon(top.to_vec(), fill, ink));
            }
        }
        Icon::Script | Icon::NewFile => {
            let pts = vec![at(3.5, 1.5), at(10.0, 1.5), at(12.5, 4.0), at(12.5, 14.5), at(3.5, 14.5)];
            p.add(Shape::convex_polygon(pts.clone(), Color32::WHITE, Stroke::NONE));
            p.add(Shape::closed_line(pts, s(w, shade(BLUE, 0.15))));
            // canto dobrado, com sombra, como o pictograma de página do MATLAB
            p.add(Shape::convex_polygon(
                vec![at(10.0, 1.5), at(12.5, 4.0), at(10.0, 4.0)],
                PALE_BLUE,
                Stroke::NONE,
            ));
            line(p, &[at(10.0, 1.5), at(10.0, 4.0), at(12.5, 4.0)], s(w * 0.9, shade(BLUE, 0.15)));
            for y in [7.0, 9.5, 12.0] {
                line(p, &[at(5.5, y), at(10.5, y)], s(w * 0.8, c));
            }
            if icon == Icon::NewFile {
                p.circle_filled(at(12.5, 12.5), 3.4 * u, NEW_YELLOW);
                p.circle_stroke(at(12.5, 12.5), 3.4 * u, s(0.9, FOLDER_OUTLINE));
                line(p, &[at(12.5, 10.8), at(12.5, 14.2)], s(w, Color32::WHITE));
                line(p, &[at(10.8, 12.5), at(14.2, 12.5)], s(w, Color32::WHITE));
            }
        }
        Icon::Plus if c == AMBER => {
            let points = [(6.0, 1.5), (10.0, 1.5), (10.0, 6.0), (14.5, 6.0), (14.5, 10.0),
                (10.0, 10.0), (10.0, 14.5), (6.0, 14.5), (6.0, 10.0), (1.5, 10.0),
                (1.5, 6.0), (6.0, 6.0)];
            p.rect_filled(rr(6.0, 1.5, 10.0, 14.5), 0.0, NEW_YELLOW);
            p.rect_filled(rr(1.5, 6.0, 14.5, 10.0), 0.0, NEW_YELLOW);
            p.add(Shape::closed_line(points.into_iter().map(|(x, y)| at(x, y)).collect(), s(0.8, FOLDER_OUTLINE)));
        }
        Icon::Plus => {
            block(p, rr(6.0, 1.5, 10.0, 14.5), 0.8 * u, c);
            block(p, rr(1.5, 6.0, 14.5, 10.0), 0.8 * u, c);
        }
        Icon::RunTime => {
            p.add(Shape::convex_polygon(vec![at(5.8, 1.1), at(15.0, 6.5), at(5.8, 11.1)],
                tone(PALE_GREEN), s(0.85, tone(ICON_GREEN_OUTLINE))));
            p.circle_filled(at(5.8, 10.3), 4.7 * u, Color32::WHITE);
            p.circle_stroke(at(5.8, 10.3), 4.7 * u, s(0.85, tone(GRAY)));
            line(p, &[at(5.8, 7.1), at(5.8, 10.3), at(4.0, 12.1)], s(0.85, tone(GRAY)));
        }
        Icon::Star => {
            let ctr = at(8.0, 8.5);
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = std::f32::consts::PI * (i as f32) / 5.0 - std::f32::consts::FRAC_PI_2;
                    let rad = if i % 2 == 0 { 7.0 * u } else { 3.0 * u };
                    ctr + vec2(a.cos(), a.sin()) * rad
                })
                .collect();
            p.add(Shape::closed_line(pts.clone(), s(w, c)));
            p.add(Shape::convex_polygon(vec![pts[1], pts[3], pts[5], pts[7], pts[9]], c, Stroke::NONE));
            for i in (0..10).step_by(2) {
                p.add(Shape::convex_polygon(vec![pts[i], pts[(i + 1) % 10], pts[(i + 9) % 10]], c, Stroke::NONE));
            }
        }
        Icon::Folder | Icon::FolderOpen => {
            p.add(Shape::convex_polygon(
                vec![at(1.5, 3.2), at(6.2, 3.2), at(7.7, 5.0), at(14.5, 5.0), at(14.5, 13.8), at(1.5, 13.8)],
                FOLDER_YELLOW,
                s(0.8, FOLDER_OUTLINE),
            ));
            if icon == Icon::FolderOpen {
                p.add(Shape::convex_polygon(
                    vec![at(2.9, 7.4), at(15.4, 7.4), at(14.0, 13.8), at(1.5, 13.8)],
                    FOLDER_YELLOW,
                    s(0.8, FOLDER_OUTLINE),
                ));
            }
        }
        Icon::FolderUp | Icon::FolderBrowse => {
            let folder = if icon == Icon::FolderUp { Icon::Folder } else { Icon::FolderOpen };
            paint(p, rr(0.0, 3.0, 16.0, 17.0), folder, c);
            let (x, tip, tail, head) = if icon == Icon::FolderUp {
                (11.6, 0.8, 8.2, 4.5)
            } else {
                (8.3, 8.0, 0.8, 4.1)
            };
            line(p, &[at(x, tail), at(x, head)], s(w * 1.8, c));
            triangle(p, [at(x - 3.2, head), at(x, tip), at(x + 3.2, head)], c);
        }
        Icon::FolderCloud => {
            paint(p, rr(-0.4, -1.0, 14.4, 14.0), Icon::Folder, c);
            p.rect_filled(rr(5.0, 10.5, 15.5, 15.0), 2.0 * u, c);
            p.circle_filled(at(11.4, 9.7), 3.4 * u, c);
            p.circle_filled(at(7.3, 11.8), 2.4 * u, c);
        }
        Icon::Save => {
            block(p, rr(2.0, 2.0, 14.0, 14.0), 1.5 * u, c);
            // etiqueta branca de cima e gaveta de baixo, como no disquete
            p.rect_filled(rr(4.5, 2.0, 11.5, 6.5), 0.0, Color32::WHITE);
            p.rect_filled(rr(9.0, 2.8, 10.5, 5.8), 0.0, shade(c, 0.25));
            p.rect_filled(rr(4.2, 9.2, 11.8, 13.6), 0.6 * u, Color32::from_rgb(0xef, 0xf2, 0xf5));
            p.rect_stroke(rr(4.2, 9.2, 11.8, 13.6), 0.6 * u, s(0.9, shade(c, 0.35)), egui::StrokeKind::Inside);
            line(p, &[at(5.6, 11.0), at(10.4, 11.0)], s(0.9, Color32::from_gray(150)));
        }
        Icon::CommentLine | Icon::UncommentLine | Icon::WrapComment
        | Icon::SmartIndent | Icon::IndentMore | Icon::IndentLess => {
            let paper = rr(1.5, 1.2, 11.7, 14.8);
            p.rect_filled(paper, u, Color32::from_gray(251));
            p.rect_stroke(paper, u, s(0.9, shade(c, 0.35)), egui::StrokeKind::Inside);
            if matches!(icon, Icon::CommentLine | Icon::UncommentLine | Icon::WrapComment) {
                p.circle_stroke(at(4.5, 4.8), 1.05 * u, s(0.9, c));
                p.circle_stroke(at(8.6, 10.7), 1.05 * u, s(0.9, c));
                line(p, &[at(4.2, 11.5), at(9.0, 4.0)], s(1.1, c));
                if icon != Icon::CommentLine {
                    let badge = rr(9.3, 8.9, 15.6, 14.6);
                    p.rect_filled(badge, u, c);
                    line(p, &[at(14.4, 11.1), at(11.0, 11.1), at(11.0, 13.2), at(14.3, 13.2)], s(0.9, Color32::WHITE));
                    if icon == Icon::UncommentLine {
                        line(p, &[at(12.5, 9.8), at(11.0, 11.1), at(12.5, 12.3)], s(0.9, Color32::WHITE));
                    }
                }
            } else {
                for (x, y) in [(3.5, 4.1), (5.0, 6.7), (5.0, 9.3), (3.5, 11.9)] {
                    line(p, &[at(x, y), at(9.7, y)], s(0.9, c));
                }
                let (tail, tip) = if icon == Icon::IndentLess { (15.7, 9.0) } else { (9.0, 15.7) };
                let shoulder = tip + (tail - tip) * 0.43;
                let y = if icon == Icon::SmartIndent { 11.0 } else { 8.0 };
                line(p, &[at(tail, y), at(tip, y)], s(1.4, c));
                line(p, &[at(shoulder, y - 2.4), at(tip, y), at(shoulder, y + 2.4)], s(1.25, c));
                if icon == Icon::SmartIndent {
                    line(p, &[at(13.1, 2.5), at(13.1, 6.5)], s(1.1, c));
                    line(p, &[at(11.1, 4.5), at(15.1, 4.5)], s(1.1, c));
                }
            }
        }
        Icon::Search => {
            p.circle_stroke(at(6.8, 6.8), 4.3 * u, s(w * 1.2, c));
            line(p, &[at(10.0, 10.0), at(14.5, 14.5)], s(w * 1.8, c));
        }
        Icon::Database => {
            // Folha de dados com seta de entrada: mais reconhecível na faixa de ferramentas.
            p.rect_filled(rr(3.0, 1.5, 12.5, 14.5), 0.5 * u, Color32::WHITE);
            p.rect_stroke(rr(3.0, 1.5, 12.5, 14.5), 0.5 * u, s(0.8 * u, shade(BLUE, 0.25)), egui::StrokeKind::Inside);
            p.rect_filled(rr(3.5, 2.0, 12.0, 4.2), 0.0, BLUE);
            for y in [6.0, 8.5, 11.0, 13.0] {
                line(p, &[at(4.0, y), at(11.5, y)], s(0.65 * u, Color32::from_rgb(0x93, 0xb6, 0xce)));
            }
            for x in [6.5, 9.0] {
                line(p, &[at(x, 4.5), at(x, 13.5)], s(0.55 * u, Color32::from_rgb(0xb0, 0xc9, 0xd9)));
            }
            p.add(Shape::convex_polygon(vec![at(0.0, 7.0), at(3.0, 7.0), at(3.0, 5.5), at(6.5, 8.5), at(3.0, 11.5), at(3.0, 10.0), at(0.0, 10.0)], PALE_GREEN, s(0.5 * u, shade(GREEN, 0.3))));
        }
        Icon::Table => {
            p.rect_filled(rr(1.5, 3.0, 14.5, 13.5), 1.0 * u, Color32::WHITE);
            p.rect_filled(rr(1.5, 3.0, 14.5, 6.0), 1.0 * u, shine(c, 0.15));
            p.rect_stroke(rr(1.5, 3.0, 14.5, 13.5), 1.0 * u, s(w * 0.9, shade(c, 0.2)), egui::StrokeKind::Inside);
            line(p, &[at(1.5, 6.0), at(14.5, 6.0)], s(w * 0.7, shade(c, 0.2)));
            line(p, &[at(6.0, 3.0), at(6.0, 13.5)], s(w * 0.6, shade(c, 0.1)));
            line(p, &[at(10.5, 3.0), at(10.5, 13.5)], s(w * 0.6, shade(c, 0.1)));
            line(p, &[at(1.5, 9.7), at(14.5, 9.7)], s(w * 0.6, shade(c, 0.1)));
            for y in [7.6, 11.6] {
                for x in [3.8, 8.2, 12.4] {
                    p.circle_filled(at(x, y), 0.8 * u, shade(c, 0.05));
                }
            }
        }
        Icon::Play => {
            p.add(Shape::convex_polygon(
                vec![at(3.0, 1.4), at(14.2, 8.0), at(3.0, 14.6)],
                tone(PALE_GREEN), s(0.75 * u, tone(ICON_GREEN_OUTLINE)),
            ));
        }
        Icon::Print => {
            let edge = s(0.8 * u, tone(GRAY));
            for (rect, fill) in [
                (rr(3.4, 1.1, 12.6, 7.3), Color32::WHITE),
                (rr(1.0, 5.8, 15.0, 11.8), Color32::from_gray(230)),
                (rr(3.8, 9.1, 12.2, 15.0), Color32::WHITE),
            ] {
                p.rect(rect, 0.7 * u, fill, edge, egui::StrokeKind::Inside);
            }
            for y in [11.0, 13.0] {
                line(p, &[at(5.2, y), at(10.6, y)], edge);
            }
        }
        Icon::GoTo | Icon::StepOver => {
            let (fill, edge) = if c == crate::theme::disabled() {
                (Color32::from_rgb(0xde, 0xec, 0xf8), Color32::from_rgb(0xa6, 0xbd, 0xd9))
            } else { (PALE_BLUE, ICON_BLUE_OUTLINE) };
            let tail = if icon == Icon::GoTo { 1.2 } else { 4.8 };
            let points = [(tail, 5.9), (6.8, 5.9), (6.8, 2.0), (12.4, 8.0),
                (6.8, 14.0), (6.8, 10.1), (tail, 10.1)];
            let stroke = s(0.75 * u, edge);
            p.rect_filled(rr(tail, 5.9, 7.0, 10.1), 0.0, fill);
            triangle(p, [at(6.8, 2.0), at(12.4, 8.0), at(6.8, 14.0)], fill);
            p.add(Shape::closed_line(points.map(|(x, y)| at(x, y)).to_vec(), stroke));
            if icon == Icon::GoTo {
                p.rect(rr(13.7, 1.8, 15.4, 14.2), 0.4 * u, fill, stroke, egui::StrokeKind::Inside);
            } else {
                line(p, &[at(5.0, 10.0), at(2.5, 9.0), at(1.5, 6.8), at(2.2, 4.0), at(4.6, 2.7)], s(1.0 * u, edge));
            }
        }
        Icon::Bookmark => {
            let outline = vec![at(4.0, 1.2), at(12.0, 1.2), at(12.0, 14.7),
                at(8.0, 11.0), at(4.0, 14.7)];
            p.rect_filled(rr(4.0, 1.2, 12.0, 11.0), 0.0, tone(PALE_BLUE));
            triangle(p, [at(4.0, 10.9), at(8.0, 10.9), at(4.0, 14.7)], tone(PALE_BLUE));
            triangle(p, [at(8.0, 10.9), at(12.0, 10.9), at(12.0, 14.7)], tone(PALE_BLUE));
            p.add(Shape::closed_line(outline, s(0.8 * u, tone(ICON_BLUE_OUTLINE))));
        }
        Icon::Refactor | Icon::Debugger | Icon::RunSection => {
            paint(p, rr(3.0, -0.4, 16.0, 14.8), Icon::Script, c);
            match icon {
                Icon::Refactor => {
                    p.text(at(10.8, 6.4), egui::Align2::CENTER_CENTER, "ƒ",
                        egui::FontId::proportional(8.0 * u), tone(GRAY));
                    p.rect_filled(rr(0.9, 8.7, 4.8, 12.5), 0.0, tone(PALE_GREEN));
                    triangle(p, [at(4.6, 6.5), at(8.1, 10.6), at(4.6, 14.5)], tone(PALE_GREEN));
                    p.add(Shape::closed_line(vec![at(0.9, 8.7), at(4.6, 8.7), at(4.6, 6.5),
                        at(8.1, 10.6), at(4.6, 14.5), at(4.6, 12.5), at(0.9, 12.5)],
                        s(0.75 * u, tone(ICON_GREEN_OUTLINE))));
                }
                Icon::Debugger => {
                    let edge = Color32::from_rgb(0x90, 0x26, 0x22);
                    let fill = if c == crate::theme::disabled() { shine(PALE_RED, 0.40) } else { PALE_RED };
                    p.circle(at(4.7, 10.0), 3.5 * u, fill, s(0.8 * u, edge));
                }
                _ => paint(p, rr(-0.7, -0.8, 10.4, 10.3), Icon::Play, c),
            }
        }
        Icon::ClearBreakpoints | Icon::ToggleBreakpoint | Icon::EnableBreakpoint => {
            let paper = if icon == Icon::ClearBreakpoints { rr(1.0, 1.0, 12.4, 13.0) }
                else { rr(5.0, 1.0, 14.7, 14.7) };
            let edge = s(0.65 * u, Color32::from_gray(112));
            p.rect(paper, 0.6 * u, Color32::WHITE, edge, egui::StrokeKind::Inside);
            let gutter = paper.left() + 4.4 * u;
            p.vline(gutter, paper.y_range().shrink(u), s(0.55 * u, Color32::from_gray(155)));
            for (index, offset) in [2.4, 4.9, 7.4, 9.9].into_iter().enumerate() {
                let y = paper.top() + offset * u;
                let length = if index % 2 == 0 { 3.9 } else { 2.7 };
                p.hline(gutter + u..=gutter + u * (1.0 + length), y, s(0.65 * u, GRAY));
                if icon == Icon::ClearBreakpoints && index < 3 {
                    p.circle_filled(pos2(paper.left() + 2.3 * u, y), 0.85 * u, ICON_RED_OUTLINE);
                }
            }
            if icon == Icon::ClearBreakpoints {
                paint_clear_badge(p, rr(8.2, 9.0, 15.5, 15.4), PALE_BLUE, ICON_BLUE_OUTLINE);
            } else {
                let toggle = icon == Icon::ToggleBreakpoint;
                let fill = if toggle { Color32::from_rgb(0xf8, 0xd6, 0xd5) } else { Color32::from_gray(245) };
                let stroke = s(0.65 * u, if toggle { ICON_RED_OUTLINE } else { GRAY });
                p.circle(at(4.0, 9.8), 3.2 * u, fill, stroke);
                if !toggle {
                    line(p, &[at(2.3, 9.8), at(5.7, 9.8)], stroke);
                }
            }
        }
        Icon::Assistant => {
            for (x, y, size) in [(10.0, 6.7, 5.0), (4.5, 12.1, 2.5)] {
                let points = [(0.0,-1.0),(0.28,-0.28),(1.0,0.0),(0.28,0.28),
                    (0.0,1.0),(-0.28,0.28),(-1.0,0.0),(-0.28,-0.28)];
                p.add(Shape::closed_line(points.map(|(dx,dy)| at(x + dx * size, y + dy * size)).to_vec(),
                    s(0.8 * u, tone(ICON_BLUE_OUTLINE))));
            }
        }
        Icon::FixedPoint => {
            p.rect(rr(2.1, 1.4, 13.9, 14.7), 0.8 * u, Color32::WHITE,
                s(0.8 * u, tone(GRAY)), egui::StrokeKind::Inside);
            p.text(at(8.0, 8.0), egui::Align2::CENTER_CENTER, "fi",
                egui::FontId::proportional(9.0 * u), tone(ICON_BLUE_OUTLINE));
        }
        Icon::PlayStep => {
            triangle(p, [at(2.0, 3.0), at(10.0, 8.0), at(2.0, 13.0)], c);
            block(p, rr(11.0, 3.0, 13.4, 13.0), 0.6 * u, c);
        }
        Icon::PlayEnd => {
            triangle(p, [at(1.5, 3.0), at(7.5, 8.0), at(1.5, 13.0)], c);
            triangle(p, [at(7.0, 3.0), at(13.0, 8.0), at(7.0, 13.0)], c);
            block(p, rr(13.0, 3.0, 14.8, 13.0), 0.5 * u, c);
        }
        Icon::Stop => {
            let (fill, edge) = if c == crate::theme::disabled() {
                (Color32::from_rgb(0xf8, 0xd6, 0xd5), Color32::from_rgb(0xd1, 0xac, 0xaa))
            } else { (PALE_RED, ICON_RED_OUTLINE) };
            p.rect(rr(2.5, 2.5, 13.5, 13.5), 1.1 * u, fill, s(0.75 * u, edge), egui::StrokeKind::Inside);
        }
        Icon::AddOns => {
            for (x, y, front, edge) in [
                (1.0, 9.3, PALE_GREEN, ICON_GREEN_OUTLINE),
                (8.1, 9.3, PALE_RED, ICON_RED_OUTLINE),
                (4.55, 3.6, PALE_BLUE, ICON_BLUE_OUTLINE),
            ] {
                let border = s(0.75, tone(edge));
                p.add(Shape::convex_polygon(vec![at(x, y), at(x + 3.5, y - 2.0),
                    at(x + 7.0, y), at(x + 3.5, y + 2.0)], tone(shine(front, 0.2)), border));
                p.add(Shape::convex_polygon(vec![at(x, y), at(x + 3.5, y + 2.0),
                    at(x + 3.5, y + 6.2), at(x, y + 4.2)], tone(front), border));
                p.add(Shape::convex_polygon(vec![at(x + 3.5, y + 2.0), at(x + 7.0, y),
                    at(x + 7.0, y + 4.2), at(x + 3.5, y + 6.2)], tone(shade(front, 0.11)), border));
            }
        }
        Icon::Layout => {
            let window = rr(1.4, 1.4, 14.6, 14.6);
            let border = s(0.8, GRAY);
            p.rect_filled(window, u, Color32::WHITE);
            p.rect_filled(rr(1.4, 1.4, 14.6, 4.1), u, if c == BLUE { PALE_BLUE } else { shine(c, 0.55) });
            p.rect_stroke(window, u, border, egui::StrokeKind::Inside);
            line(p, &[at(1.4, 4.1), at(14.6, 4.1)], border);
            line(p, &[at(8.0, 4.1), at(8.0, 14.6)], border);
            line(p, &[at(1.4, 9.35), at(14.6, 9.35)], border);
        }
        Icon::PathTree => {
            paint(p, rr(4.0, 0.4, 16.0, 12.4), Icon::Folder, c);
            paint(p, rr(0.2, 3.7, 13.1, 16.6), Icon::FolderOpen, c);
        }
        Icon::Gear => {
            let center = at(8.0, 8.0);
            let fill = tone(Color32::from_gray(217));
            p.circle_filled(center, 5.7 * u, fill);
            let mut outline = Vec::with_capacity(32);
            for tooth in 0..8 {
                let angle = tooth as f32 * std::f32::consts::TAU / 8.0;
                let point = |offset: f32, radius: f32| center + Vec2::angled(angle + offset) * (u * radius);
                let corners = [point(-0.28, 5.45), point(-0.19, 7.25), point(0.19, 7.25), point(0.28, 5.45)];
                p.add(Shape::convex_polygon(corners.to_vec(), fill, Stroke::NONE));
                outline.extend(corners);
            }
            p.add(Shape::closed_line(outline, s(0.8, tone(GRAY))));
            p.circle_filled(center, 2.1 * u, Color32::WHITE);
            p.circle_stroke(center, 2.1 * u, s(0.8, tone(GRAY)));
        }
        Icon::Help => {
            let center = at(8.0, 8.0);
            let glyph = if c == BLUE { Color32::from_rgb(0x16, 0x56, 0xA7) } else { c };
            p.circle_filled(center, 7.0 * u, Color32::WHITE);
            p.circle_stroke(center, 7.0 * u, s(0.65 * u, c));
            p.text(at(8.0, 8.1), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(11.0 * u), glyph);
        }
        Icon::Cpu => {
            p.rect_filled(rr(3.5, 3.5, 12.5, 12.5), 1.0 * u, c);
            p.rect_filled(rr(6.0, 6.0, 10.0, 10.0), 0.5 * u, Color32::WHITE);
            for k in [5.5, 8.0, 10.5] {
                line(p, &[at(k, 1.0), at(k, 3.5)], s(w * 0.8, c));
                line(p, &[at(k, 12.5), at(k, 15.0)], s(w * 0.8, c));
                line(p, &[at(1.0, k), at(3.5, k)], s(w * 0.8, c));
                line(p, &[at(12.5, k), at(15.0, k)], s(w * 0.8, c));
            }
        }
        Icon::LineChart => {
            axes(p, &at, w);
            line(p, &[at(3.0, 11.8), at(5.2, 8.2), at(7.3, 10.0), at(10.0, 4.3), at(12.0, 6.2), at(14.0, 2.8)], s(w * 0.9, BLUE));
            for (x, y) in [(3.0,11.8),(5.2,8.2),(7.3,10.0),(10.0,4.3),(12.0,6.2),(14.0,2.8)] {
                p.circle_filled(at(x,y), 0.7 * u, BLUE);
            }
        }
        Icon::BarChart | Icon::Histogram => {
            axes(p, &at, w);
            let hs: &[f32] = if icon == Icon::Histogram { &[3.0, 6.5, 10.0, 7.5, 3.5] } else { &[5.0, 9.0, 6.5, 10.5] };
            let bw = 11.0 / hs.len() as f32;
            for (i, h) in hs.iter().enumerate() {
                let x0 = 3.0 + i as f32 * bw;
                let color = if icon == Icon::Histogram { BLUE } else { [BLUE, ORANGE, AMBER, PURPLE][i] };
                let bar = rr(x0 + 0.2, 13.5 - h, x0 + bw - if icon == Icon::Histogram { 0.1 } else { 0.7 }, 13.5);
                p.rect_filled(bar, 0.0, shine(color, 0.12));
                p.rect_stroke(bar, 0.0, s(0.65 * u, shade(color, 0.3)), egui::StrokeKind::Inside);
            }
        }
        Icon::Scatter => {
            axes(p, &at, w);
            for (x, y) in [(4.0,11.0),(5.5,8.7),(6.7,11.0),(8.2,6.4),(9.5,8.2),(11.0,4.4),(12.8,6.1),(13.3,2.8)] {
                p.circle_stroke(at(x,y), 1.0 * u, s(0.8 * u, BLUE));
            }
        }
        Icon::Pie => {
            let ctr = at(8.0, 8.0);
            let colors = [BLUE, ORANGE, AMBER, PURPLE];
            let angles = [-1.57f32, 0.45, 2.15, 3.65, 4.713];
            for k in 0..4 {
                let mut pts = vec![ctr];
                for i in 0..=16 {
                    let a = angles[k] + (angles[k+1] - angles[k]) * i as f32 / 16.0;
                    pts.push(ctr + vec2(a.cos(), a.sin()) * 6.2 * u);
                }
                p.add(Shape::convex_polygon(pts, colors[k], s(0.6 * u, Color32::WHITE)));
            }
        }
        Icon::Area => {
            axes(p, &at, w);
            p.add(Shape::convex_polygon(vec![at(3.0,13.5),at(3.0,11.0),at(5.0,9.0),at(7.0,10.0),at(9.5,6.0),at(12.0,7.0),at(14.0,3.5),at(14.0,13.5)], shine(BLUE, 0.48), s(0.7 * u, BLUE)));
        }
        Icon::Mountain => {
            // Superfície colorida com linhas de malha, em perspectiva.
            let rows = [
                [(2.0,9.0),(5.0,7.0),(8.0,6.2),(11.0,7.8),(14.0,9.0)],
                [(2.0,10.5),(5.0,8.4),(8.0,3.5),(11.0,8.0),(14.0,10.5)],
                [(2.0,12.0),(5.0,10.5),(8.0,8.0),(11.0,10.4),(14.0,12.0)],
                [(2.0,13.3),(5.0,12.6),(8.0,11.8),(11.0,12.5),(14.0,13.3)],
            ];
            let cols = [Color32::from_rgb(0x31,0x75,0xb7), Color32::from_rgb(0x31,0xb5,0xa0), Color32::from_rgb(0xe8,0xc5,0x45)];
            for j in 0..3 { for i in 0..4 {
                let point = |r: usize, c: usize| at(rows[r][c].0, rows[r][c].1);
                p.add(Shape::convex_polygon(vec![point(j,i),point(j,i+1),point(j+1,i+1),point(j+1,i)], cols[j], s(0.45 * u, Color32::from_gray(70))));
            }}
        }
        Icon::Contour => {
            for (rad, color) in [(6.0,BLUE),(4.3,TEAL),(2.7,AMBER),(1.2,ORANGE)] {
                p.circle_stroke(at(8.0,8.0), rad * u, s(0.9 * u, color));
            }
        }
        Icon::Heatmap => {
            let palette = [Color32::from_rgb(0x35,0x4a,0x9b), BLUE, TEAL, AMBER, ORANGE];
            for y in 0..4 { for x in 0..4 {
                let index = (x + 2*y + (x*y)%3) % 5;
                p.rect_filled(rr(2.0+x as f32*3.0,2.0+y as f32*3.0,4.8+x as f32*3.0,4.8+y as f32*3.0),0.0,palette[index]);
            }}
        }
        Icon::Section => {
            paint(p, r, Icon::Script, c);
            line(p, &[at(3.0, 7.5), at(12.6, 7.5)], s(0.9 * u, tone(ICON_BLUE_OUTLINE)));
        }
        Icon::Comment => {
            p.text(at(8.0, 8.0), egui::Align2::CENTER_CENTER, "#", egui::FontId::monospace(14.0 * u), c);
        }
        Icon::Indent => {
            for y in [3.0, 13.0] {
                line(p, &[at(2.0, y), at(14.0, y)], s(w * 0.8, GRAY));
            }
            for y in [6.3, 9.7] {
                line(p, &[at(7.0, y), at(14.0, y)], s(w * 0.8, GRAY));
            }
            p.add(Shape::convex_polygon(vec![at(2.0, 5.5), at(5.0, 8.0), at(2.0, 10.5)], c, Stroke::NONE));
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            p.circle_stroke(at(6.8, 6.8), 4.5 * u, s(w, c));
            line(p, &[at(10.0, 10.0), at(14.5, 14.5)], s(w * 1.6, c));
            line(p, &[at(4.8, 6.8), at(8.8, 6.8)], s(w, c));
            if icon == Icon::ZoomIn {
                line(p, &[at(6.8, 4.8), at(6.8, 8.8)], s(w, c));
            }
        }
        Icon::Reset => {
            let ctr = at(8.0, 8.5);
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = -0.6 + i as f32 * (std::f32::consts::TAU * 0.8) / 20.0;
                    ctr + vec2(a.cos(), a.sin()) * 5.5 * u
                })
                .collect();
            let end = pts[0];
            line(p, &pts, s(w * 1.2, c));
            p.add(Shape::convex_polygon(vec![end + vec2(-2.5 * u, -2.5 * u), end + vec2(2.5 * u, -2.0 * u), end + vec2(0.5 * u, 2.0 * u)], c, Stroke::NONE));
        }
        Icon::LineNumbers => {
            for (k, y) in [3.5f32, 8.0, 12.5].iter().enumerate() {
                p.text(at(3.5, *y), egui::Align2::CENTER_CENTER, format!("{}", k + 1), egui::FontId::monospace(5.0 * u), c);
                line(p, &[at(6.5, *y), at(14.5, *y)], s(w * 0.8, GRAY));
            }
        }
        Icon::ArrowLeft | Icon::ArrowRight => {
            let points = [(1.4, 8.0), (7.2, 2.2), (7.2, 5.9), (14.5, 5.9),
                (14.5, 10.1), (7.2, 10.1), (7.2, 13.8), (1.4, 8.0)];
            let outline = points.map(|(x, y)| at(if icon == Icon::ArrowLeft { x } else { 16.0 - x }, y));
            line(p, &outline, s(w, c));
        }
        Icon::Download => {
            // seta para baixo a entrar numa gaveta: instalar / obter mais
            line(p, &[at(8.0, 1.5), at(8.0, 9.8)], s(w * 1.4, c));
            triangle(p, [at(4.4, 7.6), at(11.6, 7.6), at(8.0, 11.6)], c);
            line(p, &[at(3.0, 11.2), at(3.0, 14.0), at(13.0, 14.0), at(13.0, 11.2)], s(w * 1.3, c));
        }
        Icon::ChevronDown => {
            // o "v" dos menus pendentes
            line(p, &[at(3.5, 6.0), at(8.0, 10.5), at(12.5, 6.0)], s(w * 1.4, c));
        }
        Icon::Terminal => {
            // janela escura do Command Window com o sinal `>` e o cursor
            block(p, rr(1.5, 2.5, 14.5, 13.5), 1.2 * u, Color32::from_rgb(0x3a, 0x42, 0x4c));
            p.rect_filled(rr(1.5, 2.5, 14.5, 4.6), 1.2 * u, Color32::from_rgb(0x5a, 0x64, 0x70));
            line(p, &[at(4.0, 6.4), at(6.4, 8.2), at(4.0, 10.0)], s(w * 1.1, Color32::from_rgb(0x9f, 0xd8, 0xf5)));
            line(p, &[at(8.0, 10.4), at(12.0, 10.4)], s(w * 1.1, Color32::WHITE));
        }
        Icon::Clock => {
            p.circle_filled(at(8.0, 8.0), 6.2 * u, Color32::from_rgb(0xf3, 0xf6, 0xf9));
            p.circle_stroke(at(8.0, 8.0), 6.2 * u, s(w * 1.1, c));
            p.circle_stroke(at(8.0, 8.0), 4.6 * u, s(0.6 * u, c.gamma_multiply(0.35)));
            line(p, &[at(8.0, 3.8), at(8.0, 5.0)], s(0.8 * u, c));
            line(p, &[at(8.0, 8.0), at(8.0, 4.9)], s(w, c));
            line(p, &[at(8.0, 8.0), at(10.9, 9.6)], s(w, c));
            p.circle_filled(at(8.0, 8.0), 0.8 * u, c);
        }
    }
}

fn axes(p: &Painter, at: &dyn Fn(f32, f32) -> Pos2, w: f32) {
    line(p, &[at(2.0, 1.5), at(2.0, 14.0), at(15.0, 14.0)], s(w * 0.8, Color32::from_gray(90)));
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Ícone como widget (só desenho, sem clique).
pub fn icon_widget(ui: &mut egui::Ui, icon: Icon, c: Color32, size: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    paint(ui.painter(), r, icon, c);
    resp
}

#[cfg(test)]
mod file_kind_tests {
    use super::FileKind;

    #[test]
    fn the_extension_picks_the_icon() {
        for (name, kind) in [
            ("print.PDF", FileKind::Pdf), ("a.b.m", FileKind::Matlab), ("x.jl", FileKind::Julia),
            ("dados.csv", FileKind::Table), ("foto.JPeG", FileKind::Image), ("fonte.tar.gz", FileKind::Archive),
            ("salva.fig", FileKind::Figure), ("octave-workspace", FileKind::Text), (".bashrc", FileKind::Text),
        ] {
            assert_eq!(FileKind::of(name), kind, "{name}");
        }
    }
}
