// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ciclo de vida dos processos de kernel frente a mortes abruptas da IDE (SIGKILL, queda de energia, crash).
//!
//! Defesa em três camadas (Unix):
//! 1. **Sinal de morte do pai** (`PR_SET_PDEATHSIG`, Linux): o kernel recebe SIGKILL no instante em que a IDE morre.
//! 2. **Grupo de processos próprio**: ao encerrar, mata-se o grupo todo (workers `addprocs`, `multiprocessing`,
//!    o `octave-cli` lançado pelo `octave_kernel`...), não só o processo principal.
//! 3. **Registro em disco + `reap_orphans`**: cobre o que as camadas anteriores não alcançam (macOS, sinal não
//!    entregue, kernels de execuções antigas). No próximo início, a IDE encerra os kernels cujo hospedeiro morreu.

use std::path::{Path, PathBuf};

/// Pasta do registro (`KERNEL_CORE_STATE_DIR` > `XDG_STATE_HOME` > `~/.local/state` > temp).
pub fn state_dir() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(d) = env("KERNEL_CORE_STATE_DIR") {
        return d;
    }
    if let Some(x) = env("XDG_STATE_HOME") {
        return x.join("kernel-core");
    }
    if let Some(h) = env("HOME") {
        return h.join(".local/state/kernel-core");
    }
    std::env::temp_dir().join("kernel-core")
}

/// Um kernel encerrado por `reap_orphans`.
#[derive(Debug, Clone)]
pub struct ReapedKernel {
    pub kernel_pid: u32,
    pub host_pid: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Record {
    kernel_pid: u32,
    host_pid: u32,
    /// instante de início do hospedeiro (protege contra reaproveitamento de pid); só no Linux
    host_start: Option<u64>,
    connection_file: String,
}

/// Registro de um kernel vivo; o arquivo some quando esta estrutura é descartada.
pub(crate) struct Registration {
    path: PathBuf,
}

impl Registration {
    pub(crate) fn create(dir: &Path, kernel_pid: u32, connection_file: &Path) -> Option<Self> {
        std::fs::create_dir_all(dir).ok()?;
        let host_pid = std::process::id();
        let rec = Record {
            kernel_pid,
            host_pid,
            host_start: process_start_time(host_pid),
            connection_file: connection_file.file_name()?.to_string_lossy().into_owned(),
        };
        let path = dir.join(format!("{kernel_pid}.json"));
        std::fs::write(&path, serde_json::to_vec(&rec).ok()?).ok()?;
        Some(Registration { path })
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Encerra kernels registrados cujo hospedeiro (a IDE) não existe mais. Chamar uma vez ao iniciar.
pub fn reap_orphans() -> Vec<ReapedKernel> {
    reap_orphans_in(&state_dir())
}

pub fn reap_orphans_in(dir: &Path) -> Vec<ReapedKernel> {
    let mut reaped = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return reaped };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().map_or(true, |e| e != "json") {
            continue;
        }
        let Some(rec) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Record>(&b).ok()) else {
            let _ = std::fs::remove_file(&path); // registro corrompido
            continue;
        };
        if host_alive(&rec) {
            continue; // outra instância da IDE ainda é dona deste kernel
        }
        // O kernel ainda é o MESMO processo? (o pid pode ter sido reaproveitado: confere a linha de comando)
        if pid_alive(rec.kernel_pid) && cmdline(rec.kernel_pid).map_or(false, |c| c.contains(&rec.connection_file)) {
            kill_group(rec.kernel_pid, true);
            reaped.push(ReapedKernel { kernel_pid: rec.kernel_pid, host_pid: rec.host_pid });
        }
        // o arquivo de conexão (contém a chave HMAC) também fica para trás quando a IDE morre à força
        let _ = std::fs::remove_file(std::env::temp_dir().join(&rec.connection_file));
        let _ = std::fs::remove_file(crate::sandbox::runtime_dir().join(&rec.connection_file)); // difere no Flatpak
        let _ = std::fs::remove_file(&path);
    }
    reaped
}

fn host_alive(rec: &Record) -> bool {
    if !pid_alive(rec.host_pid) {
        return false;
    }
    match (rec.host_start, process_start_time(rec.host_pid)) {
        (Some(a), Some(b)) => a == b, // pid reaproveitado por outro processo => hospedeiro original morreu
        _ => true,
    }
}

