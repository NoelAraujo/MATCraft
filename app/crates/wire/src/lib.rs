// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tipos que atravessam a fronteira entre a interface e os serviços.
//! Este crate não depende de Tokio, de processos nem de egui.
//! Os structs de dados já existiam em `host-core` e `kernel-core` e continuam reexportados de lá.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod platform;
pub mod terminal;
pub use terminal::{
    ConsoleEvent, ConsoleRequest, TerminalAttributes, TerminalCell, TerminalCellRun, TerminalColor, TerminalCursor,
    TerminalCursorShape, TerminalGrid, TerminalGridDiff, TerminalModes, TerminalRequest, TerminalResponse,
    TerminalSelectionType, TerminalSide,
};

pub const PROTOCOL_VERSION: u32 = 1;

/// Envelope de um pedido ou de um evento. `v` é [`PROTOCOL_VERSION`].
/// `id` é o identificador do pedido. `session` é o identificador público da sessão local, distinto da credencial.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope<T> {
    pub v: u32,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub session: String,
    pub body: T,
}

impl<T> Envelope<T> {
    pub fn new(body: T) -> Self {
        Self { v: PROTOCOL_VERSION, id: String::new(), session: String::new(), body }
    }

    pub fn tagged(id: impl Into<String>, session: impl Into<String>, body: T) -> Self {
        Self { v: PROTOCOL_VERSION, id: id.into(), session: session.into(), body }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelInfo {
    pub name: String,
    pub display_name: String,
    pub language: String,
    /// o executável do kernelspec existe? (kernelspecs ficam desatualizados quando a linguagem é atualizada)
    pub available: bool,
    pub running: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartedKernel {
    pub name: String,
    pub pid: u32,
    pub language: String,
    pub version: String,
    pub banner: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorDto {
    pub ename: String,
    pub evalue: String,
    pub traceback: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecResult {
    pub status: String,
    pub execution_count: Option<u64>,
    pub stdout: String,
    pub stderr: String,
    pub result_text: Option<String>,
    pub displays: Vec<Value>,
    pub error: Option<ErrorDto>,
    pub interrupted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// identificador estável (para testes e para a CLI): `exe_missing`, `module_missing`, `pkg_orphaned`…
    pub code: String,
    pub message: String,
    /// comando (ou passo) que resolve, quando existe um
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KernelDiagnosis {
    pub name: String,
    pub display_name: String,
    pub language: String,
    pub ok: bool,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub kernels: Vec<KernelDiagnosis>,
    /// problemas do ambiente como um todo (sem kernelspecs, `jupyter` quebrado…)
    pub global: Vec<Problem>,
    pub search_dirs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Scalar,
    Vector,
    Matrix,
    Table,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variable {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
    pub size_bytes: u64,
    pub summary: String,
    pub shape: Option<Vec<u64>>,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub schema: u32,
    pub language: String,
    pub variables: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SliceKind {
    Vector,
    Matrix,
    Table,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SliceColumn {
    pub name: String,
    #[serde(rename = "type")]
    pub type_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VarSlice {
    pub schema: u32,
    pub name: String,
    pub kind: SliceKind,
    /// [linhas, colunas] da variável inteira
    pub shape: [u64; 2],
    pub row_offset: u64,
    pub col_offset: u64,
    pub columns: Vec<SliceColumn>,
    pub row_labels: Option<Vec<String>>,
    pub rows: Vec<Vec<Value>>,
}

/// Resposta de `complete_request`: as sugestões e a faixa do código (em caracteres) que elas substituem.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Completion {
    pub matches: Vec<String>,
    pub cursor_start: usize,
    pub cursor_end: usize,
}

/// Pedido da interface para a sessão. O desktop executa no `Host` local. A web manda o mesmo JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SessionRequest {
    Startup,
    List,
    Start { name: String },
    Execute { kernel: String, code: String, run_id: String },
    Workspace { kernel: String },
    Slice { kernel: String, name: String, rows: u64, cols: u64 },
    PlotData { kernel: String, name: String, rows: u64, cols: u64, token: u64 },
    Packages { kernel: String },
    MatNames { kernel: String, code: String, token: u64 },
    Paths { kernel: String },
    Complete { kernel: String, code: String, cursor_pos: u64, token: u64 },
    Diagnose,
    Input { kernel: String, id: String, value: String },
    Interrupt { kernel: String },
    Restart { kernel: String },
    Shutdown { kernel: String },
    ShutdownAll,
    WriteConnectionFile { kernel: String, path: String },
}

/// Evento que a sessão devolve à interface. O mesmo enum alimenta o ciclo de atualização nos dois modos.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UiEvent {
    Kernels(Vec<KernelInfo>),
    Started { name: String, result: Result<StartedKernel, String> },
    Iopub { kernel: String, foreign: bool, msg_type: String, parent: Option<String>, content: Value },
    InputRequest {
        kernel: String,
        id: String,
        prompt: String,
        password: bool,
        /// Identificador da execução (`run_id`) que pediu a entrada, quando o kernel o informa.
        #[serde(default)]
        parent: Option<String>,
    },
    Alive { kernel: String, alive: bool },
    ExecDone { kernel: String, run_id: String, result: Result<ExecResult, String> },
    Workspace { kernel: String, result: Result<Workspace, String> },
    Slice { name: String, result: Result<VarSlice, String> },
    /// Valores lidos para desenhar um gráfico com o renderizador interno (`token` diz de qual pedido veio).
    PlotData { token: u64, result: Result<VarSlice, String> },
    Packages { kernel: String, result: Result<Vec<String>, String> },
    Paths { kernel: String, result: Result<Vec<String>, String> },
    /// Sugestões do kernel para o Tab no Command Window (`token` diz de qual pedido vieram).
    Completion { token: u64, result: Result<Completion, String> },
    /// Saída de `whos("-file", ...)` para escolher variáveis de um `.mat`. Não entra no Console.
    MatNames { token: u64, result: Result<String, String> },
    Diagnostics(DiagnosticReport),
    Info(String),
    Stopped { name: String },
    /// Uma execução continuava aberta quando o socket caiu. O servidor não repete o pedido; a
    /// interface avisa que o resultado não foi confirmado e continua à espera do `ExecDone`.
    Unconfirmed { run_id: String, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn execute_request_and_exec_done_roundtrip() {
        let request = Envelope::new(SessionRequest::Execute {
            kernel: "octave".into(),
            code: "disp(1)".into(),
            run_id: "run-1".into(),
        });
        let json = serde_json::to_string(&request).unwrap();
        let back: Envelope<SessionRequest> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, request);

        let event = Envelope::new(UiEvent::ExecDone {
            kernel: "octave".into(),
            run_id: "run-1".into(),
            result: Ok(ExecResult {
                status: "ok".into(),
                execution_count: Some(1),
                stdout: "1\n".into(),
                stderr: String::new(),
                result_text: None,
                displays: vec![],
                error: None,
                interrupted: false,
            }),
        });
        let encoded = serde_json::to_string(&event).unwrap();
        let decoded: Envelope<UiEvent> = serde_json::from_str(&encoded).unwrap();
        match decoded.body {
            UiEvent::ExecDone { run_id, result, .. } => {
                assert_eq!(run_id, "run-1");
                assert_eq!(result.unwrap().stdout, "1\n");
            }
            other => panic!("evento inesperado: {other:?}"),
        }
    }

    #[test]
    fn workspace_keeps_the_type_field_name() {
        let raw = r#"{"schema":1,"language":"octave","variables":[{"name":"a","type":"double","size_bytes":8,"summary":"42","shape":[1,1],"kind":"scalar"}]}"#;
        let ws: Workspace = serde_json::from_str(raw).unwrap();
        assert_eq!(ws.variables[0].type_name, "double");
        assert_eq!(ws.variables[0].kind, Kind::Scalar);
    }
}
