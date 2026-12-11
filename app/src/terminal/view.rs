// SPDX-License-Identifier: AGPL-3.0-or-later
//! Visão do terminal: desenho da grade, seleção, teclado e rolagem.
//!
//! Não conhece PTY nem `alacritty_terminal`. Trabalha sobre um retrato
//! [`wire::TerminalGrid`] e devolve pedidos [`wire::TerminalRequest`] ao motor.
//! Assim o mesmo código desenha no desktop (retrato direto da memória) e no
//! navegador (retrato vindo pelo socket, numa fase seguinte).

use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke, Vec2};
use wire::{
    TerminalAttributes, TerminalColor, TerminalCursorShape, TerminalGrid, TerminalModes, TerminalRequest,
    TerminalSelectionType, TerminalSide,
};

const BACKGROUND: Color32 = Color32::WHITE;
const FOREGROUND: Color32 = Color32::from_rgb(0x21, 0x21, 0x21);
const SELECTION: Color32 = Color32::from_rgb(0xb4, 0xde, 0xff);
/// Respiro interno da grade do terminal (desenho do componente), em pontos.
const PAD: f32 = 6.0;
/// Espessura dos traços de 1 px: cursor sem foco, sublinhado e riscado.
const HAIRLINE: f32 = 1.0;
/// Corpo do aviso de rolagem (`↑ N linhas`) no canto da grade.
const SCROLL_LABEL_PT: f32 = 11.0;
const ANSI: [(u8, u8, u8); 16] = [
    // R2026b, `--mw-ansiColor-*` do tema do desktop.
    (0x00, 0x00, 0x00), (0xb7, 0x31, 0x2c), (0x3b, 0xaa, 0x32), (0xa0, 0x52, 0x2d),
    (0x0c, 0x02, 0xaf), (0x85, 0x16, 0xd1), (0x00, 0xa3, 0xa3), (0xa6, 0xa6, 0xa6),
    (0x4c, 0x4c, 0x4c), (0xe1, 0x1b, 0x14), (0x94, 0xef, 0x84), (0xff, 0xe8, 0x64),
    (0x0e, 0x00, 0xff), (0xe9, 0x51, 0xb8), (0x6c, 0xf4, 0xff), (0xff, 0xff, 0xff),
];

/// O que a visão preparou num quadro: o `Response` do egui, a geometria e os pedidos ao motor.
pub struct Frame {
    pub response: Response,
    pub requests: Vec<TerminalRequest>,
    rect: Rect,
    origin: Pos2,
    cell: Vec2,
    font: FontId,
    focused: bool,
}

/// Estado próprio da visão: só o resto da rolagem suave. A seleção vive no motor, como no
/// `alacritty_terminal` original, para acompanhar o histórico.
#[derive(Default)]
pub struct TerminalView {
    scroll_rest: f32,
}

