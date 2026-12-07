// SPDX-License-Identifier: AGPL-3.0-or-later
//! Camada de plataforma: o que a interface pede ao sistema.
//!
//! No desktop são os diálogos nativos, o disco e o terminal do sistema. No navegador as mesmas
//! operações viram pedidos ao servidor local (`wire::platform`) e a resposta chega pelo socket.
//! A interface nunca distingue os dois alvos: chama estes métodos e trata o resultado no ciclo
//! de atualização, como já faz com os eventos do kernel.

#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;
#[cfg(target_arch = "wasm32")]
pub use web::*;

use std::path::PathBuf;

use wire::platform::SearchOptions;

/// Um item de pasta, já com o caminho que a interface usa (absoluto no desktop; a pasta do
/// projeto mais o caminho relativo no navegador).
#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub expandable: bool,
    pub size: u64,
    /// segundos desde 1970, quando o sistema informa
    pub modified: Option<u64>,
}

/// Resultado de uma operação de plataforma: pronto no mesmo quadro (desktop) ou à espera
/// (`id` do pedido, respondido depois por [`Platform::poll`]).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum Reply<T> {
    Ready(Result<T, String>),
    Pending(u64),
}

/// Resposta já traduzida para os caminhos da interface.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum PlatformResult {
    Listed { path: PathBuf, entries: Vec<Entry> },
    Read { path: PathBuf, content: String },
    Written { path: PathBuf },
    Created { path: PathBuf, dir: bool },
    Copied { from: PathBuf, to: PathBuf },
    Moved { from: PathBuf, to: PathBuf },
    Renamed { from: PathBuf, to: PathBuf },
    Deleted { path: PathBuf },
    Replaced { from: PathBuf, to: PathBuf },
    Stat { path: PathBuf, entry: Entry },
    State(Option<String>),
    /// confirmação de que o estado guardado no servidor foi gravado
    StateSaved,
    Environment(wire::platform::EnvironmentInfo),
    /// saída de um comando `git` corrido na pasta do projeto (só na web, pelo servidor)
    Git { output: String },
    Error { op: String, message: String },
}

/// Uma ocorrência da busca, já com o caminho da interface. `line` é 0 quando casou no nome.
#[derive(Debug, Clone)]
pub struct SearchHit {
    pub path: PathBuf,
    pub line: u64,
    pub text: String,
}

/// Parte da busca recebida desde o último ciclo. `done` fecha o pedido.
#[derive(Debug, Clone, Default)]
pub struct SearchUpdate {
    pub hits: Vec<SearchHit>,
    pub done: bool,
    pub cancelled: bool,
    pub error: Option<String>,
}

/// O que o seletor de arquivos pede.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DialogKind {
    #[default]
    Open,
    Save,
    Folder,
}

/// Pedido de um diálogo de arquivo, comum ao `rfd` do desktop e ao seletor do navegador.
#[derive(Clone, Debug, Default)]
pub struct DialogRequest {
    pub kind: DialogKind,
    pub directory: Option<PathBuf>,
    pub file_name: String,
    pub filters: Vec<(String, Vec<String>)>,
}

impl DialogRequest {
    pub fn open() -> Self {
        Self::default()
    }

    pub fn save() -> Self {
        Self { kind: DialogKind::Save, ..Self::default() }
    }

    pub fn folder() -> Self {
        Self { kind: DialogKind::Folder, ..Self::default() }
    }

    pub fn directory(mut self, path: impl Into<PathBuf>) -> Self {
        self.directory = Some(path.into());
        self
    }

    pub fn file_name(mut self, name: impl Into<String>) -> Self {
        self.file_name = name.into();
        self
    }

    pub fn filter(mut self, name: impl Into<String>, extensions: &[impl ToString]) -> Self {
        self.filters.push((name.into(), extensions.iter().map(ToString::to_string).collect()));
        self
    }

}

/// Mensagem que a camada de plataforma deixa para a interface mostrar (arquivos enviados ou baixados).
#[derive(Debug, Clone)]
pub enum PlatformNotice {
    /// arquivos de fora da pasta gravados no projeto
    Uploaded { count: usize, failed: Vec<String> },
    /// o navegador começou o download
    Downloaded { path: PathBuf },
    /// o navegador recusou a escrita na área de transferência
    ClipboardFailed(String),
}

/// Opções de busca da interface, no formato usado por [`Platform::search_start`].
pub fn search_options(case_sensitive: bool, whole_word: bool, include_names: bool, name_only: bool, recursive: bool, extensions: Vec<String>) -> SearchOptions {
    SearchOptions { case_sensitive, whole_word, include_names, name_only, recursive, extensions, max_results: 1000 }
}

/// Estado da ligação com o servidor local. No desktop o `Host` vive no mesmo processo e está
/// sempre ligado; no navegador o WebSocket pode cair e a interface avisa e tenta de novo.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Connected,
    /// Sem socket: `attempts` é quantas tentativas já falharam e `message` diz o motivo.
    Disconnected { attempts: u32, message: String },
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
impl Connection {
    pub fn is_connected(&self) -> bool {
        matches!(self, Connection::Connected)
    }

    /// Texto curto para a barra de status e o Command Window.
    pub fn label(&self) -> String {
        match self {
            Connection::Connected => "Ligado ao servidor".to_string(),
            Connection::Disconnected { attempts, message } => {
                if *attempts <= 1 {
                    format!("Sem conexão com o servidor ({message}); tentando de novo…")
                } else {
                    format!("Sem conexão com o servidor ({message}); tentativa {attempts}…")
                }
            }
        }
    }
}

/// Identificador do processo para nomes de execução. No wasm não há processos: o valor é um
/// número por página, para que os `run_id` não colidam com os de antes de recarregar.
#[cfg(not(target_arch = "wasm32"))]
pub fn process_id() -> u32 {
    std::process::id()
}

#[cfg(target_arch = "wasm32")]
pub fn process_id() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    static PAGE: AtomicU32 = AtomicU32::new(0);
    let mut stamp = PAGE.load(Ordering::Relaxed);
    if stamp == 0 {
        let now = web_time::SystemTime::now()
            .duration_since(web_time::UNIX_EPOCH)
            .map_or(1, |duration| duration.as_nanos() as u32);
        let _ = PAGE.compare_exchange(0, now | 1, Ordering::Relaxed, Ordering::Relaxed);
        stamp = PAGE.load(Ordering::Relaxed);
    }
    stamp
}
