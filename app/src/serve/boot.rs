// SPDX-License-Identifier: AGPL-3.0-or-later
//! Arranque do `matcraft-serve`: onde está a pasta web e as mensagens de falha.
//!
//! `--dist` continua mandando. Sem ele, a pasta web é procurada junto do
//! executável, na pasta de instalação (`../share/matcraft/dist`) e, por
//! último, em `dist` na pasta atual — o caso de `cargo run` dentro de `app/`.
//! Assim o build normal do desktop e `cargo test` não precisam do build web.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

const INDEX: &str = "index.html";

/// Resolve a pasta web pedida por `--dist` (se houver) ou a instalada junto do servidor.
pub fn resolve_dist(explicit: Option<PathBuf>) -> Result<PathBuf, String> {
    if let Some(path) = explicit {
        return dist_dir(&path).map_err(|reason| {
            format!(
                "--dist {}: {reason}.\nGere a versão web com `trunk build --release --offline` dentro de `app/`, ou aponte --dist para a pasta que contém `{INDEX}`.",
                path.display()
            )
        });
    }
    let env = crate::app_env::var_os("MATCRAFT_DIST").map(PathBuf::from);
    let exe_dir = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    resolve_from(env.as_deref(), exe_dir.as_deref(), &cwd)
}

fn resolve_from(env: Option<&Path>, exe_dir: Option<&Path>, cwd: &Path) -> Result<PathBuf, String> {
    let mut tried = Vec::new();
    for candidate in candidates(env, exe_dir, cwd) {
        match dist_dir(&candidate) {
            Ok(path) => return Ok(path),
            Err(reason) => tried.push(format!("{} ({reason})", candidate.display())),
        }
    }
    Err(format!(
        "não achei a pasta web com `{INDEX}`. Procurei em: {}.\nGere com `trunk build --release --offline` dentro de `app/` e passe --dist, ou instale a pasta `dist/` junto do executável.",
        tried.join("; ")
    ))
}

fn candidates(env: Option<&Path>, exe_dir: Option<&Path>, cwd: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(path) = env {
        out.push(path.to_path_buf());
    }
    if let Some(dir) = exe_dir {
        out.push(dir.join("dist"));
        out.push(dir.join("..").join("share").join("matcraft").join("dist"));
        out.push(dir.join("..").join("lib").join("matcraft").join("dist"));
    }
    out.push(cwd.join("dist"));
    out
}

fn dist_dir(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err("não existe".into());
    }
    if !path.is_dir() {
        return Err("não é uma pasta".into());
    }
    if !path.join(INDEX).is_file() {
        return Err(format!("não tem `{INDEX}`"));
    }
    Ok(path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
}

/// Mensagem de porta ocupada, com o endereço alternativo pronto para copiar.
pub fn bind_error(addr: SocketAddr, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::AddrInUse {
        let port = addr.port();
        let next = if port < u16::MAX { port + 1 } else { port.saturating_sub(1) };
        format!(
            "A porta {} em {} já está em uso. Encerre o outro processo ou use outro endereço, por exemplo `--bind {}:{}`.",
            port,
            addr.ip(),
            addr.ip(),
            next
        )
    } else {
        format!("não consegui escutar em {addr}: {error}")
    }
}

/// Avisa, no arranque, quando não há kernelspec ou quando nenhum deles pode rodar.
/// O servidor continua no ar (a página abre e explica), mas sem kernel não há execução.
pub fn kernelspec_warning() -> Option<String> {
    kernelspec_warning_for(&kernel_core::discover())
}

fn kernelspec_warning_for(specs: &[kernel_core::KernelSpec]) -> Option<String> {
    if specs.is_empty() {
        return Some(
            "Nenhum kernelspec do Jupyter encontrado; nenhum kernel vai iniciar. \
             Instale um: Octave (`python3 -m pip install --user octave_kernel`), \
             Python (`python3 -m pip install --user ipykernel && python3 -m ipykernel install --user`) \
             ou Julia (`julia -e 'using Pkg; Pkg.add(\"IJulia\"); using IJulia; installkernel(\"Julia\")'`). \
             Veja também `Apps ▸ Kernel Manager` na página."
                .to_string(),
        );
    }
    let unavailable: Vec<&str> = specs.iter().filter(|spec| !spec.is_available()).map(|spec| spec.name.as_str()).collect();
    if unavailable.len() == specs.len() {
        return Some(format!(
            "Nenhum kernelspec disponível: o executável de {} não existe mais. Reinstale o kernel ou remova o kernelspec antigo; a página abre, mas não vai executar.",
            unavailable.join(", ")
        ));
    }
    None
}

