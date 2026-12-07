// SPDX-License-Identifier: AGPL-3.0-or-later
//! `kernel-core`: cliente do protocolo de mensagens do Jupyter (ZeroMQ).
//!
//! Fase 1 (spike): descoberta de kernelspecs, ciclo de vida (iniciar, interromper, reiniciar, encerrar),
//! execução com coleta de saídas, completions e heartbeat. Independe do Tauri: o `src-tauri` (Fase 2)
//! apenas consome esta API.

pub mod client;
pub mod connection;
pub mod error;
pub mod launcher;
pub mod lifecycle;
pub mod protocol;
pub mod sandbox;
pub mod spec;

pub use client::{Completion, ErrorInfo, ExecuteOptions, ExecuteOutput, InputHandler, InputRequest, KernelClient, MimeBundle, StartOptions};
pub use error::{KernelError, Result};
pub use launcher::{KernelLauncher, KernelProcess, LaunchedKernel, LocalLauncher, OutputTail};
pub use lifecycle::{reap_orphans, reap_orphans_in, ReapedKernel};
pub use spec::{discover, discover_in, search_dirs, InterruptMode, KernelSpec};

pub fn sandbox_in_flatpak() -> bool { sandbox::in_flatpak() }

pub fn sandbox_host_argv(argv: &[String], env: &[(String, String)], cwd: Option<&std::path::Path>) -> Vec<String> {
    sandbox::host_argv(argv, env, cwd)
}

pub fn sandbox_runtime_dir() -> std::path::PathBuf { sandbox::runtime_dir() }
