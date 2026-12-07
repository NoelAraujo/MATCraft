// SPDX-License-Identifier: AGPL-3.0-or-later
use thiserror::Error;

/// Erro do host. Sempre serializável como texto útil para a interface (a mensagem é o que o usuário lê).
#[derive(Debug, Error)]
pub enum HostError {
    #[error("kernel '{0}' não encontrado")]
    KernelNotFound(String),
    #[error("kernel '{0}' não está em execução")]
    KernelNotRunning(String),
    #[error("kernelspec '{name}' desatualizado: o executável `{exe}` não existe mais")]
    StaleKernelspec { name: String, exe: String },
    #[error("{0}")]
    Kernel(#[from] kernel_core::KernelError),
    #[error("arquivo: {0}")]
    Fs(String),
    #[error("introspecção do Workspace: {0}")]
    Introspection(String),
    #[error("configurações: {0}")]
    Settings(String),
}

pub type Result<T> = std::result::Result<T, HostError>;
