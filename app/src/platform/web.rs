// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plataforma do navegador: cada operação vira um pedido ao servidor local, no mesmo
//! WebSocket da sessão. Nada bloqueia: a resposta chega depois, por [`Platform::poll`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use wasm_bindgen::JsCast;
use wire::platform::{EnvironmentInfo, PlatformEvent, PlatformRequest, SearchOptions};
use wire::terminal::{ConsoleEvent, ConsoleRequest, TerminalRequest};

use super::{Connection, DialogRequest, Entry, PlatformNotice, PlatformResult, Reply, SearchHit, SearchUpdate};
use crate::session::WebSession;

/// A mensagem que o usuário vê quando uma operação do desktop ainda não tem equivalente no navegador.
pub const UNAVAILABLE: &str = "Esta operação ainda não está disponível no navegador.";

/// Avisa o usuário. Só há uma janela quando o wasm está rodando no navegador.
fn notify_unavailable() {
    if let Some(window) = web_sys::window() {
        let _ = window.alert_with_message(UNAVAILABLE);
    }
}

/// Entrega um arquivo ao usuário pelo download da página. Não grava no servidor: o
/// navegador é quem escolhe onde guardar (pasta de downloads do usuário).
pub fn download(name: &str, mime: &str, bytes: &[u8]) -> Result<(), String> {
    use eframe::wasm_bindgen::JsCast;

    let window = web_sys::window().ok_or_else(|| "sem janela".to_string())?;
    let document = window.document().ok_or_else(|| "sem documento".to_string())?;
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)
        .map_err(|_| "não consegui montar o arquivo para download".to_string())?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "não consegui criar o endereço do download".to_string())?;
    let anchor = document
        .create_element("a")
        .map_err(|_| "não consegui criar o link de download".to_string())?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "elemento de download inesperado".to_string())?;
    anchor.set_href(&url);
    anchor.set_download(name);
    if let Some(body) = document.body() {
        let _ = body.append_child(&anchor);
    }
    anchor.click();
    anchor.remove();
    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

/// Busca em andamento: as partes chegam pelo socket e ficam aqui até a interface recolher.
struct WebSearch {
    hits: Vec<SearchHit>,
    done: bool,
    cancelled: bool,
    error: Option<String>,
}

/// Pedidos de arquivos, ambiente e estado do servidor local.
pub struct Platform {
    session: Arc<WebSession>,
    /// pasta do projeto tal como o servidor a vê; os pedidos levam caminhos relativos a ela
    root: Arc<Mutex<Option<PathBuf>>>,
    next: AtomicU64,
    /// prefixo único desta página: os `id` não colidem com os de antes de recarregar,
    /// cujos eventos o servidor volta a mandar ao ligar o socket.
    prefix: String,
    searches: Arc<Mutex<HashMap<u64, WebSearch>>>,
    next_search: AtomicU64,
    /// avisos de upload/download para a interface mostrar
    notices: Arc<Mutex<Vec<PlatformNotice>>>,
}

impl Platform {
    /// Abre o console do kernel ativo (ou o shell, com `None`). Quem escolhe pasta, arquivo de
    /// conexão e processo é o servidor; a resposta chega por [`Platform::console_events`].
    pub fn open_console(&self, kernel: Option<&str>) {
        let request = match kernel {
            Some(kernel) => ConsoleRequest::Open { kernel: kernel.to_string() },
            None => ConsoleRequest::Shell,
        };
        self.session.submit_console(request);
    }

    /// Teclado, colagem, redimensionamento, rolagem, seleção ou cópia de um console aberto.
    pub fn console_send(&self, console: u64, request: TerminalRequest) {
        self.session.submit_console(ConsoleRequest::Terminal { console, request });
    }

    /// Fecha o console no servidor (processo e arquivos de conexão).
    pub fn close_console(&self, console: u64) {
        self.session.submit_console(ConsoleRequest::Close { console });
    }

