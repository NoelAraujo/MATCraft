// SPDX-License-Identifier: AGPL-3.0-or-later
//! Console visto do navegador: a mesma visão do desktop sobre retratos que chegam pelo socket.
//!
//! O processo roda no servidor (`serve::terminal`). Aqui só se guarda a grade recebida, se
//! desenha e se traduz o que o usuário faz em [`TerminalRequest`]. Abrir, fechar e reabrir são
//! pedidos ao servidor; a resposta volta como [`wire::ConsoleEvent`].

use eframe::egui;
use wire::{ConsoleEvent, TerminalGrid, TerminalRequest};

use super::view::TerminalView;

/// Em que ponto do ciclo de vida o console está.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteStatus {
    /// pedido enviado; à espera do `Opened` e do primeiro retrato
    Opening,
    /// com processo no servidor e grade a chegar
    Live,
    /// o processo terminou; a interface pode reabrir
    Closed(String),
    /// o servidor recusou ou não conseguiu abrir
    Failed(String),
}

/// Um console remoto com a visão portátil. O `local` é só desta página e não vai para o servidor.
pub struct RemoteConsole {
    pub kernel: Option<String>,
    pub title: String,
    pub local: u64,
    pub id: Option<u64>,
    pub grid: TerminalGrid,
    pub view: TerminalView,
    pub status: RemoteStatus,
    /// pedidos feitos antes de o servidor dizer o id do console
    pending: Vec<TerminalRequest>,
    /// texto da seleção à espera de ir para a área de transferência
    clipboard: Option<String>,
    /// último tamanho enviado, para não repetir o mesmo `Resize` a cada quadro
    last_resize: Option<(u16, u16)>,
    /// o painel pediu o teclado para este console neste quadro
    pub take_focus: bool,
}

impl RemoteConsole {
    pub fn new(local: u64, kernel: Option<String>, title: String) -> Self {
        Self {
            kernel,
            title,
            local,
            id: None,
            grid: TerminalGrid::default(),
            view: TerminalView::default(),
            status: RemoteStatus::Opening,
            pending: Vec::new(),
            clipboard: None,
            last_resize: None,
            take_focus: false,
        }
    }

    pub fn ui_id(&self) -> egui::Id {
        egui::Id::new(("matcraft-console", self.local))
    }

    /// `Opening` e `Live` aceitam pedidos; `Closed` e `Failed` já não.
    pub fn is_usable(&self) -> bool {
        matches!(self.status, RemoteStatus::Opening | RemoteStatus::Live)
    }

    pub fn opened(&mut self, console: u64) {
        self.id = Some(console);
        if self.status == RemoteStatus::Opening {
            self.status = RemoteStatus::Live;
        }
    }

    pub fn fail(&mut self, message: String) {
        self.status = RemoteStatus::Failed(message);
        self.id = None;
        self.pending.clear();
    }

    /// Aplica um evento do console. Eventos de outro console são ignorados.
    pub fn absorb(&mut self, event: ConsoleEvent) {
        match event {
            ConsoleEvent::Opened { console, .. } => {
                if self.id.is_none() {
                    self.opened(console);
                }
            }
            ConsoleEvent::Grid { console, grid } => {
                if self.id.is_none() || self.id == Some(console) {
                    self.id = Some(console);
                    self.grid = grid;
                    self.status = RemoteStatus::Live;
                    self.last_resize = None;
                }
            }
            ConsoleEvent::Diff { console, diff } => {
                if self.id == Some(console) && !diff.apply(&mut self.grid) {
                    // sem o retrato anterior a diferença não serve: pede a grade inteira de novo
                    self.grid = TerminalGrid::default();
                    self.pending.push(TerminalRequest::Snapshot);
                }
            }
            ConsoleEvent::Selection { console, text } => {
                if self.id == Some(console) {
                    self.clipboard = text;
                }
            }
            ConsoleEvent::Closed { console, reason } => {
                if self.id == Some(console) || self.id.is_none() {
                    self.id = None;
                    self.status = RemoteStatus::Closed(reason);
                    self.pending.clear();
                }
            }
            ConsoleEvent::Error { console, message } => {
                if self.id == Some(console) || self.id.is_none() {
                    self.fail(message);
                }
            }
        }
    }

    /// Envia o que ficou à espera de o servidor dizer o id. Chamado depois de cada ciclo de eventos.
    pub fn flush(&mut self, send: &mut dyn FnMut(u64, TerminalRequest)) {
        let Some(id) = self.id else { return };
        for request in std::mem::take(&mut self.pending) {
            send(id, request);
        }
    }

    /// Texto da tela, uma linha por linha, sem os espaços à direita. Serve para a espera do `>>`.
    pub fn text(&self) -> String {
        (0..self.grid.rows)
            .map(|row| {
                (0..self.grid.columns)
                    .filter_map(|column| self.grid.cell(row, column))
                    .map(|cell| cell.c)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn has_prompt(&self) -> bool {
        self.text().contains(">>")
    }

    pub fn take_clipboard(&mut self) -> Option<String> {
        self.clipboard.take()
    }

    /// Limpa a tela pelo próprio programa, como o `clear` do terminal do desktop.
    pub fn clear(&mut self, send: &mut dyn FnMut(u64, TerminalRequest)) {
        self.submit(TerminalRequest::Input { bytes: vec![0x0c] }, send);
    }

    /// Desenha e trata teclado, rato, seleção e rolagem, devolvendo os pedidos ao servidor.
    pub fn show(&mut self, ui: &mut egui::Ui, font_size: f32, take_focus: bool, send: &mut dyn FnMut(u64, TerminalRequest)) {
        let id = self.ui_id();
        let frame = self.view.interact(ui, id, &self.grid, font_size, take_focus);
        self.view.paint(ui, &self.grid, &frame);
        for request in frame.requests {
            self.submit(request, send);
        }
    }

    fn submit(&mut self, request: TerminalRequest, send: &mut dyn FnMut(u64, TerminalRequest)) {
        // o tamanho muda aos poucos enquanto o painel é arrastado; só o último de cada tamanho interessa
        if let TerminalRequest::Resize { columns, rows } = request {
            if self.last_resize == Some((columns, rows)) {
                return;
            }
            self.last_resize = Some((columns, rows));
        }
        match self.id {
            Some(id) => send(id, request),
            None => self.pending.push(request),
        }
    }
}
