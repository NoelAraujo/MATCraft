// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shells do painel Terminal e REPL do Command Window.

use super::*;
use crate::console::Console;

#[cfg(target_arch = "wasm32")]
use crate::terminal::{RemoteConsole, RemoteStatus};
#[cfg(target_arch = "wasm32")]
use wire::ConsoleEvent;

// o console (pasta privada, travas, arquivos de conexão e processo) é comum ao desktop e ao servidor
pub(super) use crate::console::Console as Session;

#[derive(Default)]
pub(super) struct Sessions {
    pub(super) list: Vec<Session>,
    pub(super) active: usize,
    command_console: Option<Session>,
    command_console_error: Option<String>,
    take_focus: bool,
    started: bool,
    pub(super) error: Option<String>,
    /// até onde os avisos do app já foram dispensados no Command Window
    notices_from: usize,
    /// kernel cuja primeira execução espera o REPL ligar, e desde quando
    holding: Option<(String, Instant)>,
    /// No navegador o console vive no servidor: aqui guarda-se o retrato e a visão do Command Window.
    #[cfg(target_arch = "wasm32")]
    pub(super) web_repl: Option<RemoteConsole>,
    /// e os shells do painel Terminal, um por aba.
    #[cfg(target_arch = "wasm32")]
    pub(super) web_shells: Vec<RemoteConsole>,
    #[cfg(target_arch = "wasm32")]
    pub(super) web_shell_active: usize,
    /// o servidor recusou o shell (normalmente por não ter sido iniciado com `--shell`)
    #[cfg(target_arch = "wasm32")]
    pub(super) web_shell_error: Option<String>,
    #[cfg(target_arch = "wasm32")]
    web_next: u64,
}

impl Sessions {
    /// Estado inicial; aproveita para apagar conexões deixadas por execuções que morreram.
    pub(super) fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        crate::console::sweep_consoles();
        Self::default()
    }

    pub(super) fn holds(&self, kernel: &str) -> bool {
        self.holding.as_ref().is_some_and(|(held, _)| held == kernel)
    }

    #[cfg(test)]
    pub(super) fn repl_type(&self, text: &str) {
        if let Some(session) = &self.command_console {
            session.term.write(text.as_bytes().to_vec());
        }
    }

    #[cfg(test)]
    pub(super) fn repl_text(&self) -> String {
        self.command_console.as_ref().map(|s| s.term.text()).unwrap_or_default()
    }

    pub(super) fn close(&mut self, index: usize) {
        self.list.remove(index);
        if self.active > index || self.active >= self.list.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    pub(super) fn clear_command_repl(&self) {
        if let Some(session) = &self.command_console {
            session.term.clear();
        }
    }

    pub(super) fn close_all(&mut self) {
        self.list.clear();
        self.command_console = None;
    }

    pub(super) fn cleanup_exited(&mut self) {
        for session in self.list.iter_mut().chain(&mut self.command_console) {
            if session.connection.is_some() && session.term.exited().is_some() {
                session.remove_connection();
            }
        }
    }
}

/// No navegador os consoles vivem no servidor: os eventos chegam pelo socket e a visão é a mesma
/// do desktop (`terminal::view`). O processo, a pasta e o arquivo de conexão nunca passam por aqui.
#[cfg(target_arch = "wasm32")]
impl Sessions {
    /// Recolhe os eventos dos consoles e aplica-os ao retrato guardado. Chamado uma vez por quadro.
    pub(super) fn pump_web_consoles(&mut self, platform: &crate::platform::Platform, ctx: &egui::Context) {
        for event in platform.console_events() {
            match event {
                ConsoleEvent::Opened { console, kernel } => {
                    let target = match kernel.as_deref() {
                        Some(name) => self.web_repl.as_mut().filter(|c| c.id.is_none() && c.kernel.as_deref() == Some(name)),
                        None => self.web_shells.iter_mut().find(|c| c.id.is_none()),
                    };
                    if let Some(target) = target {
                        target.opened(console);
                    }
                }
                ConsoleEvent::Error { console: 0, message } => {
                    // é a resposta ao pedido de shell, não de um console já aberto
                    self.web_shells.retain(|c| c.id.is_some());
                    if self.web_shell_active >= self.web_shells.len() {
                        self.web_shell_active = self.web_shells.len().saturating_sub(1);
                    }
                    self.web_shell_error = Some(message);
                }
                ConsoleEvent::Error { console, message } => {
                    if let Some(target) = self.find_web(console) {
                        target.fail(message);
                    } else if let Some(repl) = self.web_repl.as_mut().filter(|c| c.id.is_none()) {
                        repl.fail(message);
                    } else if let Some(shell) = self.web_shells.iter_mut().find(|c| c.id.is_none()) {
                        shell.fail(message);
                    }
                }
                other => {
                    if let Some(id) = console_of(&other) {
                        if let Some(target) = self.find_web(id) {
                            target.absorb(other);
                        }
                    }
                }
            }
        }
        let mut send = |id, request| platform.console_send(id, request);
        if let Some(repl) = &mut self.web_repl {
            repl.flush(&mut send);
            if let Some(text) = repl.take_clipboard() {
                platform.copy_text(ctx, &text);
            }
        }
        for shell in &mut self.web_shells {
            shell.flush(&mut send);
            if let Some(text) = shell.take_clipboard() {
                platform.copy_text(ctx, &text);
            }
        }
    }

