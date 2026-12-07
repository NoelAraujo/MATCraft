// SPDX-License-Identifier: AGPL-3.0-or-later
//! Console do kernel e shells do painel Terminal: pasta privada, travas, arquivos de conexão,
//! lançador e processo. É comum ao desktop (que desenha) e ao servidor (que também desenha,
//! pelo retrato enviado ao navegador).
//!
//! O arquivo de conexão carrega a chave do kernel: fica numa pasta só deste usuário, com uma
//! trava que diz a outras execuções do app que ele ainda tem dono, e é apagado quando o console
//! fecha. Quem escolhe o caminho é sempre este módulo, nunca o navegador.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::platform::terminal::{Command, Terminal};

const CONSOLE_LAUNCHER: &str = include_str!("kernel_code/matcraft_console.py");
const HOST_PTY: &str = include_str!("kernel_code/matcraft_hostpty.py");

/// Um terminal (shell ou console do kernel) com o que o console precisa limpar ao fechar.
pub struct Console {
    pub term: Terminal,
    pub title: String,
    /// console: o kernel a que está ligado
    pub kernel: Option<String>,
    /// console: o arquivo de conexão, apagado quando a sessão fecha
    pub connection: Option<PathBuf>,
    /// console: trava que diz a outras execuções do app que a conexão ainda tem dono
    lock: Option<std::fs::File>,
}

impl Console {
    /// Shell do sistema na pasta dada.
    pub fn shell(ctx: Option<&egui::Context>, cwd: PathBuf, title: String) -> std::io::Result<Console> {
        let command = pty_command(None, cwd, Vec::new())?;
        let term = spawn(ctx, command)?;
        Ok(Console { term, title, kernel: None, connection: None, lock: None })
    }

    /// Console ligado ao kernel. `write_connection` grava o arquivo de conexão onde este módulo
    /// mandou: no desktop é a ponte local; no servidor, a mesma ponte, dentro do processo.
    pub fn kernel<F>(
        ctx: Option<&egui::Context>,
        kernel: &str,
        title: String,
        cwd: PathBuf,
        lang: &str,
        write_connection: F,
    ) -> std::io::Result<Console>
    where
        F: FnOnce(&Path) -> Result<(), String>,
    {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let stamp = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let connection = private_dir()?.join(format!("matcraft-console-{}-{n}-{stamp}.json", std::process::id()));
        let launcher = helper("matcraft_console.py", CONSOLE_LAUNCHER)?;
        // a trava nasce antes da conexão: outra execução do app nunca a vê sem dono
        let lock = std::fs::File::create(connection.with_extension("lock"))?;
        lock.try_lock().map_err(std::io::Error::other)?;
        if let Err(e) = write_connection(&connection) {
            remove_console_files(&connection);
            return Err(std::io::Error::other(e));
        }
        let python = crate::app_env::var("MATCRAFT_CONSOLE_PYTHON").unwrap_or_else(|_| if cfg!(windows) { "python".into() } else { "python3".into() });
        let seen = |p: &Path| p.to_string_lossy().into_owned();
        let argv = vec![
            python,
            seen(&launcher),
            "--existing".into(),
            seen(&connection),
            "--ZMQTerminalInteractiveShell.include_other_output=True".into(),
        ];
        let env = vec![
            ("MATCRAFT_INTERRUPT_FILE".to_string(), seen(&connection.with_extension("interrupt"))),
            ("MATCRAFT_KERNEL_LANG".to_string(), lang.to_string()),
        ];
        // a sessão nasce antes do processo para o arquivo de conexão ser apagado mesmo se ele falhar
        match pty_command(Some(argv), cwd, env).and_then(|c| spawn(ctx, c)) {
            Ok(term) => Ok(Console { term, title, kernel: Some(kernel.to_string()), connection: Some(connection), lock: Some(lock) }),
            Err(e) => {
                remove_console_files(&connection);
                Err(e)
            }
        }
    }