    /// Eventos de console recebidos desde o último ciclo.
    pub fn console_events(&self) -> Vec<ConsoleEvent> {
        self.session.drain_console()
    }

    pub fn new(session: Arc<WebSession>) -> Self {
        let stamp = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos());
        Self {
            session,
            root: Arc::new(Mutex::new(None)),
            next: AtomicU64::new(1),
            prefix: format!("plataforma-{stamp}"),
            searches: Arc::new(Mutex::new(HashMap::new())),
            next_search: AtomicU64::new(1),
            notices: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn is_web(&self) -> bool {
        true
    }

    /// Estado do WebSocket da sessão: ligado, ou caindo e a tentar de novo.
    pub fn connection(&self) -> Connection {
        self.session.connection()
    }

    pub fn root(&self) -> Option<PathBuf> {
        self.root.lock().expect("pasta do projeto").clone()
    }

    /// Caminho relativo à pasta do projeto, como o servidor espera.
    fn relative(&self, path: &Path) -> Result<String, String> {
        let root = self.root.lock().expect("pasta do projeto").clone();
        let Some(root) = root else {
            return Err("a pasta do projeto ainda não foi recebida do servidor".to_string());
        };
        let relative = path.strip_prefix(&root).map_err(|_| "caminho fora da pasta do projeto".to_string())?;
        Ok(relative.to_string_lossy().replace('\\', "/"))
    }

    fn submit(&self, request: PlatformRequest) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.session.submit_platform(&format!("{}-{id}", self.prefix), request);
        id
    }

    pub fn entries(&self, dir: &Path, show_hidden: bool) -> Reply<Vec<Entry>> {
        match self.relative(dir) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::ListDir { path, show_hidden })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn read_text(&self, path: &Path) -> Reply<String> {
        match self.relative(path) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::Read { path, max_bytes: None })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn write_text(&self, path: &Path, text: &str) -> Reply<()> {
        match self.relative(path) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::Write { path, content: text.to_string() })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn create_file(&self, path: &Path) -> Reply<()> {
        match self.relative(path) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::CreateFile { path })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn create_dir(&self, path: &Path) -> Reply<()> {
        match self.relative(path) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::CreateDir { path })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn copy(&self, from: &Path, to: &Path) -> Reply<()> {
        match (self.relative(from), self.relative(to)) {
            (Ok(from), Ok(to)) => Reply::Pending(self.submit(PlatformRequest::Copy { from, to })),
            (Err(error), _) | (_, Err(error)) => Reply::Ready(Err(error)),
        }
    }

    pub fn move_entry(&self, from: &Path, to: &Path) -> Reply<()> {
        match (self.relative(from), self.relative(to)) {
            (Ok(from), Ok(to)) => Reply::Pending(self.submit(PlatformRequest::Move { from, to })),
            (Err(error), _) | (_, Err(error)) => Reply::Ready(Err(error)),
        }
    }

    pub fn rename(&self, path: &Path, name: &str) -> Reply<()> {
        match self.relative(path) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::Rename { path, name: name.to_string() })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn delete(&self, path: &Path) -> Reply<()> {
        match self.relative(path) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::Delete { path })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn replace(&self, from: &Path, to: &Path) -> Reply<()> {
        match (self.relative(from), self.relative(to)) {
            (Ok(from), Ok(to)) => Reply::Pending(self.submit(PlatformRequest::Replace { from, to })),
            (Err(error), _) | (_, Err(error)) => Reply::Ready(Err(error)),
        }
    }

    pub fn stat(&self, path: &Path) -> Reply<Entry> {
        match self.relative(path) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::Stat { path })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    /// O navegador escolhe o seletor desenhado pela interface, não o do sistema.
    pub fn native_dialog(&self, _request: &DialogRequest) -> Option<PathBuf> {
        None
    }

