// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motor do terminal: PTY, interpretador de sequências do `alacritty_terminal` e o retrato
//! da grade. Só compila no nativo; a visão em `view.rs` é que desenha os dois alvos.

use super::view::{indexed, paste_bytes, TerminalView};
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{Color, CursorShape, Rgb};
use eframe::egui;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wire::{
    TerminalAttributes, TerminalCell, TerminalColor, TerminalCursor, TerminalCursorShape, TerminalGrid, TerminalModes,
    TerminalRequest, TerminalResponse, TerminalSelectionType, TerminalSide,
};

/// O que rodar no PTY.
pub struct Command {
    /// `None`: o shell padrão do sistema.
    pub program: Option<(String, Vec<String>)>,
    pub cwd: Option<std::path::PathBuf>,
    pub env: Vec<(String, String)>,
}

#[derive(Clone, Default)]
struct Shared {
    sender: Arc<OnceLock<EventLoopSender>>,
    repaint: Arc<OnceLock<egui::Context>>,
    exited: Arc<Mutex<Option<i32>>>,
    size: Arc<Mutex<(u16, u16)>>,
    /// A grade mudou desde o último retrato.
    dirty: Arc<AtomicBool>,
}

impl Shared {
    fn send(&self, bytes: Vec<u8>) {
        if let Some(s) = self.sender.get() {
            let _ = s.send(Msg::Input(bytes.into()));
        }
    }

    fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
}

impl EventListener for Shared {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(s) => self.send(s.into_bytes()),
            Event::ColorRequest(index, format) => {
                let c = indexed(index);
                self.send(format(Rgb { r: c.r(), g: c.g(), b: c.b() }).into_bytes());
            }
            Event::TextAreaSizeRequest(format) => {
                let (cols, rows) = *self.size.lock().unwrap();
                self.send(format(window_size(cols, rows)).into_bytes());
            }
            Event::ChildExit(status) => *self.exited.lock().unwrap() = Some(status.code().unwrap_or(-1)),
            // a área de transferência (OSC 52) fica de fora: um programa no terminal não escreve nela sozinho
            _ => {}
        }
        // o retrato é refeito quando a visão pedir; nada de copiar a grade em cada evento
        self.mark_dirty();
        if let Some(ctx) = self.repaint.get() {
            ctx.request_repaint();
        }
    }
}

struct Size(usize, usize);
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }
    fn screen_lines(&self) -> usize {
        self.1
    }
    fn columns(&self) -> usize {
        self.0
    }
}

fn window_size(cols: u16, rows: u16) -> WindowSize {
    WindowSize { num_lines: rows, num_cols: cols, cell_width: 8, cell_height: 16 }
}

pub struct Terminal {
    uid: u64,
    term: Arc<FairMutex<Term<Shared>>>,
    shared: Shared,
    reader: Option<std::thread::JoinHandle<()>>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pid: u32,
    view: TerminalView,
    /// Último retrato. Só é refeito quando `Shared::dirty` está ligado.
    snapshot: TerminalGrid,
}

impl Terminal {
    pub fn spawn(ctx: &egui::Context, command: Command) -> std::io::Result<Terminal> {
        let terminal = Terminal::spawn_detached(command)?;
        let _ = terminal.shared.repaint.set(ctx.clone());
        Ok(terminal)
    }

