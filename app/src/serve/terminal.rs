// SPDX-License-Identifier: AGPL-3.0-or-later
//! Console do kernel e shell do sistema no servidor local.
//!
//! O terminal roda aqui e o navegador só desenha: cada console tem um PTY e um processo reais, e a
//! grade sai pelo socket em retratos e diferenças, com limite de frequência. O caminho e o conteúdo
//! do arquivo de conexão são escolhidos por `crate::console`: o navegador nunca informa caminho nem
//! comando. O shell do sistema só abre quando o servidor foi iniciado com `--shell`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::broadcast;
use wire::terminal::{ConsoleEvent, ConsoleRequest, TerminalGrid, TerminalGridDiff, TerminalRequest, TerminalResponse};
use wire::Envelope;

use crate::console::Console;
use crate::kernel::Bridge;

/// Limite de frequência dos retratos: no máximo um por console a cada quadro de ~30 por segundo.
const FRAME_INTERVAL: Duration = Duration::from_millis(33);

/// Consoles abertos neste processo.
pub(super) struct Terminals {
    next: AtomicU64,
    /// o shell do sistema foi liberado pela linha de comando do servidor?
    shell: bool,
    open: Mutex<HashMap<u64, Running>>,
}

struct Running {
    /// `None`: shell do sistema
    kernel: Option<String>,
    /// último retrato enviado, para reabrir com a tela atual (reconexão)
    latest: Arc<Mutex<TerminalGrid>>,
    input: Sender<TerminalRequest>,
    /// falso quando o fio do console já terminou
    alive: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Running {
    /// Fecha o console: o fio vê o canal sem dono, apaga a conexão e encerra o processo.
    fn shutdown(mut self) {
        self.alive.store(false, Ordering::Relaxed);
        drop(self.input);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Terminals {
    pub(super) fn new(shell: bool) -> Self {
        Self { next: AtomicU64::new(1), shell, open: Mutex::new(HashMap::new()) }
    }

    /// Coordena um pedido do socket. Abrir envolve processo e arquivo de conexão, então corre fora
    /// do reactor; retratos, seleção e fechamento chegam depois como eventos.
    pub(super) async fn dispatch(
        &self,
        request: ConsoleRequest,
        id: &str,
        session: &str,
        bridge: &Arc<Mutex<Bridge>>,
        project: &Path,
        events: &broadcast::Sender<String>,
    ) {
        match request {
            ConsoleRequest::Open { kernel } => self.open(Some(kernel), id, session, bridge, project, events).await,
            ConsoleRequest::Shell => {
                if !self.shell {
                    send_event(
                        events,
                        session,
                        id,
                        ConsoleEvent::Error {
                            console: 0,
                            message: "O shell do sistema está desligado neste servidor. Reinicie o matcraft-serve com --shell para ligá-lo."
                                .into(),
                        },
                    );
                    return;
                }
                self.open(None, id, session, bridge, project, events).await;
            }
            ConsoleRequest::Terminal { console, request } => self.send(console, request, id, session, events),
            ConsoleRequest::Close { console } => {
                let running = { self.open.lock().expect("consoles").remove(&console) };
                match running {
                    Some(running) => {
                        let _ = tokio::task::spawn_blocking(move || running.shutdown()).await;
                    }
                    None => send_event(events, session, id, ConsoleEvent::Closed { console, reason: "console fechado".into() }),
                }
            }
        }
    }

    async fn open(
        &self,
        kernel: Option<String>,
        id: &str,
        session: &str,
        bridge: &Arc<Mutex<Bridge>>,
        project: &Path,
        events: &broadcast::Sender<String>,
    ) {
        // um console por kernel: reabrir devolve o mesmo, sem outro processo
        if let Some(kernel) = &kernel {
            let existing = {
                let mut open = self.open.lock().expect("consoles");
                // consoles cujo processo já terminou não contam como abertos
                open.retain(|_, running| running.alive.load(Ordering::Relaxed));
                open.iter()
                    .find(|(_, running)| running.kernel.as_deref() == Some(kernel.as_str()))
                    .map(|(console, running)| (*console, running.latest.clone()))
            };
            if let Some((console, latest)) = existing {
                send_event(events, session, id, ConsoleEvent::Opened { console, kernel: Some(kernel.clone()) });
                // sem isto, uma página que recarregou ficaria sem a tela até a próxima mudança
                let grid = latest.lock().expect("retrato do console").clone();
                if grid.columns > 0 || grid.rows > 0 {
                    send_event(events, session, id, ConsoleEvent::Grid { console, grid });
                }
                return;
            }
        }
        let console = self.next.fetch_add(1, Ordering::Relaxed);
        let (input, receiver) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(true));
        let thread_alive = alive.clone();
        let latest = Arc::new(Mutex::new(TerminalGrid::default()));
        let thread_latest = latest.clone();
        let title = match &kernel {
            Some(name) => format!("Console · {name}"),
            None => "Shell".into(),
        };
        let lang = kernel.as_deref().map(kernel_lang).unwrap_or_default();
        let cwd = project.to_path_buf();
        let kernel_name = kernel;
        let bridge = bridge.clone();
        let session_out = session.to_string();
        let events_out = events.clone();
        let id_out = id.to_string();
        let opened_kernel = kernel_name.clone();
        let spawned = tokio::task::spawn_blocking(move || -> Result<Running, String> {
            let write = {
                let bridge = bridge.clone();
                let kernel = kernel_name.clone().unwrap_or_default();
                move |connection: &Path| bridge.lock().expect("ponte").write_connection_file(&kernel, connection)
            };
            let console_term = match &kernel_name {
                Some(name) => Console::kernel(None, name, title, cwd, &lang, write).map_err(|error| error.to_string())?,
                None => Console::shell(None, cwd, title).map_err(|error| error.to_string())?,
            };
            send_event(&events_out, &session_out, &id_out, ConsoleEvent::Opened { console, kernel: opened_kernel.clone() });
            let thread = std::thread::spawn(move || run(console_term, receiver, console, session_out, events_out, thread_alive, thread_latest));
            Ok(Running { kernel: kernel_name, latest, input, alive, thread: Some(thread) })
        })
        .await;
        match spawned {
            Ok(Ok(running)) => {
                self.open.lock().expect("consoles").insert(console, running);
            }
            Ok(Err(message)) => send_event(events, session, id, ConsoleEvent::Error { console, message }),
            Err(error) => send_event(events, session, id, ConsoleEvent::Error { console, message: format!("não foi possível abrir o console: {error}") }),
        }
    }

    /// Entrada, relatório, redimensionamento, rolagem, seleção e cópia, na ordem em que chegaram.
    /// Não espera nada: o socket continua lendo e os retratos saem pelo evento do console.
    pub(super) fn send(&self, console: u64, request: TerminalRequest, id: &str, session: &str, events: &broadcast::Sender<String>) {
        let sent = {
            let open = self.open.lock().expect("consoles");
            open.get(&console).is_some_and(|running| running.input.send(request).is_ok())
        };
        if !sent {
            send_event(events, session, id, ConsoleEvent::Closed { console, reason: "console fechado".into() });
        }
    }

    /// Encerra todos os consoles, sem sobras: usado na expiração da sessão e no desligamento.
    pub(super) fn close_all(&self) {
        let running: Vec<Running> = {
            let mut open = self.open.lock().expect("consoles");
            open.drain().map(|(_, running)| running).collect()
        };
        for running in running {
            running.shutdown();
        }
    }
}

/// Fio de um console: aplica os pedidos, procura o fim do processo e manda o retrato quando muda.
fn run(
    mut console: Console,
    receiver: mpsc::Receiver<TerminalRequest>,
    console_id: u64,
    session: String,
    events: broadcast::Sender<String>,
    alive: Arc<AtomicBool>,
    latest: Arc<Mutex<TerminalGrid>>,
) {
    let mut last: Option<TerminalGrid> = None;
    let mut last_frame: Option<Instant> = None;
    let reason = loop {
        match receiver.recv_timeout(FRAME_INTERVAL) {
            Ok(request) => {
                respond(&mut console, console_id, &session, &events, request, &mut last);
                while let Ok(request) = receiver.try_recv() {
                    respond(&mut console, console_id, &session, &events, request, &mut last);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break "fechado".to_string(),
        }
        if let Some(code) = console.term.exited() {
            // a última saída ainda não pode ficar de fora
            let grid = console.term.grid().clone();
            if last.as_ref() != Some(&grid) {
                let event = retrato(console_id, last.as_ref(), &grid);
                *latest.lock().expect("retrato do console") = grid.clone();
                send_event(&events, &session, "", event);
            }
            break format!("o console terminou (código {code})");
        }
        // limite de frequência: um retrato por quadro, mesmo com a entrada chegando sem parar
        if last_frame.is_some_and(|when| when.elapsed() < FRAME_INTERVAL) {
            continue;
        }
        let grid = console.term.grid().clone();
        if last.as_ref() != Some(&grid) {
            let event = retrato(console_id, last.as_ref(), &grid);
            *latest.lock().expect("retrato do console") = grid.clone();
            send_event(&events, &session, "", event);
            last = Some(grid);
        }
        last_frame = Some(Instant::now());
    };
    // solta o PTY e apaga a conexão antes de avisar: "fechado" quer dizer sem sobras
    drop(console);
    alive.store(false, Ordering::Relaxed);
    send_event(&events, &session, "", ConsoleEvent::Closed { console: console_id, reason });
}

fn respond(
    console: &mut Console,
    console_id: u64,
    session: &str,
    events: &broadcast::Sender<String>,
    request: TerminalRequest,
    last: &mut Option<TerminalGrid>,
) {
    // o pedido de retrato completo é do fio, não do emulador: esquece o anterior e a próxima
    // passagem manda a grade toda
    if request == TerminalRequest::Snapshot {
        *last = None;
        return;
    }
    for response in console.term.handle_requests(vec![request]) {
        match response {
            TerminalResponse::SelectionText { text } => send_event(events, session, "", ConsoleEvent::Selection { console: console_id, text }),
        }
    }
}

/// Retrato completo quando as dimensões mudaram ou a diferença ocuparia mais que a grade inteira;
/// caso contrário, só as células que mudaram.
fn retrato(console: u64, previous: Option<&TerminalGrid>, grid: &TerminalGrid) -> ConsoleEvent {
    match previous {
        Some(previous) if previous.columns == grid.columns && previous.rows == grid.rows && previous.cells.len() == grid.cells.len() => {
            let diff = TerminalGridDiff::between(previous, grid);
            if diff.is_smaller_than_full() {
                ConsoleEvent::Diff { console, diff }
            } else {
                ConsoleEvent::Grid { console, grid: grid.clone() }
            }
        }
        _ => ConsoleEvent::Grid { console, grid: grid.clone() },
    }
}

fn frame(session: &str, id: &str, event: ConsoleEvent) -> String {
    serde_json::to_string(&Envelope::tagged(id, session, event))
        .unwrap_or_else(|_| r#"{"v":1,"id":"","session":"","body":{"op":"error","console":0,"message":"evento ilegível"}}"#.to_string())
}

fn send_event(events: &broadcast::Sender<String>, session: &str, id: &str, event: ConsoleEvent) {
    let _ = events.send(frame(session, id, event));
}

/// Linguagem que o lançador do console espera em `MATCRAFT_KERNEL_LANG`.
fn kernel_lang(kernel: &str) -> String {
    kernel_core::discover()
        .into_iter()
        .find(|spec| spec.name == kernel)
        .map_or("python", |spec| match spec.language.to_ascii_lowercase().as_str() {
            "julia" => "julia",
            "octave" | "matlab" => "octave",
            "r" => "r",
            _ => "python",
        })
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use tokio::io::AsyncWriteExt;

    use crate::serve::tests::{client_text_frame, read_ws_text, upgrade, write_dist};
    use crate::serve::{start_in_with, IDLE_LIMIT};

    /// Os testes de console abrem processos reais: um de cada vez, para os arquivos de conexão
    /// desta execução não se misturarem.
    static ONE_CONSOLE: Mutex<()> = Mutex::new(());

    fn exclusive() -> std::sync::MutexGuard<'static, ()> {
        ONE_CONSOLE.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn ask(id: &str, request: ConsoleRequest) -> Vec<u8> {
        client_text_frame(&serde_json::to_string(&Envelope::tagged(id, "", request)).unwrap())
    }

    /// Próximo frame do socket como JSON puro: eventos da sessão e do console chegam misturados.
    async fn next_body(stream: &mut tokio::net::TcpStream) -> serde_json::Value {
        let frame = read_ws_text(stream).await;
        let envelope: Envelope<serde_json::Value> = serde_json::from_str(&frame).unwrap_or_else(|error| panic!("frame do socket: {error}: {frame}"));
        envelope.body
    }

    /// Próximo evento do console, pulando os eventos da sessão (lista de kernels, saídas…).
    async fn next_console_event(stream: &mut tokio::net::TcpStream) -> ConsoleEvent {
        loop {
            let body = next_body(stream).await;
            if let Ok(event) = serde_json::from_value::<ConsoleEvent>(body.clone()) {
                return event;
            }
        }
    }

    /// O shell diz o próprio pid (`echo $$`) e o teste confere que ele não sobra depois.
    async fn shell_pid(stream: &mut tokio::net::TcpStream, picture: &mut Picture, console: u64) -> u32 {
        stream
            .write_all(&ask("pid", ConsoleRequest::Terminal { console, request: TerminalRequest::Input { bytes: b"echo PID=$$\r".to_vec() } }))
            .await
            .unwrap();
        let mut open = Some(console);
        wait_for_console(stream, picture, &mut open, "o pid do shell", |picture| {
            picture.text().lines().any(|line| line.starts_with("PID=") && line.len() > 4 && !line.contains('$'))
        })
        .await;
        picture
            .text()
            .lines()
            .find(|line| line.starts_with("PID=") && line[4..].chars().all(|c| c.is_ascii_digit()) && line.len() > 4)
            .and_then(|line| line[4..].trim().parse().ok())
            .expect("a linha PID= do shell")
    }

    #[derive(Default)]
    struct Picture {
        grid: TerminalGrid,
        grids: usize,
        diffs: usize,
    }

    impl Picture {
        /// Aplica um retrato ou uma diferença. Devolve `false` para eventos que não desenham.
        fn absorb(&mut self, event: &ConsoleEvent) -> bool {
            match event {
                ConsoleEvent::Grid { grid, .. } => {
                    self.grid = grid.clone();
                    self.grids += 1;
                    true
                }
                ConsoleEvent::Diff { diff, .. } => {
                    assert!(diff.apply(&mut self.grid), "diferença sem o retrato anterior");
                    self.diffs += 1;
                    true
                }
                _ => false,
            }
        }

        fn frames(&self) -> usize {
            self.grids + self.diffs
        }

        fn text(&self) -> String {
            (0..self.grid.rows)
                .map(|row| (0..self.grid.columns).filter_map(|column| self.grid.cell(row, column)).map(|cell| cell.c).collect::<String>().trim_end().to_string())
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    async fn wait_for_console(
        stream: &mut tokio::net::TcpStream,
        picture: &mut Picture,
        console: &mut Option<u64>,
        what: &str,
        mut done: impl FnMut(&Picture) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            assert!(Instant::now() < deadline, "esperava {what}:\n{}", picture.text());
            let event = next_console_event(stream).await;
            match &event {
                ConsoleEvent::Opened { console: id, .. } => *console = Some(*id),
                ConsoleEvent::Error { message, .. } => panic!("{what}: {message}"),
                ConsoleEvent::Closed { reason, .. } => panic!("fechou antes de {what}: {reason}"),
                _ => {}
            }
            picture.absorb(&event);
            if done(picture) {
                return;
            }
        }
    }

    async fn wait_closed(stream: &mut tokio::net::TcpStream) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            assert!(Instant::now() < deadline, "esperava o fechamento do console");
            if let ConsoleEvent::Closed { reason, .. } = next_console_event(stream).await {
                return reason;
            }
        }
    }

    /// Arquivo de conexão deste processo (o nome leva o pid do servidor).
    #[cfg(target_os = "linux")]
    fn console_connection() -> PathBuf {
        let dir = crate::console::private_dir().expect("pasta do console");
        let prefix = format!("matcraft-console-{}-", std::process::id());
        let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
            .expect("pasta do console")
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json") && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(&prefix)))
            .collect();
        found.sort_by_key(|path| path.metadata().and_then(|meta| meta.modified()).ok());
        found.pop().expect("devia haver um arquivo de conexão")
    }

    /// Processos cuja linha de comando cita este arquivo de conexão.
    #[cfg(target_os = "linux")]
    fn console_pids(connection: &Path) -> Vec<u32> {
        let needle = connection.to_string_lossy().into_owned();
        let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
        let mut pids = Vec::new();
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_string_lossy().parse::<u32>().ok() else { continue };
            let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else { continue };
            if String::from_utf8_lossy(&cmdline).contains(&needle) {
                pids.push(pid);
            }
        }
        pids.sort_unstable();
        pids
    }

    #[cfg(target_os = "linux")]
    fn process_uses(pid: u32, connection: &Path) -> bool {
        let needle = connection.to_string_lossy().into_owned();
        std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|cmdline| String::from_utf8_lossy(&cmdline).contains(&needle))
    }

    #[cfg(target_os = "linux")]
    async fn wait_gone(pids: &[u32], connection: &Path) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while pids.iter().any(|pid| process_uses(*pid, connection)) {
            assert!(Instant::now() < deadline, "o console {:?} sobrou", pids);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn o_socket_abre_um_console_python_digita_e_ve_a_resposta_no_retrato() {
        let _one = exclusive();
        let project = tempfile::tempdir().unwrap();
        let dist = write_dist();
        let running = start_in_with("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.path().to_path_buf(), false)
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;

        stream.write_all(&client_text_frame(r#"{"v":1,"id":"kernel","body":{"op":"start","name":"python3"}}"#)).await.unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            assert!(Instant::now() < deadline, "o kernel python3 não subiu");
            if let Some(started) = next_body(&mut stream).await.get("Started") {
                assert!(started["result"]["Ok"].is_object(), "kernel python3: {started}");
                break;
            }
        }

        stream.write_all(&ask("abre", ConsoleRequest::Open { kernel: "python3".into() })).await.unwrap();
        let mut picture = Picture::default();
        let mut console = None;
        wait_for_console(&mut stream, &mut picture, &mut console, "o prompt do console", |picture| picture.text().contains(">>")).await;
        let connection = console_connection();
        let pids = console_pids(&connection);
        assert!(!pids.is_empty(), "o console python devia estar a correr: {connection:?}");
        let console = console.expect("o servidor devia dizer o id do console");

        stream
            .write_all(&ask("digita", ConsoleRequest::Terminal { console, request: TerminalRequest::Input { bytes: b"6 * 7\r".to_vec() } }))
            .await
            .unwrap();
        let mut aberto = Some(console);
        wait_for_console(&mut stream, &mut picture, &mut aberto, "a resposta do kernel", |picture| picture.text().contains("42")).await;
        assert!(picture.diffs > 0, "as mudanças seguintes deviam vir como diferença: {} retratos", picture.grids);

        stream.write_all(&ask("fecha", ConsoleRequest::Close { console })).await.unwrap();
        let reason = wait_closed(&mut stream).await;
        assert!(!reason.is_empty());
        assert!(!connection.exists(), "o arquivo de conexão devia ser apagado");
        wait_gone(&pids, &connection).await;
    }

    #[tokio::test]
    async fn os_retratos_e_as_diferencas_reconstroem_a_grade_do_shell() {
        let _one = exclusive();
        let project = tempfile::tempdir().unwrap();
        let dist = write_dist();
        let running = start_in_with("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.path().to_path_buf(), true)
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;
        stream.write_all(&ask("shell", ConsoleRequest::Shell)).await.unwrap();
        let mut picture = Picture::default();
        let mut console = None;
        wait_for_console(&mut stream, &mut picture, &mut console, "o retrato do shell", |picture| picture.grid.columns > 0).await;
        let console_id = console.expect("o servidor devia dizer o id do console");

        // o redimensionamento da visão chega ao motor e volta no retrato
        stream
            .write_all(&ask("tamanho", ConsoleRequest::Terminal { console: console_id, request: TerminalRequest::Resize { columns: 70, rows: 30 } }))
            .await
            .unwrap();
        let mut aberto = Some(console_id);
        wait_for_console(&mut stream, &mut picture, &mut aberto, "o tamanho novo", |picture| picture.grid.columns == 70 && picture.grid.rows == 30).await;

        let started = Instant::now();
        let (grids, diffs) = (picture.grids, picture.diffs);
        let command = b"i=0; while [ $i -lt 60 ]; do echo L$i; i=$((i+1)); done; echo FIM_DO''SHELL\r".to_vec();
        stream.write_all(&ask("escreve", ConsoleRequest::Terminal { console: console_id, request: TerminalRequest::Input { bytes: command } })).await.unwrap();
        let mut aberto = Some(console_id);
        wait_for_console(&mut stream, &mut picture, &mut aberto, "o fim da saída", |picture| picture.text().contains("FIM_DOSHELL")).await;
        let elapsed = started.elapsed();
        let frames = picture.frames() - grids - diffs;
        assert!(picture.diffs > diffs, "as linhas novas deviam vir como diferença: {} retratos, {} diferenças", picture.grids, picture.diffs);
        let allowed = elapsed.as_millis() as usize / FRAME_INTERVAL.as_millis() as usize + 4;
        assert!(frames <= allowed, "{frames} retratos em {elapsed:?}, mais que o limite de um a cada {FRAME_INTERVAL:?}");

        // rolar sobe no histórico e o retrato acompanha
        stream
            .write_all(&ask("rola", ConsoleRequest::Terminal { console: console_id, request: TerminalRequest::Scroll { lines: 10 } }))
            .await
            .unwrap();
        let mut aberto = Some(console_id);
        wait_for_console(&mut stream, &mut picture, &mut aberto, "a rolagem", |picture| picture.grid.display_offset > 0).await;

        // copiar sem seleção responde que não havia texto (e não interrompe o programa)
        stream
            .write_all(&ask("copia", ConsoleRequest::Terminal { console: console_id, request: TerminalRequest::CopySelection { interrupt: false } }))
            .await
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            assert!(Instant::now() < deadline, "sem resposta da cópia");
            if let ConsoleEvent::Selection { text, .. } = next_console_event(&mut stream).await {
                assert_eq!(text, None, "não havia seleção");
                break;
            }
        }

        stream.write_all(&ask("fecha", ConsoleRequest::Close { console: console_id })).await.unwrap();
        let _ = wait_closed(&mut stream).await;
    }

    #[tokio::test]
    async fn o_shell_do_sistema_so_abre_quando_o_servidor_liga_a_opcao() {
        let _one = exclusive();
        let project = tempfile::tempdir().unwrap();
        let dist = write_dist();
        let running = start_in_with("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.path().to_path_buf(), false)
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;
        stream.write_all(&ask("shell", ConsoleRequest::Shell)).await.unwrap();
        match next_console_event(&mut stream).await {
            ConsoleEvent::Error { message, .. } => {
                assert!(message.contains("desligado") && message.contains("--shell"), "{message}");
            }
            other => panic!("o shell devia ser recusado: {other:?}"),
        }
        drop(stream);
        drop(running);

        let running = start_in_with("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.path().to_path_buf(), true)
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;
        stream.write_all(&ask("shell", ConsoleRequest::Shell)).await.unwrap();
        let mut picture = Picture::default();
        let mut console = None;
        wait_for_console(&mut stream, &mut picture, &mut console, "o shell ligado", |picture| picture.grid.columns > 0).await;
        let console = console.expect("o servidor devia dizer o id do console");
        stream.write_all(&ask("fecha", ConsoleRequest::Close { console })).await.unwrap();
        let _ = wait_closed(&mut stream).await;
    }

    #[cfg(target_os = "linux")]
    async fn wait_pid_gone(pid: u32) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z ")) {
            assert!(Instant::now() < deadline, "o processo {pid} sobrou");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn fechar_o_socket_encerra_o_console_do_shell() {
        let _one = exclusive();
        let project = tempfile::tempdir().unwrap();
        let dist = write_dist();
        let running = start_in_with("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.path().to_path_buf(), true)
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;
        stream.write_all(&ask("shell", ConsoleRequest::Shell)).await.unwrap();
        let mut picture = Picture::default();
        let mut console = None;
        wait_for_console(&mut stream, &mut picture, &mut console, "o shell", |picture| picture.grid.columns > 0).await;
        let console = console.expect("o servidor devia dizer o id do console");
        let pid = shell_pid(&mut stream, &mut picture, console).await;

        // a aba fecha: o socket some e o console não fica a correr
        drop(stream);
        wait_pid_gone(pid).await;
        drop(running);
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn parar_o_servidor_encerra_o_console_sem_sobras() {
        let _one = exclusive();
        let project = tempfile::tempdir().unwrap();
        let dist = write_dist();
        let running = start_in_with("127.0.0.1:0".parse().unwrap(), dist.path().to_path_buf(), IDLE_LIMIT, project.path().to_path_buf(), true)
            .await
            .unwrap();
        let mut stream = upgrade(&running).await;
        stream.write_all(&ask("shell", ConsoleRequest::Shell)).await.unwrap();
        let mut picture = Picture::default();
        let mut console = None;
        wait_for_console(&mut stream, &mut picture, &mut console, "o shell", |picture| picture.grid.columns > 0).await;
        let console = console.expect("o servidor devia dizer o id do console");
        let pid = shell_pid(&mut stream, &mut picture, console).await;

        // o mesmo caminho que a expiração da sessão, o Ctrl+C e o SIGTERM usam
        drop(stream);
        drop(running);

        wait_pid_gone(pid).await;
    }
}
