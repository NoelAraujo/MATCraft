// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arquivo de conexão do kernel (`connection_file`): IP, 5 portas, chave HMAC.

use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::net::TcpListener;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionInfo {
    pub ip: String,
    pub transport: String,
    pub signature_scheme: String,
    pub key: String,
    pub shell_port: u16,
    pub iopub_port: u16,
    pub stdin_port: u16,
    pub control_port: u16,
    pub hb_port: u16,
}

impl ConnectionInfo {
    /// Aloca 5 portas livres em 127.0.0.1 e gera uma chave HMAC aleatória.
    /// Os 5 sockets ficam abertos ao mesmo tempo para garantir portas distintas.
    pub fn allocate() -> Result<Self> {
        let ip = "127.0.0.1";
        let listeners: Vec<TcpListener> = (0..5).map(|_| TcpListener::bind((ip, 0))).collect::<std::io::Result<_>>()?;
        let ports: Vec<u16> = listeners.iter().map(|l| l.local_addr().map(|a| a.port())).collect::<std::io::Result<_>>()?;
        drop(listeners);
        Ok(ConnectionInfo {
            ip: ip.into(),
            transport: "tcp".into(),
            signature_scheme: "hmac-sha256".into(),
            key: uuid::Uuid::new_v4().simple().to_string(),
            shell_port: ports[0],
            iopub_port: ports[1],
            stdin_port: ports[2],
            control_port: ports[3],
            hb_port: ports[4],
        })
    }

    pub fn endpoint(&self, port: u16) -> String {
        format!("{}://{}:{}", self.transport, self.ip, port)
    }

    pub fn write_to(&self, path: &Path) -> Result<()> {
        std::fs::write(path, serde_json::to_vec_pretty(self)?)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // a chave HMAC autentica quem fala com o kernel: só o dono lê
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portas_distintas_e_chave_nao_vazia() {
        let c = ConnectionInfo::allocate().unwrap();
        let mut p = vec![c.shell_port, c.iopub_port, c.stdin_port, c.control_port, c.hb_port];
        p.sort();
        p.dedup();
        assert_eq!(p.len(), 5);
        assert_eq!(c.key.len(), 32);
        assert_eq!(c.endpoint(c.shell_port), format!("tcp://127.0.0.1:{}", c.shell_port));
    }
}
