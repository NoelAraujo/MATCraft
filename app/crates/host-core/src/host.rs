// SPDX-License-Identifier: AGPL-3.0-or-later
//! O [`Host`]: orquestra kernels, arquivos e configurações, sem saber como a interface se comunica.

use crate::error::{HostError, Result};
use crate::fs::ProjectFs;
use crate::settings::SettingsStore;
use kernel_core::{discover, ExecuteOptions, KernelClient, StartOptions};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, Mutex};

type Flush = oneshot::Sender<()>;

/// Por onde os eventos chegam à interface. Tauri implementa com `AppHandle::emit`;
/// um servidor WebSocket implementaria enviando ao(s) cliente(s) conectado(s).
///
/// Eventos emitidos: `kernel-iopub`, `kernel-input-request`, `kernel-alive`.
pub trait EventSink: Send + Sync + 'static {
    fn emit(&self, event: &str, payload: Value);
}

pub use wire::{ErrorDto, ExecResult, KernelInfo, StartedKernel};

#[derive(Debug, Clone, serde::Serialize)]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub os: &'static str,
    pub selftest: bool,
}

pub struct Host {
    sink: Arc<dyn EventSink>,
    fs: Arc<dyn ProjectFs>,
    settings: Arc<dyn SettingsStore>,
    kernels: Mutex<HashMap<String, Arc<KernelClient>>>,
    /// por kernel: pede ao repassador de eventos que esvazie o que já chegou (ver `execute`)
    flushers: Mutex<HashMap<String, mpsc::UnboundedSender<Flush>>>,
    /// Kernels em encerramento: se o app sair agora, a saída espera por eles
    /// (senão sobram o registro e o arquivo de conexão).
    closing: Mutex<Vec<Arc<KernelClient>>>,
}

impl Host {
    pub fn new(sink: Arc<dyn EventSink>, fs: Arc<dyn ProjectFs>, settings: Arc<dyn SettingsStore>) -> Self {
        Host { sink, fs, settings, kernels: Mutex::default(), flushers: Mutex::default(), closing: Mutex::default() }
    }

    pub fn fs(&self) -> &Arc<dyn ProjectFs> {
        &self.fs
    }
    pub fn settings(&self) -> &Arc<dyn SettingsStore> {
        &self.settings
    }

    pub fn app_info(&self) -> AppInfo {
        AppInfo {
            name: "MATCraft",
            version: env!("CARGO_PKG_VERSION"),
            os: std::env::consts::OS,
            selftest: std::env::var_os("MATCRAFT_SELFTEST").is_some() || std::env::var_os("SCI_IDE_SELFTEST").is_some(),
        }
    }

    /// Chamar uma vez ao iniciar: encerra kernels de execuções anteriores cuja IDE morreu à força.
    /// Devolve quantos foram encerrados.
    pub fn startup(&self) -> usize {
        kernel_core::reap_orphans().len()
    }

    pub async fn list_kernels(&self) -> Vec<KernelInfo> {
        let running = self.kernels.lock().await;
        discover()
            .into_iter()
            .map(|s| KernelInfo {
                available: s.is_available(),
                running: running.contains_key(&s.name),
                name: s.name,
                display_name: s.display_name,
                language: s.language,
            })
            .collect()
    }

    /// Diagnóstico dos kernelspecs instalados e do ambiente (executa processos; roda fora do runtime assíncrono).
    pub async fn diagnose_kernels(&self) -> crate::DiagnosticReport {
        tokio::task::spawn_blocking(|| crate::diagnostics::diagnose(&discover()))
            .await
            .unwrap_or_else(|_| crate::DiagnosticReport { kernels: vec![], global: vec![], search_dirs: vec![] })
    }

    pub async fn start_kernel(&self, name: &str) -> Result<StartedKernel> {
        if let Some(c) = self.kernels.lock().await.get(name) {
            return Ok(describe(name, c).await);
        }
        let spec = discover().into_iter().find(|s| s.name == name).ok_or_else(|| HostError::KernelNotFound(name.into()))?;
        if !spec.is_available() {
            return Err(HostError::StaleKernelspec { name: name.into(), exe: spec.argv[0].clone() });
        }
        let client = Arc::new(KernelClient::start(spec, StartOptions::default()).await?);
        let flush = self.forward_events(name, &client);
        self.flushers.lock().await.insert(name.to_string(), flush);
        self.kernels.lock().await.insert(name.to_string(), client.clone());
        Ok(describe(name, &client).await)
    }