    /// Área de transferência da página. A recusa do navegador vira aviso na tela, não só log.
    pub fn copy_text(&self, _ctx: &egui::Context, text: &str) {
        let Some(window) = web_sys::window() else { return };
        if !window.is_secure_context() {
            clipboard_failed(&self.notices, "a página não está num contexto seguro".to_string());
            return;
        }
        let notices = self.notices.clone();
        let promise = window.navigator().clipboard().write_text(text);
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(error) = wasm_bindgen_futures::JsFuture::from(promise).await {
                clipboard_failed(&notices, js_string(error));
            }
        });
    }

    /// Copia a imagem como PNG, que é o formato que os navegadores aceitam na prancheta.
    pub fn copy_image(&self, _ctx: &egui::Context, image: egui::ColorImage) {
        let Some(window) = web_sys::window() else { return };
        if !window.is_secure_context() {
            clipboard_failed(&self.notices, "a página não está num contexto seguro".to_string());
            return;
        }
        let bytes = match encode_color_image(&image) {
            Ok(bytes) => bytes,
            Err(error) => {
                clipboard_failed(&self.notices, error);
                return;
            }
        };
        let item = match clipboard_item("image/png", &bytes) {
            Ok(item) => item,
            Err(error) => {
                clipboard_failed(&self.notices, js_string(error));
                return;
            }
        };
        let notices = self.notices.clone();
        let items = js_sys::Array::of1(&item);
        let promise = window.navigator().clipboard().write(&items);
        wasm_bindgen_futures::spawn_local(async move {
            if let Err(error) = wasm_bindgen_futures::JsFuture::from(promise).await {
                clipboard_failed(&notices, js_string(error));
            }
        });
    }

    /// Título da aba do navegador (arquivo aberto e marca de alterações).
    pub fn set_title(&self, _ctx: &egui::Context, title: &str) {
        if let Some(document) = web_sys::window().and_then(|window| window.document()) {
            document.set_title(title);
        }
    }

    /// Liga ou desliga o aviso do navegador ao fechar a página com alterações não salvas.
    pub fn set_unsaved(&self, unsaved: bool) {
        crate::web::UNSAVED.store(unsaved, Ordering::Relaxed);
    }

    /// Reafirma o tamanho em pixels do canvas quando a densidade da tela muda.
    pub fn sync_display(&self) {
        crate::web::sync_canvas_pixels();
    }

    /// `git` corre no servidor, na pasta do projeto: não há processo na página.
    pub fn git(&self, dir: &Path, args: &[String]) -> Reply<String> {
        match self.relative(dir) {
            Ok(path) => Reply::Pending(self.submit(PlatformRequest::Git { path, args: args.to_vec() })),
            Err(error) => Reply::Ready(Err(error)),
        }
    }

    pub fn search_start(&self, dir: &Path, query: &str, options: &SearchOptions) -> u64 {
        let token = self.next_search.fetch_add(1, Ordering::Relaxed);
        match self.relative(dir) {
            Ok(path) => {
                let request = PlatformRequest::Search { token, path, query: query.to_string(), options: options.clone() };
                self.searches
                    .lock()
                    .expect("buscas")
                    .insert(token, WebSearch { hits: Vec::new(), done: false, cancelled: false, error: None });
                self.submit(request);
            }
            Err(error) => {
                self.searches.lock().expect("buscas").insert(
                    token,
                    WebSearch { hits: Vec::new(), done: true, cancelled: false, error: Some(error) },
                );
            }
        }
        token
    }

    pub fn search_poll(&self, token: u64) -> Option<SearchUpdate> {
        let mut searches = self.searches.lock().expect("buscas");
        let search = searches.get_mut(&token)?;
        let hits = std::mem::take(&mut search.hits);
        let update = SearchUpdate { hits, done: search.done, cancelled: search.cancelled, error: search.error.clone() };
        if update.done {
            searches.remove(&token);
        }
        Some(update)
    }

    pub fn search_cancel(&self, token: u64) {
        self.submit(PlatformRequest::CancelSearch { token });
    }

    /// Abre o seletor de arquivos do sistema (input do navegador) e envia cada escolha ao
    /// servidor. Os avisos chegam por [`Platform::take_notices`].
    pub fn upload(&self, dir: &Path) -> Result<(), String> {
        let window = web_sys::window().ok_or_else(|| "sem janela".to_string())?;
        let document = window.document().ok_or_else(|| "sem documento".to_string())?;
        // Um input por vez: o anterior fica no DOM para o evento que chega depois do clique.
        if let Some(previous) = document.get_element_by_id("matcraft-upload") {
            previous.remove();
        }
        let element = document.create_element("input").map_err(js_string)?;
        let input: web_sys::HtmlInputElement = element.dyn_into().map_err(|_| "input inválido".to_string())?;
        input.set_type("file");
        input.set_multiple(true);
        input.set_id("matcraft-upload");
        input.style().set_property("display", "none").map_err(js_string)?;
        document.body().ok_or_else(|| "sem body".to_string())?.append_child(&input).map_err(js_string)?;

        let root = self.root.clone();
        let notices = self.notices.clone();
        let dir = dir.to_path_buf();
        let chosen = input.clone();
        let on_change = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            let input = chosen.clone();
            let root = root.clone();
            let notices = notices.clone();
            let dir = dir.clone();
            wasm_bindgen_futures::spawn_local(async move {
                upload_files(input, dir, root, notices).await;
            });
        });
        input.set_onchange(Some(on_change.as_ref().unchecked_ref()));
        on_change.forget();
        input.click();
        Ok(())
    }

    /// Baixa o arquivo do projeto: busca os bytes no servidor e entrega ao navegador como
    /// download. Buscar primeiro dá o conteúdo e o erro ao próprio app, e o teste vê o pedido.
    pub fn download(&self, path: &Path) -> Result<(), String> {
        let relative = self.relative(path)?;
        let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "arquivo".into());
        let path = path.to_path_buf();
        let notices = self.notices.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let Some(window) = web_sys::window() else { return };
            let Ok(response) = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(&format!(
                "/api/download?path={}",
                percent_encode(&relative)
            )))
            .await
            else {
                return;
            };
            let Ok(response) = response.dyn_into::<web_sys::Response>() else { return };
            if !response.ok() {
                return;
            }
            let Ok(promise) = response.array_buffer() else { return };
            let Ok(buffer) = wasm_bindgen_futures::JsFuture::from(promise).await else { return };
            let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
            let parts = js_sys::Array::new();
            parts.push(&js_sys::Uint8Array::from(&bytes[..]));
            let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence(&parts) else { return };
            let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else { return };
            let Some(document) = window.document() else { return };
            if let Ok(element) = document.create_element("a") {
                if let Ok(anchor) = element.dyn_into::<web_sys::HtmlAnchorElement>() {
                    anchor.set_href(&url);
                    anchor.set_download(&name);
                    if let Some(body) = document.body() {
                        let _ = body.append_child(&anchor);
                        anchor.click();
                        anchor.remove();
                    }
                }
            }
            let _ = web_sys::Url::revoke_object_url(&url);
            notices.lock().expect("avisos").push(PlatformNotice::Downloaded { path });
        });
        Ok(())
    }

    pub fn take_notices(&self) -> Vec<PlatformNotice> {
        std::mem::take(&mut *self.notices.lock().expect("avisos"))
    }

    pub fn read_state(&self) -> Reply<Option<String>> {
        Reply::Pending(self.submit(PlatformRequest::ReadState))
    }

    pub fn write_state(&self, text: &str) -> Reply<()> {
        Reply::Pending(self.submit(PlatformRequest::WriteState { content: text.to_string() }))
    }

    pub fn environment(&self) -> Reply<EnvironmentInfo> {
        Reply::Pending(self.submit(PlatformRequest::Environment))
    }

    /// Respostas de plataforma recebidas desde o último ciclo, com o `id` do pedido.
    pub fn poll(&self) -> Vec<(u64, PlatformResult)> {
        let prefix = format!("{}-", self.prefix);
        let mut results = Vec::new();
        for (id, event) in self.session.drain_platform() {
            let id = id.strip_prefix(&prefix).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
            if let PlatformEvent::SearchResults { token, hits, done, cancelled, error } = event {
                self.merge_search(token, hits, done, cancelled, error);
                continue;
            }
            if let PlatformEvent::Environment(info) = &event {
                *self.root.lock().expect("pasta do projeto") = Some(PathBuf::from(&info.project));
            }
            results.push((id, resolve(event, &self.root)));
        }
        results
    }

    fn merge_search(&self, token: u64, hits: Vec<wire::platform::SearchHit>, done: bool, cancelled: bool, error: Option<String>) {
        let root = self.root.lock().expect("pasta do projeto").clone();
        let mut searches = self.searches.lock().expect("buscas");
        let search = searches.entry(token).or_insert_with(|| WebSearch {
            hits: Vec::new(),
            done: false,
            cancelled: false,
            error: None,
        });
        search.hits.extend(hits.into_iter().map(|hit| SearchHit {
            path: join(&root, hit.path),
            line: hit.line,
            text: hit.text,
        }));
        search.done |= done;
        search.cancelled |= cancelled;
        if error.is_some() {
            search.error = error;
        }
    }
}

