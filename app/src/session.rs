// SPDX-License-Identifier: AGPL-3.0-or-later
//! Envio de pedidos e recepção de eventos, separados do repaint.
//! O desktop executa o pedido no `Host` local. A web manda o mesmo envelope por WebSocket
//! e devolve os eventos ao mesmo `try_recv` do ciclo de atualização.

use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};

use wire::platform::{PlatformEvent, PlatformRequest};
use wire::terminal::{ConsoleEvent, ConsoleRequest};
use wire::{Envelope, SessionRequest, UiEvent, PROTOCOL_VERSION};

use crate::platform::Connection;
use crate::wake::Wake;

/// Para onde a web escreve um frame JSON. O desktop não usa isto.
pub trait FrameOut: Send + Sync {
    fn send_frame(&self, frame: &str);
}

/// Sessão remota. `submit` serializa o pedido. `ingest_frame` entrega um evento ao ciclo de atualização.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct WebSession {
    out: Arc<dyn FrameOut>,
    incoming_tx: Sender<UiEvent>,
    incoming: Mutex<Receiver<UiEvent>>,
    /// eventos de plataforma ainda não recolhidos, com o `id` do pedido que os pediu
    platform_incoming: Mutex<Vec<(String, PlatformEvent)>>,
    /// eventos dos consoles (retratos, diferenças, seleção, fechamento) ainda não recolhidos
    console_incoming: Mutex<Vec<ConsoleEvent>>,
    /// ligação com o servidor; a interface mostra o aviso e recupera o estado ao voltar
    connection: Mutex<Connection>,
    wake: Arc<dyn Wake>,
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl WebSession {
    pub fn new(wake: Arc<dyn Wake>, out: Arc<dyn FrameOut>) -> Self {
        let (incoming_tx, incoming) = mpsc::channel();
        Self {
            out,
            incoming_tx,
            incoming: Mutex::new(incoming),
            platform_incoming: Mutex::new(Vec::new()),
            console_incoming: Mutex::new(Vec::new()),
            connection: Mutex::new(Connection::Connected),
            wake,
        }
    }

    /// Estado atual da ligação, para o aviso na tela e a barra de status.
    pub fn connection(&self) -> Connection {
        self.connection.lock().expect("ligação").clone()
    }

    /// O transporte avisa quando o socket cai ou volta; a interface acorda e trata a mudança.
    pub fn set_connection(&self, connection: Connection) {
        let mut current = self.connection.lock().expect("ligação");
        if *current == connection {
            return;
        }
        *current = connection;
        drop(current);
        self.wake.wake();
    }

    pub fn submit(&self, request: SessionRequest) {
        let frame = serde_json::to_string(&Envelope::new(request)).expect("pedido da sessão é serializável");
        self.out.send_frame(&frame);
        self.wake.wake();
    }

    /// Manda um pedido de plataforma com `id` próprio; a resposta volta pelo mesmo socket.
    pub fn submit_platform(&self, id: &str, request: PlatformRequest) {
        let frame = serde_json::to_string(&Envelope::tagged(id, "", request)).expect("pedido de plataforma é serializável");
        self.out.send_frame(&frame);
        self.wake.wake();
    }

    /// Manda um pedido de console (abrir, teclado, redimensionar, fechar). A resposta chega como
    /// [`ConsoleEvent`] pelo mesmo socket e é recolhida por [`WebSession::drain_console`].
    pub fn submit_console(&self, request: ConsoleRequest) {
        let frame = serde_json::to_string(&Envelope::new(request)).expect("pedido de console é serializável");
        self.out.send_frame(&frame);
        self.wake.wake();
    }

    /// Lê um frame do servidor (`{"v":1,"body":...}`) e acorda a interface.
    /// O corpo é um [`UiEvent`] (kernels), um [`PlatformEvent`] (arquivos, ambiente, estado) ou um
    /// [`ConsoleEvent`] (retrato e eventos de um console).
    pub fn ingest_frame(&self, frame: &str) -> Result<(), String> {
        if let Ok(env) = serde_json::from_str::<Envelope<UiEvent>>(frame) {
            if env.v != PROTOCOL_VERSION {
                return Err(format!("protocolo {PROTOCOL_VERSION} esperado, recebido {}", env.v));
            }
            let _ = self.incoming_tx.send(env.body);
            self.wake.wake();
            return Ok(());
        }
        if let Ok(env) = serde_json::from_str::<Envelope<PlatformEvent>>(frame) {
            if env.v != PROTOCOL_VERSION {
                return Err(format!("protocolo {PROTOCOL_VERSION} esperado, recebido {}", env.v));
            }
            self.platform_incoming.lock().expect("eventos de plataforma").push((env.id, env.body));
            self.wake.wake();
            return Ok(());
        }
        let env: Envelope<ConsoleEvent> = serde_json::from_str(frame).map_err(|error| error.to_string())?;
        if env.v != PROTOCOL_VERSION {
            return Err(format!("protocolo {PROTOCOL_VERSION} esperado, recebido {}", env.v));
        }
        self.console_incoming.lock().expect("eventos de console").push(env.body);
        self.wake.wake();
        Ok(())
    }

    pub fn try_recv(&self) -> Result<UiEvent, TryRecvError> {
        self.incoming.lock().expect("eventos").try_recv()
    }

    /// Recolhe as respostas de plataforma chegaram desde o último ciclo.
    pub fn drain_platform(&self) -> Vec<(String, PlatformEvent)> {
        std::mem::take(&mut *self.platform_incoming.lock().expect("eventos de plataforma"))
    }

    /// Recolhe os eventos dos consoles que chegaram desde o último ciclo.
    pub fn drain_console(&self) -> Vec<ConsoleEvent> {
        std::mem::take(&mut *self.console_incoming.lock().expect("eventos de console"))
    }
}

