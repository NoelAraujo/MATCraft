// SPDX-License-Identifier: AGPL-3.0-or-later
//! Peças visuais reutilizadas: botões do ribbon, cabeçalhos de painel, itens de menu.

use crate::icons::{self, Icon};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Rect, Response, Sense, Stroke, StrokeKind, Ui};


/// Botão grande do ribbon: ícone em cima, rótulo (até 2 linhas) embaixo e, opcional, a seta ▾.
pub fn large_button(ui: &mut Ui, label: &str, icon: Icon, color: Color32, enabled: bool, arrow: bool, active: bool) -> Response {
    ribbon_button(ui, label, icon, color, enabled, arrow, active, false).0
}

pub fn split_button(ui: &mut Ui, label: &str, icon: Icon, color: Color32, enabled: bool, menu_open: bool) -> (Response, Response) {
    let (primary, menu) = ribbon_button(ui, label, icon, color, enabled, true, menu_open, true);
    (primary, menu.expect("split button has a menu area"))
}

fn ribbon_button(ui: &mut Ui, label: &str, icon: Icon, color: Color32, enabled: bool, arrow: bool, active: bool, split: bool) -> (Response, Option<Response>) {
    let font = FontId::proportional(11.5);
    let lines: Vec<&str> = label.split('\n').collect();
    let tw = lines
        .iter()
        .map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), crate::theme::text()).size().x)
        .fold(0.0f32, f32::max);
    let padding = ui.spacing().button_padding.x;
    let w = (tw + 2.0 * padding).max(34.0 + 2.0 * padding);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(w, 74.0), if split { Sense::hover() } else { sense });
    let split_y = rect.top() + 33.0;
    let primary_rect = Rect::from_min_max(rect.min, pos2(rect.right(), split_y));
    let arrow_rect = Rect::from_min_max(pos2(rect.left(), split_y), rect.max);
    let (resp, menu) = if split {
        (ui.interact(primary_rect, response.id.with("primary"), sense),
            Some(ui.interact(arrow_rect, response.id.with("menu"), sense)))
    } else {
        (response, None)
    };
    let p = ui.painter();
    let menu_hovered = menu.as_ref().is_some_and(Response::hovered);
    if enabled && (resp.hovered() || menu_hovered || active) {
        if split {
            if resp.hovered() {
                p.rect_filled(primary_rect, 2.0, crate::theme::hover());
            }
            if menu_hovered || active {
                p.rect_filled(arrow_rect, 2.0, if active { crate::theme::select() } else { crate::theme::hover() });
            }
            p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, crate::theme::border()), StrokeKind::Inside);
        } else {
            p.rect(rect, CornerRadius::same(3), if active { crate::theme::select() } else { crate::theme::hover() }, Stroke::new(1.0_f32, crate::theme::context_blue()), StrokeKind::Inside);
        }
    }
    if arrow && enabled && (resp.hovered() || menu_hovered) {
        p.line_segment([pos2(rect.left() + 2.0, split_y), pos2(rect.right() - 2.0, split_y)],
            Stroke::new(1.0_f32, crate::theme::border()));
    }
    let ir = Rect::from_center_size(pos2(rect.center().x, rect.top() + 18.0), vec2(26.0, 26.0));
    icons::paint(p, ir, icon, if enabled { color } else { crate::theme::disabled() });
    let tc = if enabled { crate::theme::text() } else { crate::theme::disabled() };
    let mut y = rect.top() + 36.0;
    for l in &lines {
        p.text(pos2(rect.center().x, y), Align2::CENTER_TOP, *l, font.clone(), tc);
        y += 13.0;
    }
    if arrow {
        caret(p, pos2(rect.center().x, y + 4.0), tc);
    }
    if !enabled {
        return (resp.on_hover_text(format!("{} — ainda não implementado", label.replace('\n', " "))), menu);
    }
    (resp, menu)
}

/// Botão pequeno do ribbon (empilhados de 3 em 3).
pub fn small_button(ui: &mut Ui, label: &str, icon: Icon, color: Color32, enabled: bool, arrow: bool) -> Response {
    small_ribbon_button(ui, label, icon, color, enabled, arrow, false, false).0
}

pub fn small_split_button(
    ui: &mut Ui, label: &str, icon: Icon, color: Color32, enabled: bool, menu_open: bool,
) -> (Response, Response) {
    let (primary, menu) = small_ribbon_button(ui, label, icon, color, enabled, true, true, menu_open);
    (primary, menu.expect("split button has a menu area"))
}

