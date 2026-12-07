// SPDX-License-Identifier: AGPL-3.0-or-later
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KernelError {
    #[error("E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ZeroMQ: {0}")]
    Zmq(String),
    #[error("tempo esgotado: {0}")]
    Timeout(&'static str),
    #[error("kernelspec: {0}")]
    Spec(String),
    #[error("protocolo: {0}")]
    Protocol(String),
    #[error("kernel encerrou: {0}")]
    Exited(String),
}

impl From<zeromq::ZmqError> for KernelError {
    fn from(e: zeromq::ZmqError) -> Self {
        KernelError::Zmq(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, KernelError>;