    /// Sem janela para repintar: o servidor abre o console do kernel por aqui.
    pub fn spawn_detached(command: Command) -> std::io::Result<Terminal> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let (cols, rows) = (100u16, 24u16);
        let mut env: std::collections::HashMap<String, String> = command.env.into_iter().collect();
        env.entry("TERM".into()).or_insert_with(|| "xterm-256color".into());
        env.entry("COLORTERM".into()).or_insert_with(|| "truecolor".into());
        let options = tty::Options {
            shell: command.program.map(|(p, a)| tty::Shell::new(p, a)),
            working_directory: command.cwd,
            drain_on_exit: true,
            env,
            ..Default::default()
        };
        let pty = tty::new(&options, window_size(cols, rows), 0)?;
        #[cfg(unix)]
        let pid = pty.child().id();
        #[cfg(not(unix))]
        let pid = 0;
        let shared = Shared::default();
        *shared.size.lock().unwrap() = (cols, rows);
        let term = Arc::new(FairMutex::new(Term::new(Config::default(), &Size(cols as usize, rows as usize), shared.clone())));
        let event_loop = EventLoop::new(term.clone(), shared.clone(), pty, true, false)?;
        let _ = shared.sender.set(event_loop.channel());
        let io = event_loop.spawn();
        // o `Pty` é destruído (SIGHUP + wait) quando este fio termina
        let reader = std::thread::spawn(move || drop(io.join()));
        shared.mark_dirty();
        let mut terminal = Terminal {
            uid: NEXT.fetch_add(1, Ordering::Relaxed),
            term,
            shared,
            reader: Some(reader),
            pid,
            view: TerminalView::default(),
            snapshot: TerminalGrid::default(),
        };
        terminal.refresh_grid();
        Ok(terminal)
    }

    pub fn id(&self) -> egui::Id {
        egui::Id::new(("matcraft_terminal", self.uid))
    }

    /// Código de saída, quando o processo já terminou.
    pub fn exited(&self) -> Option<i32> {
        *self.shared.exited.lock().unwrap()
    }

    /// Aplica os pedidos da visão e devolve as respostas. O servidor usa este caminho: sem janela,
    /// quem manda os pedidos é o navegador.
    pub fn handle_requests(&mut self, requests: Vec<TerminalRequest>) -> Vec<TerminalResponse> {
        let responses = self.apply(requests);
        self.refresh_grid();
        responses
    }

    /// Retrato atualizado; só é refeito quando a grade mudou.
    pub fn grid(&mut self) -> &TerminalGrid {
        self.refresh_grid();
        &self.snapshot
    }

    /// Refez a grade? Só quando algo mudou; caso contrário o retrato anterior continua valendo.
    fn refresh_grid(&mut self) {
        if !self.shared.dirty.swap(false, Ordering::Relaxed) {
            return;
        }
        let exited = self.exited();
        self.snapshot = snapshot(&self.term.lock(), exited);
    }

    /// Aplica os pedidos da visão. A seleção é do motor, como no original: fica presa ao texto do
    /// histórico e o texto copiado sai daqui, não do retrato.
    fn apply(&mut self, requests: Vec<TerminalRequest>) -> Vec<TerminalResponse> {
        let mut responses = Vec::new();
        for request in requests {
            match request {
                TerminalRequest::Input { bytes } => self.write(bytes),
                TerminalRequest::Report { bytes } => self.shared.send(bytes),
                TerminalRequest::Resize { columns, rows } => self.resize(columns, rows),
                TerminalRequest::Scroll { lines } => {
                    if lines == 0 {
                        continue;
                    }
                    self.term.lock().scroll_display(Scroll::Delta(lines));
                    self.shared.mark_dirty();
                }
                TerminalRequest::StartSelection { kind, line, column, side } => {
                    let kind = match kind {
                        TerminalSelectionType::Simple => SelectionType::Simple,
                        TerminalSelectionType::Semantic => SelectionType::Semantic,
                        TerminalSelectionType::Lines => SelectionType::Lines,
                    };
                    self.term.lock().selection = Some(Selection::new(kind, Point::new(Line(line), Column(column as usize)), selection_side(side)));
                    self.shared.mark_dirty();
                }
                TerminalRequest::ExtendSelection { line, column, side } => {
                    let mut term = self.term.lock();
                    if let Some(selection) = term.selection.as_mut() {
                        selection.update(Point::new(Line(line), Column(column as usize)), selection_side(side));
                        self.shared.mark_dirty();
                    }
                }
                TerminalRequest::ClearSelection => {
                    self.term.lock().selection = None;
                    self.shared.mark_dirty();
                }
                TerminalRequest::CopySelection { interrupt } => {
                    let text = {
                        let mut term = self.term.lock();
                        let text = term.selection_to_string().filter(|text| !text.is_empty());
                        if text.is_some() {
                            term.selection = None;
                        }
                        text
                    };
                    if text.is_some() || interrupt {
                        self.shared.mark_dirty();
                    }
                    match text {
                        Some(text) => responses.push(TerminalResponse::SelectionText { text: Some(text) }),
                        None => {
                            responses.push(TerminalResponse::SelectionText { text: None });
                            if interrupt {
                                self.write(vec![0x03]);
                            }
                        }
                    }
                }
                // o retrato completo é do transporte: aqui não muda nada
                TerminalRequest::Snapshot => {}
            }
        }
        responses
    }

    pub fn write(&self, bytes: impl Into<Vec<u8>>) {
        let mut term = self.term.lock();
        term.scroll_display(Scroll::Bottom);
        term.selection = None;
        drop(term);
        self.shared.mark_dirty();
        self.shared.send(bytes.into());
    }

    /// Limpa o histórico de rolagem e pede ao programa que redesenhe a tela.
    pub fn clear(&self) {
        self.term.lock().grid_mut().clear_history();
        self.write(vec![0x0c]);
    }

    /// Cola texto como um terminal faz: entre marcadores quando o programa pede.
    pub fn paste(&self, text: &str) {
        let bracketed = self.term.lock().mode().contains(TermMode::BRACKETED_PASTE);
        self.write(paste_bytes(text, bracketed));
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let (cols, rows) = (cols.max(2), rows.max(1));
        let mut size = self.shared.size.lock().unwrap();
        if *size == (cols, rows) {
            return;
        }
        *size = (cols, rows);
        drop(size);
        self.term.lock().resize(Size(cols as usize, rows as usize));
        if let Some(s) = self.shared.sender.get() {
            let _ = s.send(Msg::Resize(window_size(cols, rows)));
        }
        self.shared.mark_dirty();
    }

    /// Todo o texto: histórico de rolagem e tela.
    pub fn text(&self) -> String {
        let t = self.term.lock();
        let g = t.grid();
        (-(g.history_size() as i32)..g.screen_lines() as i32)
            .map(|l| (0..g.columns()).map(|c| g[Point::new(Line(l), Column(c))].c).collect::<String>().trim_end().to_string())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Desenha o terminal no espaço disponível e trata teclado e mouse.
    /// A visão devolve os pedidos; o motor aplica antes de desenhar o retrato atualizado.
    pub fn show(&mut self, ui: &mut egui::Ui, font_size: f32, take_focus: bool) -> egui::Response {
        self.refresh_grid();
        let id = self.id();
        let mut frame = self.view.interact(ui, id, &self.snapshot, font_size, take_focus);
        let requests = std::mem::take(&mut frame.requests);
        for response in self.apply(requests) {
            match response {
                TerminalResponse::SelectionText { text: Some(text) } => ui.ctx().copy_text(text),
                TerminalResponse::SelectionText { text: None } => {}
            }
        }
        self.refresh_grid();
        self.view.paint(ui, &self.snapshot, &frame);
        frame.response.on_hover_cursor(egui::CursorIcon::Text)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        if let Some(s) = self.shared.sender.get() {
            let _ = s.send(Msg::Shutdown);
        }
        let Some(reader) = self.reader.take() else { return };
        let limit = Instant::now() + Duration::from_millis(600);
        while !reader.is_finished() && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(10));
        }
        if reader.is_finished() {
            return;
        }
        // ignorou o SIGHUP: o fio ainda está no `wait`, então o pid continua sendo dele
        #[cfg(target_os = "linux")]
        unsafe {
            libc::kill(-(self.pid as i32), libc::SIGKILL);
        }
    }
}

