// SPDX-License-Identifier: AGPL-3.0-or-later
//! `host-core`: tudo o que a IDE faz "no computador onde o código roda", sem saber COMO a interface fala com ela.
//!
//! A interface (React) conversa com o [`Host`] por comandos e recebe eventos por um [`EventSink`].
//! Hoje quem implementa o transporte é o Tauri (IPC no mesmo processo). No futuro, um servidor WebSocket
//! implementa o mesmo `EventSink` e chama os mesmos métodos do `Host` (ADR-015).
//!
//! Fronteiras (cada uma tem hoje só a implementação local):
//! - [`EventSink`]: como os eventos chegam à interface;
//! - [`ProjectFs`]: arquivos do projeto ([`LocalFs`] = disco local);
//! - [`SettingsStore`]: configurações e layout ([`FileSettings`] = arquivo JSON no diretório de configuração).

pub mod diagnostics;
pub mod error;
pub mod figures;
pub mod fs;
pub mod host;
pub mod introspect;
pub mod settings;

pub use diagnostics::{DiagnosticReport, KernelDiagnosis, Problem};
pub use error::{HostError, Result};
pub use figures::FigureStore;
pub use fs::{FileContent, FsEntry, LocalFs, ProjectFs, ReplaceResult, SearchHit, SearchOptions};
pub use host::{AppInfo, ErrorDto, EventSink, ExecResult, Host, KernelInfo, StartedKernel};
pub use introspect::{Kind, SliceColumn, SliceKind, Variable, VarSlice, Workspace};
pub use settings::{FileSettings, SettingsStore};