/// Lê os arquivos escolhidos no input e envia cada um ao servidor.
async fn upload_files(
    input: web_sys::HtmlInputElement,
    dir: PathBuf,
    root: Arc<Mutex<Option<PathBuf>>>,
    notices: Arc<Mutex<Vec<PlatformNotice>>>,
) {
    use wasm_bindgen_futures::JsFuture;

    let window = match web_sys::window() {
        Some(window) => window,
        None => return,
    };
    let Some(files) = input.files() else { return };
    let mut count = 0;
    let mut failed = Vec::new();
    for index in 0..files.length() {
        let Some(file) = files.get(index) else { continue };
        let Some(relative) = root
            .lock()
            .expect("pasta do projeto")
            .clone()
            .and_then(|root| dir.join(&file.name()).strip_prefix(&root).ok().map(|path| path.to_string_lossy().replace('\\', "/")))
        else {
            failed.push(file.name());
            continue;
        };
        let name = file.name();
        let bytes = match JsFuture::from(file.array_buffer()).await {
            Ok(buffer) => js_sys::Uint8Array::new(&buffer).to_vec(),
            Err(_) => {
                failed.push(name);
                continue;
            }
        };
        let mut status = upload_request(&window, &relative, &bytes, false).await;
        // O servidor não substitui um arquivo existente sem `overwrite=1`; a página pergunta.
        if status == Some(409) {
            if confirm_overwrite(&window, &name) {
                status = upload_request(&window, &relative, &bytes, true).await;
            } else {
                failed.push(name);
                continue;
            }
        }
        if status.is_some_and(|status| (200..300).contains(&status)) {
            count += 1;
        } else {
            failed.push(name);
        }
    }
    notices.lock().expect("avisos").push(PlatformNotice::Uploaded { count, failed });
}

