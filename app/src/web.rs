// SPDX-License-Identifier: AGPL-3.0-or-later
//! Entrada no navegador: a mesma interface do desktop (`app::MATCraft`) sobre o WebSocket
//! do servidor local. Não há segunda interface.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Weak};

use eframe::wasm_bindgen::prelude::*;
use eframe::wasm_bindgen::{JsCast, JsValue};
use crate::session::{FrameOut, Session, WebSession};
use crate::wake::Wake;

/// Há alterações no editor que ainda não foram para o servidor. O aviso ao fechar a página
/// (`beforeunload`) lê este estado; a interface atualiza-o no ciclo de desenho.
pub(crate) static UNSAVED: AtomicBool = AtomicBool::new(false);

/// Handle chamado pelo JavaScript para montar e derrubar o eframe.
#[derive(Clone)]
#[wasm_bindgen]
pub struct WebHandle {
    runner: eframe::WebRunner,
}

#[wasm_bindgen]
impl WebHandle {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self { runner: eframe::WebRunner::new() }
    }

    /// Monta a interface do desktop no canvas indicado, com a sessão web e a plataforma web.
    #[wasm_bindgen]
    pub async fn start(&self, canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        install_browser_guards();
        self.runner
            .start(canvas, eframe::WebOptions::default(), Box::new(|cc| {
                let wake: Arc<dyn Wake> = Arc::new(CtxWake(cc.egui_ctx.clone()));
                let session = match ws_url() {
                    Ok(url) => connect_socket(&url, wake.clone()),
                    Err(error) => {
                        // Sem endereço do servidor não há o que tentar: a interface abre e avisa.
                        let session = offline_session(wake.clone());
                        session.set_connection(crate::platform::Connection::Disconnected {
                            attempts: 1,
                            message: error,
                        });
                        session
                    }
                };
                let platform = crate::platform::Platform::new(session.clone());
                Ok(Box::new(crate::app::MATCraft::new(cc, None, Session::Web(session), platform))
                    as Box<dyn eframe::App>)
            }))
            .await?;
        // O eframe nem sempre vê a densidade da tela logo no arranque: acerta o canvas aqui.
        sync_canvas_pixels();
        Ok(())
    }

    #[wasm_bindgen]
    pub fn destroy(&self) {
        self.runner.destroy();
    }
}

#[wasm_bindgen(start)]
pub fn mount() {
    wasm_bindgen_futures::spawn_local(async {
        let document = eframe::web_sys::window().and_then(|window| window.document());
        let Some(document) = document else { return };
        let Some(canvas) = document.get_element_by_id("matcraft") else { return };
        let Ok(canvas) = canvas.dyn_into::<web_sys::HtmlCanvasElement>() else { return };
        let _ = WebHandle::new().start(canvas).await;
    });
}

/// Atalhos que o navegador reserva e o aviso ao fechar a página.
///
/// `Ctrl+N`, `Ctrl+T` e `Ctrl+W` são do próprio navegador: `preventDefault` não os impede.
/// A interface oferece `Ctrl+Alt+N` (script novo), `Ctrl+Alt+T` (terminal), `Ctrl+Alt+W`
/// (fechar a aba do editor) e `Ctrl+Alt+R` (executar). O `F5` é impedido aqui para executar
/// o script, como no desktop; o Ctrl com o acento grave continua a abrir o terminal.
fn install_browser_guards() {
    static INSTALLED: AtomicBool = AtomicBool::new(false);
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    let Some(window) = web_sys::window() else { return };

    let keys = eframe::wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
        |event: web_sys::KeyboardEvent| {
            let command = event.ctrl_key() || event.meta_key();
            let key = event.key();
            let reserved = key == "F5" || (command && matches!(key.as_str(), "n" | "N" | "t" | "T" | "w" | "W" | "`"));
            if reserved {
                event.prevent_default();
            }
        },
    );
    let _ = window.add_event_listener_with_callback("keydown", keys.as_ref().unchecked_ref());
    keys.forget();

    let unload = eframe::wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        |event: web_sys::Event| {
            if UNSAVED.load(Ordering::SeqCst) {
                event.prevent_default();
                let _ = js_sys::Reflect::set(
                    &event,
                    &JsValue::from_str("returnValue"),
                    &JsValue::from_str("Há alterações não salvas no MATCraft."),
                );
            }
        },
    );
    let _ = window.add_event_listener_with_callback("beforeunload", unload.as_ref().unchecked_ref());
    unload.forget();

    let resize = eframe::wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        |_: web_sys::Event| {
            sync_canvas_pixels();
        },
    );
    let _ = window.add_event_listener_with_callback("resize", resize.as_ref().unchecked_ref());
    resize.forget();

    sync_canvas_pixels();
    install_dpr_guard();
}