/// Retrato da grade visível. Células fora da tela (histórico) não entram: a visão só desenha a tela.
/// A marca de seleção vem de `content.selection`, que já está em coordenadas do histórico.
fn snapshot(term: &Term<Shared>, exited: Option<i32>) -> TerminalGrid {
    let content = term.renderable_content();
    let selection = content.selection;
    let (columns, rows) = (term.columns(), term.screen_lines());
    let mut cells = vec![TerminalCell::default(); columns * rows];
    let offset = content.display_offset as i32;
    for item in content.display_iter {
        let row = item.point.line.0 + offset;
        let column = item.point.column.0;
        if row < 0 || row as usize >= rows || column >= columns {
            continue;
        }
        let mut cell = cell_content(item.cell);
        cell.selected = selection.is_some_and(|selection| selection.contains(item.point));
        cells[row as usize * columns + column] = cell;
    }
    let cursor = if exited.is_some() {
        TerminalCursor { line: content.cursor.point.line.0 + offset, column: content.cursor.point.column.0 as u16, shape: TerminalCursorShape::Hidden }
    } else {
        TerminalCursor {
            line: content.cursor.point.line.0 + offset,
            column: content.cursor.point.column.0 as u16,
            shape: cursor_shape(content.cursor.shape),
        }
    };
    TerminalGrid {
        columns: columns as u16,
        rows: rows as u16,
        cells,
        cursor,
        history_size: term.grid().history_size() as u32,
        display_offset: content.display_offset as u32,
        modes: modes(*term.mode()),
    }
}