/// Um `PUT` do envio; devolve o código HTTP, ou `None` quando o pedido não chegou a sair.
async fn upload_request(
    window: &web_sys::Window,
    relative: &str,
    bytes: &[u8],
    overwrite: bool,
) -> Option<u16> {
    use wasm_bindgen::JsValue;
    use wasm_bindgen_futures::JsFuture;

    let options = web_sys::RequestInit::new();
    options.set_method("PUT");
    options.set_body(&JsValue::from(js_sys::Uint8Array::from(bytes)));
    let url = if overwrite {
        format!("/api/upload?overwrite=true&path={}", percent_encode(relative))
    } else {
        format!("/api/upload?path={}", percent_encode(relative))
    };
    let request = web_sys::Request::new_with_str_and_init(&url, &options).ok()?;
    let response = JsFuture::from(window.fetch_with_request(&request)).await.ok()?;
    let response: web_sys::Response = response.dyn_into().ok()?;
    Some(response.status())
}

/// Pergunta antes de substituir um arquivo que já existe no projeto.
fn confirm_overwrite(window: &web_sys::Window, name: &str) -> bool {
    window
        .confirm_with_message(&format!("Já existe {name} na pasta. Substituir?"))
        .unwrap_or(false)
}

/// Avisa (toast e uma janela do próprio navegador) que a prancheta recusou a escrita.
fn clipboard_failed(notices: &Arc<Mutex<Vec<PlatformNotice>>>, message: String) {
    notices.lock().expect("avisos").push(PlatformNotice::ClipboardFailed(message.clone()));
    if let Some(window) = web_sys::window() {
        let _ = window.alert_with_message(&format!(
            "Não foi possível copiar para a área de transferência: {message}"
        ));
    }
}