    /// Repassa saídas, pedidos de entrada e heartbeat do kernel para a interface.
    /// Devolve o canal de "flush": quem o usa espera até que tudo o que o kernel já publicou tenha sido emitido.
    fn forward_events(&self, name: &str, client: &Arc<KernelClient>) -> mpsc::UnboundedSender<Flush> {
        let (sink, n, mut rx) = (self.sink.clone(), name.to_string(), client.subscribe());
        let weak = Arc::downgrade(client);
        let (flush_tx, mut flush_rx) = mpsc::unbounded_channel::<Flush>();
        tokio::spawn(async move {
            let emit = |m: &kernel_core::protocol::Message, own: &str| {
                let foreign = m.parent_header["session"].as_str().is_some_and(|s| !own.is_empty() && s != own);
                if matches!(m.msg_type(), "stream" | "display_data" | "update_display_data" | "execute_result" | "error" | "status" | "clear_output" | "execute_input") {
                    sink.emit("kernel-iopub", json!({ "kernel": n, "msg_type": m.msg_type(), "parent": m.parent_msg_id(), "content": m.content, "foreign": foreign }));
                }
            };
            loop {
                tokio::select! {
                    r = rx.recv() => match r {
                        Ok(m) => { let own = match weak.upgrade() { Some(c) => c.session().await, None => String::new() }; emit(&m, &own) }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                        Err(_) => break,
                    },
                    f = flush_rx.recv() => {
                        let Some(done) = f else { break };
                        let own = match weak.upgrade() { Some(c) => c.session().await, None => String::new() };
                        while let Ok(m) = rx.try_recv() { emit(&m, &own); }
                        let _ = done.send(());
                    }
                }
            }
        });
        let (sink, n, mut rx) = (self.sink.clone(), name.to_string(), client.subscribe_input());
        tokio::spawn(async move {
            while let Ok(r) = rx.recv().await {
                sink.emit("kernel-input-request", json!({ "kernel": n, "id": r.id, "parent": r.parent_msg_id, "prompt": r.prompt, "password": r.password }));
            }
        });
        let (sink, n, mut rx) = (self.sink.clone(), name.to_string(), client.watch_alive());
        tokio::spawn(async move {
            while rx.changed().await.is_ok() {
                let alive = *rx.borrow();
                sink.emit("kernel-alive", json!({ "kernel": n, "alive": alive }));
            }
        });
        flush_tx
    }

    async fn get(&self, name: &str) -> Result<Arc<KernelClient>> {
        self.kernels.lock().await.get(name).cloned().ok_or_else(|| HostError::KernelNotRunning(name.into()))
    }

