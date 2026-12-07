// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cliente de kernel: processo + 5 canais ZeroMQ (shell, iopub, control, heartbeat; stdin fica para a Fase 2).

use crate::error::{KernelError, Result};
use crate::launcher::{KernelLauncher, KernelProcess, LaunchedKernel, LocalLauncher, OutputTail};
use crate::protocol::Message;
use crate::spec::{InterruptMode, KernelSpec};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot, watch, Mutex, RwLock};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout, Instant};
use zeromq::util::PeerIdentity;
use zeromq::{DealerSocket, ReqSocket, Socket, SocketOptions, SocketRecv, SocketSend, SubSocket};

pub type MimeBundle = Map<String, Value>;

#[derive(Debug, Clone)]
pub struct StartOptions {
    /// reinício: mesmas portas e chave, para os outros clientes continuarem ligados
    pub connection: Option<crate::connection::ConnectionInfo>,
    pub cwd: Option<PathBuf>,
    pub env: HashMap<String, String>,
    pub ready_timeout: Duration,
}

impl Default for StartOptions {
    fn default() -> Self {
        StartOptions { connection: None, cwd: None, env: HashMap::new(), ready_timeout: Duration::from_secs(90) }
    }
}

/// Pedido de entrada do kernel (`input()` do Python, `readline()` do Julia/R, `input` do Octave...).
#[derive(Debug, Clone)]
pub struct InputRequest {
    /// identifica este pedido (use em `send_input`)
    pub id: String,
    /// `msg_id` do `execute_request` que originou o pedido
    pub parent_msg_id: String,
    pub prompt: String,
    /// entrada sensível (senha): a UI não deve ecoar o que o usuário digita
    pub password: bool,
}

/// Responde automaticamente aos pedidos de entrada durante um `execute` (`None` = deixa para a UI via `subscribe_input`).
pub type InputHandler = Arc<dyn Fn(&InputRequest) -> Option<String> + Send + Sync>;

/// Desliga os despejos do Octave ao receber sinal (`sighup_dumps_octave_core`, `sigterm_dumps_octave_core`)
/// e em caso de falha (`crash_dumps_octave_core`). Sem isso, encerrar o kernel grava `octave-workspace`
/// na pasta corrente. Não altera variáveis nem preferências salvas.
const OCTAVE_QUIET_EXIT: &str = "sighup_dumps_octave_core(false); sigterm_dumps_octave_core(false); crash_dumps_octave_core(false);";

#[derive(Clone)]
pub struct ExecuteOptions {
    pub silent: bool,
    pub store_history: bool,
    /// Expressões avaliadas após a execução (ADR-005: atalho opcional; nem todo kernel suporta).
    pub user_expressions: HashMap<String, String>,
    pub timeout: Option<Duration>,
    /// Permite que o código peça entrada ao usuário. Desligado (padrão), `input()` falha com erro claro no kernel.
    pub allow_stdin: bool,
    /// Id da mensagem `execute_request` (padrão: gerado). Quem quer reconhecer as saídas desta execução no IOPub
    /// (`parent_header.msg_id`) escolhe o id antes de enviar.
    pub msg_id: Option<String>,
    pub on_input: Option<InputHandler>,
}