/// PNG em memória para a prancheta do navegador, sem passar pelo disco do servidor.
fn encode_color_image(image: &egui::ColorImage) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;

    let mut rgba = Vec::with_capacity(image.pixels.len() * 4);
    for pixel in &image.pixels {
        rgba.extend_from_slice(&pixel.to_array());
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, image.width() as u32, image.height() as u32, image::ExtendedColorType::Rgba8)
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// Um `ClipboardItem` com um único tipo (o navegador exige um dicionário de promessas).
fn clipboard_item(mime: &str, bytes: &[u8]) -> Result<web_sys::ClipboardItem, wasm_bindgen::JsValue> {
    let parts = js_sys::Array::new();
    parts.push(&js_sys::Uint8Array::from(bytes));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
    let record = js_sys::Object::new();
    js_sys::Reflect::set(&record, &wasm_bindgen::JsValue::from_str(mime), &blob)?;
    web_sys::ClipboardItem::new_with_record_from_str_to_blob_promise(&record)
}

fn join(root: &Option<PathBuf>, path: String) -> PathBuf {
    match root {
        Some(root) => root.join(path),
        None => PathBuf::from(path),
    }
}

fn resolve(event: PlatformEvent, root: &Mutex<Option<PathBuf>>) -> PlatformResult {
    let root = root.lock().expect("pasta do projeto").clone();
    match event {
        PlatformEvent::Listed { path, entries } => PlatformResult::Listed {
            path: join(&root, path),
            entries: entries
                .into_iter()
                .map(|entry| Entry {
                    path: join(&root, entry.path),
                    name: entry.name,
                    is_dir: entry.is_dir,
                    expandable: entry.is_dir,
                    size: entry.size,
                    modified: entry.modified,
                })
                .collect(),
        },
        PlatformEvent::Read { path, content, .. } => PlatformResult::Read { path: join(&root, path), content },
        PlatformEvent::Written { path, .. } => PlatformResult::Written { path: join(&root, path) },
        PlatformEvent::Created { path, dir } => PlatformResult::Created { path: join(&root, path), dir },
        PlatformEvent::Copied { from, to } => PlatformResult::Copied { from: join(&root, from), to: join(&root, to) },
        PlatformEvent::Moved { from, to } => PlatformResult::Moved { from: join(&root, from), to: join(&root, to) },
        PlatformEvent::Renamed { from, to } => PlatformResult::Renamed { from: join(&root, from), to: join(&root, to) },
        PlatformEvent::Replaced { from, to } => PlatformResult::Replaced { from: join(&root, from), to: join(&root, to) },
        PlatformEvent::Deleted { path } => PlatformResult::Deleted { path: join(&root, path) },
        PlatformEvent::Stat { path, entry } => PlatformResult::Stat {
            path: join(&root, path),
            entry: Entry {
                path: join(&root, entry.path),
                name: entry.name,
                is_dir: entry.is_dir,
                expandable: entry.is_dir,
                size: entry.size,
                modified: entry.modified,
            },
        },
        PlatformEvent::State { content } => PlatformResult::State(content),
        PlatformEvent::StateSaved { .. } => PlatformResult::StateSaved,
        PlatformEvent::Environment(info) => PlatformResult::Environment(info),
        PlatformEvent::Git { output } => PlatformResult::Git { output },
        PlatformEvent::Error { op, message } => PlatformResult::Error { op, message },
        PlatformEvent::StateSaved { .. } | PlatformEvent::SearchResults { .. } => PlatformResult::Error {
            op: "platform".to_string(),
            message: "evento de plataforma inesperado".to_string(),
        },
    }
}

