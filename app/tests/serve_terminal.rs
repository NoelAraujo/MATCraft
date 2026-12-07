// SPDX-License-Identifier: AGPL-3.0-or-later
//! O `SIGTERM` no `matcraft-serve` encerra o console aberto pelo navegador, sem sobras.
//! Roda o binário de verdade: é o mesmo caminho que o `Ctrl+C` e o desligamento de um serviço usam.
//! Confere também que o shell do sistema só abre com `--shell`.

// lista de processos (`/proc`) e sinais: só o Linux é verificado aqui
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wire::terminal::{ConsoleEvent, ConsoleRequest, TerminalRequest};
use wire::{Envelope, SessionRequest};

/// A mesma pasta que `crate::console::private_dir` usa, calculada do lado do teste.
fn private_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("matcraft")
}

fn connection_files(server: u32) -> Vec<PathBuf> {
    let prefix = format!("matcraft-console-{server}-");
    let Ok(entries) = std::fs::read_dir(private_dir()) else { return Vec::new() };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "json")
                && path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(&prefix))
        })
        .collect()
}

fn pids_using(connection: &Path) -> Vec<u32> {
    let needle = connection.to_string_lossy().into_owned();
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    let mut pids: Vec<u32> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_string_lossy().parse::<u32>().ok())
        .filter(|pid| std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|cmdline| String::from_utf8_lossy(&cmdline).contains(&needle)))
        .collect();
    pids.sort_unstable();
    pids
}

fn text_frame(payload: &str) -> Vec<u8> {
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
    frame.extend(bytes.iter().enumerate().map(|(index, byte)| byte ^ mask[index % 4]));
    frame
}

async fn read_text(stream: &mut tokio::net::TcpStream) -> String {
    loop {
        let mut header = [0u8; 2];
        tokio::time::timeout(Duration::from_secs(30), stream.read_exact(&mut header)).await.expect("prazo do frame").unwrap();
        let mut len = (header[1] & 0x7f) as usize;
        if len == 126 {
            let mut ext = [0u8; 2];
            stream.read_exact(&mut ext).await.unwrap();
            len = u16::from_be_bytes(ext) as usize;
        } else if len == 127 {
            let mut ext = [0u8; 8];
            stream.read_exact(&mut ext).await.unwrap();
            len = u64::from_be_bytes(ext) as usize;
        }
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).await.unwrap();
        if header[1] & 0x80 != 0 {
            let mut mask = [0u8; 4];
            stream.read_exact(&mut mask).await.unwrap();
            for (index, byte) in payload.iter_mut().enumerate() {
                *byte ^= mask[index % 4];
            }
        }
        if header[0] & 0x0f == 0x1 {
            return String::from_utf8(payload).unwrap();
        }
        if header[0] & 0x0f == 0x8 {
            return String::new();
        }
    }
}

async fn next_body(stream: &mut tokio::net::TcpStream) -> serde_json::Value {
    let frame = read_text(stream).await;
    let envelope: Envelope<serde_json::Value> = serde_json::from_str(&frame).unwrap_or_else(|error| panic!("frame do socket: {error}: {frame}"));
    envelope.body
}

async fn send(stream: &mut tokio::net::TcpStream, frame: &str) {
    stream.write_all(&text_frame(frame)).await.unwrap();
}

async fn connect(host: &str, token: &str) -> tokio::net::TcpStream {
    let mut stream = tokio::net::TcpStream::connect(host).await.expect("servidor no ar");
    let key = "dGhlIHNhbXBsZSBub25jZQ==";
    let request = format!(
        "GET /ws HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nCookie: matcraft_session={token}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {key}\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    loop {
        let mut byte = [0u8; 1];
        tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut byte)).await.expect("prazo do handshake").unwrap();
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") {
            break;
        }
    }
    assert!(String::from_utf8_lossy(&head).starts_with("HTTP/1.1 101"), "{}", String::from_utf8_lossy(&head));
    stream
}

/// Sobe o servidor de verdade e devolve o processo, o endereço e a credencial impressa.
fn boot(dist: &Path, project: &Path, shell: bool) -> (Child, String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_matcraft-serve"));
    command
        .arg("--bind")
        .arg("127.0.0.1:0")
        .arg("--dist")
        .arg(dist)
        .arg("--project")
        .arg(project)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if shell {
        command.arg("--shell");
    }
    let mut child = command.spawn().expect("matcraft-serve");
    let stdout = child.stdout.take().expect("saída do servidor");
    // drena a saída até o processo terminar: fechar o cano faria o `println!` do servidor falhar
    let (lines, printed) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let _ = lines.send(line);
        }
    });
    loop {
        let line = printed.recv_timeout(Duration::from_secs(15)).expect("o servidor não imprimiu o endereço");
        if let Some(rest) = line.strip_prefix("MATCraft em http://") {
            let (host, token) = rest.split_once("/?session=").expect("endereço impresso");
            return (child, host.to_string(), token.to_string());
        }
    }
}

