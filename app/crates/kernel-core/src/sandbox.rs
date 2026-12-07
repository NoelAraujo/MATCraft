// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rodando dentro de um sandbox Flatpak (ex.: aberto pelo Craft Anything).
//!
//! Dentro do sandbox: `XDG_DATA_HOME` aponta para a pasta privada do app (os kernelspecs de
//! `~/.local/share/jupyter` somem), `/usr` é o do runtime (Julia, R e o Python com ipykernel ficam de fora),
//! `$HOME` pode ser só leitura e `/tmp` é privado. Por isso, no sandbox, os kernels são lançados no
//! sistema de verdade com `flatpak-spawn --host`, o arquivo de conexão vai para uma pasta que os dois lados
//! enxergam e a conversa ZeroMQ segue por 127.0.0.1 (a rede é compartilhada).

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Estamos num sandbox Flatpak com `flatpak-spawn` disponível?
pub fn in_flatpak() -> bool {
    static FLAG: OnceLock<bool> = OnceLock::new();
    *FLAG.get_or_init(|| {
        if std::env::var_os("KERNEL_CORE_NO_HOST_SPAWN").is_some() {
            return false;
        }
        Path::new("/.flatpak-info").exists() && which_in_sandbox("flatpak-spawn").is_some()
    })
}

fn which_in_sandbox(exe: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths).map(|d| d.join(exe)).find(|p| p.is_file())
}

/// PATH para os processos do sistema: o PATH do usuário sem as pastas do runtime/sandbox.
pub fn host_path_var() -> String {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| {
        let mut out: Vec<PathBuf> = vec![];
        if let Some(cur) = std::env::var_os("PATH") {
            for d in std::env::split_paths(&cur) {
                let s = d.to_string_lossy();
                if s.starts_with("/app") || s.contains("craft-anything-host-shims") || s.starts_with("/run/") {
                    continue;
                }
                if !out.contains(&d) {
                    out.push(d);
                }
            }
        }
        if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
            for extra in [".juliaup/bin", ".local/bin", ".cargo/bin"] {
                let p = h.join(extra);
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
        for sys in ["/usr/local/bin", "/usr/bin", "/bin", "/usr/local/sbin", "/usr/sbin"] {
            let p = PathBuf::from(sys);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        std::env::join_paths(out).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    })
    .clone()
}

/// Caminho como o sistema o vê (`/run/host/usr/...` no sandbox é `/usr/...` lá fora).
pub fn host_visible(p: &str) -> String {
    if in_flatpak() {
        if let Some(rest) = p.strip_prefix("/run/host/") {
            return format!("/{rest}");
        }
    }
    p.to_string()
}

/// Argumentos para rodar `argv` no sistema: `flatpak-spawn --host --watch-bus --env=... argv...`.
pub fn host_argv(argv: &[String], env: &[(String, String)], cwd: Option<&Path>) -> Vec<String> {
    let mut out = vec!["flatpak-spawn".to_string(), "--host".into(), "--watch-bus".into()];
    if let Some(d) = cwd {
        out.push(format!("--directory={}", d.display()));
    }
    let mut has_path = false;
    for (k, v) in env {
        has_path |= k == "PATH";
        out.push(format!("--env={k}={v}"));
    }
    if !has_path {
        out.push(format!("--env=PATH={}", host_path_var()));
    }
    out.extend(argv.iter().map(|a| host_visible(a)));
    out
}

/// `std::process::Command` que roda `exe` no sistema quando estamos no sandbox (ou direto, fora dele).
pub fn std_command(exe: &str) -> std::process::Command {
    if in_flatpak() {
        let mut c = std::process::Command::new("flatpak-spawn");
        c.arg("--host").arg(format!("--env=PATH={}", host_path_var())).arg(host_visible(exe));
        c
    } else {
        std::process::Command::new(exe)
    }
}

/// O executável existe no sistema? (consulta o sistema de fora; resultado guardado)
pub fn host_exe_exists(exe: &str) -> bool {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(v) = cache.lock().unwrap().get(exe) {
        return *v;
    }
    let ok = std::process::Command::new("flatpak-spawn")
        .arg("--host")
        .arg(format!("--env=PATH={}", host_path_var()))
        .args(["sh", "-c", "command -v \"$1\" >/dev/null 2>&1", "sh", &host_visible(exe)])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    cache.lock().unwrap().insert(exe.to_string(), ok);
    ok
}

/// Bibliotecas Python extras que o próprio app instala quando o sistema não as tem
/// (matplotlib, sobretudo). Ficam ao lado dos arquivos de conexão, numa pasta que o app e o
/// sistema enxergam, e entram no kernel por `PYTHONPATH` — nada muda no Python do sistema.
pub fn pylibs_dir() -> PathBuf {
    runtime_dir().join("pylibs")
}

/// `PYTHONPATH` para o kernel: a pasta de bibliotecas do app, quando ela já existe.
pub fn python_path_var() -> Option<String> {
    let libs = pylibs_dir();
    if !libs.is_dir() {
        return None;
    }
    Some(host_visible(&libs.to_string_lossy()))
}

/// Pasta para os arquivos de conexão: precisa ser gravável aqui E visível para o kernel./// Fora do sandbox: a pasta temporária. No sandbox: `~/.local/share/jupyter/runtime` se der para gravar,
/// senão uma pasta ao lado do executável (que fica dentro da área compartilhada com o sistema).
pub fn runtime_dir() -> PathBuf {
    if !in_flatpak() {
        return std::env::temp_dir();
    }
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let mut cands: Vec<PathBuf> = vec![];
        if let Some(h) = std::env::var_os("HOME").map(PathBuf::from) {
            cands.push(h.join(".local/share/jupyter/runtime"));
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(d) = exe.parent() {
                cands.push(d.join("kernel-runtime"));
            }
        }
        for c in cands {
            if std::fs::create_dir_all(&c).is_ok() {
                let probe = c.join(format!(".probe-{}", std::process::id()));
                if std::fs::write(&probe, b"").is_ok() {
                    let _ = std::fs::remove_file(&probe);
                    return c;
                }
            }
        }
        std::env::temp_dir()
    })
    .clone()
}
