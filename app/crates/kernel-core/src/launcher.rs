// SPDX-License-Identifier: AGPL-3.0-or-later
//! Como um kernel é iniciado e controlado como PROCESSO.
//!
//! O cliente ([`crate::KernelClient`]) só conhece estas duas interfaces. Hoje existe apenas o lançador local
//! ([`LocalLauncher`]). Um lançador remoto (SSH com túnel das portas, Jupyter Gateway...) implementaria o mesmo
//! trait: devolve o processo (ou o que fizer as vezes dele) e o [`ConnectionInfo`] de ONDE se conectar
//! (portas já encaminhadas, no caso de túnel). Ver ADR-015.

use crate::client::StartOptions;
use crate::connection::ConnectionInfo;
use crate::error::{KernelError, Result};
use crate::lifecycle::{kill_group, Registration};
use crate::spec::KernelSpec;
use async_trait::async_trait;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex as StdMutex};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// Últimas linhas de saída (stdout/stderr) do processo: diagnóstico de falhas de inicialização.
pub type OutputTail = Arc<StdMutex<VecDeque<String>>>;

/// O processo do kernel, como o cliente o enxerga.
#[async_trait]
pub trait KernelProcess: Send + Sync {
    /// pid (0 se não houver um, ex.: kernel remoto)
    fn pid(&self) -> u32;
    /// `Some(descrição)` se o processo já terminou
    fn try_exit(&mut self) -> Option<String>;
    /// espera o processo terminar
    async fn wait(&mut self);
    /// encerra o processo à força
    async fn kill(&mut self);
    /// Ctrl+C por sinal (kernelspec com `interrupt_mode: signal`)
    fn interrupt_signal(&self) -> Result<()>;
    /// encerra o que o kernel deixou para trás (workers do Julia, `multiprocessing`...). Síncrono: também roda no Drop.
    fn kill_tree(&self);
}

/// Resultado de um lançamento.
pub struct LaunchedKernel {
    pub process: Box<dyn KernelProcess>,
    /// onde o cliente se conecta (IP, portas e chave HMAC)
    pub connection: ConnectionInfo,
    pub output_tail: OutputTail,
}

#[async_trait]
pub trait KernelLauncher: Send + Sync {
    async fn launch(&self, spec: &KernelSpec, opts: &StartOptions) -> Result<LaunchedKernel>;
}

/// Vigia do kernel quando ele roda fora do sandbox Flatpak.
///
/// Se o `flatpak-spawn` morre (SIGKILL da IDE, falha ao iniciar, `flatpak kill`), o `--watch-bus` só manda SIGINT ao
/// processo de fora, e para um kernel isso é "interromper", não "sair". O vigia fica com a ponta de leitura de um pipe
/// que só a IDE mantém aberto: quando ele fecha, por qualquer motivo, o grupo do kernel é encerrado.
/// O `exec` no fim mantém o pid do kernel, e assim a interrupção continua igual.
const HOST_WATCHDOG: &str = r#"exec 3<&0 </dev/null
(
(
  trap '' INT TERM HUP
  cat <&3 3<&- >/dev/null & eof=$!
  exec 3<&-
  while kill -0 $$ && kill -0 $eof; do sleep 1; done
  # há filhos que criam grupo próprio (workers do Julia): anota a árvore enquanto o kernel ainda a segura
  tree() { for c in $(pgrep -P "$1"); do echo "$c"; tree "$c"; done; }
  kids=$(tree $$)
  kill -TERM -$$ $kids; sleep 3
  [ -n "$kids" ] && kill -KILL $kids
  kill -KILL -$$
) >/dev/null 2>&1 &
) # o intermediário sai já: o vigia passa a ser filho do sistema, não do kernel
exec 3<&-
exec "$@""#;

fn watched(argv: &[String]) -> Vec<String> {
    ["sh", "-c", HOST_WATCHDOG, "kernel-watchdog"].iter().map(|s| s.to_string()).chain(argv.iter().cloned()).collect()
}

/// Lança o kernel como processo filho local.
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalLauncher;

struct LocalProcess {
    child: Child,
    pid: u32,
    conn_file: PathBuf,
    _registration: Option<Registration>,
    drains: Vec<JoinHandle<()>>,
    /// Flatpak: enquanto este pipe estiver aberto o vigia deixa o kernel viver (ver `HOST_WATCHDOG`)
    _keepalive: Option<tokio::process::ChildStdin>,
}