/// Percent-encoding suficiente para um caminho em `?path=`.
fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(*byte));
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn js_string(error: wasm_bindgen::JsValue) -> String {
    error.as_string().unwrap_or_else(|| format!("{error:?}"))
}

/// Figura interativa (Plotly/WGLMakie): um `iframe` sobre o canvas, isolado da página.
///
/// `sandbox="allow-scripts"` dá ao documento uma origem opaca: o gráfico roda e desenha, mas não
/// lê o DOM da página, não usa a credencial da sessão e não pode navegar a aba. `referrerpolicy`
/// evita mandar o endereço (com a credencial na consulta) a quem serve o plotly.js.
mod interactive_frame {
    use std::cell::RefCell;

    use wasm_bindgen::JsCast;

    struct Frame {
        number: u64,
        element: web_sys::Element,
        html_hash: u64,
    }

    std::thread_local! {
        static FRAME: RefCell<Option<Frame>> = const { RefCell::new(None) };
    }

    /// Mostra o HTML no `iframe` e mantém a área alinhada com o canvas do egui.
    /// `html = None` só reposiciona o que já está aberto.
    pub fn show(number: u64, html: Option<&str>, rect: egui::Rect, screen: egui::Vec2) -> Result<(), String> {
        let window = web_sys::window().ok_or_else(|| "sem janela".to_string())?;
        let document = window.document().ok_or_else(|| "sem documento".to_string())?;
        let canvas = document
            .get_element_by_id("matcraft")
            .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .ok_or_else(|| "sem o canvas da interface".to_string())?;
        // O canvas ocupa a página; pontos do egui → pixels CSS pelo tamanho em que ele foi desenhado.
        let scale_x = if screen.x > 0.0 { canvas.client_width() as f32 / screen.x } else { 1.0 };
        let scale_y = if screen.y > 0.0 { canvas.client_height() as f32 / screen.y } else { 1.0 };
        FRAME.with(|frame| {
            let mut frame = frame.borrow_mut();
            if frame.as_ref().is_none_or(|frame| frame.number != number) {
                if let Some(previous) = frame.take() {
                    previous.element.remove();
                }
                let body = document.body().ok_or_else(|| "sem body".to_string())?;
                let element = document.create_element("iframe").map_err(js_string)?;
                element.set_id("matcraft-interactive");
                element.set_attribute("sandbox", "allow-scripts").map_err(js_string)?;
                element.set_attribute("referrerpolicy", "no-referrer").map_err(js_string)?;
                element.set_attribute("title", "Figura interativa").map_err(js_string)?;
                body.append_child(&element).map_err(js_string)?;
                *frame = Some(Frame { number, element, html_hash: 0 });
            }
            let current = frame.as_mut().expect("iframe");
            let element = &current.element;
            if let Some(html) = html {
                let hash = hash(html.as_bytes());
                if hash != current.html_hash {
                    element.set_attribute("srcdoc", html).map_err(js_string)?;
                    current.html_hash = hash;
                }
            }
            if let Some(style) = element.dyn_ref::<web_sys::HtmlElement>().map(|element| element.style()) {
                let _ = style.set_property("position", "fixed");
                let _ = style.set_property("left", &format!("{:.1}px", rect.left() * scale_x));
                let _ = style.set_property("top", &format!("{:.1}px", rect.top() * scale_y));
                let _ = style.set_property("width", &format!("{:.1}px", rect.width() * scale_x));
                let _ = style.set_property("height", &format!("{:.1}px", rect.height() * scale_y));
                let _ = style.set_property("border", "0");
                let _ = style.set_property("margin", "0");
                let _ = style.set_property("padding", "0");
                let _ = style.set_property("background", "#ffffff");
                let _ = style.set_property("z-index", "20");
            }
            Ok(())
        })
    }