fn small_ribbon_button(
    ui: &mut Ui, label: &str, icon: Icon, color: Color32, enabled: bool, arrow: bool,
    split: bool, menu_open: bool,
) -> (Response, Option<Response>) {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), crate::theme::text());
    let w = galley.size().x + 28.0 + if arrow { 12.0 } else { 0.0 };
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(w, 22.0), if split { Sense::hover() } else { sense });
    let menu_start = rect.right() - 14.0;
    let (resp, menu) = if split {
        (ui.interact(rect.with_max_x(menu_start), response.id.with("primary"), sense),
            Some(ui.interact(rect.with_min_x(menu_start), response.id.with("menu"), sense)))
    } else {
        (response, None)
    };
    let p = ui.painter();
    if enabled && (resp.hovered() || menu_open || menu.as_ref().is_some_and(Response::hovered)) {
        p.rect(rect, CornerRadius::same(3), if menu_open { crate::theme::select() } else { crate::theme::hover() },
            Stroke::new(1.0_f32, crate::theme::context_blue()), StrokeKind::Inside);
        if split {
            p.vline(menu_start, rect.y_range().shrink(1.0), Stroke::new(1.0_f32, crate::theme::border()));
        }
    }
    icons::paint(p, Rect::from_min_size(pos2(rect.left() + 4.0, rect.center().y - 8.0), vec2(16.0, 16.0)), icon, if enabled { color } else { crate::theme::disabled() });
    let tc = if enabled { crate::theme::text() } else { crate::theme::disabled() };
    p.text(pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, label, font, tc);
    if arrow {
        caret(p, pos2(rect.right() - 6.0, rect.center().y), tc);
    }
    if !enabled {
        return (resp.on_hover_text(format!("{label} — ainda não implementado")), menu);
    }
    (resp, menu)
}

/// Grupo do ribbon: conteúdo em linha e o título em maiúsculas embaixo, com divisória à direita.
pub fn ribbon_group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    paint_ribbon_group(ui, title, false, add);
}

pub fn main_ribbon_group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    paint_ribbon_group(ui, title, true, add);
}

fn paint_ribbon_group(ui: &mut Ui, title: &str, compact: bool, add: impl FnOnce(&mut Ui)) {
    let title_font = FontId::new(if compact { 11.0 } else { 10.0 }, egui::FontFamily::Proportional);
    let title = ui.painter().layout_no_wrap(title.to_uppercase(), title_font, crate::theme::text());
    let r = ui
        .vertical(|ui| {
            if compact {
                ui.set_min_width(title.size().x + 4.0);
            }
            ui.set_min_height(if compact { 88.0 } else { 92.0 });
            ui.horizontal(|ui| {
                if compact {
                    ui.spacing_mut().button_padding.x = 4.0;
                }
                ui.spacing_mut().item_spacing.x = if compact { 3.0 } else { 2.0 };
                ui.set_min_height(74.0);
                add(ui);
            });
            ui.add_space(1.0);
        })
        .response;
    let rect = r.rect;
    let p = ui.painter();
    let title_inset = if compact { 3.0 } else { 2.0 };
    let title_rect = Align2::CENTER_BOTTOM.anchor_size(pos2(rect.center().x, rect.bottom() - title_inset), title.size());
    p.galley(title_rect.min, title, crate::theme::text());
    ui.add_space(if compact { 2.0 } else { 4.0 });
    let x = ui.cursor().left();
    let inset = if compact { 5.0 } else { 2.0 };
    ui.painter().line_segment([pos2(x, rect.top() + inset), pos2(x, rect.bottom() - inset)], Stroke::new(1.0_f32, crate::theme::border()));
    ui.add_space(if compact { 3.0 } else { 5.0 });
}

/// Pilha vertical de botões pequenos.
pub fn stack(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.add_space(2.0);
        add(ui);
    });
}

pub fn main_ribbon_stack(ui: &mut Ui, rows: usize, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        if rows == 2 {
            ui.add_space(10.0);
        }
        add(ui);
    });
}

pub const PANEL_HEADER_HEIGHT: f32 = 22.0;

/// Desenha o cabeçalho e deixa uma área separada para os botões à direita.
pub fn panel_header_with_icon(
    ui: &mut Ui,
    icon: crate::icons::Icon,
    title: &str,
    controls_width: f32,
    on_hover: bool,
    accent: bool,
) -> (Rect, Response) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), PANEL_HEADER_HEIGHT), Sense::hover());
    let title_rect = rect.with_max_x((rect.right() - controls_width).max(rect.left()));
    let response = ui.interact(title_rect, ui.id().with(("panel_title", title)), Sense::click_and_drag());
    if on_hover && !ui.rect_contains_pointer(rect) && !response.context_menu_opened() {
        return (rect, response);
    }
    let painter = ui.painter();
    let fill = if accent { crate::theme::header_blue() } else { Color32::WHITE };
    let text = if accent { Color32::WHITE } else { crate::theme::text() };
    painter.rect_filled(rect, CornerRadius::ZERO, fill);
    painter.line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(1.0_f32, crate::theme::border()));
    crate::icons::paint(painter, Rect::from_center_size(pos2(rect.left() + 15.0, rect.center().y), vec2(14.0, 14.0)), icon, text);
    painter.with_clip_rect(title_rect).text(
        pos2(rect.left() + 28.0, rect.center().y), Align2::LEFT_CENTER, title, FontId::proportional(12.5), text,
    );
    (rect, response)
}