/// A interface fala com esta sessão. O repaint fica no [`Wake`], fora do `Host`.
pub enum Session {
    #[cfg(not(target_arch = "wasm32"))]
    Desktop(crate::kernel::Bridge),
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Web(Arc<WebSession>),
}

impl Session {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn desktop(ctx: egui::Context) -> Self {
        Session::Desktop(crate::kernel::Bridge::new(ctx))
    }

    pub fn submit(&self, request: SessionRequest) {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Session::Desktop(bridge) => bridge.submit(request),
            Session::Web(web) => web.submit(request),
        }
    }

    pub fn try_recv(&self) -> Result<UiEvent, TryRecvError> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Session::Desktop(bridge) => bridge.rx.try_recv(),
            Session::Web(web) => web.try_recv(),
        }
    }

    pub fn startup(&self) {
        self.submit(SessionRequest::Startup);
    }

    pub fn start(&self, name: &str) {
        self.submit(SessionRequest::Start { name: name.to_string() });
    }

    pub fn execute(&self, kernel: &str, code: &str, run_id: String) {
        self.submit(SessionRequest::Execute { kernel: kernel.to_string(), code: code.to_string(), run_id });
    }

    pub fn workspace(&self, kernel: &str) {
        self.submit(SessionRequest::Workspace { kernel: kernel.to_string() });
    }

    pub fn slice(&self, kernel: &str, var: &str, rows: u64, cols: u64) {
        self.submit(SessionRequest::Slice { kernel: kernel.to_string(), name: var.to_string(), rows, cols });
    }

    pub fn plot_data(&self, kernel: &str, var: &str, rows: u64, cols: u64, token: u64) {
        self.submit(SessionRequest::PlotData { kernel: kernel.to_string(), name: var.to_string(), rows, cols, token });
    }

    pub fn packages(&self, kernel: &str) {
        self.submit(SessionRequest::Packages { kernel: kernel.to_string() });
    }

    pub fn mat_names(&self, kernel: &str, code: String, token: u64) {
        self.submit(SessionRequest::MatNames { kernel: kernel.to_string(), code, token });
    }

    pub fn paths(&self, kernel: &str) {
        self.submit(SessionRequest::Paths { kernel: kernel.to_string() });
    }

    pub fn complete(&self, kernel: &str, code: &str, cursor_pos: usize, token: u64) {
        self.submit(SessionRequest::Complete {
            kernel: kernel.to_string(),
            code: code.to_string(),
            cursor_pos: cursor_pos as u64,
            token,
        });
    }

    pub fn diagnose(&self) {
        self.submit(SessionRequest::Diagnose);
    }

    pub fn send_input(&self, kernel: &str, id: &str, value: &str) {
        self.submit(SessionRequest::Input { kernel: kernel.to_string(), id: id.to_string(), value: value.to_string() });
    }

    pub fn interrupt(&self, kernel: &str) {
        self.submit(SessionRequest::Interrupt { kernel: kernel.to_string() });
    }

    pub fn restart(&self, kernel: &str) {
        self.submit(SessionRequest::Restart { kernel: kernel.to_string() });
    }

    pub fn shutdown(&self, kernel: &str) {
        self.submit(SessionRequest::Shutdown { kernel: kernel.to_string() });
    }

    pub fn shutdown_all(&self) {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Session::Desktop(bridge) => bridge.shutdown_all(),
            Session::Web(web) => web.submit(SessionRequest::ShutdownAll),
        }
    }

    pub fn write_connection_file(&self, kernel: &str, path: &Path) -> Result<(), String> {
        match self {
            #[cfg(not(target_arch = "wasm32"))]
            Session::Desktop(bridge) => bridge.write_connection_file(kernel, path),
            Session::Web(_) => Err("O console ligado ao kernel usa o arquivo de conexão no desktop.".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    struct NopWake;

    impl Wake for NopWake {
        fn wake(&self) {}
    }

    struct MemoryFrames(Mutex<Vec<String>>);

    impl FrameOut for MemoryFrames {
        fn send_frame(&self, frame: &str) {
            self.0.lock().expect("frames").push(frame.to_string());
        }
    }

    #[test]
    fn web_frame_roundtrips_into_the_same_queue_the_ui_drains() {
        let frames = Arc::new(MemoryFrames(Mutex::new(Vec::new())));
        let session = WebSession::new(Arc::new(NopWake), frames.clone());
        session.submit(SessionRequest::Execute {
            kernel: "octave".into(),
            code: "disp(6 * 7)".into(),
            run_id: "run-7".into(),
        });
        let sent = frames.0.lock().unwrap().clone();
        assert_eq!(sent.len(), 1);
        let decoded: Envelope<SessionRequest> = serde_json::from_str(&sent[0]).unwrap();
        assert_eq!(decoded.v, PROTOCOL_VERSION);
        match decoded.body {
            SessionRequest::Execute { run_id, code, .. } => {
                assert_eq!(run_id, "run-7");
                assert_eq!(code, "disp(6 * 7)");
            }
            other => panic!("pedido inesperado: {other:?}"),
        }

        let event = Envelope::new(UiEvent::Info("42".into()));
        session.ingest_frame(&serde_json::to_string(&event).unwrap()).unwrap();
        match session.try_recv() {
            Ok(UiEvent::Info(text)) => assert_eq!(text, "42"),
            other => panic!("evento inesperado: {other:?}"),
        }
        assert!(session.ingest_frame(r#"{"v":2,"body":"Info"}"#).is_err());
    }
}