    /// Some com o `iframe` (janela Figures fechada, figura de volta à imagem ou página a sair).
    pub fn hide() {
        FRAME.with(|frame| {
            if let Some(frame) = frame.borrow_mut().take() {
                frame.element.remove();
            }
        });
    }

    /// FNV-1a: só para saber se o HTML mudou e não recarregar o Plotly a cada quadro.
    fn hash(bytes: &[u8]) -> u64 {
        let mut value = 0xcbf2_9ce4_8422_2325u64;
        for byte in bytes {
            value ^= u64::from(*byte);
            value = value.wrapping_mul(0x0000_0100_0000_01b3);
        }
        value
    }

    fn js_string(error: wasm_bindgen::JsValue) -> String {
        error.as_string().unwrap_or_else(|| format!("{error:?}"))
    }
}

pub use interactive_frame::{hide as hide_interactive_frame, show as show_interactive_frame};

/// No navegador o estado guardado fica no servidor; este caminho é só um rótulo.
pub fn config_dir() -> PathBuf {
    PathBuf::from("matcraft")
}

/// A substituição atômica usa arquivo temporário, que não existe no navegador.
pub fn replace_with_staged_copy(_source: &Path, _destination: &Path, _parent: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Other, UNAVAILABLE))
}

pub fn sandbox_in_flatpak() -> bool {
    false
}

pub fn sandbox_runtime_dir() -> PathBuf {
    config_dir()
}

pub fn sandbox_host_argv(argv: &[String], _env: &[(String, String)], _cwd: Option<&Path>) -> Vec<String> {
    argv.to_vec()
}

/// Terminal do sistema e console do kernel ainda não têm motor no navegador.
pub mod terminal {
    use std::path::PathBuf;

    use super::notify_unavailable;
    use super::UNAVAILABLE;

    pub struct Command {
        pub program: Option<(String, Vec<String>)>,
        pub cwd: Option<PathBuf>,
        pub env: Vec<(String, String)>,
    }

    pub struct Terminal {
        id: egui::Id,
    }

    impl Terminal {
        pub fn spawn(_ctx: &egui::Context, _command: Command) -> std::io::Result<Terminal> {
            notify_unavailable();
            Err(std::io::Error::new(std::io::ErrorKind::Other, UNAVAILABLE))
        }

        /// O servidor é quem abre o console sem janela; no navegador não há processo.
        pub fn spawn_detached(_command: Command) -> std::io::Result<Terminal> {
            notify_unavailable();
            Err(std::io::Error::new(std::io::ErrorKind::Other, UNAVAILABLE))
        }

        pub fn id(&self) -> egui::Id {
            self.id
        }

        pub fn exited(&self) -> Option<i32> {
            Some(1)
        }

        pub fn write(&self, _bytes: impl Into<Vec<u8>>) {}

        pub fn clear(&self) {}

        pub fn paste(&self, _text: &str) {}

        pub fn resize(&self, _cols: u16, _rows: u16) {}

        pub fn text(&self) -> String {
            UNAVAILABLE.to_string()
        }

        pub fn show(&mut self, ui: &mut egui::Ui, _font_size: f32, _take_focus: bool) -> egui::Response {
            ui.label(UNAVAILABLE)
        }
    }
}