impl TerminalView {
    /// Prepara um quadro: layout, foco, teclado, seleção e rolagem. Devolve os pedidos ao motor
    /// para ele aplicar antes do desenho.
    pub fn interact(&mut self, ui: &mut egui::Ui, id: egui::Id, grid: &TerminalGrid, font_size: f32, take_focus: bool) -> Frame {
        let font = FontId::monospace(font_size);
        let (cell_w, cell_h) = ui.fonts_mut(|f| {
            let sample = f.layout_no_wrap("M".repeat(100), font.clone(), FOREGROUND);
            (sample.size().x / 100.0, f.row_height(&font))
        });
        let rect = ui.available_rect_before_wrap();
        ui.advance_cursor_after_rect(rect);
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let mut requests = Vec::new();
        let columns = (((rect.width() - 2.0 * PAD) / cell_w) as u16).max(2);
        let rows = (((rect.height() - PAD) / cell_h) as u16).max(1);
        if (columns, rows) != (grid.columns, grid.rows) {
            requests.push(TerminalRequest::Resize { columns, rows });
        }
        let origin = rect.min + vec2(PAD, PAD / 2.0);

        if take_focus || response.clicked() || response.drag_started() {
            response.request_focus();
        }
        let focused = response.has_focus();
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
            });
            // No navegador o agente de texto do eframe só recebe a composição (teclas mortas,
            // acentos e IME) quando existe um `IMEOutput`. O terminal também precisa dele.
            let at = pos2(
                origin.x + grid.cursor.column as f32 * cell_w,
                origin.y + grid.cursor.line.max(0) as f32 * cell_h,
            );
            ui.ctx().output_mut(|output| {
                output.ime = Some(egui::output::IMEOutput::new(
                    id,
                    1,
                    egui::IMEPurpose::Normal,
                    rect,
                    Rect::from_min_size(at, vec2(cell_w, cell_h)),
                ));
            });
            self.keyboard(ui, grid, &mut requests);
        }
        self.mouse(ui, &response, grid, origin, vec2(cell_w, cell_h), &mut requests);
        Frame { response, requests, rect, origin, cell: vec2(cell_w, cell_h), font, focused }
    }

    fn keyboard(&mut self, ui: &mut egui::Ui, grid: &TerminalGrid, requests: &mut Vec<TerminalRequest>) {
        let events = ui.input_mut(|i| {
            let (mine, others): (Vec<_>, Vec<_>) = std::mem::take(&mut i.events).into_iter().partition(|e| {
                matches!(e, egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Ime(_) | egui::Event::Key { .. })
            });
            i.events = others;
            mine
        });
        let shift = ui.input(|i| i.modifiers.shift);
        let alt_chord = events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if modifiers.alt && !modifiers.ctrl && letter(*key).is_some()));
        for event in events {
            match event {
                egui::Event::Text(t) if !alt_chord => self.input(t.into_bytes(), requests),
                egui::Event::Ime(egui::ImeEvent::Commit(t)) => self.input(t.into_bytes(), requests),
                egui::Event::Paste(t) => {
                    let bracketed = grid.modes.contains(TerminalModes::BRACKETED_PASTE);
                    self.input(paste_bytes(&t, bracketed), requests);
                }
                // o egui transforma Ctrl+C em "copiar": o motor copia a seleção ou interrompe
                egui::Event::Copy => requests.push(TerminalRequest::CopySelection { interrupt: !shift }),
                egui::Event::Cut => self.input(vec![0x18], requests),
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    if modifiers.shift && matches!(key, Key::PageUp | Key::PageDown) {
                        let lines = grid.rows as i32 * if key == Key::PageUp { 1 } else { -1 };
                        requests.push(TerminalRequest::Scroll { lines });
                        continue;
                    }
                    if let Some(bytes) = encode_key(key, modifiers, grid.modes.contains(TerminalModes::APP_CURSOR)) {
                        self.input(bytes, requests);
                    }
                }
                _ => {}
            }
        }
    }

    fn input(&mut self, bytes: Vec<u8>, requests: &mut Vec<TerminalRequest>) {
        requests.push(TerminalRequest::Input { bytes });
    }

    fn report(&self, bytes: Vec<u8>, requests: &mut Vec<TerminalRequest>) {
        requests.push(TerminalRequest::Report { bytes });
    }

    fn mouse(&mut self, ui: &egui::Ui, response: &Response, grid: &TerminalGrid, origin: Pos2, cell: Vec2, requests: &mut Vec<TerminalRequest>) {
        let (columns, rows) = (grid.columns, grid.rows);
        let locate = |p: Pos2| -> (i32, u16, TerminalSide) {
            let x = ((p.x - origin.x) / cell.x).max(0.0);
            let column = (x as usize).min(columns.saturating_sub(1) as usize) as u16;
            let row = (((p.y - origin.y) / cell.y).max(0.0) as usize).min(rows.saturating_sub(1) as usize);
            let side = if x.fract() < 0.5 { TerminalSide::Left } else { TerminalSide::Right };
            (row as i32 - grid.display_offset as i32, column, side)
        };
        let press = ui.input(|i| i.pointer.press_origin());
        if response.triple_clicked() || response.double_clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let (line, column, side) = locate(p);
                // duplo clique seleciona a palavra, triplo a linha: a expansão é do motor
                let kind = if response.triple_clicked() { TerminalSelectionType::Lines } else { TerminalSelectionType::Semantic };
                requests.push(TerminalRequest::StartSelection { kind, line, column, side });
            }
        } else if response.drag_started() {
            if let Some(p) = press {
                let (line, column, side) = locate(p);
                requests.push(TerminalRequest::StartSelection { kind: TerminalSelectionType::Simple, line, column, side });
            }
        } else if response.clicked() {
            requests.push(TerminalRequest::ClearSelection);
        }
        if response.dragged() {
            if let Some(p) = response.interact_pointer_pos() {
                let (line, column, side) = locate(p);
                requests.push(TerminalRequest::ExtendSelection { line, column, side });
            }
        }
        if !response.hovered() {
            return;
        }
        self.scroll_rest += ui.input(|i| i.smooth_scroll_delta.y) / cell.y;
        let lines = self.scroll_rest.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.scroll_rest -= lines as f32;
        let up = lines > 0;
        let modes = grid.modes;
        if modes.intersects(TerminalModes::MOUSE_MODE) && modes.contains(TerminalModes::SGR_MOUSE) {
            let (line, column, _) = response.hover_pos().map(locate).unwrap_or((0, 0, TerminalSide::Left));
            let row = line + grid.display_offset as i32;
            let report = format!("\x1b[<{};{};{}M", if up { 64 } else { 65 }, column + 1, row + 1);
            self.report(report.repeat(lines.unsigned_abs() as usize).into_bytes(), requests);
        } else if modes.contains(TerminalModes::ALT_SCREEN | TerminalModes::ALTERNATE_SCROLL) {
            let key = if up { Key::ArrowUp } else { Key::ArrowDown };
            let bytes = encode_key(key, Modifiers::NONE, modes.contains(TerminalModes::APP_CURSOR)).unwrap_or_default();
            self.report(bytes.repeat(lines.unsigned_abs() as usize), requests);
        } else {
            requests.push(TerminalRequest::Scroll { lines });
        }
    }

    /// Desenha a grade do retrato. As células selecionadas vêm marcadas pelo motor; o foco é desta visão.
    pub fn paint(&self, ui: &egui::Ui, grid: &TerminalGrid, frame: &Frame) {
        let painter = ui.painter().with_clip_rect(frame.rect);
        painter.rect_filled(frame.rect, 0.0, BACKGROUND);
        let show_cursor = grid.cursor.shape != TerminalCursorShape::Hidden;
        // trechos de mesma cor são desenhados juntos; fora do ASCII, caractere a caractere para não sair da grade
        let mut run: Option<(Pos2, Color32, String, usize)> = None;
        let flush = |run: &mut Option<(Pos2, Color32, String, usize)>| {
            if let Some((at, color, text, _)) = run.take() {
                painter.text(at, Align2::LEFT_TOP, text, frame.font.clone(), color);
            }
        };
        for row in 0..grid.rows {
            for column in 0..grid.columns {
                let Some(cell) = grid.cell(row, column) else { continue };
                if cell.attributes.contains(TerminalAttributes::WIDE_CHAR_SPACER) {
                    continue;
                }
                let at = frame.origin + vec2(column as f32 * frame.cell.x, row as f32 * frame.cell.y);
                let width = if cell.attributes.contains(TerminalAttributes::WIDE_CHAR) { 2.0 } else { 1.0 };
                let area = Rect::from_min_size(at, vec2(frame.cell.x * width, frame.cell.y));
                let bold = cell.attributes.contains(TerminalAttributes::BOLD);
                let mut fg = color(cell.fg, bold);
                let mut bg = color(cell.bg, false);
                if cell.attributes.contains(TerminalAttributes::DIM) {
                    fg = fg.lerp_to_gamma(BACKGROUND, 0.35);
                }
                if cell.attributes.contains(TerminalAttributes::INVERSE) {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if cell.selected {
                    bg = SELECTION;
                }
                let at_cursor = show_cursor && grid.cursor.line == row as i32 && grid.cursor.column == column;
                if at_cursor && frame.focused {
                    (fg, bg) = (BACKGROUND, FOREGROUND);
                }
                if bg != BACKGROUND {
                    painter.rect_filled(area, 0.0, bg);
                }
                if at_cursor && !frame.focused {
                    painter.rect_stroke(area, 0.0, Stroke::new(HAIRLINE, FOREGROUND), egui::StrokeKind::Inside);
                }
                if cell.attributes.contains(TerminalAttributes::UNDERLINE) {
                    painter.hline(area.x_range(), area.bottom() - 1.0, Stroke::new(HAIRLINE, fg));
                }
                if cell.attributes.contains(TerminalAttributes::STRIKEOUT) {
                    painter.hline(area.x_range(), area.center().y, Stroke::new(HAIRLINE, fg));
                }
                if cell.c == ' ' || cell.c == '\t' || cell.attributes.contains(TerminalAttributes::HIDDEN) {
                    flush(&mut run);
                    continue;
                }
                if cell.c.is_ascii() && cell.zerowidth.is_empty() {
                    match &mut run {
                        Some((start, col, text, next)) if start.y == at.y && *col == fg && *next == column as usize => {
                            text.push(cell.c);
                            *next += 1;
                        }
                        _ => {
                            flush(&mut run);
                            run = Some((at, fg, cell.c.to_string(), column as usize + 1));
                        }
                    }
                } else {
                    flush(&mut run);
                    let mut text = cell.c.to_string();
                    text.extend(cell.zerowidth.iter());
                    painter.text(at, Align2::LEFT_TOP, text, frame.font.clone(), fg);
                }
            }
        }
        flush(&mut run);
        if grid.display_offset > 0 {
            painter.text(
                pos2(frame.rect.right() - 8.0, frame.rect.top() + 4.0),
                Align2::RIGHT_TOP,
                format!("↑ {} linhas", grid.display_offset),
                FontId::proportional(SCROLL_LABEL_PT),
                Color32::from_rgb(0x64, 0x74, 0x8b),
            );
        }
    }
}