    /// Apaga a conexão e solta a trava. Chamado no fechamento e quando o processo termina.
    pub fn remove_connection(&mut self) {
        if let Some(path) = self.connection.take() {
            remove_console_files(&path);
        }
        self.lock = None;
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.remove_connection();
    }
}

/// Abre o processo num PTY, com janela (desktop) ou sem (servidor).
fn spawn(ctx: Option<&egui::Context>, command: Command) -> std::io::Result<Terminal> {
    match ctx {
        Some(ctx) => Terminal::spawn(ctx, command),
        None => Terminal::spawn_detached(command),
    }
}

/// Pasta só deste usuário para os scripts e as conexões do console (a conexão tem a chave do kernel).
pub(crate) fn private_dir() -> std::io::Result<PathBuf> {
    // no Flatpak precisa ser uma pasta que o sistema de fora também veja
    let base = if crate::platform::sandbox_in_flatpak() {
        crate::platform::sandbox_runtime_dir()
    } else {
        std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(crate::platform::config_dir)
    };
    let dir = base.join("matcraft");
    std::fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // falha se a pasta for de outro usuário
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

pub(crate) fn remove_console_files(connection: &Path) {
    for extension in ["json", "interrupt", "lock"] {
        let _ = std::fs::remove_file(connection.with_extension(extension));
    }
}

/// Apaga as conexões deixadas por execuções do app que morreram sem limpar.
pub(crate) fn sweep_consoles() {
    let Ok(dir) = private_dir() else { return };
    sweep_consoles_in(&dir);
}

/// Apaga as conexões cuja trava ninguém segura.
fn sweep_consoles_in(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|e| e != "lock") {
            continue;
        }
        if std::fs::File::open(&path).is_ok_and(|f| f.try_lock().is_ok()) {
            remove_console_files(&path);
        }
    }
}

/// Grava um dos scripts embutidos onde o app e o sistema o enxergam.
fn helper(name: &str, body: &str) -> std::io::Result<PathBuf> {
    let path = private_dir()?.join(name);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(body) {
        std::fs::write(&path, body)?;
    }
    Ok(path)
}

/// O comando para rodar `argv` num PTY; no Flatpak, no sistema de fora.
fn pty_command(argv: Option<Vec<String>>, cwd: PathBuf, env: Vec<(String, String)>) -> std::io::Result<Command> {
    if !crate::platform::sandbox_in_flatpak() {
        let program = argv.map(|mut a| (a.remove(0), a));
        return Ok(Command { program, cwd: Some(cwd), env });
    }
    let bridge = helper("matcraft_hostpty.py", HOST_PTY)?;
    let argv = argv.unwrap_or_else(|| ["sh", "-c", "exec \"${SHELL:-/bin/bash}\" -l"].map(String::from).to_vec());
    let mut full = vec!["python3".to_string(), bridge.to_string_lossy().into_owned()];
    full.extend(argv);
    let mut env = env;
    env.push(("TERM".into(), "xterm-256color".into()));
    env.push(("COLORTERM".into(), "truecolor".into()));
    let mut host = crate::platform::sandbox_host_argv(&full, &env, Some(&cwd));
    Ok(Command { program: Some((host.remove(0), host)), cwd: None, env: vec![] })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_limpeza_apaga_so_as_conexoes_sem_dono() {
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let json = dir.path().join(name).with_extension("json");
            std::fs::write(&json, "{}").unwrap();
            (json.clone(), std::fs::File::create(json.with_extension("lock")).unwrap())
        };
        let (alive, lock) = make("viva");
        lock.try_lock().unwrap();
        let (dead, _) = make("morta");
        sweep_consoles_in(dir.path());
        assert!(alive.exists() && !dead.exists() && !dead.with_extension("lock").exists());
    }

    #[test]
    fn a_pasta_do_console_e_so_do_usuario() {
        use std::os::unix::fs::PermissionsExt;
        let dir = private_dir().unwrap();
        assert_eq!(std::fs::metadata(dir).unwrap().permissions().mode() & 0o777, 0o700);
    }
}