fn cell_content(c: &alacritty_terminal::term::cell::Cell) -> TerminalCell {
    TerminalCell {
        c: c.c,
        zerowidth: c.zerowidth().map(<[char]>::to_vec).unwrap_or_default(),
        fg: terminal_color(c.fg),
        bg: terminal_color(c.bg),
        attributes: attributes(c.flags),
        selected: false,
    }
}

fn terminal_color(c: Color) -> TerminalColor {
    match c {
        Color::Spec(rgb) => TerminalColor::Rgb { r: rgb.r, g: rgb.g, b: rgb.b },
        Color::Indexed(i) => TerminalColor::Indexed(i),
        Color::Named(n) => TerminalColor::Named(n as u16),
    }
}

fn attributes(flags: Flags) -> TerminalAttributes {
    let mut out = TerminalAttributes::empty();
    let mut set = |flag: Flags, attribute: TerminalAttributes| {
        if flags.contains(flag) {
            out = out | attribute;
        }
    };
    set(Flags::BOLD, TerminalAttributes::BOLD);
    set(Flags::DIM, TerminalAttributes::DIM);
    set(Flags::INVERSE, TerminalAttributes::INVERSE);
    set(Flags::STRIKEOUT, TerminalAttributes::STRIKEOUT);
    set(Flags::HIDDEN, TerminalAttributes::HIDDEN);
    set(Flags::WIDE_CHAR, TerminalAttributes::WIDE_CHAR);
    set(Flags::WIDE_CHAR_SPACER, TerminalAttributes::WIDE_CHAR_SPACER);
    if flags.intersects(Flags::ALL_UNDERLINES) {
        out = out | TerminalAttributes::UNDERLINE;
    }
    out
}

fn selection_side(side: TerminalSide) -> Side {
    match side {
        TerminalSide::Left => Side::Left,
        TerminalSide::Right => Side::Right,
    }
}

fn cursor_shape(shape: CursorShape) -> TerminalCursorShape {
    match shape {
        CursorShape::Block => TerminalCursorShape::Block,
        CursorShape::Underline => TerminalCursorShape::Underline,
        CursorShape::Beam => TerminalCursorShape::Beam,
        CursorShape::HollowBlock => TerminalCursorShape::HollowBlock,
        CursorShape::Hidden => TerminalCursorShape::Hidden,
    }
}