    /// `run_id`: id escolhido pela interface para a execução; as saídas no IOPub chegam com `parent` = esse id,
    /// e assim a interface mostra só as dela (e não, por exemplo, a introspecção do Workspace).
    pub async fn execute(&self, name: &str, code: &str, run_id: Option<String>) -> Result<ExecResult> {
        let c = self.get(name).await?;
        // allow_stdin: `input()` chega à interface como o evento `kernel-input-request`; ela responde com `send_input`
        let opts = ExecuteOptions { allow_stdin: true, timeout: None, msg_id: run_id, ..Default::default() };
        let o = c.execute(code, &opts).await;
        // `execute` volta quando o kernel diz "ocioso", mas o repassador de eventos pode ainda não ter emitido
        // as últimas saídas: espera esvaziar, para a interface nunca ver o fim ANTES da saída.
        let flush = self.flushers.lock().await.get(name).cloned();
        if let Some(f) = flush {
            let (tx, rx) = oneshot::channel();
            if f.send(tx).is_ok() {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(2), rx).await;
            }
        }
        let o = o?;
        Ok(ExecResult {
            interrupted: o.was_interrupted(),
            result_text: o.result_text().map(String::from),
            displays: o.displays.iter().map(|d| Value::Object(d.clone())).collect(),
            error: o.error.map(|e| ErrorDto { ename: e.ename, evalue: e.evalue, traceback: e.traceback }),
            status: o.status,
            execution_count: o.execution_count,
            stdout: o.stdout,
            stderr: o.stderr,
        })
    }

    /// Variáveis do kernel (ADR-005): roda o script de introspecção da linguagem num `execute` NORMAL com
    /// `store_history=false` (não aparece no histórico) e lê a linha marcada. A saída não vai ao Console: quem
    /// mostra saída na interface só o faz durante execuções do próprio usuário.
    /// Se o kernel estiver ocupado, o pedido espera na fila do kernel (o Workspace atualiza ao terminar).
    pub async fn workspace(&self, name: &str) -> Result<crate::introspect::Workspace> {
        let c = self.get(name).await?;
        let lang = c.spec().language.clone();
        let code = crate::introspect::script(&lang).ok_or_else(|| HostError::Introspection(format!("sem script de introspecção para '{lang}'")))?;
        let opts = ExecuteOptions { store_history: false, allow_stdin: false, timeout: Some(std::time::Duration::from_secs(60)), ..Default::default() };
        let o = c.execute(code, &opts).await?;
        if let Some(e) = o.error {
            return Err(HostError::Introspection(format!("{}: {}", e.ename, e.evalue)));
        }
        crate::introspect::parse(&o.stdout)
    }

    /// Uma janela (linhas × colunas) de uma matriz, vetor ou tabela do kernel, para o Variable Viewer paginado (ADR-005).
    /// O kernel devolve só a janela e o tamanho total; o limite por pedido é `MAX_SLICE_ROWS` × `MAX_SLICE_COLS`.
    pub async fn variable_slice(&self, name: &str, var: &str, row_offset: u64, row_limit: u64, col_offset: u64, col_limit: u64) -> Result<crate::introspect::VarSlice> {
        let c = self.get(name).await?;
        let lang = c.spec().language.clone();
        let code = crate::introspect::slice_code(&lang, var, row_offset, row_limit, col_offset, col_limit)?;
        let opts = ExecuteOptions { store_history: false, allow_stdin: false, timeout: Some(std::time::Duration::from_secs(60)), ..Default::default() };
        let o = c.execute(&code, &opts).await?;
        if let Some(e) = o.error {
            return Err(HostError::Introspection(format!("{}: {}", e.ename, e.evalue)));
        }
        crate::introspect::parse_slice(&o.stdout)
    }

    /// Caminho de busca do kernel (Set Path): Python `sys.path`, Julia `LOAD_PATH`, R `.libPaths()`.
    pub async fn kernel_paths(&self, name: &str) -> Result<Vec<String>> {
        let c = self.get(name).await?;
        let lang = c.spec().language.clone();
        let code = crate::introspect::paths_script(&lang).ok_or_else(|| HostError::Introspection(format!("sem script de caminhos para '{lang}'")))?;
        let opts = ExecuteOptions { store_history: false, allow_stdin: false, timeout: Some(std::time::Duration::from_secs(30)), ..Default::default() };
        let o = c.execute(code, &opts).await?;
        if let Some(e) = o.error {
            return Err(HostError::Introspection(format!("{}: {}", e.ename, e.evalue)));
        }
        crate::introspect::parse_paths(&o.stdout)
    }

    pub async fn kernel_packages(&self, name: &str) -> Result<Vec<String>> {
        let client = self.get(name).await?;
        let code = match client.spec().language.to_ascii_lowercase().as_str() {
            "python" => r#"print("\n".join("@@package@@" + str(d.metadata.get("Name") or "") + "  " + str(d.version or "") for d in __import__("importlib.metadata", fromlist=["distributions"]).distributions() if d.metadata.get("Name")))"#,
            "julia" => r#"import Pkg
            let
                for pkg in values(Pkg.dependencies())
                    println("@@package@@", pkg.name, "  ", something(pkg.version, ""))
                end
            end"#,
            "r" => r#"local({p <- utils::installed.packages(); for (i in seq_len(nrow(p))) cat("@@package@@", p[i, "Package"], "  ", p[i, "Version"], "\n", sep = "")})"#,
            language => return Err(HostError::Introspection(format!("Pacotes indisponíveis para {language}."))),
        };
        let opts = ExecuteOptions {
            store_history: false,
            allow_stdin: false,
            timeout: Some(std::time::Duration::from_secs(30)),
            ..Default::default()
        };
        let output = client.execute(code, &opts).await?;
        if let Some(error) = output.error {
            return Err(HostError::Introspection(format!("{}: {}", error.ename, error.evalue)));
        }
        let mut packages: Vec<_> = output.stdout.lines().filter_map(|line| {
            line.strip_prefix("@@package@@").map(|name| name.trim().to_owned())
        }).collect();
        packages.sort_by_cached_key(|name| name.to_lowercase());
        packages.dedup();
        Ok(packages)
    }

    pub async fn send_input(&self, name: &str, request_id: &str, value: &str) -> Result<()> {
        Ok(self.get(name).await?.send_input(request_id, value).await?)
    }

    /// Sugestões de autocompletar do kernel para `code` com o cursor em `cursor_pos` (caracteres).
    pub async fn complete(&self, name: &str, code: &str, cursor_pos: usize) -> Result<kernel_core::Completion> {
        Ok(self.get(name).await?.complete_range(code, cursor_pos).await?)
    }

    pub async fn write_connection_file(&self, name: &str, path: &std::path::Path) -> Result<()> {
        let c = self.get(name).await?;
        c.connection_info().await.write_to(path)?;
        // o console pede a interrupção criando este arquivo; quem interrompe é o host, do jeito de cada plataforma
        let request = path.with_extension("interrupt");
        let weak = Arc::downgrade(&c);
        let connection = path.to_path_buf();
        tokio::spawn(async move {
            // acaba com o console: ele apaga o arquivo de conexão ao fechar
            while let Some(c) = weak.upgrade().filter(|_| connection.exists()) {
                if std::fs::remove_file(&request).is_ok() {
                    if let Err(e) = c.interrupt().await {
                        eprintln!("console: interromper: {e}");
                    }
                }
                drop(c);
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        });
        Ok(())
    }

    pub async fn interrupt(&self, name: &str) -> Result<()> {
        Ok(self.get(name).await?.interrupt().await?)
    }

    pub async fn restart(&self, name: &str) -> Result<()> {
        self.get(name).await?.restart().await?;
        Ok(())
    }

    pub async fn shutdown(&self, name: &str) -> Result<()> {
        self.flushers.lock().await.remove(name);
        let c = self.kernels.lock().await.remove(name).ok_or_else(|| HostError::KernelNotRunning(name.into()))?;
        self.closing.lock().await.push(c.clone());
        let r = c.shutdown().await;
        self.closing.lock().await.retain(|x| !Arc::ptr_eq(x, &c));
        Ok(r?)
    }

    /// Encerra todos os kernels (ao sair do app), inclusive os que já estavam sendo encerrados.
    pub async fn shutdown_all(&self) {
        let mut all: Vec<_> = self.kernels.lock().await.drain().map(|(_, c)| c).collect();
        all.extend(self.closing.lock().await.iter().cloned());
        for c in all {
            let _ = c.shutdown().await;
        }
    }
}

