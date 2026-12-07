// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formato de mensagens do protocolo Jupyter (v5.x) sobre ZeroMQ.
//!
//! Multipart: `[identidades..., "<IDS|MSG>", hmac, header, parent_header, metadata, content, buffers...]`.
//! A assinatura é `HMAC-SHA256(key, header ‖ parent_header ‖ metadata ‖ content)` em hexadecimal
//! (vazia quando a chave é vazia).

use crate::error::{KernelError, Result};
use bytes::Bytes;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};
use zeromq::ZmqMessage;

pub const DELIMITER: &[u8] = b"<IDS|MSG>";
pub const PROTOCOL_VERSION: &str = "5.3";

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Header {
    pub msg_id: String,
    pub session: String,
    pub username: String,
    pub date: String,
    pub msg_type: String,
    pub version: String,
}

#[derive(Debug, Clone)]
pub struct Message {
    pub identities: Vec<Bytes>,
    pub header: Header,
    pub parent_header: Value,
    pub metadata: Value,
    pub content: Value,
    pub buffers: Vec<Bytes>,
}

impl Message {
    pub fn new(session: &str, msg_type: &str, content: Value) -> Self {
        Message {
            identities: vec![],
            header: Header {
                msg_id: uuid::Uuid::new_v4().to_string(),
                session: session.to_string(),
                username: "ide".to_string(),
                date: iso_now(),
                msg_type: msg_type.to_string(),
                version: PROTOCOL_VERSION.to_string(),
            },
            parent_header: json!({}),
            metadata: json!({}),
            content,
            buffers: vec![],
        }
    }

    /// `msg_id` da requisição que originou esta mensagem (resposta ou saída do IOPub).
    pub fn parent_msg_id(&self) -> Option<&str> {
        self.parent_header.get("msg_id").and_then(Value::as_str)
    }

    pub fn msg_type(&self) -> &str {
        &self.header.msg_type
    }

    pub fn encode(&self, key: &[u8]) -> Result<ZmqMessage> {
        let header = serde_json::to_vec(&self.header)?;
        let parent = serde_json::to_vec(&self.parent_header)?;
        let meta = serde_json::to_vec(&self.metadata)?;
        let content = serde_json::to_vec(&self.content)?;
        let sig = sign(key, &[&header, &parent, &meta, &content]);

        let mut frames: Vec<Bytes> = self.identities.clone();
        frames.push(Bytes::from_static(DELIMITER));
        frames.push(Bytes::from(sig));
        frames.push(Bytes::from(header));
        frames.push(Bytes::from(parent));
        frames.push(Bytes::from(meta));
        frames.push(Bytes::from(content));
        frames.extend(self.buffers.iter().cloned());
        ZmqMessage::try_from(frames).map_err(|_| KernelError::Protocol("mensagem vazia".into()))
    }

    pub fn decode(msg: ZmqMessage, key: &[u8]) -> Result<Message> {
        let frames = msg.into_vec();
        let delim = frames
            .iter()
            .position(|f| f.as_ref() == DELIMITER)
            .ok_or_else(|| KernelError::Protocol("delimitador <IDS|MSG> ausente".into()))?;
        let parts = &frames[delim + 1..];
        if parts.len() < 5 {
            return Err(KernelError::Protocol(format!("mensagem incompleta ({} partes)", parts.len())));
        }
        let (sig, header, parent, meta, content) = (&parts[0], &parts[1], &parts[2], &parts[3], &parts[4]);
        if !key.is_empty() && !verify(key, &[header, parent, meta, content], sig) {
            return Err(KernelError::Protocol("assinatura HMAC inválida".into()));
        }
        Ok(Message {
            identities: frames[..delim].to_vec(),
            header: serde_json::from_slice(header)?,
            parent_header: serde_json::from_slice(parent)?,
            metadata: serde_json::from_slice(meta)?,
            content: serde_json::from_slice(content)?,
            buffers: parts[5..].to_vec(),
        })
    }
}

fn mac(key: &[u8], parts: &[&[u8]]) -> HmacSha256 {
    let mut m = HmacSha256::new_from_slice(key).expect("HMAC aceita qualquer tamanho de chave");
    for p in parts {
        m.update(p);
    }
    m
}

pub fn sign(key: &[u8], parts: &[&[u8]]) -> Vec<u8> {
    if key.is_empty() {
        return Vec::new();
    }
    hex::encode(mac(key, parts).finalize().into_bytes()).into_bytes()
}

fn verify(key: &[u8], parts: &[&Bytes; 4], sig: &Bytes) -> bool {
    let raw: Vec<&[u8]> = parts.iter().map(|b| b.as_ref()).collect();
    match hex::decode(sig.as_ref()) {
        Ok(expected) => mac(key, &raw).verify_slice(&expected).is_ok(), // comparação em tempo constante
        Err(_) => false,
    }
}

/// Data/hora UTC em ISO 8601 (sem depender de `chrono`).
pub fn iso_now() -> String {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (secs, micros) = (d.as_secs() as i64, d.subsec_micros());
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // dias desde 1970-01-01 -> data civil (algoritmo de Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{micros:06}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_com_assinatura() {
        let key = b"segredo";
        let m = Message::new("sessao", "execute_request", json!({"code": "1+1"}));
        let dec = Message::decode(m.encode(key).unwrap(), key).unwrap();
        assert_eq!(dec.header.msg_id, m.header.msg_id);
        assert_eq!(dec.content["code"], "1+1");
    }

    #[test]
    fn assinatura_invalida_e_rejeitada() {
        let m = Message::new("s", "kernel_info_request", json!({}));
        let enc = m.encode(b"chave-a").unwrap();
        assert!(Message::decode(enc, b"chave-b").is_err());
    }

    #[test]
    fn chave_vazia_nao_assina() {
        let m = Message::new("s", "kernel_info_request", json!({}));
        let enc = m.encode(b"").unwrap();
        assert!(Message::decode(enc, b"").is_ok());
    }

    #[test]
    fn data_iso_tem_formato_esperado() {
        let d = iso_now();
        assert_eq!(d.len(), 27, "{d}");
        assert!(d.starts_with("20") && d.ends_with('Z') && d.contains('T'));
    }

    #[test]
    fn civil_from_days_data_conhecida() {
        // 2000-03-01T00:00:00Z = 951868800 s
        let secs: i64 = 951_868_800;
        let days = secs / 86_400;
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        assert_eq!((if month <= 2 { y + 1 } else { y }, month, day), (2000, 3, 1));
    }
}