impl Drop for LocalProcess {
    fn drop(&mut self) {
        for t in &self.drains {
            t.abort();
        }
        // a IDE está descartando o cliente: nada de workers órfãos
        kill_group(self.pid, false);
        let _ = std::fs::remove_file(&self.conn_file);
    }
}

#[async_trait]
impl KernelProcess for LocalProcess {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn try_exit(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(status.to_string()),
            _ => None,
        }
    }
    async fn wait(&mut self) {
        let _ = self.child.wait().await;
    }
    async fn kill(&mut self) {
        // Flatpak: matar o `flatpak-spawn` não mata o kernel. Fechar o pipe aciona o vigia, e o `flatpak-spawn`
        // só sai quando o processo de fora acaba: sem esperar, um reinício disputaria as portas com o kernel antigo.
        if self._keepalive.take().is_some() {
            let gone = tokio::time::timeout(std::time::Duration::from_secs(8), self.child.wait()).await.is_ok();
            if gone {
                return;
            }
        }
        let _ = self.child.kill().await;
    }
    fn interrupt_signal(&self) -> Result<()> {
        #[cfg(unix)]
        {
            if unsafe { libc::kill(self.pid as i32, libc::SIGINT) } != 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            Ok(())
        }
        #[cfg(not(unix))]
        {
            Err(KernelError::Spec("interrupt por sinal ainda não suportado nesta plataforma".into()))
        }
    }
    fn kill_tree(&self) {
        kill_group(self.pid, false);
    }
}

#[async_trait]
impl KernelLauncher for LocalLauncher {
    async fn launch(&self, spec: &KernelSpec, opts: &StartOptions) -> Result<LaunchedKernel> {
        let info = match &opts.connection { Some(c) => c.clone(), None => ConnectionInfo::allocate()? };
        let conn_file = crate::sandbox::runtime_dir().join(format!("kernel-{}.json", uuid::Uuid::new_v4()));
        info.write_to(&conn_file)?;
        let argv = spec.command_line(&conn_file);

        let mut cmd = if crate::sandbox::in_flatpak() {
            // sandbox: o kernel roda no sistema de verdade (lá estão Julia, R e o Python com ipykernel)
            let mut env: Vec<(String, String)> = spec.env.iter().chain(opts.env.iter()).map(|(k, v)| (k.clone(), v.clone())).collect();
            if !env.iter().any(|(k, _)| k == "PATH") {
                if let Some(bin) = std::path::Path::new(&argv[0]).parent().filter(|p| p.is_absolute()) {
                    env.push(("PATH".into(), format!("{}:{}", crate::sandbox::host_visible(&bin.to_string_lossy()), crate::sandbox::host_path_var())));
                }
            }
            // Bibliotecas Python que o app guardou para si (matplotlib quando o sistema não tem).
            if let Some(pp) = crate::sandbox::python_path_var() {
                env.push(("PYTHONPATH".into(), pp));
            }
            let full = crate::sandbox::host_argv(&watched(&argv), &env, opts.cwd.as_deref());
            let mut c = Command::new(&full[0]);
            c.args(&full[1..]);
            c
        } else {
            let mut c = Command::new(&argv[0]);
            c.args(&argv[1..])
                .envs(&spec.env)
                .envs(&opts.env)
                .env("JPY_PARENT_PID", std::process::id().to_string()); // ipykernel encerra se o pai sumir
            activate_environment(&mut c, spec, opts, &argv[0]);
            if let Some(pp) = crate::sandbox::python_path_var() {
                c.env("PYTHONPATH", pp);
            }
            if let Some(d) = &opts.cwd {
                c.current_dir(d);
            }
            c
        };
        cmd.stdin(if crate::sandbox::in_flatpak() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        #[cfg(unix)]
        {
            cmd.process_group(0); // grupo próprio: dá para matar workers/filhos junto com o kernel
            #[cfg(target_os = "linux")]
            if std::env::var_os("KERNEL_CORE_NO_PDEATHSIG").is_none() {
                let parent = unsafe { libc::getpid() };
                unsafe {
                    cmd.pre_exec(move || {
                        // morre junto com a IDE, mesmo com SIGKILL
                        if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                            return Err(std::io::Error::last_os_error());
                        }
                        // corrida: se a IDE já morreu entre o fork e o prctl, não deixar o kernel viver
                        if libc::getppid() != parent {
                            libc::_exit(1);
                        }
                        Ok(())
                    });
                }
            }
        }
        let mut child = match spawn_process(cmd).await {
            Ok(c) => c,
            Err(e) => {
                // o arquivo de conexão guarda a chave HMAC: não pode ficar para trás se o lançamento falhou
                let _ = std::fs::remove_file(&conn_file);
                return Err(KernelError::Spec(format!("não foi possível executar `{}`: {e}", argv[0])));
            }
        };
        let pid = child.id().unwrap_or(0);
        // tirado do `Child`: `wait()` fecharia o pipe e o vigia derrubaria o kernel no meio do encerramento
        let keepalive = child.stdin.take();
        let registration = Registration::create(&crate::lifecycle::state_dir(), pid, &conn_file);

        // Guarda as últimas linhas de saída e drena os pipes (o kernel nunca bloqueia escrevendo)
        let tail: OutputTail = Arc::new(StdMutex::new(VecDeque::new()));
        let mut drains: Vec<JoinHandle<()>> = vec![];
        if let Some(o) = child.stdout.take() {
            drains.push(tokio::spawn(drain(BufReader::new(o), tail.clone())));
        }
        if let Some(e) = child.stderr.take() {
            drains.push(tokio::spawn(drain(BufReader::new(e), tail.clone())));
        }

        Ok(LaunchedKernel {
            process: Box::new(LocalProcess { child, pid, conn_file, _registration: registration, drains, _keepalive: keepalive }),
            connection: info,
            output_tail: tail,
        })
    }
}

