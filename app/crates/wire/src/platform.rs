// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pedidos e eventos de plataforma (arquivos, busca, estado e ambiente).
//! Viajam no mesmo [`crate::Envelope`] dos pedidos de sessão; o `body` é um
//! [`PlatformRequest`] ou um [`PlatformEvent`]. Os caminhos são relativos à pasta do projeto.

use serde::{Deserialize, Serialize};

/// Prefixo de versão dos pedidos de plataforma. Acompanha [`crate::PROTOCOL_VERSION`].
pub const PLATFORM_VERSION: u32 = 1;

/// Item de uma pasta, com os metadados que a interface mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    /// relativo à pasta do projeto, com `/`; vazio para a própria pasta do projeto
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// segundos desde 1970, quando o sistema informa
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<u64>,
    /// o item é um link simbólico (não é seguido na listagem)
    #[serde(default)]
    pub is_symlink: bool,
}

/// Opções da busca em arquivos. Valores padrão para o que a interface não mandar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchOptions {
    pub case_sensitive: bool,
    /// só ocorrências que não estejam coladas em letras, dígitos ou `_`
    pub whole_word: bool,
    /// casar também no nome do arquivo (além do conteúdo)
    #[serde(default = "default_true")]
    pub include_names: bool,
    /// não ler o conteúdo: só o nome do arquivo
    pub name_only: bool,
    pub recursive: bool,
    /// extensões sem o ponto (`m`, `py`); vazio = todas
    pub extensions: Vec<String>,
    /// limite de ocorrências devolvidas
    pub max_results: u64,
}

fn default_true() -> bool {
    true
}

impl Default for SearchOptions {
    fn default() -> Self {
        SearchOptions {
            case_sensitive: false,
            whole_word: false,
            include_names: true,
            name_only: false,
            recursive: true,
            extensions: Vec::new(),
            max_results: 1000,
        }
    }
}

/// Uma ocorrência da busca. `line` é 1-based; para busca só no nome, é 0 e `text` é o nome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    /// relativo à pasta do projeto, com `/`
    pub path: String,
    pub line: u64,
    pub text: String,
}

/// O que a plataforma oferece. A interface desativa o menu correspondente quando é `false`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capabilities {
    pub files: bool,
    pub search: bool,
    pub state: bool,
    pub git: bool,
    /// abrir no aplicativo do sistema (no navegador não existe)
    pub open_external: bool,
    /// terminal de shell do sistema
    pub terminal: bool,
    /// diálogos nativos de arquivo
    pub native_dialogs: bool,
}

/// Informações do ambiente em que a interface está rodando (ou o servidor, no caso da web).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvironmentInfo {
    /// pasta do projeto (caminho absoluto, como o servidor a vê)
    pub project: String,
    /// separador de caminho do sistema (`/` ou `\`)
    pub separator: String,
    /// linguagem que a interface usa por padrão, como no kernelspec (`julia`, `python`, `r`); vazia sem kernel
    #[serde(default)]
    pub language: String,
    pub os: String,
    pub arch: String,
    pub capabilities: Capabilities,
}

/// Pedido de plataforma. O `body` do envelope é este enum, marcado por `op`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PlatformRequest {
    /// Lista uma pasta. `path` vazio é a raiz do projeto.
    ListDir {
        #[serde(default)]
        path: String,
        #[serde(default)]
        show_hidden: bool,
    },
    Read {
        path: String,
        /// teto de leitura; o servidor limita ao máximo da plataforma
        #[serde(default)]
        max_bytes: Option<u64>,
    },
    /// Grava de forma atômica (temporário no mesmo diretório + renomear).
    Write { path: String, content: String },
    CreateFile { path: String },
    CreateDir { path: String },
    Copy { from: String, to: String },
    Move { from: String, to: String },
    /// Troca só o nome, no mesmo diretório.
    Rename { path: String, name: String },
    Delete { path: String },
    /// Substitui o destino (que precisa existir e ser arquivo comum) por uma cópia da origem.
    Replace { from: String, to: String },
    Stat { path: String },
    /// Busca no nome ou no conteúdo, com resultados em partes e cancelamento por `token`.
    Search {
        token: u64,
        #[serde(default)]
        path: String,
        query: String,
        #[serde(default)]
        options: SearchOptions,
    },
    CancelSearch { token: u64 },
    /// Lê o estado da interface guardado no servidor (separado do `state.json` do desktop).
    ReadState,
    WriteState { content: String },
    /// Corre `git` no servidor, dentro da pasta do projeto. `path` é relativo (vazio = raiz).
    Git {
        #[serde(default)]
        path: String,
        args: Vec<String>,
    },
    Environment,
}

/// Evento de plataforma. O envelope correspondente carrega o `id` do pedido.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum PlatformEvent {
    Listed { path: String, entries: Vec<FileEntry> },
    Read { path: String, content: String, truncated: bool, bytes: u64 },
    Written { path: String, bytes: u64 },
    Created { path: String, dir: bool },
    Copied { from: String, to: String },
    Moved { from: String, to: String },
    Renamed { from: String, to: String },
    Replaced { from: String, to: String },
    Deleted { path: String },
    Stat { path: String, entry: FileEntry },
    /// Uma parte da busca. `done` fecha o pedido; `cancelled` diz que foi interrompido.
    SearchResults {
        token: u64,
        hits: Vec<SearchHit>,
        done: bool,
        cancelled: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    State {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content: Option<String>,
    },
    StateSaved { bytes: u64 },
    /// Saída combinada do `git` (stdout quando corre, stderr quando falha).
    Git { output: String },
    Environment(EnvironmentInfo),
    /// Erro de disco ou de validação de caminho. A sessão continua aberta.
    Error { op: String, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_dir_and_read_roundtrip_in_the_envelope() {
        let request = crate::Envelope::new(PlatformRequest::ListDir { path: "sub".into(), show_hidden: true });
        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains(r#""op":"list_dir""#), "{json}");
        let back: crate::Envelope<PlatformRequest> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, request);

        let event = crate::Envelope::tagged("req-1", "sessao", PlatformEvent::Read {
            path: "a.m".into(),
            content: "disp(1)\n".into(),
            truncated: false,
            bytes: 8,
        });
        let json = serde_json::to_string(&event).unwrap();
        assert!(json.contains(r#""event":"read""#), "{json}");
        let back: crate::Envelope<PlatformEvent> = serde_json::from_str(&json).unwrap();
        assert_eq!(back.id, "req-1");
        match back.body {
            PlatformEvent::Read { path, content, .. } => {
                assert_eq!(path, "a.m");
                assert_eq!(content, "disp(1)\n");
            }
            other => panic!("evento inesperado: {other:?}"),
        }
    }

    #[test]
    fn search_options_have_defaults() {
        let options: SearchOptions = serde_json::from_str("{}").unwrap();
        assert!(options.recursive);
        assert!(!options.case_sensitive);
        assert_eq!(options.max_results, 1000);
    }

    #[test]
    fn environment_keeps_capabilities() {
        let info = EnvironmentInfo {
            project: "/projeto".into(),
            separator: "/".into(),
            language: "octave".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            capabilities: Capabilities {
                files: true,
                search: true,
                state: true,
                git: false,
                open_external: false,
                terminal: false,
                native_dialogs: false,
            },
        };
        let event = PlatformEvent::Environment(info.clone());
        let json = serde_json::to_string(&event).unwrap();
        let back: PlatformEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(back, event);
    }
}