fn modes(mode: TermMode) -> TerminalModes {
    let mut bits = 0;
    let mut set = |source: TermMode, target: TerminalModes| {
        if mode.contains(source) {
            bits |= target.0;
        }
    };
    set(TermMode::SHOW_CURSOR, TerminalModes::SHOW_CURSOR);
    set(TermMode::APP_CURSOR, TerminalModes::APP_CURSOR);
    set(TermMode::MOUSE_REPORT_CLICK, TerminalModes::MOUSE_REPORT_CLICK);
    set(TermMode::BRACKETED_PASTE, TerminalModes::BRACKETED_PASTE);
    set(TermMode::SGR_MOUSE, TerminalModes::SGR_MOUSE);
    set(TermMode::MOUSE_MOTION, TerminalModes::MOUSE_MOTION);
    set(TermMode::ALT_SCREEN, TerminalModes::ALT_SCREEN);
    set(TermMode::MOUSE_DRAG, TerminalModes::MOUSE_DRAG);
    set(TermMode::ALTERNATE_SCROLL, TerminalModes::ALTERNATE_SCROLL);
    TerminalModes(bits)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2, FontId, Key, Modifiers, Rect};

    const PAD: f32 = 6.0;

    fn sh(ctx: &egui::Context) -> Terminal {
        let command = Command { program: Some(("/bin/sh".into(), vec!["-i".into()])), cwd: Some("/".into()), env: vec![("PS1".into(), "$ ".into())] };
        Terminal::spawn(ctx, command).unwrap()
    }

    fn frame(ctx: &egui::Context, t: &mut Terminal, events: Vec<egui::Event>, focus: bool) {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0))), events, ..Default::default() };
        let _ = crate::test_run_frame(&ctx, input, |ui|{
            egui::CentralPanel::default().show(ui, |ui| {
                t.show(ui, 13.0, focus);
            });
        });
    }

    fn wait(t: &Terminal, what: &str) {
        let limit = Instant::now() + Duration::from_secs(8);
        while !t.text().contains(what) {
            assert!(Instant::now() < limit, "esperava {what:?}:\n{}", t.text());
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    fn key(key: Key, modifiers: Modifiers) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    /// Primeira ocorrência do texto na tela: linha e coluna, em coordenadas do retrato.
    fn find_text(t: &mut Terminal, needle: &str) -> (i32, u16) {
        t.refresh_grid();
        for row in 0..t.snapshot.rows {
            let text: String = (0..t.snapshot.columns).filter_map(|column| t.snapshot.cell(row, column)).map(|cell| cell.c).collect();
            if let Some(column) = text.find(needle) {
                return (row as i32, column as u16);
            }
        }
        panic!("{needle:?} não está na tela:\n{}", t.text());
    }

    fn start_selection(t: &mut Terminal, kind: TerminalSelectionType, (row, column): (i32, u16), side: TerminalSide) {
        t.refresh_grid();
        let line = row - t.snapshot.display_offset as i32;
        t.apply(vec![TerminalRequest::StartSelection { kind, line, column, side }]);
    }

    fn extend_selection(t: &mut Terminal, (row, column): (i32, u16), side: TerminalSide) {
        t.refresh_grid();
        let line = row - t.snapshot.display_offset as i32;
        t.apply(vec![TerminalRequest::ExtendSelection { line, column, side }]);
    }

    /// Pede ao motor o texto da seleção, como o `Ctrl+C` faz.
    fn copy(t: &mut Terminal) -> Option<String> {
        t.apply(vec![TerminalRequest::CopySelection { interrupt: false }])
            .into_iter()
            .find_map(|response| match response {
                TerminalResponse::SelectionText { text } => text,
            })
    }

    #[test]
    fn digitar_no_widget_chega_ao_shell_e_ctrl_c_interrompe() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        frame(&ctx, &mut t, vec![], false);
        wait(&t, "$");
        frame(&ctx, &mut t, vec![egui::Event::Text("test -t 0 && echo é_um_t''ty; pwd".into()), key(Key::Enter, Modifiers::NONE)], false);
        wait(&t, "é_um_tty\n/");
        frame(&ctx, &mut t, vec![egui::Event::Text("sleep 30; echo SOB''ROU".into()), key(Key::Enter, Modifiers::NONE)], false);
        std::thread::sleep(Duration::from_millis(300));
        let started = Instant::now();
        frame(&ctx, &mut t, vec![egui::Event::Copy], false);
        frame(&ctx, &mut t, vec![egui::Event::Text("echo VOL''TOU".into()), key(Key::Enter, Modifiers::NONE)], false);
        wait(&t, "VOLTOU");
        assert!(started.elapsed() < Duration::from_secs(8) && !t.text().contains("\nSOBROU"));
    }

    #[test]
    fn o_tamanho_acompanha_o_painel_e_o_fim_do_processo_e_percebido() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        let (cols, rows) = *t.shared.size.lock().unwrap();
        assert!(cols > 40 && rows > 10 && (cols, rows) != (100, 24), "{cols}x{rows}");
        t.write(b"stty size\r".to_vec());
        wait(&t, &format!("{rows} {cols}"));
        t.resize(61, 17);
        t.write(b"stty size\r".to_vec());
        wait(&t, "17 61");
        t.write(b"exit 3\r".to_vec());
        let limit = Instant::now() + Duration::from_secs(8);
        while t.exited().is_none() {
            assert!(Instant::now() < limit, "não terminou");
            std::thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(t.exited(), Some(3));
    }

    #[test]
    fn arrastar_seleciona_ctrl_c_copia_colar_e_rolar_funcionam() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        wait(&t, "$");
        t.write(b"clear; echo COPIE''_ISTO\r".to_vec());
        wait(&t, "COPIE_ISTO");
        std::thread::sleep(Duration::from_millis(200));
        let row = (0..t.shared.size.lock().unwrap().1 as i32)
            .find(|l| { let g = t.term.lock(); (0..10).map(|c| g.grid()[Point::new(Line(*l), Column(c))].c).collect::<String>() == "COPIE_ISTO" })
            .expect("linha na tela");
        let cell = ctx.fonts_mut(|f| f.row_height(&FontId::monospace(13.0)));
        let y = PAD / 2.0 + 8.0 + cell * (row as f32 + 0.5);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let (a, b) = (pos2(PAD + 9.0, y), pos2(700.0, y));
        frame(&ctx, &mut t, vec![egui::Event::PointerMoved(a)], false);
        frame(&ctx, &mut t, vec![button(a, true)], false);
        frame(&ctx, &mut t, vec![egui::Event::PointerMoved(b)], false);
        frame(&ctx, &mut t, vec![button(b, false)], false);
        t.refresh_grid();
        let selected = t.term.lock().selection_to_string().unwrap_or_default();
        assert!(selected.contains("COPIE_ISTO"), "seleção: {selected:?}");
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0))), events: vec![egui::Event::Copy], ..Default::default() };
        let out = crate::test_run_frame(&ctx, input, |ui|{ egui::CentralPanel::default().show(ui, |ui| { t.show(ui, 13.0, false); }); });
        assert!(out.platform_output.commands.iter().any(|c| matches!(c, egui::OutputCommand::CopyText(s) if s.contains("COPIE_ISTO"))), "nada copiado");
        frame(&ctx, &mut t, vec![egui::Event::Paste("echo COLA''DO".into()), key(Key::Enter, Modifiers::NONE)], false);
        wait(&t, "\nCOLADO");
        t.write(b"i=0; while [ $i -lt 80 ]; do echo L$i; i=$((i+1)); done\r".to_vec());
        wait(&t, "L79");
        std::thread::sleep(Duration::from_millis(200));
        frame(&ctx, &mut t, vec![egui::Event::PointerMoved(pos2(300.0, 200.0))], false);
        frame(&ctx, &mut t, vec![egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, 5.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::NONE }], false);
        for _ in 0..20 {
            frame(&ctx, &mut t, vec![], false);
        }
        t.refresh_grid();
        assert!(t.snapshot.display_offset > 0, "não rolou");
    }

    #[test]
    fn selecionar_rolar_e_copiar_inclui_o_historico() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        wait(&t, "$");
        t.write(b"clear; i=0; while [ $i -lt 120 ]; do echo L$i; i=$((i+1)); done\r".to_vec());
        wait(&t, "L119");
        std::thread::sleep(Duration::from_millis(200));
        let (row, column) = find_text(&mut t, "L119");
        start_selection(&mut t, TerminalSelectionType::Simple, (row, column), TerminalSide::Left);
        extend_selection(&mut t, (row, column + 3), TerminalSide::Right);
        // rolar depois de selecionar: o texto selecionado sai da tela mas continua na seleção
        t.apply(vec![TerminalRequest::Scroll { lines: 20 }]);
        t.refresh_grid();
        assert!(t.snapshot.display_offset > 0, "não rolou");
        assert_eq!(copy(&mut t).as_deref(), Some("L119"));
    }

    #[test]
    fn a_selecao_continua_no_mesmo_texto_quando_a_tela_empurra_linhas_para_o_historico() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        wait(&t, "$");
        // `A''LVO` imprime ALVO sem deixar a palavra na linha do comando
        t.write(b"clear; echo A''LVO; sleep 1; i=0; while [ $i -lt 40 ]; do echo N$i; i=$((i+1)); done\r".to_vec());
        wait(&t, "ALVO");
        let (row, column) = find_text(&mut t, "ALVO");
        start_selection(&mut t, TerminalSelectionType::Simple, (row, column), TerminalSide::Left);
        extend_selection(&mut t, (row, column + 3), TerminalSide::Right);
        // a saída seguinte empurra a linha selecionada para o histórico
        wait(&t, "N39");
        std::thread::sleep(Duration::from_millis(100));
        t.refresh_grid();
        assert!(t.snapshot.history_size > 0, "a linha selecionada devia ter ido para o histórico");
        assert_eq!(copy(&mut t).as_deref(), Some("ALVO"), "a seleção deslizou para outro texto");
    }

    #[test]
    fn linha_quebrada_automaticamente_nao_ganha_quebra_ao_copiar() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        wait(&t, "$");
        t.write(
            b"clear; printf 'IN''ICIO'; i=0; while [ $i -lt 300 ]; do printf x; i=$((i+1)); done; printf 'F''IM'; echo\r".to_vec(),
        );
        wait(&t, "FIM");
        std::thread::sleep(Duration::from_millis(150));
        let (start_row, start_column) = find_text(&mut t, "INICIO");
        let (end_row, end_column) = find_text(&mut t, "FIM");
        assert!(end_row > start_row, "a linha devia ter quebrado: {start_row}..{end_row}");
        start_selection(&mut t, TerminalSelectionType::Simple, (start_row, start_column), TerminalSide::Left);
        extend_selection(&mut t, (end_row, end_column + 2), TerminalSide::Right);
        let text = copy(&mut t).expect("texto copiado");
        assert!(!text.contains('\n'), "a quebra automática virou \\n: {text:?}");
        assert!(text.starts_with("INICIO") && text.ends_with("FIM"), "{text:?}");
    }

    #[test]
    fn duplo_e_triplo_clique_selecionam_a_palavra_e_a_linha() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        wait(&t, "$");
        t.write(b"clear; echo u''m dois\r".to_vec());
        wait(&t, "um dois");
        std::thread::sleep(Duration::from_millis(150));
        let (row, column) = find_text(&mut t, "dois");
        start_selection(&mut t, TerminalSelectionType::Semantic, (row, column + 1), TerminalSide::Left);
        t.refresh_grid();
        assert!((0..t.snapshot.rows).any(|r| (0..t.snapshot.columns).any(|c| t.snapshot.cell(r, c).is_some_and(|cell| cell.selected))), "o retrato devia marcar as células selecionadas");
        assert_eq!(copy(&mut t).as_deref(), Some("dois"));
        start_selection(&mut t, TerminalSelectionType::Lines, (row, column), TerminalSide::Left);
        assert_eq!(copy(&mut t).as_deref(), Some("um dois\n"));
    }

    #[test]
    fn o_retrato_so_e_refeito_quando_a_grade_muda() {
        let ctx = egui::Context::default();
        let mut t = sh(&ctx);
        frame(&ctx, &mut t, vec![], true);
        wait(&t, "$");
        // deixa o prompt assentar e parte de um retrato limpo
        std::thread::sleep(Duration::from_millis(150));
        t.refresh_grid();
        // sem eventos novos, o retrato não é refeito: nenhuma cópia por quadro
        let before = t.snapshot.clone();
        frame(&ctx, &mut t, vec![], false);
        t.refresh_grid();
        assert_eq!(t.snapshot, before);
        let original = t.snapshot.clone();
        t.write(b"echo MU''DOU\r".to_vec());
        wait(&t, "MUDOU");
        t.refresh_grid();
        assert_ne!(t.snapshot, original, "a grade mudou e o retrato devia acompanhar");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn fechar_o_terminal_encerra_quem_ignora_sighup() {
        let ctx = egui::Context::default();
        let command = Command { program: Some(("/bin/sh".into(), vec!["-c".into(), "trap '' HUP; echo PRON''TO; sleep 60".into()])), cwd: None, env: vec![] };
        let t = Terminal::spawn(&ctx, command).unwrap();
        wait(&t, "PRONTO");
        let pid = t.pid;
        drop(t);
        let limit = Instant::now() + Duration::from_secs(5);
        while std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z ")) {
            assert!(Instant::now() < limit, "o processo {pid} sobrou");
            std::thread::sleep(Duration::from_millis(30));
        }
    }
}