#[cfg(unix)]
pub(crate) fn pid_alive(pid: u32) -> bool {
    // EPERM também significa "existe"
    unsafe { libc::kill(pid as i32, 0) == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) }
}
#[cfg(not(unix))]
pub(crate) fn pid_alive(_pid: u32) -> bool {
    true
}

/// Mata o grupo de processos do kernel (o kernel é líder do próprio grupo). `graceful`: SIGTERM antes do SIGKILL.
#[cfg(unix)]
pub(crate) fn kill_group(pid: u32, graceful: bool) {
    if pid == 0 {
        return;
    }
    let (pgid, p) = (-(pid as i32), pid as i32);
    unsafe {
        // sinaliza o grupo (workers e filhos) e o próprio pid (kernel sem grupo próprio)
        if graceful {
            libc::kill(pgid, libc::SIGTERM);
            libc::kill(p, libc::SIGTERM);
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if libc::kill(p, 0) != 0 && libc::kill(pgid, 0) != 0 {
                    return;
                }
            }
        }
        libc::kill(pgid, libc::SIGKILL);
        libc::kill(p, libc::SIGKILL);
    }
}
#[cfg(not(unix))]
pub(crate) fn kill_group(_pid: u32, _graceful: bool) {}

#[cfg(target_os = "linux")]
fn cmdline(pid: u32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    Some(String::from_utf8_lossy(&raw).replace('\0', " "))
}
#[cfg(all(unix, not(target_os = "linux")))]
fn cmdline(pid: u32) -> Option<String> {
    let out = std::process::Command::new("ps").args(["-p", &pid.to_string(), "-o", "args="]).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}
#[cfg(not(unix))]
fn cmdline(_pid: u32) -> Option<String> {
    None
}