/// Lança processos a partir de UMA thread que vive até o fim do programa.
/// Motivo: `PR_SET_PDEATHSIG` vale enquanto a *thread* que fez o fork estiver viva; se o kernel fosse lançado de uma
/// thread do runtime que depois termina, ele seria morto à toa. Esta thread só termina junto com a IDE.
struct SpawnJob {
    cmd: Command,
    handle: tokio::runtime::Handle,
    reply: oneshot::Sender<std::io::Result<Child>>,
}

fn spawner() -> &'static std::sync::mpsc::Sender<SpawnJob> {
    static SPAWNER: std::sync::OnceLock<std::sync::mpsc::Sender<SpawnJob>> = std::sync::OnceLock::new();
    SPAWNER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<SpawnJob>();
        std::thread::Builder::new()
            .name("kernel-spawner".into())
            .spawn(move || {
                for mut job in rx {
                    let _guard = job.handle.enter(); // tokio::process precisa do contexto do runtime
                    let r = job.cmd.spawn();
                    let _ = job.reply.send(r);
                }
            })
            .expect("não foi possível criar a thread de lançamento de kernels");
        tx
    })
}

async fn spawn_process(cmd: Command) -> std::io::Result<Child> {
    let (tx, rx) = oneshot::channel();
    spawner()
        .send(SpawnJob { cmd, handle: tokio::runtime::Handle::current(), reply: tx })
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "thread de lançamento indisponível"))?;
    rx.await.map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "lançamento cancelado"))?
}

/// Equivalente leve a "ativar" o ambiente do interpretador: kernelspecs de venv/conda usam o caminho absoluto do
/// executável e dependem de ferramentas ao lado dele (ex.: o `gap` do SageMath). Sem isso o kernel quebra
/// ao iniciar fora de um shell com o ambiente ativado. Só atua se nem o kernelspec nem o chamador definiram PATH.
fn activate_environment(cmd: &mut Command, spec: &KernelSpec, opts: &StartOptions, exe: &str) {
    if spec.env.contains_key("PATH") || opts.env.contains_key("PATH") {
        return;
    }
    let Some(bin) = std::path::Path::new(exe).parent().filter(|p| p.is_absolute()) else { return };
    let mut paths = vec![bin.to_path_buf()];
    if let Some(cur) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&cur));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        cmd.env("PATH", joined);
    }
    if let Some(prefix) = bin.parent().filter(|p| p.join("conda-meta").is_dir()) {
        cmd.env("CONDA_PREFIX", prefix);
        // isola do ~/.local (pacotes do usuário em versões incompatíveis quebram o ambiente conda)
        if !spec.env.contains_key("PYTHONNOUSERSITE") {
            cmd.env("PYTHONNOUSERSITE", "1");
        }
    }
}

async fn drain<R: tokio::io::AsyncRead + Unpin>(r: BufReader<R>, tail: OutputTail) {
    let mut lines = r.lines();
    while let Ok(Some(l)) = lines.next_line().await {
        let mut t = tail.lock().unwrap();
        if t.len() >= 20 {
            t.pop_front();
        }
        t.push_back(l);
    }
}