fn wait_gone(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.contains(") Z ")) {
        assert!(Instant::now() < deadline, "o processo {pid} sobrou");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_file_gone(path: &Path) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while path.exists() {
        assert!(Instant::now() < deadline, "o arquivo {} sobrou", path.display());
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[tokio::test]
async fn o_shell_so_abre_com_a_opcao_e_o_sigterm_encerra_o_console_do_kernel() {
    let project = tempfile::tempdir().unwrap();
    let dist = tempfile::tempdir().unwrap();
    std::fs::write(dist.path().join("index.html"), b"<p>ok</p>").unwrap();

    // sem `--shell`: o shell é recusado com mensagem
    let (mut server, host, token) = boot(dist.path(), project.path(), false);
    let mut stream = connect(&host, &token).await;
    send(&mut stream, &serde_json::to_string(&Envelope::tagged("shell", "", ConsoleRequest::Shell)).unwrap()).await;
    loop {
        let body = next_body(&mut stream).await;
        if let Ok(ConsoleEvent::Error { message, .. }) = serde_json::from_value::<ConsoleEvent>(body.clone()) {
            assert!(message.contains("desligado") && message.contains("--shell"), "{message}");
            break;
        }
    }
    drop(stream);
    let _ = server.kill();
    let _ = server.wait();

    // com `--shell`: o shell abre e o console do kernel Python funciona
    let (mut server, host, token) = boot(dist.path(), project.path(), true);
    let mut stream = connect(&host, &token).await;
    send(&mut stream, &serde_json::to_string(&Envelope::tagged("shell", "", ConsoleRequest::Shell)).unwrap()).await;
    let mut opened = false;
    loop {
        let body = next_body(&mut stream).await;
        match serde_json::from_value::<ConsoleEvent>(body) {
            Ok(ConsoleEvent::Opened { .. }) => opened = true,
            Ok(ConsoleEvent::Grid { grid, .. }) if opened && grid.columns > 0 => break,
            Ok(ConsoleEvent::Error { message, .. }) => panic!("o shell devia abrir: {message}"),
            _ => {}
        }
    }

    send(&mut stream, &serde_json::to_string(&Envelope::tagged("kernel", "", SessionRequest::Start { name: "python3".into() })).unwrap()).await;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        assert!(Instant::now() < deadline, "o kernel python3 não subiu");
        let body = next_body(&mut stream).await;
        if let Some(started) = body.get("Started") {
            assert!(started["result"]["Ok"].is_object(), "kernel python3: {started}");
            break;
        }
    }
    send(&mut stream, &serde_json::to_string(&Envelope::tagged("abre", "", ConsoleRequest::Open { kernel: "python3".into() })).unwrap()).await;
    let mut console = None;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        assert!(Instant::now() < deadline, "o console do kernel não abriu");
        let body = next_body(&mut stream).await;
        match serde_json::from_value::<ConsoleEvent>(body) {
            Ok(ConsoleEvent::Opened { console: id, .. }) => console = Some(id),
            Ok(ConsoleEvent::Grid { grid, .. }) if console.is_some() && grid.columns > 0 => break,
            Ok(ConsoleEvent::Error { message, .. }) => panic!("o console do kernel devia abrir: {message}"),
            _ => {}
        }
    }
    let console = console.expect("id do console");
    send(
        &mut stream,
        &serde_json::to_string(&Envelope::tagged(
            "digita",
            "",
            ConsoleRequest::Terminal { console, request: TerminalRequest::Input { bytes: b"6 * 7\r".to_vec() } },
        ))
        .unwrap(),
    )
    .await;

    // o arquivo de conexão e o processo do console existem antes do sinal
    let deadline = Instant::now() + Duration::from_secs(20);
    let connection = loop {
        assert!(Instant::now() < deadline, "sem arquivo de conexão do console");
        if let Some(path) = connection_files(server.id()).into_iter().next() {
            break path;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    let pids = pids_using(&connection);
    assert!(!pids.is_empty(), "o console Python devia estar a correr: {connection:?}");

    // SIGTERM, como um serviço ao parar
    unsafe { libc::kill(server.id() as i32, libc::SIGTERM) };
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(status) = server.try_wait().expect("espera do servidor") {
            break status;
        }
        assert!(Instant::now() < deadline, "o servidor não terminou com SIGTERM");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(status.success(), "o servidor devia sair limpo: {status}");

    // sem sobras: nem o processo do console, nem o arquivo com a chave do kernel
    for pid in pids {
        wait_gone(pid);
    }
    wait_file_gone(&connection);
    assert!(connection_files(server.id()).is_empty(), "conexões sobrando");
}
