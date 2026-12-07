// SPDX-License-Identifier: AGPL-3.0-or-later
//! Log de diagnóstico da cadeia de gráficos, escrito direto em disco (uma linha por evento, com flush).
//!
//! Arquivo: `$MATCRAFT_PLOT_LOG` se definida; senão `logs/plots.log` na pasta onde o app foi iniciado.
//! Cada execução do app começa com uma linha `=== sessão`.

use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

static FILE: OnceLock<Mutex<Option<std::fs::File>>> = OnceLock::new();

fn path() -> std::path::PathBuf {
    crate::app_env::var_os("MATCRAFT_PLOT_LOG")
        .map(Into::into)
        .unwrap_or_else(|| std::path::PathBuf::from("logs/plots.log"))
}

fn file() -> &'static Mutex<Option<std::fs::File>> {
    FILE.get_or_init(|| {
        let p = path();
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).ok();
        if let Some(f) = f.as_mut() {
            let _ = writeln!(f, "=== sessão pid {} ===", std::process::id());
            eprintln!("plotlog: escrevendo em {}", std::fs::canonicalize(&p).unwrap_or(p).display());
        }
        Mutex::new(f)
    })
}

static LAST: Mutex<String> = Mutex::new(String::new());

pub fn write(tag: &str, msg: &str) {
    // linhas idênticas e consecutivas (ex.: estado repetido a cada frame) são gravadas uma só vez
    if let Ok(mut last) = LAST.lock() {
        let line = format!("{tag}|{msg}");
        if *last == line {
            return;
        }
        *last = line;
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    if let Ok(mut guard) = file().lock() {
        if let Some(f) = guard.as_mut() {
            let _ = writeln!(f, "{}.{:03} [{tag}] {msg}", now.as_secs() % 100000, now.subsec_millis());
            let _ = f.flush();
        }
    }
}

/// Resumo curto e estável de bytes (FNV-1a), para saber se duas imagens/códigos são idênticos.
pub fn hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

#[macro_export]
macro_rules! plog {
    ($tag:expr, $($arg:tt)*) => { $crate::plotlog::write($tag, &format!($($arg)*)) };
}
