// SPDX-License-Identifier: AGPL-3.0-or-later
//! Configurações e layout persistidos. A interface não usa `localStorage` no app: pede ao [`SettingsStore`].
//! Valores são texto (em geral JSON), como no `localStorage`, para a migração ser direta.

use crate::error::{HostError, Result};
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::path::PathBuf;
use tokio::sync::Mutex;

#[async_trait]
pub trait SettingsStore: Send + Sync {
    async fn get_all(&self) -> Result<BTreeMap<String, String>>;
    async fn set(&self, key: &str, value: &str) -> Result<()>;
    async fn remove(&self, key: &str) -> Result<()>;
}

/// Guarda tudo em um arquivo JSON (`<pasta de configuração>/settings.json`), gravado de forma atômica.
pub struct FileSettings {
    path: PathBuf,
    /// serializa leituras/escritas: duas gravações simultâneas não se sobrepõem
    cache: Mutex<Option<BTreeMap<String, String>>>,
}

impl FileSettings {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        FileSettings { path: dir.into().join("settings.json"), cache: Mutex::new(None) }
    }

    async fn load(&self) -> Result<BTreeMap<String, String>> {
        match tokio::fs::read(&self.path).await {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(m) => Ok(m),
                Err(_) => {
                    // arquivo corrompido: guarda uma cópia para diagnóstico e recomeça (nunca impedir o app de abrir)
                    let _ = tokio::fs::rename(&self.path, self.path.with_extension("json.corrompido")).await;
                    Ok(BTreeMap::new())
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(HostError::Settings(format!("{}: {e}", self.path.display()))),
        }
    }

    async fn save(&self, map: &BTreeMap<String, String>) -> Result<()> {
        let err = |e: std::io::Error| HostError::Settings(format!("{}: {e}", self.path.display()));
        if let Some(dir) = self.path.parent() {
            tokio::fs::create_dir_all(dir).await.map_err(err)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let json = serde_json::to_vec_pretty(map).map_err(|e| HostError::Settings(e.to_string()))?;
        tokio::fs::write(&tmp, json).await.map_err(err)?;
        tokio::fs::rename(&tmp, &self.path).await.map_err(err)
    }
}

#[async_trait]
impl SettingsStore for FileSettings {
    async fn get_all(&self) -> Result<BTreeMap<String, String>> {
        let mut c = self.cache.lock().await;
        if c.is_none() {
            *c = Some(self.load().await?);
        }
        Ok(c.clone().unwrap_or_default())
    }

    async fn set(&self, key: &str, value: &str) -> Result<()> {
        let mut c = self.cache.lock().await;
        if c.is_none() {
            *c = Some(self.load().await?);
        }
        let map = c.as_mut().expect("carregado acima");
        map.insert(key.to_string(), value.to_string());
        self.save(map).await
    }

    async fn remove(&self, key: &str) -> Result<()> {
        let mut c = self.cache.lock().await;
        if c.is_none() {
            *c = Some(self.load().await?);
        }
        let map = c.as_mut().expect("carregado acima");
        if map.remove(key).is_some() {
            self.save(map).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("hc-set-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn persiste_entre_instancias() {
        let d = tmp();
        let a = FileSettings::new(&d);
        a.set("layout", r#"{"grid":1}"#).await.unwrap();
        a.set("tema", "claro").await.unwrap();
        let b = FileSettings::new(&d); // "reiniciou o app"
        let m = b.get_all().await.unwrap();
        assert_eq!(m["layout"], r#"{"grid":1}"#);
        assert_eq!(m["tema"], "claro");
    }

    #[tokio::test]
    async fn remover_funciona_e_e_persistido() {
        let d = tmp();
        let a = FileSettings::new(&d);
        a.set("k", "v").await.unwrap();
        a.remove("k").await.unwrap();
        a.remove("nunca-existiu").await.unwrap(); // idempotente
        assert!(FileSettings::new(&d).get_all().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn cria_a_pasta_de_configuracao_se_nao_existir() {
        let d = tmp().join("sub/dir/fundo");
        FileSettings::new(&d).set("a", "1").await.unwrap();
        assert!(d.join("settings.json").is_file());
    }

    #[tokio::test]
    async fn arquivo_corrompido_nao_impede_o_app_de_abrir() {
        let d = tmp();
        std::fs::write(d.join("settings.json"), "{ isso nao e json").unwrap();
        let s = FileSettings::new(&d);
        assert!(s.get_all().await.unwrap().is_empty());
        assert!(d.join("settings.json.corrompido").is_file(), "deveria guardar cópia para diagnóstico");
        s.set("ok", "1").await.unwrap(); // e já dá para gravar de novo
        assert_eq!(FileSettings::new(&d).get_all().await.unwrap()["ok"], "1");
    }

    #[tokio::test]
    async fn gravacoes_simultaneas_nao_se_perdem() {
        let d = tmp();
        let s = std::sync::Arc::new(FileSettings::new(&d));
        let mut hs = vec![];
        for i in 0..20 {
            let s = s.clone();
            hs.push(tokio::spawn(async move { s.set(&format!("k{i}"), &i.to_string()).await.unwrap() }));
        }
        for h in hs { h.await.unwrap(); }
        assert_eq!(FileSettings::new(&d).get_all().await.unwrap().len(), 20);
    }
}