pub(crate) fn indexed(i: usize) -> Color32 {
    match i {
        0..=15 => {
            let (r, g, b) = ANSI[i];
            Color32::from_rgb(r, g, b)
        }
        16..=231 => {
            let n = i - 16;
            let level = |v: usize| if v == 0 { 0 } else { 55 + 40 * v as u8 };
            Color32::from_rgb(level(n / 36), level(n / 6 % 6), level(n % 6))
        }
        232..=255 => Color32::from_gray(8 + 10 * (i - 232) as u8),
        // `TerminalColor::BACKGROUND` é a cor nomeada 257
        257 => BACKGROUND,
        _ => FOREGROUND,
    }
}

fn color(c: TerminalColor, bold: bool) -> Color32 {
    match c {
        TerminalColor::Rgb { r, g, b } => Color32::from_rgb(r, g, b),
        TerminalColor::Indexed(i) => indexed(i as usize),
        TerminalColor::Named(n) => {
            let i = n as usize;
            match n {
                257 => BACKGROUND,
                _ if i < 8 && bold => indexed(i + 8),
                _ if i < 16 => indexed(i),
                _ => FOREGROUND,
            }
        }
    }
}

fn letter(key: Key) -> Option<u8> {
    let name = key.name().as_bytes();
    (name.len() == 1 && name[0].is_ascii_uppercase()).then(|| name[0])
}