/// Em telas de alta densidade o canvas precisa de `tamanho em CSS × devicePixelRatio` pixels.
/// O eframe usa o `ResizeObserver`, que em alguns ambientes informa só o tamanho em CSS.
pub(crate) fn sync_canvas_pixels() {
    let Some(window) = web_sys::window() else { return };
    let Some(document) = window.document() else { return };
    let Some(element) = document.get_element_by_id("matcraft") else { return };
    let Ok(canvas) = element.dyn_into::<web_sys::HtmlCanvasElement>() else { return };
    let (css_width, css_height) = (canvas.offset_width(), canvas.offset_height());
    if css_width <= 0 || css_height <= 0 {
        return;
    }
    let dpr = window.device_pixel_ratio();
    let width = (css_width as f64 * dpr).round() as u32;
    let height = (css_height as f64 * dpr).round() as u32;
    if canvas.width() == width && canvas.height() == height {
        return;
    }
    canvas.set_width(width);
    canvas.set_height(height);
}

/// Acompanha a mudança de densidade (mover a janela para outro monitor, zoom do navegador).
fn install_dpr_guard() {
    let Some(window) = web_sys::window() else { return };
    let dpr = window.device_pixel_ratio();
    let Ok(Some(query)) = window.match_media(&format!("(resolution: {dpr}dppx)")) else { return };
    let changed = eframe::wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        |_: web_sys::Event| {
            sync_canvas_pixels();
            install_dpr_guard();
        },
    );
    let _ = query.add_event_listener_with_callback("change", changed.as_ref().unchecked_ref());
    changed.forget();
}

struct CtxWake(egui::Context);

impl Wake for CtxWake {
    fn wake(&self) {
        self.0.request_repaint();
    }
}

struct NullOut;

impl FrameOut for NullOut {
    fn send_frame(&self, _frame: &str) {}
}

fn offline_session(wake: Arc<dyn Wake>) -> Arc<WebSession> {
    Arc::new(WebSession::new(wake, Arc::new(NullOut)))
}

/// Liga a sessão web ao WebSocket do servidor local. Se a ligação cair, a mesma sessão é
/// religada sozinha e os frames escritos enquanto isso ficam na fila.
pub fn connect_socket(url: &str, wake: Arc<dyn Wake>) -> Arc<WebSession> {
    let out = Arc::new(SocketOut::new(url.to_string(), wake.clone()));
    let session = Arc::new(WebSession::new(wake, out.clone()));
    out.attach(&session);
    out.connect();
    session
}

struct SocketOut {
    url: String,
    socket: Mutex<Option<eframe::web_sys::WebSocket>>,
    pending: Mutex<Vec<String>>,
    session: Mutex<Weak<WebSession>>,
    wake: Arc<dyn Wake>,
    /// tentativas de reconexão já falhadas, para o intervalo e o aviso na tela
    attempts: AtomicU32,
    /// há uma reconexão agendada; evita duas para a mesma queda
    reconnecting: AtomicBool,
    /// o socket está aberto; uma queda só é tratada uma vez (onerror e onclose)
    online: AtomicBool,
    /// muda a cada ligação boa, para cancelar uma reconexão agendada que já não é precisa
    epoch: AtomicU32,
}

impl SocketOut {
    fn new(url: String, wake: Arc<dyn Wake>) -> Self {
        Self {
            url,
            socket: Mutex::new(None),
            pending: Mutex::new(Vec::new()),
            session: Mutex::new(Weak::new()),
            wake,
            attempts: AtomicU32::new(0),
            reconnecting: AtomicBool::new(false),
            online: AtomicBool::new(false),
            epoch: AtomicU32::new(0),
        }
    }

    fn attach(&self, session: &Arc<WebSession>) {
        *self.session.lock().expect("sessão") = Arc::downgrade(session);
    }

    fn session(&self) -> Option<Arc<WebSession>> {
        self.session.lock().expect("sessão").upgrade()
    }

    fn set_connection(&self, connection: crate::platform::Connection) {
        if let Some(session) = self.session() {
            session.set_connection(connection);
        }
        self.wake.wake();
    }

