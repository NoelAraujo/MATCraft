// SPDX-License-Identifier: AGPL-3.0-or-later
//! Descoberta de kernelspecs do Jupyter (`<dir>/kernels/<nome>/kernel.json`).

use crate::error::{KernelError, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum InterruptMode {
    #[default]
    Signal,
    Message,
}

#[derive(Debug, Clone, Deserialize)]
struct RawSpec {
    argv: Vec<String>,
    display_name: Option<String>,
    language: Option<String>,
    #[serde(default)]
    env: HashMap<String, String>,
    #[serde(default)]
    interrupt_mode: InterruptMode,
}

#[derive(Debug, Clone)]
pub struct KernelSpec {
    pub name: String,
    pub display_name: String,
    pub language: String,
    pub argv: Vec<String>,
    pub env: HashMap<String, String>,
    pub interrupt_mode: InterruptMode,
    pub resource_dir: PathBuf,
}

impl KernelSpec {
    pub fn load(dir: &Path) -> Result<Self> {
        let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
        let raw: RawSpec = serde_json::from_slice(&std::fs::read(dir.join("kernel.json"))?)?;
        if raw.argv.is_empty() {
            return Err(KernelError::Spec(format!("{name}: argv vazio")));
        }
        Ok(KernelSpec {
            display_name: raw.display_name.unwrap_or_else(|| name.clone()),
            language: raw.language.unwrap_or_default().to_lowercase(),
            name,
            argv: raw.argv,
            env: raw.env,
            interrupt_mode: raw.interrupt_mode,
            resource_dir: dir.to_path_buf(),
        })
    }

    /// O executável do kernelspec existe? (kernelspecs ficam desatualizados quando a linguagem é atualizada/removida)
    pub fn is_available(&self) -> bool {
        if crate::sandbox::in_flatpak() {
            return crate::sandbox::host_exe_exists(&self.argv[0]);
        }
        let exe = Path::new(&self.argv[0]);
        if exe.components().count() > 1 {
            return exe.exists();
        }
        std::env::var_os("PATH").map_or(false, |paths| {
            std::env::split_paths(&paths).any(|d| {
                let p = d.join(exe);
                p.is_file() || (cfg!(windows) && p.with_extension("exe").is_file())
            })
        })
    }

    /// argv com `{connection_file}` e `{resource_dir}` substituídos.
    pub fn command_line(&self, connection_file: &Path) -> Vec<String> {
        self.argv
            .iter()
            .map(|a| {
                a.replace("{connection_file}", &connection_file.to_string_lossy())
                    .replace("{resource_dir}", &self.resource_dir.to_string_lossy())
            })
            .collect()
    }
}

/// Diretórios onde procurar, em ordem de precedência (como o `jupyter_core`).
pub fn search_dirs() -> Vec<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    let mut dirs: Vec<PathBuf> = vec![];

    if let Some(p) = env("JUPYTER_PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    if let Some(d) = env("JUPYTER_DATA_DIR") {
        dirs.push(d.into());
    }
    let home = env("HOME").or_else(|| env("USERPROFILE")).map(PathBuf::from);
    #[cfg(target_os = "macos")]
    if let Some(h) = &home {
        dirs.push(h.join("Library/Jupyter"));
    }
    #[cfg(windows)]
    if let Some(a) = env("APPDATA") {
        dirs.push(PathBuf::from(a).join("jupyter"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        match env("XDG_DATA_HOME") {
            Some(x) => dirs.push(PathBuf::from(x).join("jupyter")),
            None => {}
        }
        // Mesmo com XDG_DATA_HOME definido (sandbox Flatpak aponta para uma pasta privada), os kernels
        // do usuário continuam em ~/.local/share/jupyter.
        if let Some(h) = &home {
            let d = h.join(".local/share/jupyter");
            if !dirs.contains(&d) {
                dirs.push(d);
            }
        }
    }
    #[cfg(target_os = "linux")]
    if crate::sandbox::in_flatpak() {
        dirs.push("/run/host/usr/local/share/jupyter".into());
        dirs.push("/run/host/usr/share/jupyter".into());
    }
    #[cfg(unix)]
    {
        dirs.push("/usr/local/share/jupyter".into());
        dirs.push("/usr/share/jupyter".into());
    }
    #[cfg(windows)]
    if let Some(p) = env("PROGRAMDATA") {
        dirs.push(PathBuf::from(p).join("jupyter"));
    }
    dirs
}

/// Descobre kernelspecs em `dirs` (cada um com subpasta `kernels/`). O primeiro nome encontrado vence.
pub fn discover_in(dirs: &[PathBuf]) -> Vec<KernelSpec> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for base in dirs {
        let Ok(rd) = std::fs::read_dir(base.join("kernels")) else { continue };
        let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.join("kernel.json").is_file()).collect();
        entries.sort();
        for path in entries {
            if let Ok(spec) = KernelSpec::load(&path) {
                if seen.insert(spec.name.clone()) {
                    out.push(spec);
                }
            }
        }
    }
    out
}

pub fn discover() -> Vec<KernelSpec> {
    discover_in(&search_dirs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("kc-spec-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn write_spec(base: &Path, name: &str, json: &str) {
        let d = base.join("kernels").join(name);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("kernel.json"), json).unwrap();
    }

    #[test]
    fn descobre_e_substitui_connection_file() {
        let base = tmp("a");
        write_spec(&base, "py", r#"{"argv":["python","-f","{connection_file}"],"display_name":"Py","language":"Python"}"#);
        let specs = discover_in(&[base]);
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].language, "python"); // normalizado em minúsculas
        assert_eq!(specs[0].interrupt_mode, InterruptMode::Signal); // padrão
        assert_eq!(specs[0].command_line(Path::new("/x/c.json")), vec!["python", "-f", "/x/c.json"]);
    }

    #[test]
    fn primeiro_diretorio_vence_e_invalidos_sao_ignorados() {
        let (a, b) = (tmp("b1"), tmp("b2"));
        write_spec(&a, "k", r#"{"argv":["a"],"display_name":"A"}"#);
        write_spec(&b, "k", r#"{"argv":["b"],"display_name":"B"}"#);
        write_spec(&b, "ruim", "{ nao e json");
        write_spec(&b, "vazio", r#"{"argv":[]}"#);
        let specs = discover_in(&[a, b]);
        assert_eq!(specs.len(), 1);
        assert_eq!(specs[0].display_name, "A");
    }

    #[test]
    fn detecta_kernelspec_desatualizado() {
        let base = tmp("d");
        write_spec(&base, "velho", r#"{"argv":["/nao/existe/julia-1.0","-i"]}"#);
        write_spec(&base, "ok", r#"{"argv":["sh","-c","true"]}"#);
        let specs = discover_in(&[base]);
        let velho = specs.iter().find(|s| s.name == "velho").unwrap();
        let ok = specs.iter().find(|s| s.name == "ok").unwrap();
        assert!(!velho.is_available());
        assert!(ok.is_available());
    }

    #[test]
    fn interrupt_mode_message() {
        let base = tmp("c");
        write_spec(&base, "m", r#"{"argv":["x"],"interrupt_mode":"message"}"#);
        assert_eq!(discover_in(&[base])[0].interrupt_mode, InterruptMode::Message);
    }
}