/// Prefixo para qualquer falha que impeça o servidor de subir.
pub fn startup_failure(error: String) -> String {
    format!("falha de inicialização do servidor: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dist_with_index(root: &Path) -> PathBuf {
        std::fs::create_dir_all(root).unwrap();
        std::fs::write(root.join(INDEX), b"<p>ok</p>").unwrap();
        root.to_path_buf()
    }

    #[test]
    fn usa_a_pasta_pedida_por_dist() {
        let dir = tempfile::tempdir().unwrap();
        let dist = dist_with_index(&dir.path().join("dist"));
        assert_eq!(resolve_dist(Some(dist.clone())).unwrap(), dist);
    }

    #[test]
    fn dist_sem_index_diz_como_gerar() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("vazia");
        std::fs::create_dir_all(&empty).unwrap();
        let error = resolve_dist(Some(empty)).unwrap_err();
        assert!(error.contains("index.html"), "{error}");
        assert!(error.contains("trunk build --release --offline"), "{error}");
    }

    #[test]
    fn acha_a_pasta_instalada_junto_do_executavel() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let dist = dist_with_index(&root.path().join("share/matcraft/dist"));
        assert_eq!(resolve_from(None, Some(&bin), &root.path().join("outra")).unwrap(), dist);
    }

    #[test]
    fn acha_dist_ao_lado_do_executavel() {
        let root = tempfile::tempdir().unwrap();
        let bin = root.path().join("bin");
        let dist = dist_with_index(&bin.join("dist"));
        assert_eq!(resolve_from(None, Some(&bin), &root.path().join("outra")).unwrap(), dist);
    }

    #[test]
    fn cai_para_dist_da_pasta_atual() {
        let root = tempfile::tempdir().unwrap();
        let cwd = root.path().join("app");
        let dist = dist_with_index(&cwd.join("dist"));
        assert_eq!(resolve_from(None, None, &cwd).unwrap(), dist);
    }

    #[test]
    fn sem_pasta_web_lista_os_lugares_procurados() {
        let root = tempfile::tempdir().unwrap();
        let error = resolve_from(None, Some(&root.path().join("bin")), &root.path().join("app")).unwrap_err();
        assert!(error.contains("share/matcraft/dist"), "{error}");
        assert!(error.contains("app/dist"), "{error}");
        assert!(error.contains("--dist"), "{error}");
    }

    #[test]
    fn porta_ocupada_sugere_outro_endereco() {
        let addr: SocketAddr = "127.0.0.1:8731".parse().unwrap();
        let error = std::io::Error::from(std::io::ErrorKind::AddrInUse);
        let message = bind_error(addr, &error);
        assert!(message.contains("8731"), "{message}");
        assert!(message.contains("--bind 127.0.0.1:8732"), "{message}");
    }

    #[test]
    fn falha_de_arranque_tem_contexto() {
        assert!(startup_failure("sem runtime".into()).contains("falha de inicialização do servidor: sem runtime"));
    }

    #[test]
    fn sem_kernelspec_avisa_com_comandos() {
        let warning = kernelspec_warning_for(&[]).expect("devia avisar");
        assert!(warning.contains("Nenhum kernelspec"), "{warning}");
        assert!(warning.contains("ipykernel"), "{warning}");
        assert!(warning.contains("IJulia"), "{warning}");
        assert!(warning.contains("octave_kernel"), "{warning}");
    }

    #[test]
    fn kernelspec_sem_executavel_avisa() {
        let spec = kernel_core::KernelSpec {
            name: "sumido".into(),
            display_name: "Sumido".into(),
            language: "python".into(),
            argv: vec!["/nao/existe/python".into(), "-m".into(), "ipykernel_launcher".into()],
            env: Default::default(),
            interrupt_mode: Default::default(),
            resource_dir: "/tmp/sumido".into(),
        };
        let warning = kernelspec_warning_for(&[spec]).expect("devia avisar");
        assert!(warning.contains("sumido"), "{warning}");
        assert!(warning.contains("não existe mais"), "{warning}");
    }
}
