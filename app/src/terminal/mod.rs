// SPDX-License-Identifier: AGPL-3.0-or-later
//! Terminal: motor (PTY e interpretador, só nativo) e visão (desenho, seleção, teclado e
//! rolagem, comum aos dois alvos). A visão trabalha sobre `wire::TerminalGrid`.

#[cfg(not(target_arch = "wasm32"))]
mod engine;
#[cfg(target_arch = "wasm32")]
mod remote;
pub mod view;

#[cfg(not(target_arch = "wasm32"))]
pub use engine::{Command, Terminal};
#[cfg(target_arch = "wasm32")]
pub use remote::{RemoteConsole, RemoteStatus};
