// SPDX-License-Identifier: AGPL-3.0-or-later
//! Servidor em `127.0.0.1`. A página, `/api` e `/ws` saem da mesma origem.
//! Cada processo gera uma credencial. Sem ela, e sem `Host` e `Origin` certos, a chamada para.
//! GET e HEAD da própria origem podem vir sem `Origin`, como o navegador faz; os demais não.

use std::collections::{HashMap, HashSet, VecDeque};
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, Method, StatusCode, Uri};
use axum::response::Response;
use axum::response::IntoResponse;
use axum::body::Bytes;
use axum::routing::{get, post, put};
use axum::Router;
use serde::Deserialize;
use tokio::sync::{broadcast, Notify};
use wire::platform::PlatformRequest;
use wire::terminal::ConsoleRequest;
use wire::{Envelope, SessionRequest, UiEvent, PROTOCOL_VERSION};

use crate::kernel::Bridge;
use crate::wake::Wake;

mod boot;
mod platform;
mod terminal;

const COOKIE: &str = "matcraft_session";
const SESSION_HEADER: &str = "x-matcraft-session";
pub const DEFAULT_BIND: &str = "127.0.0.1:8731";
const IDLE_LIMIT: Duration = Duration::from_secs(30 * 60);

struct Gate {
    token: String,
    host: String,
    origin: String,
    dist: PathBuf,
    project: PathBuf,
    session: Arc<LocalSession>,
    platform: platform::Platform,
}

/// Uma ponte `Host` por processo. O Jupyter e o arquivo de conexão ficam neste processo.
struct LocalSession {
    bridge: Arc<Mutex<Bridge>>,
    events: broadcast::Sender<String>,
    notify: Arc<Notify>,
    session_id: String,
    inflight: Mutex<HashMap<String, String>>,
    open_runs: Mutex<HashSet<String>>,
    unconfirmed: Mutex<HashSet<String>>,
    /// consoles do kernel e shells abertos por esta sessão
    terminals: terminal::Terminals,
    /// últimos `ExecDone` já enviados, para quem se liga tarde ainda receber o resultado
    finished: Mutex<VecDeque<String>>,
    clients: Mutex<usize>,
    last_disconnect: Mutex<Option<Instant>>,
    idle: Duration,
}

struct ServerWake(Arc<Notify>);

impl Wake for ServerWake {
    fn wake(&self) {
        self.0.notify_one();
    }
}

#[derive(Deserialize, Default)]
struct SessionQuery {
    session: Option<String>,
}

pub fn main_from_args() -> Result<(), String> {
    let mut bind = DEFAULT_BIND.to_string();
    let mut dist: Option<PathBuf> = None;
    let mut project = std::env::current_dir().map_err(|error| error.to_string())?;
    // o kernel já executa qualquer código com a conta do usuário; o shell do sistema fica desligado
    // por padrão e só liga por opção explícita do servidor
    let mut shell = false;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bind" => {
                bind = args.get(i + 1).cloned().ok_or_else(|| "falta o endereço depois de --bind".to_string())?;
                i += 1;
            }
            "--dist" => {
                dist = Some(PathBuf::from(args.get(i + 1).ok_or_else(|| "falta a pasta depois de --dist".to_string())?));
                i += 1;
            }
            "--project" => {
                project = PathBuf::from(args.get(i + 1).ok_or_else(|| "falta a pasta depois de --project".to_string())?);
                i += 1;
            }
            "--shell" => shell = true,
            "--help" | "-h" => {
                println!("matcraft-serve [--bind 127.0.0.1:8731] [--dist PASTA] [--project PASTA] [--shell]");
                println!("Sem --dist, procura a pasta web junto do executável (`dist/`, `../share/matcraft/dist`) e em `dist` na pasta atual.");
                println!("O shell do sistema no navegador fica desligado sem --shell.");
                return Ok(());
            }
            other => return Err(format!("argumento desconhecido: {other}")),
        }
        i += 1;
    }
    let addr = parse_loopback(&bind)?;
    let dist = boot::resolve_dist(dist)?;
    crate::platform::migrate_config().map_err(|error| format!("falha ao importar as configurações anteriores: {error}"))?;
    let runtime = tokio::runtime::Runtime::new().map_err(|error| format!("falha ao criar o runtime: {error}"))?;
    let mut running = runtime
        .block_on(start_in_with(addr, dist, IDLE_LIMIT, project, shell))
        .map_err(boot::startup_failure)?;
    println!("MATCraft em http://{}/?session={}", running.host, running.token);
    println!("Pasta web: {}", running.dist.display());
    println!("Pasta do projeto: {}", running.project.display());
    if let Some(warning) = boot::kernelspec_warning() {
        eprintln!("aviso: {warning}");
    }
    println!("A API e o WebSocket exigem essa credencial.");
    if shell {
        println!("Shell do sistema: ligado (--shell).");
    }
    let handle = running.handle.take().ok_or_else(|| "servidor sem tarefa".to_string())?;
    // Ctrl+C ou SIGTERM encerram os kernels e os consoles ao passar pelo `Drop` de `Running`
    let result = runtime.block_on(async {
        tokio::select! {
            result = handle => result.map_err(|error| error.to_string())?.map_err(|error| error.to_string()),
            _ = termination_signal() => Ok(()),
        }
    });
    // A ponte tem o próprio runtime, que não pode ser derrubado de dentro de uma tarefa assíncrona.
    // Esta referência garante que a última a cair seja aqui fora, depois do runtime do servidor.
    let session = running.session.clone();
    drop(running);
    drop(runtime);
    drop(session);
    result.map_err(boot::startup_failure)
}

/// Espera o pedido de encerramento do sistema. `Ctrl+C` nos dois alvos; `SIGTERM` é o que um
/// serviço recebe ao parar.
async fn termination_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut terminate = match signal(SignalKind::terminate()) {
            Ok(terminate) => terminate,
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

pub struct Running {
    pub host: String,
    pub origin: String,
    pub token: String,
    pub project: PathBuf,
    pub dist: PathBuf,
    pub addr: SocketAddr,
    handle: Option<tokio::task::JoinHandle<std::io::Result<()>>>,
    pump: Option<tokio::task::JoinHandle<()>>,
    idle_task: Option<tokio::task::JoinHandle<()>>,
    session: Option<Arc<LocalSession>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            shutdown_session(&session);
        }
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
        if let Some(pump) = self.pump.take() {
            pump.abort();
        }
        if let Some(idle_task) = self.idle_task.take() {
            idle_task.abort();
        }
    }
}

pub async fn start(addr: SocketAddr, dist: PathBuf) -> Result<Running, String> {
    start_for(addr, dist, IDLE_LIMIT).await
}

async fn start_for(addr: SocketAddr, dist: PathBuf, idle: Duration) -> Result<Running, String> {
    start_in(addr, dist, idle, std::env::temp_dir()).await
}

async fn start_in(addr: SocketAddr, dist: PathBuf, idle: Duration, project: PathBuf) -> Result<Running, String> {
    start_in_with(addr, dist, idle, project, false).await
}

/// `shell`: libera o shell do sistema no navegador. Só a linha de comando do servidor decide isso.
async fn start_in_with(addr: SocketAddr, dist: PathBuf, idle: Duration, project: PathBuf, shell: bool) -> Result<Running, String> {
    // conexões de consoles que ficaram de um servidor morto não têm dono e podem sair
    crate::console::sweep_consoles();
    if !addr.ip().is_loopback() {
        return Err("O servidor local só escuta em 127.0.0.1.".into());
    }
    let project = project.canonicalize().map_err(|error| format!("a pasta do projeto não existe: {}: {error}", project.display()))?;
    if !project.is_dir() {
        return Err(format!("a pasta do projeto não existe: {}", project.display()));
    }
    let listener = tokio::net::TcpListener::bind(addr).await.map_err(|error| boot::bind_error(addr, &error))?;
    let bound = listener.local_addr().map_err(|error| error.to_string())?;
    let host = format!("{}:{}", bound.ip(), bound.port());
    let gate = Arc::new(Gate {
        token: new_token(),
        origin: format!("http://{host}"),
        host: host.clone(),
        dist: dist.clone(),
        project: project.clone(),
        session: open_session(idle, shell),
        platform: platform::Platform::new(project.clone(), web_state_path()),
    });
    let token = gate.token.clone();
    let origin = gate.origin.clone();
    let kept = gate.session.clone();
    let pump = spawn_pump(gate.session.clone());
    let idle_task = spawn_idle(gate.session.clone());
    let app = router(gate);
    let handle = tokio::spawn(async move { axum::serve(listener, app).await });
    Ok(Running {
        host,
        origin,
        token,
        project,
        dist,
        addr: bound,
        handle: Some(handle),
        pump: Some(pump),
        idle_task: Some(idle_task),
        session: Some(kept),
    })
}

/// Estado da interface web, separado do `state.json` do desktop (`<config>/matcraft/state.json`).
fn web_state_path() -> PathBuf {
    crate::platform::config_dir().join("web").join("state.json")
}