async fn describe(name: &str, c: &KernelClient) -> StartedKernel {
    let info = c.kernel_info();
    StartedKernel {
        name: name.to_string(),
        pid: c.pid().await,
        language: info["language_info"]["name"].as_str().unwrap_or("").to_string(),
        version: info["language_info"]["version"].as_str().unwrap_or("").to_string(),
        banner: info["banner"].as_str().unwrap_or("").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FileSettings, LocalFs};

    /// Sink de teste: guarda os eventos para conferir.
    #[derive(Default)]
    struct Recorder(std::sync::Mutex<Vec<(String, Value)>>);
    impl EventSink for Recorder {
        fn emit(&self, event: &str, payload: Value) {
            self.0.lock().unwrap().push((event.to_string(), payload));
        }
    }

    fn host() -> (Host, Arc<Recorder>) {
        let rec = Arc::new(Recorder::default());
        let dir = std::env::temp_dir().join(format!("hc-host-{}", std::process::id()));
        (Host::new(rec.clone(), Arc::new(LocalFs), Arc::new(FileSettings::new(dir))), rec)
    }

    #[tokio::test]
    async fn kernel_inexistente_da_erro_claro() {
        let (h, _) = host();
        let e = h.start_kernel("nao-existe-xyz").await.unwrap_err();
        assert!(matches!(e, HostError::KernelNotFound(_)), "{e}");
        assert!(e.to_string().contains("nao-existe-xyz"));
    }

    #[tokio::test]
    async fn comandos_sobre_kernel_parado_dizem_que_nao_esta_em_execucao() {
        let (h, _) = host();
        for e in [h.execute("k", "1", None).await.map(|_| ()), h.interrupt("k").await, h.restart("k").await, h.shutdown("k").await, h.send_input("k", "i", "v").await] {
            assert!(matches!(e, Err(HostError::KernelNotRunning(_))), "{e:?}");
        }
    }

    #[tokio::test]
    async fn lista_kernels_sem_iniciar_nenhum() {
        let (h, _) = host();
        assert!(h.list_kernels().await.iter().all(|k| !k.running));
    }

    #[tokio::test]
    async fn shutdown_all_sem_kernels_nao_trava() {
        let (h, _) = host();
        tokio::time::timeout(std::time::Duration::from_secs(2), h.shutdown_all()).await.expect("travou");
    }

    #[test]
    fn app_info_tem_versao_e_so_ativa_selftest_com_a_variavel() {
        let (h, _) = host();
        let i = h.app_info();
        assert!(!i.version.is_empty() && !i.os.is_empty());
    }
}
