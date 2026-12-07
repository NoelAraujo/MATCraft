// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ponte entre a interface (egui, síncrona) e o `Host` (tokio, assíncrono).
//! A interface chama métodos que disparam tarefas; os resultados voltam como [`UiEvent`] num canal.

#[cfg(not(target_arch = "wasm32"))]
use host_core::{EventSink, FileSettings, Host, LocalFs};
#[cfg(not(target_arch = "wasm32"))]
use serde_json::Value;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{channel, Receiver, Sender};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use wire::SessionRequest;

#[cfg_attr(target_arch = "wasm32", allow(unused_imports))]
pub use crate::wake::Wake;
#[cfg_attr(target_arch = "wasm32", allow(unused_imports))]
pub use wire::UiEvent;

#[cfg(not(target_arch = "wasm32"))]
pub struct EguiWake(pub egui::Context);

#[cfg(not(target_arch = "wasm32"))]
impl Wake for EguiWake {
    fn wake(&self) {
        self.0.request_repaint();
    }
}

#[cfg(not(target_arch = "wasm32"))]
struct Sink {
    tx: Sender<UiEvent>,
    wake: Arc<dyn Wake>,
}

#[cfg(not(target_arch = "wasm32"))]
impl EventSink for Sink {
    fn emit(&self, event: &str, p: Value) {
        let s = |k: &str| p[k].as_str().unwrap_or_default().to_string();
        let ev = match event {
            "kernel-iopub" => UiEvent::Iopub {
                kernel: s("kernel"),
                foreign: p["foreign"].as_bool().unwrap_or(false),
                msg_type: s("msg_type"),
                parent: p["parent"].as_str().map(String::from),
                content: p["content"].clone(),
            },
            "kernel-input-request" => UiEvent::InputRequest {
                kernel: s("kernel"),
                id: s("id"),
                prompt: s("prompt"),
                password: p["password"].as_bool().unwrap_or(false),
                parent: p["parent"].as_str().map(str::to_string),
            },
            "kernel-alive" => UiEvent::Alive { kernel: s("kernel"), alive: p["alive"].as_bool().unwrap_or(false) },
            _ => return,
        };
        let _ = self.tx.send(ev);
        self.wake.wake();
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Bridge {
    rt: tokio::runtime::Runtime,
    host: Arc<Host>,
    tx: Sender<UiEvent>,
    wake: Arc<dyn Wake>,
    pub rx: Receiver<UiEvent>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Bridge {
    pub fn new(ctx: egui::Context) -> Self {
        Self::with_wake(Arc::new(EguiWake(ctx)))
    }

    pub fn with_wake(wake: Arc<dyn Wake>) -> Self {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("runtime tokio");
        let (tx, rx) = channel();
        let dir = crate::platform::config_dir();
        let host = {
            let wake = wake.clone();
            let _g = rt.enter();
            Arc::new(Host::new(Arc::new(Sink { tx: tx.clone(), wake }), Arc::new(LocalFs), Arc::new(FileSettings::new(dir))))
        };
        Bridge { rt, host, tx, wake, rx }
    }

    fn spawn<F>(&self, f: impl FnOnce(Arc<Host>, Sender<UiEvent>) -> F)
    where
        F: std::future::Future<Output = Option<UiEvent>> + Send + 'static,
    {
        let fut = f(self.host.clone(), self.tx.clone());
        let (tx, wake) = (self.tx.clone(), self.wake.clone());
        self.rt.spawn(async move {
            if let Some(ev) = fut.await {
                let _ = tx.send(ev);
            }
            wake.wake();
        });
    }

    /// Executa um pedido no `Host` local. A web manda o mesmo [`SessionRequest`] pelo transporte.
    pub fn submit(&self, request: SessionRequest) {
        match request {
            SessionRequest::Startup => self.startup(),
            SessionRequest::List => self.list(),
            SessionRequest::Start { name } => self.start(&name),
            SessionRequest::Execute { kernel, code, run_id } => self.execute(&kernel, &code, run_id),
            SessionRequest::Workspace { kernel } => self.workspace(&kernel),
            SessionRequest::Slice { kernel, name, rows, cols } => self.slice(&kernel, &name, rows, cols),
            SessionRequest::PlotData { kernel, name, rows, cols, token } => self.plot_data(&kernel, &name, rows, cols, token),
            SessionRequest::Packages { kernel } => self.packages(&kernel),
            SessionRequest::MatNames { kernel, code, token } => self.mat_names(&kernel, code, token),
            SessionRequest::Paths { kernel } => self.paths(&kernel),
            SessionRequest::Complete { kernel, code, cursor_pos, token } => self.complete(&kernel, &code, cursor_pos as usize, token),
            SessionRequest::Diagnose => self.diagnose(),
            SessionRequest::Input { kernel, id, value } => self.send_input(&kernel, &id, &value),
            SessionRequest::Interrupt { kernel } => self.interrupt(&kernel),
            SessionRequest::Restart { kernel } => self.restart(&kernel),
            SessionRequest::Shutdown { kernel } => self.shutdown(&kernel),
            SessionRequest::ShutdownAll => self.shutdown_all(),
            SessionRequest::WriteConnectionFile { kernel, path } => {
                let _ = self.write_connection_file(&kernel, std::path::Path::new(&path));
            }
        }
    }

    /// Encerra kernels órfãos de execuções anteriores e lista os kernels instalados.
    pub fn startup(&self) {
        self.spawn(|h, _| async move {
            let n = tokio::task::spawn_blocking({
                let h = h.clone();
                move || h.startup()
            })
            .await
            .unwrap_or(0);
            if n > 0 {
                eprintln!("{n} kernel(s) órfão(s) encerrado(s)");
            }
            Some(UiEvent::Kernels(h.list_kernels().await))
        });
    }

    /// Pede a lista de kernels outra vez (o arranque já a pede; serve para o menu Kernel ▸ Atualizar).
    #[allow(dead_code)]
    pub fn list(&self) {
        self.spawn(|h, _| async move { Some(UiEvent::Kernels(h.list_kernels().await)) });
    }

    pub fn start(&self, name: &str) {
        let name = name.to_string();
        self.spawn(|h, tx| async move {
            let result = h.start_kernel(&name).await.map_err(|e| e.to_string());
            let _ = tx.send(UiEvent::Started { name, result });
            Some(UiEvent::Kernels(h.list_kernels().await))
        });
    }

    pub fn execute(&self, kernel: &str, code: &str, run_id: String) {
        let (kernel, code) = (kernel.to_string(), code.to_string());
        self.spawn(|h, _| async move {
            let result = h.execute(&kernel, &code, Some(run_id.clone())).await.map_err(|e| e.to_string());
            Some(UiEvent::ExecDone { kernel, run_id, result })
        });
    }

    pub fn workspace(&self, kernel: &str) {
        let kernel = kernel.to_string();
        self.spawn(|h, _| async move {
            let result = h.workspace(&kernel).await.map_err(|e| e.to_string());
            Some(UiEvent::Workspace { kernel, result })
        });
    }

    pub fn slice(&self, kernel: &str, var: &str, rows: u64, cols: u64) {
        let (kernel, var) = (kernel.to_string(), var.to_string());
        self.spawn(|h, _| async move {
            let result = h.variable_slice(&kernel, &var, 0, rows, 0, cols).await.map_err(|e| e.to_string());
            Some(UiEvent::Slice { name: var, result })
        });
    }

    /// Lê os números de uma variável para o gráfico desenhado pelo próprio app (sem matplotlib).
    pub fn plot_data(&self, kernel: &str, var: &str, rows: u64, cols: u64, token: u64) {
        let (kernel, var) = (kernel.to_string(), var.to_string());
        self.spawn(|h, _| async move {
            let result = h.variable_slice(&kernel, &var, 0, rows, 0, cols).await.map_err(|e| e.to_string());
            Some(UiEvent::PlotData { token, result })
        });
    }

    pub fn packages(&self, kernel: &str) {
        let kernel = kernel.to_string();
        self.spawn(|h, _| async move {
            let result = h.kernel_packages(&kernel).await.map_err(|error| error.to_string());
            Some(UiEvent::Packages { kernel, result })
        });
    }

    /// Executa no kernel e devolve só o stdout. A interface ignora o iopub desse pedido.
    pub fn mat_names(&self, kernel: &str, code: String, token: u64) {
        let kernel = kernel.to_string();
        self.spawn(|h, _| async move {
            let result = match h.execute(&kernel, &code, None).await {
                Ok(out) => match out.error {
                    Some(error) => Err(if error.evalue.is_empty() { error.ename } else { format!("{}: {}", error.ename, error.evalue) }),
                    None => Ok(out.stdout),
                },
                Err(error) => Err(error.to_string()),
            };
            Some(UiEvent::MatNames { token, result })
        });
    }

    pub fn paths(&self, kernel: &str) {
        let kernel = kernel.to_string();
        self.spawn(|h, _| async move { Some(UiEvent::Paths { result: h.kernel_paths(&kernel).await.map_err(|e| e.to_string()), kernel }) });
    }

    pub fn complete(&self, kernel: &str, code: &str, cursor_pos: usize, token: u64) {
        let (kernel, code) = (kernel.to_string(), code.to_string());
        self.spawn(|h, _| async move {
            let result = h.complete(&kernel, &code, cursor_pos).await.map_err(|e| e.to_string());
            Some(UiEvent::Completion { token, result })
        });
    }

    pub fn diagnose(&self) {
        self.spawn(|h, _| async move { Some(UiEvent::Diagnostics(h.diagnose_kernels().await)) });
    }

    pub fn send_input(&self, kernel: &str, id: &str, value: &str) {
        let (kernel, id, value) = (kernel.to_string(), id.to_string(), value.to_string());
        self.spawn(|h, _| async move { h.send_input(&kernel, &id, &value).await.err().map(|e| UiEvent::Info(format!("entrada: {e}"))) });
    }

    pub fn write_connection_file(&self, kernel: &str, path: &std::path::Path) -> Result<(), String> {
        self.rt.block_on(self.host.write_connection_file(kernel, path)).map_err(|e| e.to_string())
    }

    pub fn interrupt(&self, kernel: &str) {
        let kernel = kernel.to_string();
        self.spawn(|h, _| async move { h.interrupt(&kernel).await.err().map(|e| UiEvent::Info(format!("interromper: {e}"))) });
    }

    pub fn restart(&self, kernel: &str) {
        let kernel = kernel.to_string();
        self.spawn(|h, _| async move {
            Some(match h.restart(&kernel).await {
                Ok(()) => UiEvent::Info(format!("Kernel {kernel} reiniciado.")),
                Err(e) => UiEvent::Info(format!("reiniciar: {e}")),
            })
        });
    }

    pub fn shutdown(&self, kernel: &str) {
        let name = kernel.to_string();
        self.spawn(|h, tx| async move {
            let _ = h.shutdown(&name).await;
            let _ = tx.send(UiEvent::Stopped { name });
            Some(UiEvent::Kernels(h.list_kernels().await))
        });
    }

    /// Ao sair do app: encerra todos os kernels (espera no máximo alguns segundos).
    pub fn shutdown_all(&self) {
        let h = self.host.clone();
        self.rt.block_on(async move {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), h.shutdown_all()).await;
        });
    }
}

/// Tira os códigos de cor ANSI (tracebacks do Julia/IPython vêm coloridos).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            if it.peek() == Some(&'[') {
                it.next();
                while let Some(&n) = it.peek() {
                    it.next();
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}