fn open_session(idle: Duration, shell: bool) -> Arc<LocalSession> {
    let notify = Arc::new(Notify::new());
    let bridge = Bridge::with_wake(Arc::new(ServerWake(notify.clone())));
    let (events, _) = broadcast::channel(256);
    Arc::new(LocalSession {
        bridge: Arc::new(Mutex::new(bridge)),
        terminals: terminal::Terminals::new(shell),
        events,
        notify,
        session_id: new_id(),
        inflight: Mutex::new(HashMap::new()),
        open_runs: Mutex::new(HashSet::new()),
        unconfirmed: Mutex::new(HashSet::new()),
        finished: Mutex::new(VecDeque::new()),
        clients: Mutex::new(0),
        last_disconnect: Mutex::new(None),
        idle,
    })
}

fn shutdown_session(session: &Arc<LocalSession>) {
    let session = session.clone();
    let _ = std::thread::spawn(move || {
        // primeiro os consoles (o PTY e o processo), depois os kernels
        session.terminals.close_all();
        if let Ok(bridge) = session.bridge.lock() {
            bridge.shutdown_all();
        }
    })
    .join();
}

fn spawn_idle(session: Arc<LocalSession>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let clients = *session.clients.lock().expect("clientes");
            let due = session.last_disconnect.lock().expect("ociosidade").is_some_and(|when| when.elapsed() >= session.idle);
            if clients == 0 && due {
                shutdown_session(&session);
                session.open_runs.lock().expect("execuções").clear();
                session.unconfirmed.lock().expect("pendências").clear();
                session.finished.lock().expect("resultados").clear();
                *session.last_disconnect.lock().expect("ociosidade") = None;
            }
        }
    })
}

fn spawn_pump(session: Arc<LocalSession>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            session.notify.notified().await;
            loop {
                let next = session.bridge.lock().expect("ponte").rx.try_recv();
                match next {
                    Ok(event) => {
                        settle(&session, &event);
                        let finished = matches!(event, UiEvent::ExecDone { .. });
                        let id = correlation(&session, &event);
                        let frame = Envelope::tagged(id, session.session_id.clone(), event);
                        if let Ok(json) = serde_json::to_string(&frame) {
                            if finished {
                                remember_finished(&session, &json);
                            }
                            let _ = session.events.send(json);
                        }
                    }
                    Err(_) => break,
                }
            }
        }
    })
}

fn router(gate: Arc<Gate>) -> Router {
    Router::new()
        .route("/api/session", get(session_probe))
        .route("/api/files", get(list_files))
        .route("/api/file", get(read_project_file).put(write_project_file))
        .route("/api/rename", post(rename_project_file))
        .route("/api/download", get(download_project_file))
        .route("/api/upload", put(upload_project_file))
        .route("/ws", get(socket))
        .fallback(get(asset))
        .with_state(gate)
}

fn new_token() -> String {
    random_hex(32)
}

fn new_id() -> String {
    random_hex(16)
}

fn random_hex(n: usize) -> String {
    let mut bytes = vec![0u8; n];
    getrandom::getrandom(&mut bytes).expect("entropia do sistema");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn request_key(request: &SessionRequest) -> String {
    match request {
        SessionRequest::Startup | SessionRequest::List | SessionRequest::Diagnose | SessionRequest::ShutdownAll => "list".to_string(),
        SessionRequest::Start { name } => format!("start:{name}"),
        SessionRequest::Execute { run_id, .. } => format!("exec:{run_id}"),
        SessionRequest::Interrupt { kernel } => format!("interrupt:{kernel}"),
        SessionRequest::Restart { kernel } => format!("restart:{kernel}"),
        SessionRequest::Shutdown { kernel } => format!("shutdown:{kernel}"),
        SessionRequest::Input { id, .. } => format!("input:{id}"),
        SessionRequest::Workspace { kernel } => format!("workspace:{kernel}"),
        SessionRequest::Slice { kernel, name, .. } => format!("slice:{kernel}:{name}"),
        SessionRequest::PlotData { token, .. } => format!("plot:{token}"),
        SessionRequest::Packages { kernel } => format!("packages:{kernel}"),
        SessionRequest::MatNames { token, .. } => format!("mat:{token}"),
        SessionRequest::Paths { kernel } => format!("paths:{kernel}"),
        SessionRequest::Complete { token, .. } => format!("complete:{token}"),
        SessionRequest::WriteConnectionFile { kernel, .. } => format!("connection:{kernel}"),
    }
}

fn take_prefix(map: &mut HashMap<String, String>, prefix: &str) -> String {
    let key = map.keys().find(|key| key.starts_with(prefix)).cloned();
    key.and_then(|key| map.remove(&key)).unwrap_or_default()
}

/// Cola o id do pedido no evento que fecha esse pedido. Saídas de uma execução copiam o id sem consumir, e guardam o `run_id` no próprio evento.
fn correlation(session: &LocalSession, event: &UiEvent) -> String {
    let mut map = session.inflight.lock().expect("pedidos");
    match event {
        UiEvent::ExecDone { run_id, .. } => map.remove(&format!("exec:{run_id}")).unwrap_or_default(),
        UiEvent::Iopub { parent: Some(run_id), .. } | UiEvent::InputRequest { parent: Some(run_id), .. } => {
            map.get(&format!("exec:{run_id}")).cloned().unwrap_or_default()
        }
        UiEvent::Started { name, .. } => map.remove(&format!("start:{name}")).unwrap_or_default(),
        UiEvent::Stopped { name } => map.remove(&format!("shutdown:{name}")).unwrap_or_default(),
        UiEvent::Kernels(_) | UiEvent::Diagnostics(_) => map.remove("list").unwrap_or_default(),
        UiEvent::Info(text) if text.starts_with("interromper") => take_prefix(&mut map, "interrupt:"),
        UiEvent::Info(text) if text.starts_with("reiniciar") || text.starts_with("Kernel ") => take_prefix(&mut map, "restart:"),
        UiEvent::Workspace { kernel, .. } => map.remove(&format!("workspace:{kernel}")).unwrap_or_default(),
        UiEvent::Packages { kernel, .. } => map.remove(&format!("packages:{kernel}")).unwrap_or_default(),
        UiEvent::Paths { kernel, .. } => map.remove(&format!("paths:{kernel}")).unwrap_or_default(),
        UiEvent::Completion { token, .. } => map.remove(&format!("complete:{token}")).unwrap_or_default(),
        UiEvent::MatNames { token, .. } => map.remove(&format!("mat:{token}")).unwrap_or_default(),
        UiEvent::PlotData { token, .. } => map.remove(&format!("plot:{token}")).unwrap_or_default(),
        UiEvent::Slice { name, .. } => {
            let key = map.keys().find(|key| key.starts_with("slice:") && key.ends_with(&format!(":{name}"))).cloned();
            key.and_then(|key| map.remove(&key)).unwrap_or_default()
        }
        _ => String::new(),
    }
}

fn tokens_eq(left: &str, right: &str) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.bytes().zip(right.bytes()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn header_str<'a>(headers: &'a HeaderMap, name: &header::HeaderName) -> &'a str {
    headers.get(name).and_then(|value| value.to_str().ok()).unwrap_or("")
}

fn credential(headers: &HeaderMap) -> Option<String> {
    if let Some(value) = headers.get(SESSION_HEADER).and_then(|value| value.to_str().ok()) {
        return Some(value.to_string());
    }
    let cookie = header_str(headers, &header::COOKIE);
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix(&format!("{COOKIE}=")) {
            return Some(value.to_string());
        }
    }
    None
}

fn host_ok(headers: &HeaderMap, expected: &str) -> bool {
    header_str(headers, &header::HOST).eq_ignore_ascii_case(expected)
}

/// O `Sec-Fetch-Site` só restringe quando vem. A ausência do cabeçalho não é motivo para recusar.
fn fetch_site_ok(headers: &HeaderMap) -> bool {
    match headers.get("sec-fetch-site") {
        None => true,
        Some(value) => match value.to_str() {
            Ok(site) => site.eq_ignore_ascii_case("same-origin") || site.eq_ignore_ascii_case("none"),
            Err(_) => false,
        },
    }
}

/// O navegador não manda `Origin` num GET/HEAD para a própria origem. Nesses métodos o cabeçalho
/// pode faltar, mas um `Origin` presente e diferente continua sendo recusado.
fn origin_ok(headers: &HeaderMap, expected: &str, allow_missing: bool) -> bool {
    match headers.get(header::ORIGIN) {
        Some(value) => value.to_str().ok() == Some(expected),
        None => allow_missing && fetch_site_ok(headers),
    }
}