/// Instante de início do processo (campo 22 de /proc/<pid>/stat).
#[cfg(target_os = "linux")]
fn process_start_time(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rest = &stat[stat.rfind(')')? + 2..]; // depois de "(comm) "
    rest.split_whitespace().nth(19)?.parse().ok()
}
#[cfg(not(target_os = "linux"))]
fn process_start_time(_pid: u32) -> Option<u64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!("kc-life-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn registro_e_removido_ao_descartar() {
        let dir = tmp();
        let reg = Registration::create(&dir, 4242, Path::new("/x/kernel-abc.json")).unwrap();
        assert!(dir.join("4242.json").is_file());
        drop(reg);
        assert!(!dir.join("4242.json").exists());
    }

    #[test]
    fn registro_de_hospedeiro_vivo_e_preservado() {
        let dir = tmp();
        let _reg = Registration::create(&dir, 4243, Path::new("/x/kernel-viv.json")).unwrap(); // host = este processo
        assert!(reap_orphans_in(&dir).is_empty());
        assert!(dir.join("4243.json").is_file(), "não pode apagar o registro de um hospedeiro vivo");
    }

    #[test]
    fn registro_sem_kernel_vivo_e_limpo_sem_matar_ninguem() {
        let dir = tmp();
        // hospedeiro inexistente (pid enorme) e kernel inexistente
        let rec = Record { kernel_pid: 4_000_000, host_pid: 4_000_001, host_start: None, connection_file: "kernel-zzz.json".into() };
        std::fs::write(dir.join("4000000.json"), serde_json::to_vec(&rec).unwrap()).unwrap();
        assert!(reap_orphans_in(&dir).is_empty());
        assert!(!dir.join("4000000.json").exists());
    }

    #[test]
    fn pid_reaproveitado_nao_e_morto() {
        // O "kernel" registrado é este mesmo processo de teste, mas a linha de comando não contém o
        // arquivo de conexão registrado => é outro processo com o mesmo pid: nunca matar.
        let dir = tmp();
        let me = std::process::id();
        let rec = Record { kernel_pid: me, host_pid: 4_000_001, host_start: None, connection_file: "kernel-nao-sou-eu.json".into() };
        std::fs::write(dir.join(format!("{me}.json")), serde_json::to_vec(&rec).unwrap()).unwrap();
        assert!(reap_orphans_in(&dir).is_empty());
        assert!(pid_alive(me), "o teste não pode ter se matado");
    }

    /// Processo "kernel" falso: só precisa ter o nome do arquivo de conexão na linha de comando.
    #[cfg(unix)]
    fn fake_kernel(conn_name: &str) -> std::process::Child {
        use std::os::unix::process::CommandExt;
        std::process::Command::new("sh")
            // dois comandos para o sh NÃO fazer exec direto do sleep (senão o $0 some da linha de comando)
            .args(["-c", "sleep 300; :", conn_name]) // $0 = nome do arquivo de conexão
            .process_group(0)
            .spawn()
            .unwrap()
    }

    #[cfg(unix)]
    fn wait_gone(pid: u32) -> bool {
        for _ in 0..50 {
            if !pid_alive(pid) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        false
    }

    #[cfg(unix)]
    #[test]
    fn reap_mata_kernel_de_hospedeiro_morto_e_limpa_arquivos() {
        let dir = tmp();
        let conn = format!("kernel-fake-{}.json", uuid::Uuid::new_v4());
        let conn_path = std::env::temp_dir().join(&conn);
        std::fs::write(&conn_path, b"{}").unwrap();
        let mut kernel = fake_kernel(&conn);
        let kpid = kernel.id();
        // hospedeiro morto: um processo que já terminou
        let mut dead = std::process::Command::new("true").spawn().unwrap();
        let host = dead.id();
        dead.wait().unwrap();
        let rec = Record { kernel_pid: kpid, host_pid: host, host_start: None, connection_file: conn.clone() };
        std::fs::write(dir.join(format!("{kpid}.json")), serde_json::to_vec(&rec).unwrap()).unwrap();

        let reaped = reap_orphans_in(&dir);
        let killed = reaped.len() == 1;
        if !killed { kill_group(kpid, false); }
        let _ = kernel.wait(); // colhe o zumbi (o "pai" deste teste é este processo)
        assert!(killed, "{reaped:?}");
        assert_eq!(reaped[0].kernel_pid, kpid);
        assert!(wait_gone(kpid), "o kernel órfão continuou vivo");
        assert!(!dir.join(format!("{kpid}.json")).exists());
        assert!(!conn_path.exists(), "arquivo de conexão deveria ter sido apagado");
    }

    #[cfg(unix)]
    #[test]
    fn reap_nao_mexe_em_kernel_de_hospedeiro_vivo() {
        let dir = tmp();
        let conn = format!("kernel-fake-{}.json", uuid::Uuid::new_v4());
        let mut kernel = fake_kernel(&conn);
        let kpid = kernel.id();
        // hospedeiro = este processo de teste (vivo), com o mesmo instante de início
        let me = std::process::id();
        let rec = Record { kernel_pid: kpid, host_pid: me, host_start: process_start_time(me), connection_file: conn };
        std::fs::write(dir.join(format!("{kpid}.json")), serde_json::to_vec(&rec).unwrap()).unwrap();

        assert!(reap_orphans_in(&dir).is_empty());
        assert!(pid_alive(kpid), "matou o kernel de uma IDE que ainda está viva");
        kill_group(kpid, false);
        let _ = kernel.wait();
    }

    #[cfg(unix)]
    #[test]
    fn kill_group_encerra_o_grupo_inteiro() {
        use std::os::unix::process::CommandExt;
        // líder do grupo que dispara um neto; matar o grupo mata os dois
        let mut leader = std::process::Command::new("sh").args(["-c", "sleep 300 & wait"]).process_group(0).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let pgid = leader.id() as i32;
        let in_group = |pgid: i32| unsafe { libc::kill(-pgid, 0) == 0 };
        assert!(in_group(pgid));
        kill_group(leader.id(), false);
        let _ = leader.wait();
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!in_group(pgid), "sobrou processo no grupo (neto órfão)");
    }

    #[test]
    fn registro_corrompido_e_removido() {
        let dir = tmp();
        std::fs::write(dir.join("1.json"), b"{ nao e json").unwrap();
        assert!(reap_orphans_in(&dir).is_empty());
        assert!(!dir.join("1.json").exists());
    }

    #[test]
    fn inicio_do_processo_e_estavel() {
        let a = process_start_time(std::process::id());
        let b = process_start_time(std::process::id());
        assert_eq!(a, b);
        #[cfg(target_os = "linux")]
        assert!(a.is_some());
    }
}