    /// Abre um WebSocket novo; se falhar, agenda outra tentativa.
    fn connect(self: &Arc<Self>) {
        self.online.store(true, Ordering::SeqCst);
        let socket = match eframe::web_sys::WebSocket::new(&self.url) {
            Ok(socket) => socket,
            Err(_) => {
                self.lost("o servidor não aceitou a ligação");
                return;
            }
        };
        socket.set_binary_type(eframe::web_sys::BinaryType::Arraybuffer);

        let weak = Arc::downgrade(self);
        let incoming = weak.clone();
        let on_message = eframe::wasm_bindgen::closure::Closure::<dyn FnMut(eframe::web_sys::MessageEvent)>::new(
            move |event: eframe::web_sys::MessageEvent| {
                let Some(out) = incoming.upgrade() else { return };
                let Some(session) = out.session() else { return };
                if let Some(text) = event.data().as_string() {
                    let _ = session.ingest_frame(&text);
                }
            },
        );
        socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        on_message.forget();

        let opened = Arc::downgrade(self);
        let on_open = eframe::wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if let Some(out) = opened.upgrade() {
                out.opened();
            }
        });
        socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
        on_open.forget();

        let failed = Arc::downgrade(self);
        let on_error = eframe::wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if let Some(out) = failed.upgrade() {
                out.lost("a ligação falhou");
            }
        });
        socket.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        on_error.forget();

        let closed = Arc::downgrade(self);
        let on_close = eframe::wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if let Some(out) = closed.upgrade() {
                out.lost("a ligação caiu");
            }
        });
        socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        on_close.forget();

        *self.socket.lock().expect("socket") = Some(socket);
    }

    fn opened(&self) {
        self.attempts.store(0, Ordering::SeqCst);
        self.online.store(true, Ordering::SeqCst);
        self.epoch.fetch_add(1, Ordering::SeqCst);
        self.set_connection(crate::platform::Connection::Connected);
        self.flush();
    }

    /// O socket caiu ou não abriu: avisa a interface e tenta de novo com um intervalo maior.
    fn lost(self: &Arc<Self>, message: &str) {
        if !self.online.swap(false, Ordering::SeqCst) {
            // a primeira chamada já tratou esta queda
            return;
        }
        *self.socket.lock().expect("socket") = None;
        let attempts = self.attempts.fetch_add(1, Ordering::SeqCst) + 1;
        self.set_connection(crate::platform::Connection::Disconnected {
            attempts,
            message: message.to_string(),
        });
        self.schedule(attempts);
    }

    fn schedule(self: &Arc<Self>, attempts: u32) {
        if self.reconnecting.swap(true, Ordering::SeqCst) {
            return;
        }
        // 1 s, 2 s, 4 s e depois de 5 em 5 segundos
        let delay = 1000u32.saturating_mul(1 << attempts.min(2)).min(5000);
        let epoch = self.epoch.load(Ordering::SeqCst);
        let out = self.clone();
        let callback = eframe::wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            out.reconnecting.store(false, Ordering::SeqCst);
            if out.epoch.load(Ordering::SeqCst) != epoch {
                return;
            }
            out.connect();
        });
        match web_sys::window() {
            Some(window) => {
                match window.set_timeout_with_callback_and_timeout_and_arguments_0(
                    callback.as_ref().unchecked_ref(),
                    delay as i32,
                ) {
                    Ok(_) => callback.forget(),
                    Err(_) => {
                        self.reconnecting.store(false, Ordering::SeqCst);
                    }
                }
            }
            None => {
                self.reconnecting.store(false, Ordering::SeqCst);
            }
        }
    }

    fn flush(&self) {
        let frames = {
            let mut pending = self.pending.lock().expect("fila");
            std::mem::take(&mut *pending)
        };
        for frame in frames {
            self.send_now(&frame);
        }
    }

    fn send_now(&self, frame: &str) {
        if let Some(socket) = self.socket.lock().expect("socket").as_ref() {
            if socket.ready_state() == 1 {
                let _ = socket.send_with_str(frame);
            }
        }
    }
}

impl FrameOut for SocketOut {
    fn send_frame(&self, frame: &str) {
        let open = {
            let socket = self.socket.lock().expect("socket");
            socket.as_ref().is_some_and(|socket| socket.ready_state() == 1)
        };
        if open {
            self.send_now(frame);
        } else {
            self.pending.lock().expect("fila").push(frame.to_string());
        }
    }
}

/// Só o teste de navegador liga `window.__matcraftTest`; no uso normal nada é montado.
pub fn ui_state_wanted() -> bool {
    std::thread_local! {
        static WANTED: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
    }
    WANTED.with(|wanted| {
        *wanted.get_or_init(|| {
            eframe::web_sys::window()
                .and_then(|window| js_sys::Reflect::get(&window, &"__matcraftTest".into()).ok())
                .is_some_and(|value| value.is_truthy())
        })
    })
}

/// Publica no canvas o resumo das janelas abertas. O desenho do egui é opaco para o DOM: o teste
/// de navegador lê este atributo em vez de tentar ler a tela.
pub fn publish_ui_state(state: &str) {
    std::thread_local! {
        static LAST: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    }
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if last.as_str() == state {
            return;
        }
        *last = state.to_string();
        if let Some(document) = eframe::web_sys::window().and_then(|window| window.document()) {
            if let Some(canvas) = document.get_element_by_id("matcraft") {
                let _ = canvas.set_attribute("data-matcraft-state", state);
            }
        }
    });
}

fn ws_url() -> Result<String, String> {
    let window = web_sys::window().ok_or_else(|| "sem janela".to_string())?;
    let location = window.location();
    let protocol = location.protocol().map_err(|error| js_string(&error))?;
    let host = location.host().map_err(|error| js_string(&error))?;
    let scheme = if protocol == "https:" { "wss:" } else { "ws:" };
    Ok(format!("{scheme}//{host}/ws"))
}

fn js_string(value: &JsValue) -> String {
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}