/// Cabeçalho permanente com o título, o botão de menu e o resultado do botão de fechar.
pub fn panel_header(
    ui: &mut Ui,
    icon: crate::icons::Icon,
    title: &str,
    accent: bool,
    close_tooltip: Option<&str>,
) -> (Response, Response, bool) {
    const CONTROL_WIDTH: f32 = PANEL_HEADER_HEIGHT;
    let close_tooltip = close_tooltip.filter(|_| ui.available_width() >= 110.0);
    let controls_width = if close_tooltip.is_some() { 2.0 * CONTROL_WIDTH } else { CONTROL_WIDTH };
    let (rect, title_response) = panel_header_with_icon(ui, icon, title, controls_width, false, accent);
    let text = if accent { Color32::WHITE } else { crate::theme::text() };
    let hover = if accent { crate::theme::context_blue() } else { crate::theme::hover() };
    let control = |offset: f32, label: &str| {
        let right = rect.right() - offset;
        let bounds = rect.with_min_x((right - CONTROL_WIDTH).max(rect.left())).with_max_x(right);
        let response = ui.interact(bounds, ui.scope_id().with(("panel_header_control", title, label)), Sense::click());
        if response.hovered() {
            ui.painter().rect_filled(bounds, CornerRadius::ZERO, hover);
        }
        response
    };

    let more = control(0.0, "menu").on_hover_text(format!("{title} menu"));
    for offset in [-3.0, 0.0, 3.0] {
        ui.painter().circle_filled(more.rect.center() + vec2(0.0, offset), 0.9, text);
    }
    let closed = close_tooltip.is_some_and(|tooltip| {
        let close = control(CONTROL_WIDTH, "close").on_hover_text(tooltip);
        ui.painter().text(close.rect.center(), Align2::CENTER_CENTER, "×", FontId::proportional(15.0), text);
        close.clicked()
    });
    (title_response, more, closed)
}

/// Moldura branca com borda, usada em cada painel.
pub fn panel_frame() -> egui::Frame {
    egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, crate::theme::border())).inner_margin(egui::Margin::ZERO)
}

/// Item de menu: marca opcional, rótulo e atalho.
pub fn menu_item(ui: &mut Ui, label: &str, shortcut: &str, check: bool, enabled: bool, dot: Option<Color32>) -> Response {
    let font = FontId::proportional(12.5);
    let w = ui.available_width().max(220.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 24.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(rect, CornerRadius::same(2), crate::theme::hover());
    }
    let tc = if enabled { crate::theme::text() } else { crate::theme::disabled() };
    if check {
        let c = pos2(rect.left() + 12.0, rect.center().y);
        p.line(vec![c + vec2(-4.0, 0.0), c + vec2(-1.0, 3.5), c + vec2(4.5, -4.0)], Stroke::new(1.8_f32, icons::BLUE));
    }
    let mut x = rect.left() + 26.0;
    if let Some(c) = dot {
        p.circle_filled(pos2(x + 4.0, rect.center().y), 4.0, c);
        x += 14.0;
    }
    let label_right = if shortcut.is_empty() {
        rect.right() - 8.0
    } else {
        let width = p.layout_no_wrap(shortcut.to_owned(), FontId::proportional(11.5), crate::theme::muted()).size().x;
        rect.right() - width - 16.0
    };
    p.with_clip_rect(rect.with_max_x(label_right))
        .text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, font, tc);
    let resp = if p.layout_no_wrap(label.to_owned(), FontId::proportional(12.5), tc).size().x > label_right - x {
        resp.on_hover_text(label)
    } else {
        resp
    };
    if !shortcut.is_empty() {
        p.text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, shortcut, FontId::proportional(11.5), crate::theme::muted());
    }
    resp
}

pub fn menu_header(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().max(220.0), 22.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, crate::theme::bg());
    ui.painter().text(pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, text.to_uppercase(), FontId::proportional(10.5), crate::theme::muted());
}

pub fn human_size(b: u64) -> String {
    match b {
        0..=1023 => format!("{b} B"),
        1024..=1_048_575 => format!("{:.1} KB", b as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", b as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", b as f64 / 1_073_741_824.0),
    }
}

/// Pequeno triângulo para baixo (seta de menu).
pub fn caret(p: &egui::Painter, c: egui::Pos2, col: Color32) {
    p.add(egui::Shape::convex_polygon(vec![c + vec2(-3.5, -2.0), c + vec2(3.5, -2.0), c + vec2(0.0, 2.5)], col, Stroke::NONE));
}