pub(crate) fn paste_bytes(text: &str, bracketed: bool) -> Vec<u8> {
    if bracketed {
        // o texto colado não pode fechar o marcador por conta própria
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

/// Sequência de uma tecla no padrão xterm. Texto comum chega por `Event::Text` e não passa por aqui.
fn encode_key(key: Key, m: Modifiers, app_cursor: bool) -> Option<Vec<u8>> {
    let code = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.ctrl as u8;
    let arrow = |last: char| {
        if code > 1 {
            format!("\x1b[1;{code}{last}")
        } else if app_cursor {
            format!("\x1bO{last}")
        } else {
            format!("\x1b[{last}")
        }
    };
    let tilde = |n: u8| if code > 1 { format!("\x1b[{n};{code}~") } else { format!("\x1b[{n}~") };
    let function = |last: char| if code > 1 { format!("\x1b[1;{code}{last}") } else { format!("\x1bO{last}") };
    let alt = |b: &[u8]| if m.alt { [b"\x1b", b].concat() } else { b.to_vec() };
    let text = match key {
        Key::Enter => return Some(alt(b"\r")),
        Key::Backspace => return Some(alt(if m.ctrl { b"\x08" } else { b"\x7f" })),
        Key::Tab => return Some(if m.shift { b"\x1b[Z".to_vec() } else { b"\t".to_vec() }),
        Key::Escape => return Some(b"\x1b".to_vec()),
        Key::ArrowUp => arrow('A'),
        Key::ArrowDown => arrow('B'),
        Key::ArrowRight => arrow('C'),
        Key::ArrowLeft => arrow('D'),
        Key::Home => arrow('H'),
        Key::End => arrow('F'),
        Key::Insert => tilde(2),
        Key::Delete => tilde(3),
        Key::PageUp => tilde(5),
        Key::PageDown => tilde(6),
        Key::F1 => function('P'),
        Key::F2 => function('Q'),
        Key::F3 => function('R'),
        Key::F4 => function('S'),
        Key::F5 => tilde(15),
        Key::F6 => tilde(17),
        Key::F7 => tilde(18),
        Key::F8 => tilde(19),
        Key::F9 => tilde(20),
        Key::F10 => tilde(21),
        Key::F11 => tilde(23),
        Key::F12 => tilde(24),
        Key::Space if m.ctrl => return Some(vec![0]),
        Key::OpenBracket if m.ctrl => return Some(vec![0x1b]),
        Key::Backslash if m.ctrl => return Some(vec![0x1c]),
        Key::CloseBracket if m.ctrl => return Some(vec![0x1d]),
        _ => {
            let l = letter(key)?;
            if m.ctrl {
                return Some(alt(&[l - b'A' + 1]));
            }
            if m.alt {
                return Some(vec![0x1b, if m.shift { l } else { l.to_ascii_lowercase() }]);
            }
            return None;
        }
    };
    Some(text.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wire::TerminalCell;

    #[test]
    fn teclas_no_padrao_xterm() {
        let e = |k, m| encode_key(k, m, false).unwrap();
        assert_eq!(e(Key::ArrowUp, Modifiers::NONE), b"\x1b[A");
        assert_eq!(encode_key(Key::ArrowUp, Modifiers::NONE, true).unwrap(), b"\x1bOA");
        assert_eq!(e(Key::ArrowLeft, Modifiers::CTRL), b"\x1b[1;5D");
        assert_eq!(e(Key::R, Modifiers::CTRL), [0x12]);
        assert_eq!(e(Key::B, Modifiers::ALT), b"\x1bb");
        assert_eq!(e(Key::Delete, Modifiers::NONE), b"\x1b[3~");
        assert_eq!(e(Key::Tab, Modifiers::SHIFT), b"\x1b[Z");
        assert_eq!(encode_key(Key::A, Modifiers::NONE, false), None, "letra comum chega como texto");
    }

    #[test]
    fn colar_nao_escapa_do_marcador() {
        assert_eq!(paste_bytes("a\nb", false), b"a\rb");
        assert_eq!(paste_bytes("a\x1b[201~b", true), b"\x1b[200~a[201~b\x1b[201~");
    }

    fn grid(text: &str) -> TerminalGrid {
        let columns = text.lines().next().map_or(0, |line| line.chars().count()) as u16;
        let rows = text.lines().count() as u16;
        let mut cells = Vec::new();
        for line in text.lines() {
            for c in line.chars().chain(std::iter::repeat(' ')).take(columns as usize) {
                cells.push(TerminalCell { c, ..TerminalCell::default() });
            }
        }
        TerminalGrid {
            columns,
            rows,
            cells,
            cursor: wire::TerminalCursor::default(),
            history_size: 0,
            display_offset: 0,
            modes: TerminalModes::empty(),
        }
    }

    fn run(ctx: &egui::Context, view: &mut TerminalView, grid: &TerminalGrid, events: Vec<egui::Event>, modifiers: Modifiers, focus: bool) -> Vec<TerminalRequest> {
        // `RawInput::modifiers` saiu no 0.37: o estado dos modificadores vem dos eventos.
        // Para o teste continuar a exercitar Shift, um evento de tecla carrega os modificadores.
        let mut events = events;
        // No 0.37 o estado dos modificadores chega por `Event::ModifiersChanged`, e ele
        // persiste entre passos: cada passo do teste declara o seu.
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0))),
            events,
            ..Default::default()
        };
        let mut requests = Vec::new();
        let _ = crate::test_run_frame(&ctx, input, |ui|{
            egui::CentralPanel::default().show(ui, |ui| {
                let frame = view.interact(ui, egui::Id::new("terminal-da-visao"), grid, 13.0, focus);
                requests = frame.requests.clone();
                view.paint(ui, grid, &frame);
            });
        });
        requests
    }

    #[test]
    fn ctrl_c_vira_pedido_de_copia_e_o_shift_evita_interromper() {
        let ctx = egui::Context::default();
        let grid = grid("alfa beta\nsegunda linha");
        let mut view = TerminalView::default();
        run(&ctx, &mut view, &grid, vec![], Modifiers::NONE, true);
        let copy = |ctx: &egui::Context, view: &mut TerminalView, modifiers| {
            run(ctx, view, &grid, vec![egui::Event::Copy], modifiers, false)
                .into_iter()
                .find(|r| matches!(r, TerminalRequest::CopySelection { .. }))
                .expect("pedido de cópia")
        };
        assert_eq!(copy(&ctx, &mut view, Modifiers { shift: true, ..Default::default() }), TerminalRequest::CopySelection { interrupt: false });
        assert_eq!(copy(&ctx, &mut view, Modifiers::NONE), TerminalRequest::CopySelection { interrupt: true });
    }

    #[test]
    fn arrastar_pede_selecao_simples_ao_motor() {
        let ctx = egui::Context::default();
        let grid = grid("alfa beta\nsegunda linha");
        let mut view = TerminalView::default();
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let (a, b) = (pos2(20.0, 20.0), pos2(180.0, 20.0));
        let mut requests = Vec::new();
        for events in [
            vec![],
            vec![egui::Event::PointerMoved(a)],
            vec![button(a, true)],
            vec![egui::Event::PointerMoved(b)],
            vec![button(b, false)],
        ] {
            // o conteúdo da grade não entra na decisão do arrasto
            requests.extend(run(&ctx, &mut view, &grid, events, Modifiers::NONE, true));
        }
        assert!(
            requests.iter().any(|r| matches!(r, TerminalRequest::StartSelection { kind: TerminalSelectionType::Simple, .. })),
            "sem começo de seleção: {requests:?}"
        );
        assert!(requests.iter().any(|r| matches!(r, TerminalRequest::ExtendSelection { .. })), "sem extensão: {requests:?}");
    }

    #[test]
    fn a_visao_desenha_um_retrato_sem_motor() {
        let grid = grid("alfa beta\nsegunda linha");
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 200.0))),
            ..Default::default()
        };
        let _ = crate::test_run_frame(&ctx, input, |ui|{
            egui::CentralPanel::default().show(ui, |ui| {
                let mut view = TerminalView::default();
                let frame = view.interact(ui, egui::Id::new("terminal-sem-motor"), &grid, 13.0, true);
                view.paint(ui, &grid, &frame);
            });
        });
    }
}