fn authorize_with(gate: &Gate, headers: &HeaderMap, allow_missing_origin: bool) -> Result<(), StatusCode> {
    if !host_ok(headers, &gate.host) || !origin_ok(headers, &gate.origin, allow_missing_origin) {
        return Err(StatusCode::FORBIDDEN);
    }
    match credential(headers) {
        Some(value) if tokens_eq(&value, &gate.token) => Ok(()),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

/// GET e HEAD podem dispensar o `Origin`; PUT, POST e o WebSocket (GET, mas com outro portão) não.
fn authorize(gate: &Gate, method: &Method, headers: &HeaderMap) -> Result<(), StatusCode> {
    let allow_missing_origin = *method == Method::GET || *method == Method::HEAD;
    authorize_with(gate, headers, allow_missing_origin)
}

async fn session_probe(State(gate): State<Arc<Gate>>, method: Method, headers: HeaderMap) -> Response {
    if let Err(status) = authorize(&gate, &method, &headers) {
        return status.into_response();
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(format!(
            r#"{{"v":1,"ok":true,"origin":"{}","session":"{}"}}"#,
            gate.origin, gate.session.session_id
        )))
        .unwrap()
}

async fn socket(State(gate): State<Arc<Gate>>, headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    // O WebSocket continua exigindo `Origin` mesmo sendo um GET.
    if let Err(status) = authorize_with(&gate, &headers, false) {
        return status.into_response();
    }
    let events = gate.session.events.subscribe();
    upgrade.on_upgrade(move |ws| drive_socket(ws, gate, events))
}

fn info_frame(session: &str, id: &str, text: &str) -> String {
    serde_json::to_string(&Envelope::tagged(id, session, UiEvent::Info(text.to_string())))
        .unwrap_or_else(|_| r#"{"v":1,"id":"","session":"","body":{"Info":"pedido ilegível"}}"#.to_string())
}

/// Lista explícita do que a web pode pedir. O desktop continua com os pedidos todos.
/// Um pedido novo que não esteja aqui é recusado com mensagem legível.
fn web_session_allowed(request: &SessionRequest) -> bool {
    matches!(
        request,
        SessionRequest::Startup
            | SessionRequest::List
            | SessionRequest::Start { .. }
            | SessionRequest::Execute { .. }
            | SessionRequest::Workspace { .. }
            | SessionRequest::Slice { .. }
            | SessionRequest::PlotData { .. }
            | SessionRequest::Packages { .. }
            | SessionRequest::MatNames { .. }
            | SessionRequest::Paths { .. }
            | SessionRequest::Complete { .. }
            | SessionRequest::Diagnose
            | SessionRequest::Input { .. }
            | SessionRequest::Interrupt { .. }
            | SessionRequest::Restart { .. }
            | SessionRequest::Shutdown { .. }
            | SessionRequest::ShutdownAll
    )
}

fn web_session_rejection(request: &SessionRequest) -> Option<String> {
    if web_session_allowed(request) {
        return None;
    }
    Some(match request {
        SessionRequest::WriteConnectionFile { .. } => {
            "pedido exclusivo do desktop: quem escolhe onde gravar o arquivo de conexão é o servidor".to_string()
        }
        _ => "pedido exclusivo do desktop: não permitido pela web".to_string(),
    })
}

fn accept_request(gate: &Gate, text: &str) -> Vec<String> {
    let envelope = match serde_json::from_str::<Envelope<serde_json::Value>>(text) {
        Ok(envelope) => envelope,
        Err(_) => return vec![info_frame(&gate.session.session_id, "", "pedido ilegível")],
    };
    if envelope.v != PROTOCOL_VERSION {
        return vec![info_frame(&gate.session.session_id, &envelope.id, "versão de protocolo não suportada")];
    }
    if !envelope.session.is_empty() && envelope.session != gate.session.session_id {
        return vec![info_frame(&gate.session.session_id, &envelope.id, "sessão desconhecida")];
    }
    // Os pedidos de plataforma têm `op` próprio (`list_dir`, `read`, `write`, `environment`…);
    // os de sessão (`list`, `execute`…) seguem para a ponte do kernel.
    if let Ok(request) = serde_json::from_value::<PlatformRequest>(envelope.body.clone()) {
        return gate.platform.dispatch(request, &envelope.id, &gate.session.session_id, &gate.session.events);
    }
    // Os pedidos do console (`open`, `shell`, `terminal`, `close`): os de entrada, rolagem e
    // seleção seguem na ordem do socket; abrir e fechar mexem em processos e correm fora daqui.
    if let Ok(request) = serde_json::from_value::<ConsoleRequest>(envelope.body.clone()) {
        match request {
            ConsoleRequest::Terminal { console, request } => {
                gate.session.terminals.send(console, request, &envelope.id, &gate.session.session_id, &gate.session.events);
            }
            others => {
                let session = gate.session.clone();
                let project = gate.project.clone();
                let id = envelope.id;
                tokio::spawn(async move {
                    session
                        .terminals
                        .dispatch(others, &id, &session.session_id, &session.bridge, &project, &session.events)
                        .await;
                });
            }
        }
        return Vec::new();
    }
    let mut body = match serde_json::from_value::<SessionRequest>(envelope.body) {
        Ok(body) => body,
        Err(_) => return vec![info_frame(&gate.session.session_id, &envelope.id, "pedido ilegível")],
    };
    if let Some(message) = web_session_rejection(&body) {
        return vec![info_frame(&gate.session.session_id, &envelope.id, &message)];
    }
    if let SessionRequest::Execute { run_id, .. } = &body {
        gate.session.open_runs.lock().expect("execuções").insert(run_id.clone());
    }
    let key = request_key(&body);
    gate.session.inflight.lock().expect("pedidos").insert(key, envelope.id);
    gate.session.bridge.lock().expect("ponte").submit(body);
    Vec::new()
}

fn settle(session: &LocalSession, event: &UiEvent) {
    if let UiEvent::ExecDone { run_id, .. } = event {
        session.open_runs.lock().expect("execuções").remove(run_id);
        session.unconfirmed.lock().expect("pendências").remove(run_id);
    }
}

fn mark_unconfirmed(session: &LocalSession) {
    let open = session.open_runs.lock().expect("execuções");
    let mut missing = session.unconfirmed.lock().expect("pendências");
    for run in open.iter() {
        missing.insert(run.clone());
    }
}

struct ClientGuard(Arc<LocalSession>);

impl ClientGuard {
    fn enter(session: Arc<LocalSession>) -> Self {
        *session.clients.lock().expect("clientes") += 1;
        *session.last_disconnect.lock().expect("ociosidade") = None;
        Self(session)
    }
}

impl Drop for ClientGuard {
    fn drop(&mut self) {
        let mut clients = self.0.clients.lock().expect("clientes");
        *clients = clients.saturating_sub(1);
        let left = *clients;
        drop(clients);
        if left == 0 {
            *self.0.last_disconnect.lock().expect("ociosidade") = Some(Instant::now());
            // fechar a aba encerra os consoles: eles são do socket, não da sessão que sobrevive
            let session = self.0.clone();
            std::thread::spawn(move || session.terminals.close_all());
        }
        mark_unconfirmed(&self.0);
    }
}

/// Guarda só os fins de execução: um cliente que se liga depois ainda recebe o resultado, e
/// repetir um `ExecDone` que ele já viu não faz efeito (o `run_id` já saiu da lista).
fn remember_finished(session: &LocalSession, json: &str) {
    let mut finished = session.finished.lock().expect("resultados");
    finished.push_back(json.to_string());
    while finished.len() > 32 {
        finished.pop_front();
    }
}

/// Ao ligar (de novo) o socket, o servidor avisa o que ficou sem resposta e reenvia os fins de
/// execução recentes. A lista de kernels e o Workspace são pedidos de novo pela interface, por
/// isso o log completo de eventos não é repetido — repeti-lo duplicava os avisos do app.
async fn announce(gate: &Gate, socket: &mut WebSocket) {
    let pending: Vec<String> = gate.session.unconfirmed.lock().expect("pendências").iter().cloned().collect();
    for run in pending {
        let message = format!("A execução {run} ficou sem resultado confirmado.");
        let frame = serde_json::to_string(&Envelope::tagged(
            "",
            gate.session.session_id.clone(),
            UiEvent::Unconfirmed { run_id: run, message },
        ))
        .unwrap_or_default();
        if socket.send(Message::Text(frame.into())).await.is_err() {
            return;
        }
    }
    let finished: Vec<String> = gate.session.finished.lock().expect("resultados").iter().cloned().collect();
    for frame in finished {
        if socket.send(Message::Text(frame.into())).await.is_err() {
            return;
        }
    }
}

async fn drive_socket(mut socket: WebSocket, gate: Arc<Gate>, mut events: broadcast::Receiver<String>) {
    let _client = ClientGuard::enter(gate.session.clone());
    announce(&gate, &mut socket).await;
    loop {
        tokio::select! {
            incoming = socket.recv() => {
                match incoming {
                    Some(Ok(Message::Text(text))) => {
                        let replies = accept_request(&gate, text.as_str());
                        let mut failed = false;
                        for reply in replies {
                            if socket.send(Message::Text(reply.into())).await.is_err() {
                                failed = true;
                                break;
                            }
                        }
                        if failed {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Err(_)) => break,
                    Some(Ok(_)) => {}
                }
            }
            event = events.recv() => {
                match event {
                    Ok(json) => {
                        if socket.send(Message::Text(json.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

async fn asset(State(gate): State<Arc<Gate>>, uri: Uri, Query(query): Query<SessionQuery>, headers: HeaderMap) -> Response {
    if !host_ok(&headers, &gate.host) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(session) = query.session.as_deref() {
        if !tokens_eq(session, &gate.token) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        return Response::builder()
            .status(StatusCode::SEE_OTHER)
            .header(header::LOCATION, "/")
            .header(
                header::SET_COOKIE,
                format!("{COOKIE}={}; HttpOnly; SameSite=Strict; Path=/", gate.token),
            )
            .body(Body::empty())
            .unwrap();
    }
    let Some(path) = safe_file(&gate.dist, uri.path()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    Response::builder()
        .header(header::CONTENT_TYPE, content_type(&path))
        .body(Body::from(bytes))
        .unwrap()
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Só aceita um caminho relativo dentro de `dist`. Link que sai da pasta não entra.
fn safe_file(dist: &Path, url_path: &str) -> Option<PathBuf> {
    let rel = url_path.trim_start_matches('/');
    let rel = if rel.is_empty() { "index.html" } else { rel };
    let relative = Path::new(rel);
    if relative.components().any(|component| !matches!(component, Component::Normal(_))) {
        return None;
    }
    let dist = dist.canonicalize().ok()?;
    let candidate = dist.join(relative);
    let canon = candidate.canonicalize().ok()?;
    canon.starts_with(&dist).then_some(canon)
}

const MAX_PROJECT_FILE: usize = 1024 * 1024;
/// Teto do envio e do download de arquivos de fora da pasta (binários incluídos).
const MAX_UPLOAD: usize = 16 * 1024 * 1024;

#[derive(Deserialize, Default)]
#[serde(default)]
struct FileQuery {
    path: Option<String>,
    /// o envio só substitui um arquivo existente com `overwrite=1` (a página pergunta antes)
    overwrite: bool,
}

#[derive(Deserialize)]
struct RenameBody {
    from: String,
    to: String,
}

fn json_body(status: StatusCode, body: serde_json::Value) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn file_error(status: StatusCode, message: &str) -> Response {
    json_body(status, serde_json::json!({ "v": 1, "error": message }))
}

/// Caminho relativo dentro da pasta do projeto. Link que sai da pasta não entra.
/// `create` vale para um arquivo que ainda não existe: o pai precisa estar dentro.
fn project_file(root: &Path, rel: &str, create: bool) -> Result<PathBuf, StatusCode> {
    let rel = rel.trim_matches('/');
    let relative = Path::new(rel);
    if relative.is_absolute() || relative.components().any(|component| !matches!(component, Component::Normal(_))) {
        return Err(StatusCode::NOT_FOUND);
    }
    let root = root.canonicalize().map_err(|_| StatusCode::NOT_FOUND)?;
    if rel.is_empty() {
        return Ok(root);
    }
    let candidate = root.join(relative);
    if candidate.symlink_metadata().is_ok() {
        let canon = candidate.canonicalize().map_err(|_| StatusCode::NOT_FOUND)?;
        if !canon.starts_with(&root) {
            return Err(StatusCode::NOT_FOUND);
        }
        return Ok(canon);
    }
    if !create {
        return Err(StatusCode::NOT_FOUND);
    }
    let Some(parent) = candidate.parent() else {
        return Err(StatusCode::NOT_FOUND);
    };
    let parent = parent.canonicalize().map_err(|_| StatusCode::NOT_FOUND)?;
    if !parent.starts_with(&root) {
        return Err(StatusCode::NOT_FOUND);
    }
    let Some(name) = candidate.file_name() else {
        return Err(StatusCode::NOT_FOUND);
    };
    if Path::new(name).components().any(|component| !matches!(component, Component::Normal(_))) {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(parent.join(name))
}

fn relative_arg(query: &FileQuery) -> String {
    query.path.clone().unwrap_or_default()
}

async fn list_files(State(gate): State<Arc<Gate>>, method: Method, Query(query): Query<FileQuery>, headers: HeaderMap) -> Response {
    if let Err(status) = authorize(&gate, &method, &headers) {
        return status.into_response();
    }
    let rel = relative_arg(&query);
    let Ok(path) = project_file(&gate.project, &rel, false) else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    if !path.is_dir() {
        return file_error(StatusCode::NOT_FOUND, "não é uma pasta");
    }
    let Ok(rd) = std::fs::read_dir(&path) else {
        return file_error(StatusCode::NOT_FOUND, "não é uma pasta");
    };
    let mut entries = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let meta = entry.metadata().ok();
        entries.push(serde_json::json!({
            "name": name,
            "dir": meta.as_ref().map(|meta| meta.is_dir()).unwrap_or(false),
            "size": meta.as_ref().map(|meta| meta.len()).unwrap_or(0),
        }));
    }
    entries.sort_by(|left, right| {
        let dir = right["dir"].as_bool().unwrap_or(false).cmp(&left["dir"].as_bool().unwrap_or(false));
        dir.then_with(|| left["name"].as_str().unwrap_or("").to_lowercase().cmp(&right["name"].as_str().unwrap_or("").to_lowercase()))
    });
    json_body(StatusCode::OK, serde_json::json!({ "v": 1, "path": rel.trim_matches('/'), "entries": entries }))
}

async fn read_project_file(State(gate): State<Arc<Gate>>, method: Method, Query(query): Query<FileQuery>, headers: HeaderMap) -> Response {
    if let Err(status) = authorize(&gate, &method, &headers) {
        return status.into_response();
    }
    let rel = relative_arg(&query);
    let Ok(path) = project_file(&gate.project, &rel, false) else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    if path.is_dir() {
        return file_error(StatusCode::NOT_FOUND, "é uma pasta");
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return file_error(StatusCode::NOT_FOUND, "arquivo não encontrado");
    };
    if bytes.len() > MAX_PROJECT_FILE {
        return file_error(StatusCode::PAYLOAD_TOO_LARGE, "arquivo grande demais");
    }
    if bytes.contains(&0) {
        return file_error(StatusCode::BAD_REQUEST, "arquivo binário");
    }
    let Ok(content) = String::from_utf8(bytes) else {
        return file_error(StatusCode::BAD_REQUEST, "não é texto UTF-8");
    };
    json_body(StatusCode::OK, serde_json::json!({ "v": 1, "path": rel.trim_matches('/'), "content": content, "truncated": false }))
}

async fn write_project_file(State(gate): State<Arc<Gate>>, method: Method, Query(query): Query<FileQuery>, headers: HeaderMap, body: Bytes) -> Response {
    if let Err(status) = authorize(&gate, &method, &headers) {
        return status.into_response();
    }
    if body.len() > MAX_PROJECT_FILE {
        return file_error(StatusCode::PAYLOAD_TOO_LARGE, "arquivo grande demais");
    }
    if body.contains(&0) {
        return file_error(StatusCode::BAD_REQUEST, "arquivo binário");
    }
    if std::str::from_utf8(&body).is_err() {
        return file_error(StatusCode::BAD_REQUEST, "não é texto UTF-8");
    }
    let rel = relative_arg(&query);
    if rel.trim_matches('/').is_empty() {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    }
    let Ok(path) = project_file(&gate.project, &rel, true) else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    if path.is_dir() {
        return file_error(StatusCode::NOT_FOUND, "é uma pasta");
    }
    let Some(parent) = path.parent() else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    let tmp = parent.join(format!(".matcraft-{}", new_id()));
    if std::fs::write(&tmp, &body).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return file_error(StatusCode::NOT_FOUND, "não foi possível gravar");
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return file_error(StatusCode::NOT_FOUND, "não foi possível gravar");
    }
    json_body(StatusCode::OK, serde_json::json!({ "v": 1, "path": rel.trim_matches('/'), "bytes": body.len() }))
}

async fn rename_project_file(State(gate): State<Arc<Gate>>, method: Method, headers: HeaderMap, body: Bytes) -> Response {
    if let Err(status) = authorize(&gate, &method, &headers) {
        return status.into_response();
    }
    let Ok(names) = serde_json::from_slice::<RenameBody>(&body) else {
        return file_error(StatusCode::BAD_REQUEST, "pedido ilegível");
    };
    let Ok(from) = project_file(&gate.project, &names.from, false) else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    if project_file(&gate.project, &names.to, false).is_ok() {
        return file_error(StatusCode::CONFLICT, "já existe");
    }
    let Ok(to) = project_file(&gate.project, &names.to, true) else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    if std::fs::rename(&from, &to).is_err() {
        return file_error(StatusCode::NOT_FOUND, "não foi possível renomear");
    }
    json_body(
        StatusCode::OK,
        serde_json::json!({ "v": 1, "from": names.from.trim_matches('/'), "to": names.to.trim_matches('/') }),
    )
}

/// Baixa o arquivo do projeto como está no disco, inclusive binário. `Content-Disposition`
/// faz o navegador guardar em vez de abrir.
async fn download_project_file(State(gate): State<Arc<Gate>>, method: Method, Query(query): Query<FileQuery>, headers: HeaderMap) -> Response {
    if let Err(status) = authorize(&gate, &method, &headers) {
        return status.into_response();
    }
    let rel = relative_arg(&query);
    let Ok(path) = project_file(&gate.project, &rel, false) else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    if path.is_dir() {
        return file_error(StatusCode::NOT_FOUND, "é uma pasta");
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return file_error(StatusCode::NOT_FOUND, "arquivo não encontrado");
    };
    if bytes.len() > MAX_UPLOAD {
        return file_error(StatusCode::PAYLOAD_TOO_LARGE, "arquivo grande demais");
    }
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", name.replace('"', "")))
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(bytes))
        .unwrap()
}

/// Recebe um arquivo de fora da pasta (upload do navegador) e grava no projeto.
async fn upload_project_file(State(gate): State<Arc<Gate>>, method: Method, Query(query): Query<FileQuery>, headers: HeaderMap, body: Bytes) -> Response {
    if let Err(status) = authorize(&gate, &method, &headers) {
        return status.into_response();
    }
    if body.len() > MAX_UPLOAD {
        return file_error(StatusCode::PAYLOAD_TOO_LARGE, "arquivo grande demais");
    }
    let rel = relative_arg(&query);
    if rel.trim_matches('/').is_empty() {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    }
    let Ok(path) = project_file(&gate.project, &rel, true) else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    if path.is_dir() {
        return file_error(StatusCode::NOT_FOUND, "é uma pasta");
    }
    // Um envio nunca troca um arquivo existente sem o `overwrite=1`, que a página pede
    // depois de perguntar ao usuário.
    if path.exists() && !query.overwrite {
        return file_error(StatusCode::CONFLICT, "já existe um arquivo com esse nome");
    }
    let Some(parent) = path.parent() else {
        return file_error(StatusCode::NOT_FOUND, "caminho fora da pasta do projeto");
    };
    let tmp = parent.join(format!(".matcraft-{}", new_id()));
    if std::fs::write(&tmp, &body).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return file_error(StatusCode::NOT_FOUND, "não foi possível gravar");
    }
    if std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return file_error(StatusCode::NOT_FOUND, "não foi possível gravar");
    }
    json_body(StatusCode::OK, serde_json::json!({ "v": 1, "path": rel.trim_matches('/'), "bytes": body.len() }))
}

fn parse_loopback(text: &str) -> Result<SocketAddr, String> {
    let addr: SocketAddr = text.parse().map_err(|_| format!("endereço inválido: {text}"))?;
    if !addr.ip().is_loopback() {
        return Err("O servidor local só escuta em 127.0.0.1.".into());
    }
    Ok(addr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    pub(super) fn write_dist() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("index.html"), b"<p>ok</p>").unwrap();
        std::fs::write(dir.path().join("app.js"), b"console.log(1)").unwrap();
        dir
    }

    async fn boot(dist: &Path) -> Running {
        start("127.0.0.1:0".parse().unwrap(), dist.to_path_buf()).await.unwrap()
    }

    async fn exchange(addr: SocketAddr, request: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect(addr))
            .await
            .expect("prazo")
            .unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut buffer = vec![0u8; 8192];
        let n = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut buffer)).await.expect("prazo de leitura").unwrap();
        String::from_utf8_lossy(&buffer[..n]).into_owned()
    }

    fn status(response: &str) -> u16 {
        response.split_whitespace().nth(1).unwrap().parse().unwrap()
    }

    #[tokio::test]
    async fn page_sets_the_cookie_and_api_rejects_foreign_origin_host_and_token() {
        let dist = write_dist();
        let running = boot(dist.path()).await;
        let outside_dir = tempfile::tempdir().unwrap();
        let outside = outside_dir.path().join("fora.txt");
        std::fs::write(&outside, b"segredo").unwrap();
        std::os::unix::fs::symlink(&outside, dist.path().join("fuga.txt")).unwrap();

        let open = exchange(
            running.addr,
            &format!("GET /?session={} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", running.token, running.host),
        ).await;
        assert_eq!(status(&open), 303, "{open}");
        assert!(open.to_ascii_lowercase().contains("samesite=strict"));
        assert!(open.contains(&format!("{COOKIE}={}", running.token)));

        let page = exchange(running.addr, &format!("GET / HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", running.host)).await;
        assert_eq!(status(&page), 200, "{page}");
        assert!(page.contains("<p>ok</p>"));

        let script = exchange(running.addr, &format!("GET /app.js HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", running.host)).await;
        assert!(script.contains("text/javascript"), "{script}");

        let bad_host = exchange(
            running.addr,
            &format!(
                "GET /api/session HTTP/1.1\r\nHost: evil.example:{}\r\nOrigin: {}\r\nCookie: {COOKIE}={}\r\nConnection: close\r\n\r\n",
                running.addr.port(),
                running.origin,
                running.token
            ),
        ).await;
        assert_eq!(status(&bad_host), 403, "{bad_host}");

        let bad_origin = exchange(
            running.addr,
            &format!(
                "GET /api/session HTTP/1.1\r\nHost: {}\r\nOrigin: http://evil.example\r\nCookie: {COOKIE}={}\r\nConnection: close\r\n\r\n",
                running.host, running.token
            ),
        ).await;
        assert_eq!(status(&bad_origin), 403, "{bad_origin}");

        let no_token = exchange(
            running.addr,
            &format!("GET /api/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nConnection: close\r\n\r\n", running.host, running.origin),
        ).await;
        assert_eq!(status(&no_token), 401, "{no_token}");

        let ok = exchange(
            running.addr,
            &format!(
                "GET /api/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {COOKIE}={}\r\nConnection: close\r\n\r\n",
                running.host, running.origin, running.token
            ),
        ).await;
        assert_eq!(status(&ok), 200, "{ok}");
        assert!(ok.contains(r#""ok":true"#), "{ok}");

        let header = exchange(
            running.addr,
            &format!(
                "GET /api/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nX-Matcraft-Session: {}\r\nConnection: close\r\n\r\n",
                running.host, running.origin, running.token
            ),
        ).await;
        assert_eq!(status(&header), 200, "{header}");

        let escape = exchange(running.addr, &format!("GET /fuga.txt HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", running.host)).await;
        assert_eq!(status(&escape), 404, "{escape}");
        let parent = exchange(running.addr, &format!("GET /../Cargo.toml HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n", running.host)).await;
        assert_eq!(status(&parent), 404, "{parent}");
    }

    #[tokio::test]
    async fn websocket_upgrade_requires_the_same_credential() {
        let dist = write_dist();
        let running = boot(dist.path()).await;
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let bad = exchange(
            running.addr,
            &format!(
                "GET /ws HTTP/1.1\r\nHost: {}\r\nOrigin: http://evil.example\r\nCookie: {COOKIE}={}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n",
                running.host, running.token
            ),
        ).await;
        assert_eq!(status(&bad), 403, "{bad}");

        let ok = exchange(
            running.addr,
            &format!(
                "GET /ws HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {COOKIE}={}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n",
                running.host, running.origin, running.token
            ),
        ).await;
        assert_eq!(status(&ok), 101, "{ok}");
    }

    async fn boot_project(project: &Path) -> Running {
        let dist = write_dist();
        start_in("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.to_path_buf())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn get_and_head_accept_a_missing_origin_from_the_same_site() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("a.m"), b"disp(1)\n").unwrap();
        let running = boot_project(project.path()).await;
        let host = &running.host;
        let cookie = format!("{COOKIE}={}", running.token);

        // GET sem `Origin` e sem `Sec-Fetch-Site`, como o navegador faz na própria origem.
        let bare = exchange(
            running.addr,
            &format!("GET /api/files HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        ).await;
        assert_eq!(status(&bare), 200, "{bare}");
        assert!(bare.contains("a.m"), "{bare}");

        // O navegador só acrescenta `Sec-Fetch-Site: same-origin` (ou `none`) quando o manda.
        for site in ["same-origin", "none"] {
            let response = exchange(
                running.addr,
                &format!("GET /api/files HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nSec-Fetch-Site: {site}\r\nConnection: close\r\n\r\n"),
            ).await;
            assert_eq!(status(&response), 200, "{response}");
            assert!(response.contains("a.m"), "{response}");
        }

        let head = exchange(
            running.addr,
            &format!("HEAD /api/files HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        ).await;
        assert_eq!(status(&head), 200, "{head}");

        let session = exchange(
            running.addr,
            &format!("GET /api/session HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nSec-Fetch-Site: same-origin\r\nConnection: close\r\n\r\n"),
        ).await;
        assert_eq!(status(&session), 200, "{session}");
    }

    #[tokio::test]
    async fn get_without_origin_is_rejected_when_fetch_site_host_or_credential_is_wrong() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("a.m"), b"disp(1)\n").unwrap();
        let running = boot_project(project.path()).await;
        let host = &running.host;
        let cookie = format!("{COOKIE}={}", running.token);

        for site in ["cross-site", "same-site"] {
            let response = exchange(
                running.addr,
                &format!("GET /api/files HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nSec-Fetch-Site: {site}\r\nConnection: close\r\n\r\n"),
            ).await;
            assert_eq!(status(&response), 403, "{response}");
            assert!(!response.contains("a.m"), "{response}");
        }

        let bad_host = exchange(
            running.addr,
            &format!(
                "GET /api/files HTTP/1.1\r\nHost: evil.example:{}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n",
                running.addr.port()
            ),
        ).await;
        assert_eq!(status(&bad_host), 403, "{bad_host}");

        // Sem credencial continua 401, mesmo com `Origin` ausente.
        let no_credential = exchange(
            running.addr,
            &format!("GET /api/files HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        ).await;
        assert_eq!(status(&no_credential), 401, "{no_credential}");

        let head_no_credential = exchange(
            running.addr,
            &format!("HEAD /api/files HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"),
        ).await;
        assert_eq!(status(&head_no_credential), 401, "{head_no_credential}");
    }

    #[tokio::test]
    async fn foreign_origin_is_rejected_in_every_method_and_writes_still_need_origin() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("a.m"), b"disp(1)\n").unwrap();
        let running = boot_project(project.path()).await;
        let host = &running.host;
        let origin = &running.origin;
        let cookie = format!("{COOKIE}={}", running.token);

        // `Origin` presente e diferente continua 403, mesmo em GET/HEAD e com `Sec-Fetch-Site` certo.
        let foreign = exchange(
            running.addr,
            &format!("GET /api/files HTTP/1.1\r\nHost: {host}\r\nOrigin: http://evil.example\r\nCookie: {cookie}\r\nSec-Fetch-Site: same-origin\r\nConnection: close\r\n\r\n"),
        ).await;
        assert_eq!(status(&foreign), 403, "{foreign}");

        let foreign_head = exchange(
            running.addr,
            &format!("HEAD /api/files HTTP/1.1\r\nHost: {host}\r\nOrigin: http://evil.example\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        ).await;
        assert_eq!(status(&foreign_head), 403, "{foreign_head}");

        // PUT sem `Origin`: 403, mesmo com `Host` e credencial certos.
        let body = "disp(2)\n";
        let put = exchange(
            running.addr,
            &format!(
                "PUT /api/file?path=b.m HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ),
        ).await;
        assert_eq!(status(&put), 403, "{put}");
        assert!(!project.path().join("b.m").exists());

        // POST sem `Origin`: 403.
        let rename_body = r#"{"from":"a.m","to":"c.m"}"#;
        let post = exchange(
            running.addr,
            &format!(
                "POST /api/rename HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{rename_body}",
                rename_body.len()
            ),
        ).await;
        assert_eq!(status(&post), 403, "{post}");
        assert!(project.path().join("a.m").is_file());

        // O WebSocket é um GET, mas continua exigindo `Origin`.
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let ws = exchange(
            running.addr,
            &format!(
                "GET /ws HTTP/1.1\r\nHost: {host}\r\nCookie: {cookie}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\nSec-Fetch-Site: same-origin\r\n\r\n"
            ),
        ).await;
        assert_eq!(status(&ws), 403, "{ws}");

        // Com o `Origin` certo as mesmas chamadas passam.
        let put_ok = exchange(
            running.addr,
            &format!(
                "PUT /api/file?path=b.m HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ),
        ).await;
        assert_eq!(status(&put_ok), 200, "{put_ok}");
        assert_eq!(std::fs::read_to_string(project.path().join("b.m")).unwrap(), body);

        let rename_ok = exchange(
            running.addr,
            &format!(
                "POST /api/rename HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{rename_body}",
                rename_body.len()
            ),
        ).await;
        assert_eq!(status(&rename_ok), 200, "{rename_ok}");
        assert!(project.path().join("c.m").is_file());
    }

    pub(super) fn client_text_frame(payload: &str) -> Vec<u8> {
        let mask = [0x11u8, 0x22, 0x33, 0x44];
        let bytes = payload.as_bytes();
        let mut frame = vec![0x81];
        if bytes.len() < 126 {
            frame.push(0x80 | bytes.len() as u8);
        } else {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        frame.extend(bytes.iter().enumerate().map(|(i, byte)| byte ^ mask[i % 4]));
        frame
    }

    async fn read_exact_timeout(stream: &mut tokio::net::TcpStream, buf: &mut [u8]) {
        tokio::time::timeout(Duration::from_secs(20), async {
            use tokio::io::AsyncReadExt;
            stream.read_exact(buf).await.unwrap();
        })
        .await
        .expect("prazo");
    }

    pub(super) async fn read_ws_text(stream: &mut tokio::net::TcpStream) -> String {
        use tokio::io::AsyncWriteExt;
        loop {
            let mut header = [0u8; 2];
            read_exact_timeout(stream, &mut header).await;
            let opcode = header[0] & 0x0f;
            let mut len = (header[1] & 0x7f) as usize;
            if len == 126 {
                let mut ext = [0u8; 2];
                read_exact_timeout(stream, &mut ext).await;
                len = u16::from_be_bytes(ext) as usize;
            } else if len == 127 {
                let mut ext = [0u8; 8];
                read_exact_timeout(stream, &mut ext).await;
                len = u64::from_be_bytes(ext) as usize;
            }
            if header[1] & 0x80 != 0 {
                let mut mask = [0u8; 4];
                read_exact_timeout(stream, &mut mask).await;
                let mut payload = vec![0u8; len];
                read_exact_timeout(stream, &mut payload).await;
                for (i, byte) in payload.iter_mut().enumerate() {
                    *byte ^= mask[i % 4];
                }
                if opcode == 0x1 {
                    return String::from_utf8(payload).unwrap();
                }
                if opcode == 0x8 {
                    return String::new();
                }
                continue;
            }
            let mut payload = vec![0u8; len];
            read_exact_timeout(stream, &mut payload).await;
            if opcode == 0x9 {
                let mut pong = vec![0x8A];
                pong.push(payload.len() as u8);
                pong.extend_from_slice(&payload);
                stream.write_all(&pong).await.unwrap();
                continue;
            }
            if opcode == 0x1 {
                return String::from_utf8(payload).unwrap();
            }
            if opcode == 0x8 {
                return String::new();
            }
        }
    }

    pub(super) async fn wait_text(stream: &mut tokio::net::TcpStream, needle: &str) -> String {
        let mut seen = String::new();
        for _ in 0..32 {
            let frame = read_ws_text(stream).await;
            seen.push_str(&frame);
            seen.push('\n');
            if frame.contains(needle) {
                return frame;
            }
        }
        panic!("não achei {needle} em {seen}");
    }

    #[tokio::test]
    async fn socket_forwards_list_execute_interrupt_restart_and_shutdown() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dist = write_dist();
        let running = boot(dist.path()).await;
        let mut stream = tokio::net::TcpStream::connect(running.addr).await.unwrap();
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let request = format!(
            "GET /ws HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {COOKIE}={}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n",
            running.host, running.origin, running.token
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        loop {
            let mut byte = [0u8; 1];
            tokio::time::timeout(Duration::from_secs(2), stream.read_exact(&mut byte)).await.expect("prazo").unwrap();
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let head = String::from_utf8_lossy(&head);
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");

        let ask = |op: &str| client_text_frame(op);
        stream.write_all(&ask(r#"{"v":1,"id":"req-list","body":{"op":"list"}}"#)).await.unwrap();
        let listed = wait_text(&mut stream, "Kernels").await;
        assert!(listed.contains("\"v\":1"), "{listed}");
        assert!(listed.contains("\"id\":\"req-list\""), "{listed}");
        let session = listed.split("\"session\":\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("");
        assert_eq!(session.len(), 32, "{listed}");

        let execute = format!(
            r#"{{"v":1,"id":"req-exec","session":"{session}","body":{{"op":"execute","kernel":"__ausente__","code":"disp(1)","run_id":"r1"}}}}"#
        );
        stream.write_all(&ask(&execute)).await.unwrap();
        let executed = wait_text(&mut stream, "ExecDone").await;
        assert!(executed.contains("\"id\":\"req-exec\""), "{executed}");
        assert!(executed.contains(&format!("\"session\":\"{session}\"")), "{executed}");
        assert!(executed.contains("\"run_id\":\"r1\""), "{executed}");
        assert!(executed.contains("não está em execução"), "{executed}");

        stream.write_all(&ask(r#"{"v":1,"id":"req-int","body":{"op":"interrupt","kernel":"__ausente__"}}"#)).await.unwrap();
        let interrupted = wait_text(&mut stream, "interromper").await;
        assert!(interrupted.contains("\"id\":\"req-int\""), "{interrupted}");
        assert!(interrupted.contains("não está em execução"), "{interrupted}");

        stream.write_all(&ask(r#"{"v":1,"id":"req-restart","body":{"op":"restart","kernel":"__ausente__"}}"#)).await.unwrap();
        let restarted = wait_text(&mut stream, "reiniciar").await;
        assert!(restarted.contains("\"id\":\"req-restart\""), "{restarted}");
        assert!(restarted.contains("não está em execução"), "{restarted}");

        stream.write_all(&ask(r#"{"v":1,"id":"req-stop","body":{"op":"shutdown","kernel":"__ausente__"}}"#)).await.unwrap();
        let stopped = wait_text(&mut stream, "Stopped").await;
        assert!(stopped.contains("\"id\":\"req-stop\""), "{stopped}");
        assert!(stopped.contains("__ausente__"), "{stopped}");

        stream.write_all(&ask(r#"{"v":1,"id":"req-start","body":{"op":"start","name":"__ausente__"}}"#)).await.unwrap();
        let started = wait_text(&mut stream, "Started").await;
        assert!(started.contains("\"id\":\"req-start\""), "{started}");
        assert!(started.contains("não encontrado"), "{started}");

        stream.write_all(&ask(r#"{"v":9,"id":"req-old","body":{"op":"list"}}"#)).await.unwrap();
        let rejected = wait_text(&mut stream, "versão de protocolo não suportada").await;
        assert!(rejected.contains("\"id\":\"req-old\""), "{rejected}");
        assert!(rejected.contains(&format!("\"session\":\"{session}\"")), "{rejected}");

        stream.write_all(&ask(r#"{"v":1,"id":"req-other","session":"outra-sessao","body":{"op":"list"}}"#)).await.unwrap();
        let foreign = wait_text(&mut stream, "sessão desconhecida").await;
        assert!(foreign.contains("\"id\":\"req-other\""), "{foreign}");
    }

    #[tokio::test]
    async fn octave_stdout_and_stream_keep_the_run_id() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dist = write_dist();
        let running = boot(dist.path()).await;
        let mut stream = tokio::net::TcpStream::connect(running.addr).await.unwrap();
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let request = format!(
            "GET /ws HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {COOKIE}={}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n",
            running.host, running.origin, running.token
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        loop {
            let mut byte = [0u8; 1];
            tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut byte)).await.expect("prazo").unwrap();
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }

        stream.write_all(&client_text_frame(r#"{"v":1,"id":"req-up","body":{"op":"start","name":"octave"}}"#)).await.unwrap();
        let started = wait_text(&mut stream, "Started").await;
        assert!(started.contains("\"Ok\""), "{started}");
        let session = started.split("\"session\":\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("");

        let execute = format!(
            r#"{{"v":1,"id":"req-42","session":"{session}","body":{{"op":"execute","kernel":"octave","code":"disp(6 * 7)","run_id":"run-42"}}}}"#
        );
        stream.write_all(&client_text_frame(&execute)).await.unwrap();
        let mut streams = Vec::new();
        let mut done = None;
        for _ in 0..16 {
            let frame = read_ws_text(&mut stream).await;
            if frame.contains("ExecDone") {
                done = Some(frame);
                break;
            }
            if frame.contains("\"stream\"") {
                streams.push(frame);
            }
        }
        let fail = format!(
            r#"{{"v":1,"id":"req-err","session":"{session}","body":{{"op":"execute","kernel":"octave","code":"error(\"falhou\")","run_id":"run-err"}}}}"#
        );
        stream.write_all(&client_text_frame(&fail)).await.unwrap();
        let failed = wait_text(&mut stream, "\"run_id\":\"run-err\"").await;
        stream.write_all(&client_text_frame(r#"{"v":1,"id":"req-down","body":{"op":"shutdown","kernel":"octave"}}"#)).await.unwrap();
        let _stopped = wait_text(&mut stream, "Stopped").await;

        let done = done.expect("ExecDone não chegou");
        let value: serde_json::Value = serde_json::from_str(&done).unwrap();
        assert_eq!(value["id"], "req-42", "{done}");
        assert_eq!(value["session"], session, "{done}");
        assert_eq!(value["body"]["ExecDone"]["run_id"], "run-42", "{done}");
        let stdout = value["body"]["ExecDone"]["result"]["Ok"]["stdout"].as_str().unwrap_or("");
        assert!(stdout.contains("42"), "{done}");
        assert!(streams.iter().any(|frame| frame.contains("\"parent\":\"run-42\"") && frame.contains("\"id\":\"req-42\"")), "{streams:?}");
        let failed_value: serde_json::Value = serde_json::from_str(&failed).unwrap();
        assert_eq!(failed_value["id"], "req-err", "{failed}");
        assert_eq!(failed_value["body"]["ExecDone"]["run_id"], "run-err", "{failed}");
        let failed_stdout = failed_value["body"]["ExecDone"]["result"]["Ok"]["stdout"].as_str().unwrap_or("");
        let failed_stderr = failed_value["body"]["ExecDone"]["result"]["Ok"]["stderr"].as_str().unwrap_or("");
        let failed_error = failed_value["body"]["ExecDone"]["result"]["Ok"]["error"]["evalue"].as_str().unwrap_or("");
        assert!(
            failed_stdout.contains("falhou") || failed_stderr.contains("falhou") || failed_error.contains("falhou"),
            "{failed}"
        );
        assert!(!stdout.contains("falhou"), "{done}");
    }

    pub(super) async fn upgrade(running: &Running) -> tokio::net::TcpStream {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(running.addr).await.unwrap();
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let request = format!(
            "GET /ws HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\nCookie: {COOKIE}={}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n",
            running.host, running.origin, running.token
        );
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        loop {
            let mut byte = [0u8; 1];
            tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut byte)).await.expect("prazo").unwrap();
            head.push(byte[0]);
            if head.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        stream
    }

    #[tokio::test]
    async fn dropped_execute_is_unconfirmed_on_reconnect_and_not_rerun() {
        use tokio::io::AsyncWriteExt;
        let dist = write_dist();
        let running = boot(dist.path()).await;
        let mut stream = upgrade(&running).await;
        stream.write_all(&client_text_frame(r#"{"v":1,"id":"req-up","body":{"op":"start","name":"octave"}}"#)).await.unwrap();
        let started = wait_text(&mut stream, "\"Ok\"").await;
        assert!(started.contains("Started"), "{started}");
        stream
            .write_all(&client_text_frame(
                r#"{"v":1,"id":"req-slow","body":{"op":"execute","kernel":"octave","code":"pause(3); disp(9)","run_id":"run-slow"}}"#,
            ))
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        let _ = stream.shutdown().await;
        drop(stream);
        tokio::time::sleep(Duration::from_millis(400)).await;

        let mut again = upgrade(&running).await;
        let notice = wait_text(&mut again, "run-slow").await;
        assert!(notice.contains("ficou sem resultado confirmado"), "{notice}");
        assert!(!notice.contains("\"op\":\"execute\""), "{notice}");
        again.write_all(&client_text_frame(r#"{"v":1,"id":"req-down","body":{"op":"shutdown","kernel":"octave"}}"#)).await.unwrap();
        let _stopped = wait_text(&mut again, "Stopped").await;
    }

    #[tokio::test]
    async fn idle_session_shuts_octave_down_and_reload_keeps_the_same_host() {
        use tokio::io::AsyncWriteExt;
        let dist = write_dist();
        let running = start_for("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), Duration::from_millis(300))
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;
        stream.write_all(&client_text_frame(r#"{"v":1,"id":"req-up","body":{"op":"start","name":"octave"}}"#)).await.unwrap();
        let started = wait_text(&mut stream, "\"Ok\"").await;
        assert!(started.contains("Started"), "{started}");
        let session = started.split("\"session\":\"").nth(1).and_then(|rest| rest.split('"').next()).unwrap_or("").to_string();
        let _ = stream.shutdown().await;
        drop(stream);
        tokio::time::sleep(Duration::from_millis(800)).await;

        let mut again = upgrade(&running).await;
        let listed_request = format!(r#"{{"v":1,"id":"req-list","session":"{session}","body":{{"op":"list"}}}}"#);
        again.write_all(&client_text_frame(&listed_request)).await.unwrap();
        let listed = wait_text(&mut again, "\"id\":\"req-list\"").await;
        let value: serde_json::Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(value["session"], session, "{listed}");
        let running_octave = value["body"]["Kernels"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["name"] == "octave"))
            .and_then(|row| row["running"].as_bool());
        assert_eq!(running_octave, Some(false), "{listed}");
    }

    #[tokio::test]
    async fn project_files_reject_symlink_escape() {
        let project = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("segredo.txt"), b"segredo-fora").unwrap();
        std::fs::write(project.path().join("a.m"), b"disp(1)\n").unwrap();
        std::fs::write(project.path().join("b.m"), b"disp(2)\n").unwrap();
        std::fs::create_dir(project.path().join("sub")).unwrap();
        std::os::unix::fs::symlink(outside.path().join("segredo.txt"), project.path().join("fuga.m")).unwrap();
        std::os::unix::fs::symlink(outside.path(), project.path().join("fora")).unwrap();
        let dist = write_dist();
        let running = start_in(
            "127.0.0.1:0".parse().unwrap(),
            dist.path().to_path_buf(),
            IDLE_LIMIT,
            project.path().to_path_buf(),
        )
        .await
        .unwrap();
        let host = &running.host;
        let origin = &running.origin;
        let cookie = format!("{COOKIE}={}", running.token);

        let bare = exchange(
            running.addr,
            &format!("GET /api/files HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert_eq!(status(&bare), 401, "{bare}");

        let list = exchange(
            running.addr,
            &format!("GET /api/files HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert_eq!(status(&list), 200, "{list}");
        assert!(list.contains("a.m"), "{list}");
        assert!(!list.contains("segredo-fora"), "{list}");

        let open = exchange(
            running.addr,
            &format!("GET /api/file?path=a.m HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert_eq!(status(&open), 200, "{open}");
        assert!(open.contains("disp(1)"), "{open}");

        let link = exchange(
            running.addr,
            &format!("GET /api/file?path=fuga.m HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert_eq!(status(&link), 404, "{link}");
        assert!(!link.contains("segredo-fora"), "{link}");

        let parent = exchange(
            running.addr,
            &format!("GET /api/file?path=../a.m HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert_eq!(status(&parent), 404, "{parent}");

        let outside_dir = exchange(
            running.addr,
            &format!("GET /api/files?path=fora HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nConnection: close\r\n\r\n"),
        )
        .await;
        assert_eq!(status(&outside_dir), 404, "{outside_dir}");
        assert!(!outside_dir.contains("segredo-fora"), "{outside_dir}");

        let body = "disp(3)\n";
        let save = exchange(
            running.addr,
            &format!(
                "PUT /api/file?path=sub/c.m HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            ),
        )
        .await;
        assert_eq!(status(&save), 200, "{save}");
        assert_eq!(std::fs::read_to_string(project.path().join("sub/c.m")).unwrap(), body);

        let leak = "disp(9)\n";
        let save_out = exchange(
            running.addr,
            &format!(
                "PUT /api/file?path=fora/x.m HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{leak}",
                leak.len()
            ),
        )
        .await;
        assert_eq!(status(&save_out), 404, "{save_out}");
        assert!(!outside.path().join("x.m").exists());

        let rename_body = r#"{"from":"a.m","to":"d.m"}"#;
        let renamed = exchange(
            running.addr,
            &format!(
                "POST /api/rename HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{rename_body}",
                rename_body.len()
            ),
        )
        .await;
        assert_eq!(status(&renamed), 200, "{renamed}");
        assert!(project.path().join("d.m").is_file());
        assert!(!project.path().join("a.m").exists());

        let clash = r#"{"from":"d.m","to":"b.m"}"#;
        let clash_res = exchange(
            running.addr,
            &format!(
                "POST /api/rename HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{clash}",
                clash.len()
            ),
        )
        .await;
        assert_eq!(status(&clash_res), 409, "{clash_res}");
        assert!(project.path().join("d.m").is_file());

        let out_name = r#"{"from":"d.m","to":"fora/d.m"}"#;
        let out_res = exchange(
            running.addr,
            &format!(
                "POST /api/rename HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out_name}",
                out_name.len()
            ),
        )
        .await;
        assert_eq!(status(&out_res), 404, "{out_res}");
        assert!(project.path().join("d.m").is_file());
        assert!(!outside.path().join("d.m").exists());
    }

    #[tokio::test]
    async fn execute_finds_helper_m_in_the_project_folder() {
        use tokio::io::AsyncWriteExt;
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("aux.m"), "disp(42)\n").unwrap();
        let dist = write_dist();
        let running = start_in("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.path().to_path_buf())
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;
        stream.write_all(&client_text_frame(r#"{"v":1,"id":"req-up","body":{"op":"start","name":"octave"}}"#)).await.unwrap();
        let started = wait_text(&mut stream, "\"Ok\"").await;
        assert!(started.contains("Started"), "{started}");

        let run = |code: &str, id: &str, run_id: &str| {
            format!(r#"{{"v":1,"id":"{id}","body":{{"op":"execute","kernel":"octave","code":"{code}","run_id":"{run_id}"}}}}"#)
        };
        // A interface manda o `cd` da pasta do projeto ao iniciar o kernel (kernel_cd_command).
        // O servidor já não prefixa `cd` em cada execução.
        let folder = running.project.to_string_lossy();
        let cd = format!("cd('{}');", folder.replace('\'', "''"));
        stream.write_all(&client_text_frame(&run(&cd, "req-cd", "run-cd"))).await.unwrap();
        let _moved = wait_text(&mut stream, "\"run_id\":\"run-cd\"").await;
        stream.write_all(&client_text_frame(&run("aux", "req-aux", "run-aux"))).await.unwrap();
        let aux = wait_text(&mut stream, "\"run_id\":\"run-aux\"").await;
        stream.write_all(&client_text_frame(&run("disp(pwd)", "req-pwd", "run-pwd"))).await.unwrap();
        let pwd = wait_text(&mut stream, "\"run_id\":\"run-pwd\"").await;
        stream.write_all(&client_text_frame(r#"{"v":1,"id":"req-down","body":{"op":"shutdown","kernel":"octave"}}"#)).await.unwrap();
        let _stopped = wait_text(&mut stream, "Stopped").await;

        let aux_value: serde_json::Value = serde_json::from_str(&aux).unwrap();
        let aux_out = aux_value["body"]["ExecDone"]["result"]["Ok"]["stdout"].as_str().unwrap_or("");
        assert!(aux_out.contains("42"), "{aux}");
        let pwd_value: serde_json::Value = serde_json::from_str(&pwd).unwrap();
        let pwd_out = pwd_value["body"]["ExecDone"]["result"]["Ok"]["stdout"].as_str().unwrap_or("");
        assert!(pwd_out.contains(folder.as_ref()), "{pwd}");
    }

    #[test]
    fn web_only_accepts_session_requests_from_the_explicit_list() {
        for request in [
            SessionRequest::Startup,
            SessionRequest::List,
            SessionRequest::Start { name: "octave".into() },
            SessionRequest::Execute { kernel: "octave".into(), code: "disp(1)".into(), run_id: "r1".into() },
            SessionRequest::Workspace { kernel: "octave".into() },
            SessionRequest::Slice { kernel: "octave".into(), name: "a".into(), rows: 1, cols: 1 },
            SessionRequest::PlotData { kernel: "octave".into(), name: "a".into(), rows: 1, cols: 1, token: 1 },
            SessionRequest::Packages { kernel: "octave".into() },
            SessionRequest::MatNames { kernel: "octave".into(), code: "whos".into(), token: 1 },
            SessionRequest::Paths { kernel: "octave".into() },
            SessionRequest::Complete { kernel: "octave".into(), code: "dis".into(), cursor_pos: 3, token: 1 },
            SessionRequest::Diagnose,
            SessionRequest::Input { kernel: "octave".into(), id: "i1".into(), value: "1".into() },
            SessionRequest::Interrupt { kernel: "octave".into() },
            SessionRequest::Restart { kernel: "octave".into() },
            SessionRequest::Shutdown { kernel: "octave".into() },
            SessionRequest::ShutdownAll,
        ] {
            assert!(web_session_allowed(&request), "devia permitir {request:?}");
            assert!(web_session_rejection(&request).is_none(), "devia permitir {request:?}");
        }
        let desktop_only = SessionRequest::WriteConnectionFile { kernel: "octave".into(), path: "/tmp/qualquer.json".into() };
        assert!(!web_session_allowed(&desktop_only));
        let rejection = web_session_rejection(&desktop_only).expect("devia recusar");
        assert!(rejection.contains("exclusivo do desktop"), "{rejection}");
    }

    #[tokio::test]
    async fn socket_answers_platform_requests_and_refuses_desktop_only_ones() {
        use tokio::io::AsyncWriteExt;
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("a.m"), b"disp(1)\n").unwrap();
        let running = boot_project(project.path()).await;
        let mut stream = upgrade(&running).await;

        stream
            .write_all(&client_text_frame(r#"{"v":1,"id":"req-dir","body":{"op":"list_dir","path":""}}"#))
            .await
            .unwrap();
        let listed = wait_text(&mut stream, "\"event\":\"listed\"").await;
        let value: serde_json::Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(value["id"], "req-dir", "{listed}");
        assert!(listed.contains("a.m"), "{listed}");

        stream
            .write_all(&client_text_frame(
                r#"{"v":1,"id":"req-conn","body":{"op":"write_connection_file","kernel":"octave","path":"/tmp/matcraft-nunca.json"}}"#,
            ))
            .await
            .unwrap();
        let refused = wait_text(&mut stream, "exclusivo do desktop").await;
        let value: serde_json::Value = serde_json::from_str(&refused).unwrap();
        assert_eq!(value["id"], "req-conn", "{refused}");
        assert!(!std::path::Path::new("/tmp/matcraft-nunca.json").exists(), "{refused}");

        // erro de disco vira evento e a sessão continua respondendo
        stream
            .write_all(&client_text_frame(r#"{"v":1,"id":"req-miss","body":{"op":"read","path":"nao-existe.m"}}"#))
            .await
            .unwrap();
        let missing = wait_text(&mut stream, "\"event\":\"error\"").await;
        let value: serde_json::Value = serde_json::from_str(&missing).unwrap();
        assert_eq!(value["id"], "req-miss", "{missing}");

        stream
            .write_all(&client_text_frame(r#"{"v":1,"id":"req-dir2","body":{"op":"list_dir","path":""}}"#))
            .await
            .unwrap();
        let again = wait_text(&mut stream, "\"id\":\"req-dir2\"").await;
        assert!(again.contains("\"event\":\"listed\""), "{again}");

        stream
            .write_all(&client_text_frame(r#"{"v":1,"id":"req-env","body":{"op":"environment"}}"#))
            .await
            .unwrap();
        let environment = wait_text(&mut stream, "\"event\":\"environment\"").await;
        assert!(environment.contains(&running.project.to_string_lossy().replace('\\', "\\\\")), "{environment}");
        assert!(environment.contains("\"files\":true"), "{environment}");
    }

    #[tokio::test]
    async fn upload_refuses_to_replace_an_existing_file_without_overwrite() {
        let project = tempfile::tempdir().unwrap();
        std::fs::write(project.path().join("a.m"), b"antigo\n").unwrap();
        let running = boot_project(project.path()).await;
        let host = &running.host;
        let origin = &running.origin;
        let cookie = format!("{COOKIE}={}", running.token);
        async fn put(addr: SocketAddr, host: &str, origin: &str, cookie: &str, url: &str, body: &str) -> String {
            let request = format!(
                "PUT {url} HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nCookie: {cookie}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            exchange(addr, &request).await
        }

        let refused = put(running.addr, host, origin, &cookie, "/api/upload?path=a.m", "novo\n").await;
        assert_eq!(status(&refused), 409, "{refused}");
        assert_eq!(std::fs::read_to_string(project.path().join("a.m")).unwrap(), "antigo\n");

        let replaced = put(running.addr, host, origin, &cookie, "/api/upload?overwrite=true&path=a.m", "novo\n").await;
        assert_eq!(status(&replaced), 200, "{replaced}");
        assert_eq!(std::fs::read_to_string(project.path().join("a.m")).unwrap(), "novo\n");

        let fresh = put(running.addr, host, origin, &cookie, "/api/upload?path=b.m", "primeiro\n").await;
        assert_eq!(status(&fresh), 200, "{fresh}");
        assert_eq!(std::fs::read_to_string(project.path().join("b.m")).unwrap(), "primeiro\n");
    }

    #[test]
    fn public_bind_is_refused() {
        let error = parse_loopback("0.0.0.0:8731").unwrap_err();
        assert_eq!(error, "O servidor local só escuta em 127.0.0.1.");
    }
}
