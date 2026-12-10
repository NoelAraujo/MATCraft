// SPDX-License-Identifier: AGPL-3.0-or-later
//! Captura os estados de `docs/port/states/*.json` com o canal de controle (P0.6).
//!
//! Abre uma janela de verdade, então roda `#[ignore]` por padrão:
//!
//! ```sh
//! cargo test --test screens -- --ignored --nocapture
//! ```
//!
//! Cada estado vira `docs/port/shots/<área>/old-<estado>.png`. O app antigo é a referência do
//! port (porting §6.4); depois da primeira área portada, estas capturas são imutáveis.

#![cfg(not(target_arch = "wasm32"))]

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use craft::automation::client::ControlClient;

/// Onde as capturas do app antigo ficam.
fn shots_dir(area: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/port/shots").join(area)
}

/// Um estado do arquivo de estados.
struct State {
    id: String,
    steps: Vec<(String, serde_json::Value)>,
}

/// O app rodando com o canal de controle aberto.
struct App {
    child: Child,
    client: ControlClient,
    /// O stderr do app, para diagnóstico (`MATCRAFT_APP_LOG=1` imprime no fim).
    log: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl App {
    fn start() -> Self {
        // Uma porta livre: liga em 0, guarda a que o sistema deu e solta.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("porta livre")
            .port();
        // O canal exige 64 dígitos hexadecimais: o gerador da própria biblioteca serve.
        let token = craft::automation::security::generate_token().expect("token novo");
        let token_file = std::env::temp_dir().join(format!("matcraft-control-{port}.token"));
        std::fs::write(&token_file, &token).expect("token em arquivo");
        // O canal recusa um arquivo de token legível por grupo/outros (é uma proteção dele).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).expect("token 0600");
        }

        let mut child = Command::new(env!("CARGO_BIN_EXE_matcraft"))
            .args(["--control", &port.to_string(), "--control-token-file"])
            .arg(&token_file)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("abre o app");

        // O stderr é lido numa thread: `lines.next()` bloqueia e o prazo nunca seria checado.
        let stderr = child.stderr.take().expect("stderr");
        let (tx, rx) = std::sync::mpsc::channel();
        let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = std::sync::Arc::clone(&log);
        std::thread::spawn(move || {
            for line in std::io::BufRead::lines(std::io::BufReader::new(stderr)).map_while(Result::ok) {
                if let Ok(mut kept) = kept.lock() {
                    kept.push(line.clone());
                }
                if tx.send(line).is_err() {
                    return;
                }
            }
        });

        let deadline = Instant::now() + Duration::from_secs(60);
        let mut addr = None;
        let mut seen = Vec::new();
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(line) => {
                    if let Some(rest) = line.split("control server listening on ").nth(1) {
                        addr = rest.trim().parse().ok();
                        break;
                    }
                    seen.push(line);
                }
                Err(_) => break,
            }
        }
        // O resto do stderr vai para o vazio, senão o app trava ao encher o pipe.
        std::thread::spawn(move || for _ in rx {});
        let Some(addr) = addr else {
            let _ = child.kill();
            panic!("o app não anunciou o canal de controle; stderr: {seen:#?}");
        };
        let client = ControlClient::connect(addr, &token).expect("conecta no canal");
        Self { child, client, log }
    }

    /// Aplica os passos e captura o estado em `path`.
    fn capture(&mut self, size: (f64, f64), steps: &[(String, serde_json::Value)], path: &Path) {
        let started = Instant::now();
        self.client
            .call("ui.resize", serde_json::json!({ "width": size.0, "height": size.1 }))
            .expect("redimensiona");
        // O resize vale no quadro seguinte: sem esta espera, os cliques do estado seriam
        // medidos contra a geometria antiga (foi o que fez duas sondas errarem o alvo).
        std::thread::sleep(Duration::from_millis(400));
        println!("  ui.resize em {:?}", started.elapsed());
        for (method, params) in steps {
            // `ui.wait` é do harness: espera o kernel antes da captura (o canal responde na hora).
            if method == "ui.wait" {
                let ms = params.get("ms").and_then(|ms| ms.as_u64()).unwrap_or(500);
                std::thread::sleep(Duration::from_millis(ms));
                continue;
            }
            let started = Instant::now();
            let reply = self.client.call(method, params.clone()).unwrap_or_else(|error| panic!("{method}: {error}"));
            println!("  {method} {params} -> {reply} em {:?}", started.elapsed());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).expect("cria a pasta das capturas");
        }
        let reply = self
            .client
            .call("ui.screenshot", serde_json::json!({ "path": path.display().to_string() }))
            .expect("captura");
        println!("  ui.screenshot em {:?}", started.elapsed());
        assert_eq!(reply.get("path").and_then(|value| value.as_str()), Some(path.to_str().expect("utf-8")), "captura em {reply}");
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if std::env::var_os("MATCRAFT_APP_LOG").is_some() {
            if let Ok(log) = self.log.lock() {
                println!("--- stderr do app ---");
                for line in log.iter() {
                    println!("{line}");
                }
            }
        }
    }
}

#[test]
#[ignore = "abre uma janela de verdade; rode com --ignored"]
fn captures_the_baseline_states() {
    let states: serde_json::Value = serde_json::from_str(include_str!("../../docs/port/states/baseline.json"))
        .expect("estados válidos");
    let area = states["area"].as_str().unwrap_or("baseline").to_string();
    let size = (
        states["size"]["width"].as_f64().unwrap_or(1440.0),
        states["size"]["height"].as_f64().unwrap_or(900.0),
    );
    let list: Vec<State> = states["states"]
        .as_array()
        .expect("lista de estados")
        .iter()
        .map(|state| State {
            id: state["id"].as_str().expect("id").to_string(),
            steps: state["steps"]
                .as_array()
                .map(|steps| {
                    steps
                        .iter()
                        .map(|step| {
                            (step["method"].as_str().expect("method").to_string(), step["params"].clone())
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .collect();

    let mut app = App::start();
    for state in &list {
        // `MATCRAFT_SHOT_PREFIX=new` grava o app portado; o padrão é a referência antiga.
        let prefix = std::env::var("MATCRAFT_SHOT_PREFIX").unwrap_or_else(|_| "old".into());
        let path = shots_dir(&area).join(format!("{prefix}-{}.png", state.id));
        app.capture(size, &state.steps, &path);
        let bytes = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        assert!(bytes > 1024, "{} ficou com {bytes} bytes", path.display());
        println!("capturado {} ({bytes} bytes)", path.display());
    }
}