    fn find_web(&mut self, console: u64) -> Option<&mut RemoteConsole> {
        if self.web_repl.as_ref().is_some_and(|c| c.id == Some(console)) {
            return self.web_repl.as_mut();
        }
        self.web_shells.iter_mut().find(|c| c.id == Some(console))
    }

    fn next_web_local(&mut self) -> u64 {
        self.web_next += 1;
        self.web_next
    }

    /// Abre o REPL do kernel no servidor, se ainda não houver um para ele.
    pub(super) fn open_web_repl(&mut self, platform: &crate::platform::Platform, kernel: &str) {
        if self.web_repl.as_ref().is_some_and(|c| c.kernel.as_deref() == Some(kernel)) {
            return;
        }
        self.close_web_repl(platform);
        let local = self.next_web_local();
        let title = format!("Console · {kernel}");
        self.web_repl = Some(RemoteConsole::new(local, Some(kernel.to_string()), title));
        platform.open_console(Some(kernel));
    }

    pub(super) fn close_web_repl(&mut self, platform: &crate::platform::Platform) {
        if let Some(repl) = self.web_repl.take() {
            if let Some(id) = repl.id {
                platform.close_console(id);
            }
        }
    }

    /// O Command Window desenha o REPL e devolve o teclado à visão.
    pub(super) fn show_web_repl(&mut self, ui: &mut egui::Ui, platform: &crate::platform::Platform, take_focus: bool) -> bool {
        let Some(console) = &self.web_repl else { return false };
        match console.status.clone() {
            RemoteStatus::Failed(message) => {
                ui.label(RichText::new(format!("Não foi possível abrir o REPL: {message}")).color(RED));
                if ui.button("Reabrir REPL").clicked() {
                    self.close_web_repl(platform);
                }
            }
            RemoteStatus::Closed(reason) => {
                ui.label(RichText::new(format!("O REPL encerrou ({reason}).")).color(crate::theme::muted()));
                if ui.button("Reabrir REPL").clicked() {
                    self.close_web_repl(platform);
                }
            }
            status => {
                if status == RemoteStatus::Opening && console.grid.columns == 0 {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new("Abrindo o console do kernel…").color(crate::theme::muted()));
                    });
                }
                if let Some(console) = &mut self.web_repl {
                    console.show(ui, 13.0, take_focus, &mut |id, request| platform.console_send(id, request));
                }
            }
        }
        true
    }

    /// O REPL já mostra o prompt (ou já não vai mostrar): a primeira execução pode seguir.
    pub(super) fn web_repl_ready(&self) -> bool {
        self.web_repl.as_ref().is_none_or(|c| !c.is_usable() || c.has_prompt())
    }

    pub(super) fn open_web_shell(&mut self, platform: &crate::platform::Platform) {
        self.started = true;
        self.web_shell_error = None;
        let local = self.next_web_local();
        let title = format!("Shell {}", self.web_shells.len() + 1);
        let mut shell = RemoteConsole::new(local, None, title);
        shell.take_focus = true;
        self.web_shells.push(shell);
        self.web_shell_active = self.web_shells.len() - 1;
        platform.open_console(None);
    }

    /// O painel Terminal no navegador: abas dos shells, explicação quando o servidor os desliga.
    pub(super) fn show_web_terminal(&mut self, ui: &mut egui::Ui, platform: &crate::platform::Platform) {
        if !self.started {
            self.open_web_shell(platform);
        }
        let (mut select, mut close, mut shell) = (None, None, false);
        ui.horizontal_wrapped(|ui| {
            for (i, s) in self.web_shells.iter().enumerate() {
                let title = if s.is_usable() { s.title.clone() } else { format!("{} (encerrado)", s.title) };
                if ui.selectable_label(i == self.web_shell_active, title).clicked() {
                    select = Some(i);
                }
                if ui.small_button("×").on_hover_text("Fechar este terminal").clicked() {
                    close = Some(i);
                }
                ui.add_space(6.0);
            }
            shell = ui.small_button("+ Shell").on_hover_text("Shell na pasta do projeto").clicked();
        });
        if let Some(i) = select {
            self.web_shell_active = i;
            if let Some(s) = self.web_shells.get_mut(i) {
                s.take_focus = true;
            }
        }
        if let Some(i) = close {
            if let Some(s) = self.web_shells.get(i) {
                if let Some(id) = s.id {
                    platform.close_console(id);
                }
            }
            self.web_shells.remove(i);
            if self.web_shell_active > i || self.web_shell_active >= self.web_shells.len() {
                self.web_shell_active = self.web_shell_active.saturating_sub(1);
            }
        }
        if shell {
            self.open_web_shell(platform);
        }
        if let Some(error) = &self.web_shell_error {
            ui.label(RichText::new(error).color(RED));
        }
        match self.web_shells.get_mut(self.web_shell_active) {
            Some(s) if s.is_usable() => {
                let focus = std::mem::take(&mut s.take_focus);
                s.show(ui, 13.0, focus, &mut |id, request| platform.console_send(id, request));
            }
            Some(s) => {
                ui.label(RichText::new(format!("{}: {}", s.title, closed_reason(&s.status))).color(crate::theme::muted()));
            }
            None => {
                ui.label(RichText::new("Nenhum terminal aberto.").color(crate::theme::muted()));
            }
        }
    }

    /// Encerra os consoles do navegador no servidor (o fecho da aba também o faz pelo socket).
    pub(super) fn close_web_consoles(&mut self, platform: &crate::platform::Platform) {
        if let Some(repl) = self.web_repl.take() {
            if let Some(id) = repl.id {
                platform.close_console(id);
            }
        }
        for shell in self.web_shells.drain(..) {
            if let Some(id) = shell.id {
                platform.close_console(id);
            }
        }
    }

    pub(super) fn web_focused(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|memory| memory.focused()).is_some_and(|id| {
            self.web_repl.as_ref().is_some_and(|c| c.ui_id() == id)
                || self.web_shells.iter().any(|c| c.ui_id() == id)
        })
    }

    pub(super) fn leave_web(&self, ctx: &egui::Context) {
        for id in self.web_repl.iter().map(|c| c.ui_id()).chain(self.web_shells.iter().map(|c| c.ui_id())) {
            ctx.memory_mut(|memory| memory.surrender_focus(id));
        }
    }

    /// `clear` do Command Window: limpa a tela do REPL e esquece o texto já mostrado.
    pub(super) fn clear_web_repl(&mut self, platform: &crate::platform::Platform) {
        if let Some(repl) = &mut self.web_repl {
            repl.clear(&mut |id, request| platform.console_send(id, request));
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn console_of(event: &ConsoleEvent) -> Option<u64> {
    match event {
        ConsoleEvent::Grid { console, .. }
        | ConsoleEvent::Diff { console, .. }
        | ConsoleEvent::Selection { console, .. }
        | ConsoleEvent::Closed { console, .. }
        | ConsoleEvent::Error { console, .. } => Some(*console),
        ConsoleEvent::Opened { console, .. } => Some(*console),
    }
}

#[cfg(target_arch = "wasm32")]
fn closed_reason(status: &RemoteStatus) -> &str {
    match status {
        RemoteStatus::Closed(reason) => reason,
        RemoteStatus::Failed(message) => message,
        _ => "fechado",
    }
}

impl MATCraft {
    pub(super) fn terminal_focused(&self, ctx: &egui::Context) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            return self.terminals.web_focused(ctx);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let focused = ctx.memory(|m| m.focused());
            focused.is_some_and(|id| {
                self.terminals.list.iter().chain(&self.terminals.command_console)
                    .any(|session| session.term.id() == id)
            })
        }
    }

    fn leave_terminal(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        self.terminals.leave_web(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        for s in &self.terminals.list {
            ctx.memory_mut(|m| m.surrender_focus(s.term.id()));
        }
        self.terminals.take_focus = false;
    }

    /// Traz o painel Terminal para a frente e dá-lhe o teclado.
    pub(super) fn show_terminal(&mut self) {
        if self.dock.zone_of(Panel::Terminal).is_none() && !self.detached_panels.contains_key(&Panel::Terminal) {
            self.place_panel(Panel::Terminal, Zone::Bottom);
        }
        if self.dock.zone_of(Panel::Terminal) == Some(Zone::Center) {
            self.doc = Doc::Panel(Panel::Terminal);
        }
        self.bottom_tab = Panel::Terminal;
        self.terminals.take_focus = true;
    }

    pub(super) fn show_command_window(&mut self, ctx: &egui::Context) {
        self.leave_terminal(ctx);
        self.bottom_tab = Panel::Console;
        self.focus_cmd = true;
    }

    /// ``Ctrl+` ``: vai para o terminal; se o teclado já está nele, volta ao Command Window.
    pub(super) fn toggle_terminal(&mut self, ctx: &egui::Context) {
        if self.bottom_tab == Panel::Terminal {
            self.show_command_window(ctx);
        } else {
            self.show_terminal();
        }
    }

    pub(super) fn clear_command_window(&mut self) {
        self.console.clear();
        #[cfg(target_arch = "wasm32")]
        self.terminals.clear_web_repl(&self.platform);
        #[cfg(not(target_arch = "wasm32"))]
        self.terminals.clear_command_repl();
    }

    pub(super) fn release_command_repl_focus(&self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        self.terminals.leave_web(ctx);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(session) = &self.terminals.command_console {
            ctx.memory_mut(|memory| memory.surrender_focus(session.term.id()));
        }
    }

    /// Avisos e erros do próprio app: com o REPL no Command Window, a lista antiga não é desenhada.
    pub(super) fn app_notices(&mut self, ui: &mut egui::Ui) {
        if self.console.len() < self.terminals.notices_from {
            self.terminals.notices_from = 0;
        }
        let notices: Vec<(bool, String)> = self.console[self.terminals.notices_from..]
            .iter()
            .rev()
            .filter(|l| l.run.is_none() && matches!(l.kind, LineKind::Info | LineKind::Err))
            .take(3)
            .map(|l| (l.kind == LineKind::Err, l.text.trim_end().to_string()))
            .collect();
        if notices.is_empty() {
            return;
        }
        ui.horizontal_top(|ui| {
            if ui.small_button("×").on_hover_text("Dispensar avisos").clicked() {
                self.terminals.notices_from = self.console.len();
            }
            ui.vertical(|ui| {
                for (error, text) in notices.iter().rev() {
                    let line = text.lines().next().unwrap_or_default();
                    ui.add(egui::Label::new(RichText::new(line).small().color(if *error { RED } else { crate::theme::muted() })).truncate()).on_hover_text(text);
                }
            });
        });
    }

    fn open_repl(&mut self, ctx: &egui::Context, kernel: &str) {
        if self.terminals.command_console.as_ref().is_some_and(|session| session.kernel.as_deref() != Some(kernel)) {
            self.terminals.command_console = None;
        }
        if self.terminals.command_console.is_some() || self.terminals.command_console_error.is_some() {
            return;
        }
        match self.console_session(ctx, kernel) {
            Ok(session) => {
                self.terminals.command_console = Some(session);
                // o que veio antes (banner, "pronto") o próprio console já mostra
                self.terminals.notices_from = self.console.len();
            }
            Err(error) => self.terminals.command_console_error = Some(error.to_string()),
        }
    }

    /// Há um Command Window à vista que vai mostrar o REPL deste kernel? Falso sem janela.
    fn expects_repl(&self, kernel: &str) -> bool {
        let covered = self.bottom_tab == Panel::Terminal
            && self.dock.zone_of(Panel::Console) == Some(Zone::Bottom)
            && self.dock.zone_of(Panel::Terminal) == Some(Zone::Bottom);
        let shown = self.dock.is_shown(Panel::Console) || self.detached_panels.contains_key(&Panel::Console);
        self.frame > 0 && self.active.as_deref() == Some(kernel) && shown && !covered
    }

    /// Kernel acabou de subir: o REPL só mostra o que o kernel publica depois de ligado, por isso as execuções
    /// (as que já esperavam e as pedidas enquanto ele liga) ficam na fila até lá.
    pub(super) fn hold_runs_for_repl(&mut self, kernel: &str) -> bool {
        // Nos dois alvos o REPL é um terminal: no navegador o processo corre no servidor.
        if !self.expects_repl(kernel) {
            return false;
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.terminals.close_web_repl(&self.platform);
            self.terminals.open_web_repl(&self.platform, kernel);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let ctx = self.bridge_ctx();
            self.terminals.command_console = None;
            self.terminals.command_console_error = None;
            self.open_repl(&ctx, kernel);
        }
        self.terminals.holding = Some((kernel.to_string(), Instant::now()));
        true
    }

    pub(super) fn release_held_runs(&mut self, ctx: &egui::Context) {
        let Some((kernel, since)) = self.terminals.holding.clone() else { return };
        #[cfg(target_arch = "wasm32")]
        let connected = self.terminals.web_repl_ready();
        #[cfg(not(target_arch = "wasm32"))]
        let connected = self.terminals.command_console.as_ref().is_none_or(|s| s.term.exited().is_some() || s.term.text().contains(">>"));
        let alive = self.status(&kernel) == KStatus::Idle;
        if alive && !connected && since.elapsed() < Duration::from_secs(10) && self.expects_repl(&kernel) {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        self.terminals.holding = None;
        if alive {
            self.flush_pending(&kernel);
        } else {
            self.pending.retain(|run| run.kernel != kernel);
        }
    }

    /// O Command Window no navegador: o mesmo terminal do desktop, desenhado sobre os retratos
    /// que o servidor manda pelo socket. O processo e o arquivo de conexão ficam no servidor.
    #[cfg(target_arch = "wasm32")]
    fn show_web_command_repl(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(kernel) = self.active.clone().filter(|kernel| self.status(kernel) == KStatus::Idle) else {
            self.terminals.close_web_repl(&self.platform);
            return false;
        };
        if self.terminals.web_repl.as_ref().is_some_and(|console| console.kernel.as_deref() != Some(&kernel)) {
            self.terminals.close_web_repl(&self.platform);
        }
        self.terminals.open_web_repl(&self.platform, &kernel);
        let focus = std::mem::take(&mut self.focus_cmd);
        self.terminals.show_web_repl(ui, &self.platform, focus);
        true
    }

    pub(super) fn show_command_repl(&mut self, ui: &mut egui::Ui) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            return self.show_web_command_repl(ui);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(kernel) = self.active.clone().filter(|kernel| self.status(kernel) == KStatus::Idle) else {
                self.terminals.command_console = None;
                self.terminals.command_console_error = None;
                return false;
            };
            if self.terminals.command_console.as_ref().is_some_and(|session| session.kernel.as_ref() != Some(&kernel)) {
                self.terminals.command_console = None;
            }

            let retry = self.terminals.command_console_error.is_some()
                || self.terminals.command_console.as_ref().is_some_and(|session| session.term.exited().is_some());
            if retry && ui.button("Reabrir REPL").clicked() {
                self.terminals.command_console = None;
                self.terminals.command_console_error = None;
            }
            self.open_repl(ui.ctx(), &kernel);
            if let Some(session) = &mut self.terminals.command_console {
                let focus = std::mem::take(&mut self.focus_cmd);
                let last_error = self.console.iter().rev().find(|line| line.kind == LineKind::Err);
                session.term.show(ui, 13.0, focus).context_menu(|ui| {
                    if let Some(error) = last_error {
                        for (path, line) in super::docs::error_source_locations(&error.text, &self.cwd) {
                            let name = path.file_name().unwrap_or_default().to_string_lossy();
                            if ui.button(format!("Abrir {name}:{}", line + 1)).clicked() {
                                self.actions.push(Action::OpenAtLine(path, line));
                                ui.close();
                            }
                        }
                    }
                });
            } else if let Some(error) = &self.terminals.command_console_error {
                ui.label(RichText::new(format!("Não foi possível abrir o REPL: {error}")).color(RED));
            }
            true
        }
    }

    fn push_session(&mut self, session: std::io::Result<Session>) {
        match session {
            Ok(s) => {
                self.terminals.list.push(s);
                self.terminals.active = self.terminals.list.len() - 1;
                self.terminals.take_focus = true;
                self.terminals.error = None;
            }
            Err(e) => self.terminals.error = Some(format!("Não foi possível abrir o terminal: {e}")),
        }
        self.terminals.started = true;
    }

    pub(super) fn new_shell(&mut self, ctx: &egui::Context) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
            // o servidor escolhe o shell; sem `--shell` responde com a explicação
            self.terminals.open_web_shell(&self.platform);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let cwd = self.cwd.clone();
            let n = self.terminals.list.iter().filter(|s| s.kernel.is_none()).count() + 1;
            let session = Console::shell(Some(ctx), cwd, format!("Shell {n}"));
            self.push_session(session);
        }
    }

    #[cfg(test)]
    pub(super) fn new_console(&mut self, ctx: &egui::Context) {
        let Some(kernel) = self.active.clone().filter(|k| self.status(k) == KStatus::Idle) else {
            self.terminals.error = Some("Inicie um kernel antes de abrir o console.".into());
            return;
        };
        let session = self.console_session(ctx, &kernel);
        self.push_session(session);
    }

    fn console_session(&mut self, ctx: &egui::Context, kernel: &str) -> std::io::Result<Session> {
        let title = format!("Console · {}", self.display_name(kernel));
        let lang = self.lang_of(kernel).name().to_lowercase();
        let cwd = self.cwd.clone();
        let bridge = &self.bridge;
        Console::kernel(Some(ctx), kernel, title, cwd, &lang, |connection| bridge.write_connection_file(kernel, connection))
    }

    /// Cola a seleção do editor (ou a linha do cursor) no terminal ativo e confirma.
    pub(super) fn send_to_terminal(&mut self, ctx: &egui::Context) {
        let Some(i) = self.cur_script() else { return };
        let (code, _, _) = self.selection_text(i);
        let code = code.trim_end();
        if code.trim().is_empty() {
            return;
        }
        self.show_terminal();
        if self.terminals.list.get(self.terminals.active).is_none_or(|s| s.term.exited().is_some()) {
            self.new_shell(ctx);
        }
        if let Some(s) = self.terminals.list.get(self.terminals.active) {
            s.term.paste(code);
            s.term.write(b"\r".to_vec());
        }
    }

    pub(super) fn terminal_panel(&mut self, ui: &mut egui::Ui) {
        #[cfg(target_arch = "wasm32")]
        {
            self.dock_header(ui, Panel::Terminal);
            self.terminals.show_web_terminal(ui, &self.platform);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.dock_header(ui, Panel::Terminal);
            let ctx = ui.ctx().clone();
            if !self.terminals.started {
                self.new_shell(&ctx);
            }
            let (mut select, mut close, mut shell) = (None, None, false);
            ui.horizontal_wrapped(|ui| {
                for (i, s) in self.terminals.list.iter().enumerate() {
                    let title = if s.term.exited().is_some() { format!("{} (encerrado)", s.title) } else { s.title.clone() };
                    if ui.selectable_label(i == self.terminals.active, title).clicked() {
                        select = Some(i);
                    }
                    if ui.small_button("×").on_hover_text("Fechar este terminal").clicked() {
                        close = Some(i);
                    }
                    ui.add_space(6.0);
                }
                shell = ui.small_button("+ Shell").on_hover_text("Shell na pasta atual").clicked();
            });
            if let Some(i) = select {
                self.terminals.active = i;
                self.terminals.take_focus = true;
            }
            if let Some(i) = close {
                self.terminals.close(i);
            }
            if shell {
                self.new_shell(&ctx);
            }
            if let Some(e) = &self.terminals.error {
                ui.label(RichText::new(e).color(RED));
            }
            let take = std::mem::take(&mut self.terminals.take_focus);
            match self.terminals.list.get_mut(self.terminals.active) {
                Some(s) => {
                    s.term.show(ui, 13.0, take);
                }
                None => {
                    ui.label(RichText::new("Nenhum terminal aberto.").color(crate::theme::muted()));
                }
            }
        }
    }
}