impl Default for ExecuteOptions {
    fn default() -> Self {
        ExecuteOptions {
            silent: false,
            store_history: true,
            user_expressions: HashMap::new(),
            timeout: Some(Duration::from_secs(120)),
            allow_stdin: false,
            msg_id: None,
            on_input: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ErrorInfo {
    pub ename: String,
    pub evalue: String,
    pub traceback: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ExecuteOutput {
    pub status: String,
    pub execution_count: Option<u64>,
    pub stdout: String,
    pub stderr: String,
    /// `execute_result` (valor da última expressão)
    pub results: Vec<MimeBundle>,
    /// `display_data` (gráficos, HTML, imagens...)
    pub displays: Vec<MimeBundle>,
    pub error: Option<ErrorInfo>,
    /// Resposta de `user_expressions`: nome -> `{status, data{mime: ...}}`
    pub user_expressions: Value,
}

impl ExecuteOutput {
    /// A execução foi interrompida (Ctrl+C)? Python/Julia respondem `error` (KeyboardInterrupt/InterruptException);
    /// o IRkernel responde `abort` sem detalhes de erro.
    pub fn was_interrupted(&self) -> bool {
        self.status == "abort"
            || self.error.as_ref().map_or(false, |e| e.ename.contains("Interrupt") || e.evalue.contains("Interrupt"))
    }

    /// Texto do valor da última expressão: `text/plain` do `execute_result`.
    /// O IRkernel (R) não envia `execute_result`: devolve o valor como `display_data`, então usamos o
    /// último `display_data` com `text/plain` como alternativa.
    pub fn result_text(&self) -> Option<&str> {
        fn plain(b: &MimeBundle) -> Option<&str> {
            b.get("text/plain").and_then(Value::as_str)
        }
        self.results.first().and_then(plain).or_else(|| self.displays.iter().rev().find_map(plain))
    }
}

struct Request {
    msg: Message,
    reply: oneshot::Sender<Message>,
}

struct InputReply {
    request_id: String,
    value: String,
}

struct Running {
    connection: crate::connection::ConnectionInfo,
    session: String,
    pid: u32,
    process: Mutex<Box<dyn KernelProcess>>,
    shell_tx: mpsc::Sender<Request>,
    control_tx: mpsc::Sender<Request>,
    stdin_tx: mpsc::Sender<InputReply>,
    tasks: Vec<JoinHandle<()>>,
    tail: OutputTail,
}

impl Drop for Running {
    fn drop(&mut self) {
        // encerrar o processo e limpar arquivos é do lançador (o `process` faz isso no seu próprio Drop)
        for t in &self.tasks {
            t.abort();
        }
    }
}

pub use wire::Completion;


pub struct KernelClient {
    launcher: Arc<dyn KernelLauncher>,
    spec: KernelSpec,
    opts: StartOptions,
    running: RwLock<Arc<Running>>,
    events: broadcast::Sender<Arc<Message>>,
    inputs: broadcast::Sender<Arc<InputRequest>>,
    alive: Arc<watch::Sender<bool>>,
    info: StdMutex<Value>,
}

type SendResult = Result<oneshot::Receiver<Message>>;

impl KernelClient {
    /// Inicia o kernel como processo local e espera ficar pronto (kernel_info + IOPub conectado).
    pub async fn start(spec: KernelSpec, opts: StartOptions) -> Result<Self> {
        Self::start_with(Arc::new(LocalLauncher), spec, opts).await
    }

    /// Como `start`, com um lançador à escolha (ex.: remoto).
    pub async fn start_with(launcher: Arc<dyn KernelLauncher>, spec: KernelSpec, opts: StartOptions) -> Result<Self> {
        let (events, _) = broadcast::channel(4096);
        let (inputs, _) = broadcast::channel(64);
        let alive = Arc::new(watch::channel(false).0);
        let t0 = Instant::now();
        let running = spawn_kernel(&*launcher, &spec, &opts, events.clone(), inputs.clone(), alive.clone()).await?;
        let client = KernelClient {
            launcher,
            spec,
            running: RwLock::new(Arc::new(running)),
            opts: opts.clone(),
            events,
            inputs,
            alive,
            info: StdMutex::new(Value::Null),
        };
        // prazo único: o que já foi gasto conectando os sockets conta
        let remaining = opts.ready_timeout.saturating_sub(t0.elapsed()).max(Duration::from_secs(2));
        if let Err(e) = client.wait_ready(remaining).await {
            let _ = client.shutdown().await;
            return Err(e);
        }
        client.prepare_exit().await;
        Ok(client)
    }

    /// O `octave_kernel` encerra o Octave com SIGHUP/SIGTERM e, por padrão, o Octave grava
    /// `octave-workspace` na pasta corrente nesses sinais — inclusive na pasta do projeto.
    /// Desligar os despejos não mexe nas variáveis do usuário: só evita o arquivo ao encerrar.
    async fn prepare_exit(&self) {
        if !self.spec.language.eq_ignore_ascii_case("octave") {
            return;
        }
        let opts = ExecuteOptions { silent: true, store_history: false, timeout: Some(Duration::from_secs(10)), ..ExecuteOptions::default() };
        let _ = self.execute(OCTAVE_QUIET_EXIT, &opts).await;
    }

    pub fn spec(&self) -> &KernelSpec {
        &self.spec
    }
    pub async fn pid(&self) -> u32 {
        self.running.read().await.pid
    }
    pub fn is_alive(&self) -> bool {
        *self.alive.subscribe().borrow()
    }
    /// Assina o fluxo bruto do IOPub (para a UI mostrar saídas em tempo real).
    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Message>> {
        self.events.subscribe()
    }
    /// Assina os pedidos de entrada (`input()`): a UI mostra o prompt e responde com `send_input`.
    pub fn subscribe_input(&self) -> broadcast::Receiver<Arc<InputRequest>> {
        self.inputs.subscribe()
    }
    /// Responde a um pedido de entrada.
    pub async fn send_input(&self, request_id: &str, value: &str) -> Result<()> {
        let r = self.current().await;
        r.stdin_tx
            .send(InputReply { request_id: request_id.to_string(), value: value.to_string() })
            .await
            .map_err(|_| KernelError::Exited(tail_text(&r)))
    }
    /// Assina mudanças do heartbeat.
    pub fn watch_alive(&self) -> watch::Receiver<bool> {
        self.alive.subscribe()
    }
    /// `content` do último `kernel_info_reply` (linguagem, versão, banner...).
    pub fn kernel_info(&self) -> Value {
        self.info.lock().unwrap().clone()
    }
    /// Últimas linhas de stdout/stderr do processo (diagnóstico de falhas de inicialização).
    pub async fn output_tail(&self) -> Vec<String> {
        let r = self.running.read().await.clone();
        let t = r.tail.lock().unwrap().iter().cloned().collect();
        t
    }

    async fn current(&self) -> Arc<Running> {
        self.running.read().await.clone()
    }

    async fn send_to(&self, shell: bool, msg: Message) -> SendResult {
        let r = self.current().await;
        let (tx, rx) = oneshot::channel();
        let chan = if shell { &r.shell_tx } else { &r.control_tx };
        chan.send(Request { msg, reply: tx })
            .await
            .map_err(|_| KernelError::Exited(tail_text(&r)))?;
        Ok(rx)
    }

    async fn new_msg(&self, msg_type: &str, content: Value) -> Message {
        Message::new(&self.current().await.session, msg_type, content)
    }

    async fn child_exited(&self) -> Option<String> {
        let r = self.current().await;
        let exited = r.process.lock().await.try_exit();
        exited.map(|status| format!("{status}; {}", tail_text(&r)))
    }

    async fn wait_ready(&self, total: Duration) -> Result<()> {
        let deadline = Instant::now() + total;
        let mut rx = self.events.subscribe();
        let mut sent: HashSet<String> = HashSet::new();
        loop {
            if Instant::now() >= deadline {
                return Err(KernelError::Timeout("kernel não ficou pronto"));
            }
            if let Some(why) = self.child_exited().await {
                return Err(KernelError::Exited(why));
            }
            let msg = self.new_msg("kernel_info_request", json!({})).await;
            sent.insert(msg.header.msg_id.clone());
            let mut reply_rx = self.send_to(true, msg).await?;
            let step = Instant::now() + Duration::from_secs(2);
            let (mut reply, mut iopub_ok) = (None::<Message>, false);
            while reply.is_none() || !iopub_ok {
                tokio::select! {
                    r = &mut reply_rx, if reply.is_none() => { if let Ok(m) = r { reply = Some(m); } else { break; } }
                    ev = rx.recv() => {
                        if let Ok(m) = ev {
                            if m.msg_type() == "status" && m.parent_msg_id().map_or(false, |p| sent.contains(p)) { iopub_ok = true; }
                        }
                    }
                    _ = tokio::time::sleep_until(step) => break,
                }
            }
            if let (Some(r), true) = (&reply, iopub_ok) {
                *self.info.lock().unwrap() = r.content.clone();
                return Ok(());
            }
        }
    }

    /// Envia um pedido no shell e devolve o `content` da resposta (erro se `status != ok`).
    async fn shell_request(&self, msg_type: &str, content: Value, wait: Duration) -> Result<Value> {
        let msg = self.new_msg(msg_type, content).await;
        let rx = self.send_to(true, msg).await?;
        let reply = timeout(wait, rx)
            .await
            .map_err(|_| KernelError::Timeout("resposta do shell"))?
            .map_err(|_| KernelError::Exited(String::new()))?;
        Ok(reply.content)
    }

    pub async fn connection_info(&self) -> crate::connection::ConnectionInfo {
        self.current().await.connection.clone()
    }

    pub async fn session(&self) -> String {
        self.current().await.session.clone()
    }

    pub async fn execute(&self, code: &str, opts: &ExecuteOptions) -> Result<ExecuteOutput> {
        let mut rx = self.events.subscribe(); // assina ANTES de enviar: não perde mensagens
        let mut input_rx = self.inputs.subscribe();
        let mut msg = self
            .new_msg(
                "execute_request",
                json!({
                    "code": code, "silent": opts.silent, "store_history": opts.store_history,
                    "user_expressions": opts.user_expressions, "allow_stdin": opts.allow_stdin, "stop_on_error": true
                }),
            )
            .await;
        if let Some(id) = &opts.msg_id {
            msg.header.msg_id = id.clone();
        }
        let id = msg.header.msg_id.clone();
        let mut reply_rx = self.send_to(true, msg).await?;
        let deadline = opts.timeout.map(|t| Instant::now() + t);

        let mut out = ExecuteOutput::default();
        let (mut reply, mut idle) = (None::<Message>, false);
        let mut tick = tokio::time::interval(Duration::from_millis(500));
        while reply.is_none() || !idle {
            tokio::select! {
                r = &mut reply_rx, if reply.is_none() => {
                    reply = Some(r.map_err(|_| KernelError::Exited(String::new()))?);
                }
                ev = rx.recv() => match ev {
                    Ok(m) if m.parent_msg_id() == Some(id.as_str()) => apply_iopub(&mut out, &m, &mut idle),
                    Ok(_) | Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => return Err(KernelError::Exited(String::new())),
                },
                inp = input_rx.recv(), if opts.allow_stdin => {
                    if let Ok(req) = inp {
                        if req.parent_msg_id == id {
                            if let Some(v) = opts.on_input.as_ref().and_then(|h| h(&req)) {
                                self.send_input(&req.id, &v).await?;
                            }
                        }
                    }
                }
                _ = tick.tick() => {
                    if let Some(why) = self.child_exited().await { return Err(KernelError::Exited(why)); }
                    if deadline.map_or(false, |d| Instant::now() >= d) { return Err(KernelError::Timeout("execução")); }
                }
            }
        }
        let c = reply.map(|m| m.content).unwrap_or(Value::Null);
        out.status = c["status"].as_str().unwrap_or("").to_string();
        out.execution_count = c["execution_count"].as_u64();
        out.user_expressions = c.get("user_expressions").cloned().unwrap_or(Value::Null);
        if out.error.is_none() && out.status == "error" {
            out.error = Some(ErrorInfo {
                ename: c["ename"].as_str().unwrap_or("").into(),
                evalue: c["evalue"].as_str().unwrap_or("").into(),
                traceback: vec![],
            });
        }
        Ok(out)
    }

    /// Atalho: execução normal com opções padrão.
    pub async fn run(&self, code: &str) -> Result<ExecuteOutput> {
        self.execute(code, &ExecuteOptions::default()).await
    }

    pub async fn complete(&self, code: &str, cursor_pos: usize) -> Result<Vec<String>> {
        let c = self.shell_request("complete_request", json!({"code": code, "cursor_pos": cursor_pos}), Duration::from_secs(20)).await?;
        Ok(c["matches"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default())
    }

    /// Como `complete`, com a faixa de texto (em caracteres) que as sugestões substituem.
    pub async fn complete_range(&self, code: &str, cursor_pos: usize) -> Result<Completion> {
        let c = self.shell_request("complete_request", json!({"code": code, "cursor_pos": cursor_pos}), Duration::from_secs(20)).await?;
        let matches = c["matches"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        Ok(Completion {
            matches,
            cursor_start: c["cursor_start"].as_u64().map(|n| n as usize).unwrap_or(cursor_pos),
            cursor_end: c["cursor_end"].as_u64().map(|n| n as usize).unwrap_or(cursor_pos),
        })
    }

    /// Ajuda/documentação (`?`): devolve o `data` (MIME) se o kernel encontrou algo.
    pub async fn inspect(&self, code: &str, cursor_pos: usize) -> Result<Option<MimeBundle>> {
        let c = self
            .shell_request("inspect_request", json!({"code": code, "cursor_pos": cursor_pos, "detail_level": 0}), Duration::from_secs(20))
            .await?;
        Ok(if c["found"].as_bool().unwrap_or(false) { c["data"].as_object().cloned() } else { None })
    }

    /// Interrompe a execução atual (Ctrl+C), conforme `interrupt_mode` do kernelspec.
    pub async fn interrupt(&self) -> Result<()> {
        match self.spec.interrupt_mode {
            InterruptMode::Signal => self.current().await.process.lock().await.interrupt_signal(),
            InterruptMode::Message => {
                let msg = self.new_msg("interrupt_request", json!({})).await;
                let rx = self.send_to(false, msg).await?;
                timeout(Duration::from_secs(5), rx).await.map_err(|_| KernelError::Timeout("interrupt_reply"))?.ok();
                Ok(())
            }
        }
    }

    /// Encerra o kernel: `shutdown_request`, espera a saída e, se preciso, mata o processo.
    pub async fn shutdown(&self) -> Result<()> {
        shutdown_running(self.current().await, &self.alive).await
    }

    /// Reinicia: encerra o processo atual e sobe um novo (o estado do kernel é perdido).
    pub async fn restart(&self) -> Result<()> {
        shutdown_running(self.current().await, &self.alive).await?;
        let t0 = Instant::now();
        let mut opts = self.opts.clone();
        opts.connection = Some(self.current().await.connection.clone());
        let new = spawn_kernel(&*self.launcher, &self.spec, &opts, self.events.clone(), self.inputs.clone(), self.alive.clone()).await?;
        *self.running.write().await = Arc::new(new);
        self.wait_ready(self.opts.ready_timeout.saturating_sub(t0.elapsed()).max(Duration::from_secs(2))).await?;
        self.prepare_exit().await;
        Ok(())
    }
}

fn tail_text(r: &Running) -> String {
    r.tail.lock().unwrap().iter().cloned().collect::<Vec<_>>().join(" | ")
}

fn apply_iopub(out: &mut ExecuteOutput, m: &Message, idle: &mut bool) {
    let c = &m.content;
    match m.msg_type() {
        "stream" => {
            let text = c["text"].as_str().unwrap_or("");
            if c["name"] == "stderr" { out.stderr.push_str(text) } else { out.stdout.push_str(text) }
        }
        "execute_result" => {
            if let Some(d) = c["data"].as_object() { out.results.push(d.clone()) }
        }
        "display_data" => {
            if let Some(d) = c["data"].as_object() { out.displays.push(d.clone()) }
        }
        "error" => {
            out.error = Some(ErrorInfo {
                ename: c["ename"].as_str().unwrap_or("").into(),
                evalue: c["evalue"].as_str().unwrap_or("").into(),
                traceback: c["traceback"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default(),
            })
        }
        "status" if c["execution_state"] == "idle" => *idle = true,
        _ => {}
    }
}

async fn shutdown_running(r: Arc<Running>, alive: &watch::Sender<bool>) -> Result<()> {
    let (tx, rx) = oneshot::channel();
    let msg = Message::new(&r.session, "shutdown_request", json!({"restart": false}));
    if r.control_tx.send(Request { msg, reply: tx }).await.is_ok() {
        let _ = timeout(Duration::from_secs(3), rx).await;
    }
    let mut process = r.process.lock().await;
    if timeout(Duration::from_secs(5), process.wait()).await.is_err() {
        process.kill().await; // não saiu sozinho
    }
    // sobras do kernel (workers do Julia, multiprocessing, o `octave-cli` do octave_kernel...)
    process.kill_tree();
    alive.send_replace(false);
    Ok(())
}

/// Tenta conectar até o kernel abrir a porta (zeromq-rs não reconecta sozinho).
/// Cada tentativa tem prazo próprio: sem ninguém escutando, `connect()` pode ficar pendente para sempre.
/// Se o processo do kernel morrer enquanto esperamos, desiste na hora e devolve a saída dele.
async fn connect_retry<S: Socket>(
    mk: &impl Fn() -> S,
    endpoint: &str,
    deadline: Instant,
    process: &mut dyn KernelProcess,
    tail: &OutputTail,
) -> Result<S> {
    loop {
        if let Some(status) = process.try_exit() {
            // dá um instante para os pipes de saída serem lidos
            sleep(Duration::from_millis(150)).await;
            let out = tail.lock().unwrap().iter().cloned().collect::<Vec<_>>().join(" | ");
            return Err(KernelError::Exited(format!("{status}; {out}")));
        }
        let now = Instant::now();
        if now >= deadline {
            return Err(KernelError::Timeout("conexão com o kernel"));
        }
        let mut s = mk();
        let attempt = (deadline - now).min(Duration::from_millis(1500));
        match timeout(attempt, s.connect(endpoint)).await {
            Ok(Ok(())) => return Ok(s),
            Ok(Err(_)) | Err(_) => sleep(Duration::from_millis(100)).await,
        }
    }
}

/// DEALER com identidade fixa. O kernel responde no `stdin` para a identidade que enviou o `execute_request` no
/// shell; por isso shell, control e stdin precisam usar a MESMA identidade (a sessão), como o `jupyter_client`.
fn dealer_with_identity(session: &str) -> impl Fn() -> DealerSocket {
    let id = session.as_bytes().to_vec();
    move || {
        let mut o = SocketOptions::default();
        if let Ok(pid) = PeerIdentity::try_from(id.clone()) {
            o.peer_identity(pid);
        }
        DealerSocket::with_options(o)
    }
}

async fn spawn_kernel(
    launcher: &dyn KernelLauncher,
    spec: &KernelSpec,
    opts: &StartOptions,
    events: broadcast::Sender<Arc<Message>>,
    inputs: broadcast::Sender<Arc<InputRequest>>,
    alive: Arc<watch::Sender<bool>>,
) -> Result<Running> {
    // COMO o kernel nasce (processo local, SSH, gateway...) é do lançador; daqui em diante só há sockets
    let LaunchedKernel { mut process, connection: info, output_tail: tail } = launcher.launch(spec, opts).await?;
    let pid = process.pid();

    let key = info.key.clone().into_bytes();
    let deadline = Instant::now() + opts.ready_timeout;
    let session = uuid::Uuid::new_v4().to_string();
    let mk = dealer_with_identity(&session);

    let shell = connect_retry(&mk, &info.endpoint(info.shell_port), deadline, &mut *process, &tail).await?;
    let control = connect_retry(&mk, &info.endpoint(info.control_port), deadline, &mut *process, &tail).await?;
    let stdin = connect_retry(&mk, &info.endpoint(info.stdin_port), deadline, &mut *process, &tail).await?;
    let mut iopub = connect_retry(&SubSocket::new, &info.endpoint(info.iopub_port), deadline, &mut *process, &tail).await?;
    iopub.subscribe("").await?;

    let (shell_tx, shell_rx) = mpsc::channel(64);
    let (control_tx, control_rx) = mpsc::channel(16);
    let (stdin_tx, stdin_rx) = mpsc::channel(16);
    let tasks = vec![
        tokio::spawn(request_task(shell, shell_rx, key.clone())),
        tokio::spawn(request_task(control, control_rx, key.clone())),
        tokio::spawn(stdin_task(stdin, stdin_rx, inputs, key.clone())),
        tokio::spawn(iopub_task(iopub, events, key)),
        tokio::spawn(heartbeat_task(info.endpoint(info.hb_port), alive, control_tx.clone(), session.clone())),
    ];

    Ok(Running { connection: info.clone(), session, pid, process: Mutex::new(process), shell_tx, control_tx, stdin_tx, tasks, tail })
}

/// Canal `stdin`: recebe `input_request` (o código pediu entrada) e envia `input_reply`.
async fn stdin_task(mut sock: DealerSocket, mut rx: mpsc::Receiver<InputReply>, out: broadcast::Sender<Arc<InputRequest>>, key: Vec<u8>) {
    let mut pending: HashMap<String, Message> = HashMap::new();
    loop {
        tokio::select! {
            cmd = rx.recv() => match cmd {
                Some(InputReply { request_id, value }) => {
                    if let Some(req) = pending.remove(&request_id) {
                        let mut reply = Message::new(&req.header.session, "input_reply", json!({"value": value, "status": "ok"}));
                        reply.parent_header = serde_json::to_value(&req.header).unwrap_or(Value::Null);
                        reply.identities = req.identities.clone();
                        if let Ok(frames) = reply.encode(&key) {
                            if sock.send(frames).await.is_err() { break; }
                        }
                    }
                }
                None => break,
            },
            res = sock.recv() => match res {
                Ok(frames) => {
                    if let Ok(m) = Message::decode(frames, &key) {
                        if m.msg_type() == "input_request" {
                            let req = InputRequest {
                                id: m.header.msg_id.clone(),
                                parent_msg_id: m.parent_msg_id().unwrap_or("").to_string(),
                                prompt: m.content["prompt"].as_str().unwrap_or("").to_string(),
                                password: m.content["password"].as_bool().unwrap_or(false),
                            };
                            pending.insert(req.id.clone(), m);
                            let _ = out.send(Arc::new(req));
                        }
                    }
                }
                Err(_) => break,
            },
        }
    }
}

/// Tarefa dona de um socket DEALER: envia pedidos e entrega cada resposta a quem pediu (pelo `parent_header`).
async fn request_task(mut sock: DealerSocket, mut rx: mpsc::Receiver<Request>, key: Vec<u8>) {
    let mut pending: HashMap<String, oneshot::Sender<Message>> = HashMap::new();
    loop {
        tokio::select! {
            req = rx.recv() => match req {
                Some(Request { msg, reply }) => {
                    pending.retain(|_, reply| !reply.is_closed());
                    if reply.is_closed() { continue; }
                    let id = msg.header.msg_id.clone();
                    match msg.encode(&key) {
                        Ok(frames) => { if sock.send(frames).await.is_err() { break; } pending.insert(id, reply); }
                        Err(_) => drop(reply),
                    }
                }
                None => break,
            },
            res = sock.recv() => match res {
                Ok(frames) => {
                    if let Ok(m) = Message::decode(frames, &key) {
                        if let Some(tx) = m.parent_msg_id().and_then(|p| pending.remove(p)) { let _ = tx.send(m); }
                    }
                }
                Err(_) => break,
            },
        }
    }
}

async fn iopub_task(mut sock: SubSocket, events: broadcast::Sender<Arc<Message>>, key: Vec<u8>) {
    while let Ok(frames) = sock.recv().await {
        if let Ok(m) = Message::decode(frames, &key) {
            let _ = events.send(Arc::new(m)); // sem assinantes não é erro
        }
    }
}

fn set_alive_if_changed(alive: &watch::Sender<bool>, current: bool) {
    let _ = alive.send_if_modified(|previous| {
        if *previous == current {
            false
        } else {
            *previous = current;
            true
        }
    });
}

// IJulia pode perder o heartbeat depois de usar Profile e continuar aceitando comandos.
async fn control_responds(control: &mpsc::Sender<Request>, session: &str) -> bool {
    let probe = async {
        let (reply, response) = oneshot::channel();
        let msg = Message::new(session, "kernel_info_request", json!({}));
        control.send(Request { msg, reply }).await.ok()?;
        response.await.ok().filter(|msg| msg.msg_type() == "kernel_info_reply")
    };
    matches!(timeout(Duration::from_secs(2), probe).await, Ok(Some(_)))
}

async fn heartbeat_task(endpoint: String, alive: Arc<watch::Sender<bool>>, control: mpsc::Sender<Request>, session: String) {
    loop {
        let mut s = ReqSocket::new();
        if matches!(timeout(Duration::from_secs(3), s.connect(&endpoint)).await, Ok(Ok(()))) {
            loop {
                let ping = async {
                    s.send("ping".into()).await?;
                    s.recv().await
                };
                if matches!(timeout(Duration::from_secs(3), ping).await, Ok(Ok(_))) {
                    set_alive_if_changed(&alive, true);
                } else {
                    break; // REQ fica preso sem resposta: recria o socket.
                }
                sleep(Duration::from_millis(1000)).await;
            }
        }
        set_alive_if_changed(&alive, control_responds(&control, &session).await);
        sleep(Duration::from_millis(500)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::{set_alive_if_changed, ExecuteOptions, KernelClient, StartOptions};
    use std::path::PathBuf;
    use std::time::Duration;
    use tokio::sync::watch;

    #[cfg(unix)]
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kc-octave-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Inicia o kernel Octave de verdade, executa e simula a morte abrupta do servidor/IDE:
    /// o processo Python do kernel leva SIGKILL e o `octave-cli` filho fica órfão com o pty fechado.
    /// Devolve se `octave-workspace` apareceu na pasta. `None` quando o kernel não inicia/executa.
    #[cfg(unix)]
    async fn octave_workspace_after_abrupt_death(spec: crate::KernelSpec, tag: &str) -> Option<bool> {
        let dir = temp_dir(tag);
        let opts = StartOptions { cwd: Some(dir.clone()), ready_timeout: Duration::from_secs(60), ..StartOptions::default() };
        let client = match KernelClient::start(spec, opts).await {
            Ok(client) => client,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&dir);
                eprintln!("kernel Octave não iniciou (ambiente): teste pulado: {error}");
                return None;
            }
        };
        let ran = client.execute("x = 42; disp(x)", &ExecuteOptions { timeout: Some(Duration::from_secs(30)), ..ExecuteOptions::default() }).await;
        let ran = match ran {
            Ok(ran) => ran,
            Err(error) => {
                let _ = client.shutdown().await;
                let _ = std::fs::remove_dir_all(&dir);
                eprintln!("kernel Octave não executou (ambiente): teste pulado: {error}");
                return None;
            }
        };
        // o `prepare_exit` só mexe nos despejos de sinal: a execução e o workspace continuam normais
        assert!(ran.stdout.contains("42"), "o kernel devia executar e mostrar x=42: {ran:?}");
        let pid = client.pid().await as i32;
        assert!(unsafe { libc::kill(pid, libc::SIGKILL) } == 0, "matar o processo do kernel");
        // o pty do Octave fecha e ele recebe SIGHUP; o processo pode levar um instante para gravar
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline && !dir.join("octave-workspace").exists() {
            std::thread::sleep(Duration::from_millis(50));
        }
        let leaked = dir.join("octave-workspace").exists();
        drop(client); // o Drop do processo encerra o grupo (o `octave-cli` não fica sobrando)
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&dir);
        Some(leaked)
    }

    /// Reprodução e correção no caminho real (servidor e desktop): quando o hospedeiro morre à força,
    /// o Octave recebe SIGHUP com o pty fechado e, sem desligar os despejos, grava `octave-workspace`
    /// na pasta corrente. Com `prepare_exit`, não grava.
    #[cfg(unix)]
    #[tokio::test(flavor = "multi_thread")]
    async fn octave_kernel_shutdown_does_not_leave_a_workspace_file() {
        let Some(spec) = crate::discover().into_iter().find(|spec| spec.language.eq_ignore_ascii_case("octave") && spec.is_available()) else {
            eprintln!("kernel Octave não instalado: teste pulado");
            return;
        };
        // o mesmo kernelspec, mas com outra "linguagem" para o cliente não aplicar o `prepare_exit`
        let mut sem_despejo = spec.clone();
        sem_despejo.language = "octave-sem-despejo".into();
        let Some(leaked_without_fix) = octave_workspace_after_abrupt_death(sem_despejo, "repro").await else { return };
        assert!(leaked_without_fix, "sem desligar os despejos, o SIGHUP devia gravar octave-workspace (causa)");

        let Some(leaked) = octave_workspace_after_abrupt_death(spec, "corrigido").await else { return };
        assert!(!leaked, "o encerramento não pode gravar octave-workspace na pasta do projeto");
    }

    #[test]
    fn heartbeat_publishes_only_alive_state_transitions() {
        let (sender, mut receiver) = watch::channel(false);

        set_alive_if_changed(&sender, false);
        assert!(!receiver.has_changed().unwrap());

        set_alive_if_changed(&sender, true);
        assert!(receiver.has_changed().unwrap());
        assert!(*receiver.borrow_and_update());

        set_alive_if_changed(&sender, true);
        assert!(!receiver.has_changed().unwrap());

        set_alive_if_changed(&sender, false);
        assert!(receiver.has_changed().unwrap());
        assert!(!*receiver.borrow_and_update());
    }
}
