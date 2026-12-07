// SPDX-License-Identifier: AGPL-3.0-or-later
//! Diagnóstico de kernels: para cada kernelspec, diz POR QUE ele não funciona e o comando que resolve
//! (nunca só "indisponível"). Cobre os achados da Fase 1: executável ausente após atualização da
//! linguagem, `ipykernel`/`IRkernel` não instalado, pacotes `pip --user` orfanados por troca de versão
//! do Python, `jupyter` quebrado e nenhum kernelspec instalado.

use kernel_core::{search_dirs, KernelSpec};
use std::path::PathBuf;
pub use wire::{DiagnosticReport, KernelDiagnosis, Problem};
use std::process::Stdio;
use std::time::{Duration, Instant};

fn problem(code: &str, message: impl Into<String>, fix: Option<String>) -> Problem {
    Problem { code: code.into(), message: message.into(), fix }
}

/// Executa `exe args` com prazo; devolve (sucesso, stdout+stderr). `None` se não deu para executar ou estourou o prazo.
fn run_capture(exe: &str, args: &[&str], limit: Duration) -> Option<(bool, String)> {
    let mut child = kernel_core::sandbox::std_command(exe).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let t0 = Instant::now();
    loop {
        match child.try_wait().ok()? {
            Some(st) => {
                let out = child.wait_with_output().ok()?;
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&out.stderr));
                return Some((st.success(), text));
            }
            None if t0.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            None => std::thread::sleep(Duration::from_millis(25)),
        }
    }
}

fn last_line(s: &str) -> String {
    s.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string()
}

/// Pacote pip que fornece o módulo (`ipykernel_launcher` vem do `ipykernel`).
fn pip_package(module: &str) -> &str {
    match module {
        "ipykernel_launcher" => "ipykernel",
        m => m.split('.').next().unwrap_or(m),
    }
}

/// Módulo Python que o kernelspec executa (`python -m <módulo>`), se for esse o caso.
fn python_module(argv: &[String]) -> Option<&str> {
    argv.iter().position(|a| a == "-m").and_then(|i| argv.get(i + 1)).map(|s| s.as_str())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

/// `~/.local/lib/pythonX.Y/site-packages/<pacote>` com versões diferentes da do interpretador:
/// é o que sobra depois de o Python do sistema ser atualizado.
fn orphaned_user_packages(package: &str, current_minor: &str) -> Vec<String> {
    let Some(home) = home() else { return vec![] };
    let base = home.join(".local/lib");
    let Ok(rd) = std::fs::read_dir(base) else { return vec![] };
    let mut v: Vec<String> = rd
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_prefix("python")).map(String::from))
        .filter(|ver| ver != current_minor && home.join(format!(".local/lib/python{ver}/site-packages/{package}")).exists())
        .collect();
    v.sort();
    v
}

fn diagnose_python_module(exe: &str, module: &str, out: &mut Vec<Problem>) {
    let code = format!("import {module}");
    match run_capture(exe, &["-c", &code], Duration::from_secs(20)) {
        Some((true, _)) => {}
        Some((false, text)) => {
            let pkg = pip_package(module);
            let ver = run_capture(exe, &["-c", "import sys;print('%d.%d'%sys.version_info[:2])"], Duration::from_secs(10))
                .filter(|(ok, _)| *ok)
                .map(|(_, v)| v.trim().to_string());
            let orphans = ver.as_deref().map(|v| orphaned_user_packages(pkg, v)).unwrap_or_default();
            if let (false, Some(v)) = (orphans.is_empty(), ver.as_deref()) {
                problem_orphan(out, exe, pkg, &orphans, v);
            } else {
                out.push(problem(
                    "module_missing",
                    format!("o Python `{exe}` não consegue importar `{module}` ({})", last_line(&text)),
                    Some(format!("{exe} -m pip install --user {pkg}")),
                ));
            }
        }
        None => out.push(problem("exe_unrunnable", format!("não foi possível executar `{exe}` (ou demorou demais)"), None)),
    }
}

fn problem_orphan(out: &mut Vec<Problem>, exe: &str, pkg: &str, old: &[String], current: &str) {
    out.push(problem(
        "pkg_orphaned",
        format!(
            "`{pkg}` está instalado para o Python {} (em ~/.local/lib), mas o interpretador atual é o {current}: a atualização do Python deixou os pacotes do usuário invisíveis",
            old.join(", ")
        ),
        Some(format!("{exe} -m pip install --user jupyter {pkg}")),
    ));
}

fn diagnose_r(exe: &str, out: &mut Vec<Problem>) {
    let probe = "quit(status = if (requireNamespace('IRkernel', quietly = TRUE)) 0 else 1)";
    match run_capture(exe, &["--slave", "-e", probe], Duration::from_secs(30)) {
        Some((true, _)) => {}
        Some((false, _)) => out.push(problem(
            "module_missing",
            "o pacote R `IRkernel` não está instalado",
            Some(format!("{exe} -e \"install.packages('IRkernel'); IRkernel::installspec()\"")),
        )),
        None => out.push(problem("exe_unrunnable", format!("não foi possível executar `{exe}` (ou demorou demais)"), None)),
    }
}

fn install_hint(language: &str) -> Option<String> {
    Some(match language {
        "julia" => "julia -e 'using Pkg; Pkg.add(\"IJulia\"); using IJulia; installkernel(\"Julia\")'  (instale/atualize o Julia com `juliaup` se o `julia` não existir)".into(),
        "python" => "python3 -m pip install --user ipykernel && python3 -m ipykernel install --user".into(),
        "r" => "R -e \"install.packages('IRkernel'); IRkernel::installspec()\"".into(),
        "octave" => "python3 -m pip install --user octave_kernel  (e instale o GNU Octave)".into(),
        _ => return None,
    })
}

/// Diagnostica um kernelspec. Executa processos (rápidos, com prazo): chame fora da thread da interface.
pub fn diagnose_spec(spec: &KernelSpec) -> KernelDiagnosis {
    let mut problems = vec![];
    let exe = spec.argv[0].as_str();
    if !spec.is_available() {
        problems.push(problem(
            "exe_missing",
            format!("o executável `{exe}` do kernelspec não existe mais (a linguagem foi atualizada, movida ou removida)"),
            install_hint(&spec.language).or_else(|| Some(format!("reinstale o kernel '{}' ou remova a pasta {}", spec.name, spec.resource_dir.display()))),
        ));
    } else if let Some(m) = python_module(&spec.argv) {
        diagnose_python_module(exe, m, &mut problems);
    } else if spec.language == "r" && spec.argv.iter().any(|a| a.contains("IRkernel")) {
        diagnose_r(exe, &mut problems);
    } else if cfg!(unix) && spec.language == "julia" {
        if let Some((false, t)) = run_capture(exe, &["--version"], Duration::from_secs(20)) {
            problems.push(problem("exe_unrunnable", format!("`{exe} --version` falhou: {}", last_line(&t)), install_hint("julia")));
        }
    }
    KernelDiagnosis { ok: problems.is_empty(), name: spec.name.clone(), display_name: spec.display_name.clone(), language: spec.language.clone(), problems }
}

/// Problemas do ambiente em geral. `jupyter` não é necessário para EXECUTAR (a IDE fala o protocolo direto),
/// mas é o que instala kernelspecs; quebrado, o usuário não consegue registrar kernels.
fn diagnose_global(specs: &[KernelSpec]) -> Vec<Problem> {
    let mut out = vec![];
    if specs.is_empty() {
        out.push(problem(
            "no_kernelspecs",
            "nenhum kernelspec do Jupyter foi encontrado nos diretórios de busca",
            Some("python3 -m pip install --user jupyter ipykernel && python3 -m ipykernel install --user".into()),
        ));
    }
    if let Some((false, t)) = run_capture("jupyter", &["kernelspec", "list"], Duration::from_secs(20)) {
        out.push(problem(
            "jupyter_broken",
            format!("o comando `jupyter` existe mas falha ({}); instalar novos kernels pode não funcionar", last_line(&t)),
            Some("python3 -m pip install --user --force-reinstall jupyter_core jupyter_client".into()),
        ));
    }
    out
}

/// Diagnóstico completo do ambiente.
pub fn diagnose(specs: &[KernelSpec]) -> DiagnosticReport {
    // os kernels são independentes: diagnostica em paralelo para a tela não esperar a soma dos prazos
    let kernels = std::thread::scope(|sc| {
        let hs: Vec<_> = specs.iter().map(|s| sc.spawn(move || diagnose_spec(s))).collect();
        hs.into_iter().filter_map(|h| h.join().ok()).collect()
    });
    DiagnosticReport {
        kernels,
        global: diagnose_global(specs),
        search_dirs: search_dirs().iter().map(|p| p.display().to_string()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(argv: &[&str], language: &str) -> KernelSpec {
        KernelSpec {
            name: "t".into(),
            display_name: "T".into(),
            language: language.into(),
            argv: argv.iter().map(|s| s.to_string()).collect(),
            env: Default::default(),
            interrupt_mode: Default::default(),
            resource_dir: "/tmp/t".into(),
        }
    }

    #[test]
    fn executavel_ausente_diz_o_motivo_e_o_comando() {
        let d = diagnose_spec(&spec(&["/nao/existe/julia-1.0", "-i", "{connection_file}"], "julia"));
        assert!(!d.ok);
        assert_eq!(d.problems[0].code, "exe_missing");
        assert!(d.problems[0].fix.as_deref().unwrap().contains("IJulia"));
    }

    #[test]
    fn python_sem_o_modulo_aponta_o_pip() {
        let py = ["python3", "python"].into_iter().find(|p| run_capture(p, &["-c", "pass"], Duration::from_secs(10)).is_some());
        let Some(py) = py else { return };
        let d = diagnose_spec(&spec(&[py, "-m", "modulo_que_nao_existe_xyz", "-f", "{connection_file}"], "python"));
        assert_eq!(d.problems[0].code, "module_missing", "{d:?}");
        assert!(d.problems[0].fix.as_deref().unwrap().contains("pip install"));
    }

    #[test]
    fn python_com_o_modulo_presente_esta_ok() {
        let py = ["python3", "python"].into_iter().find(|p| run_capture(p, &["-c", "pass"], Duration::from_secs(10)).is_some());
        let Some(py) = py else { return };
        let d = diagnose_spec(&spec(&[py, "-m", "json.tool"], "python"));
        assert!(d.ok, "{d:?}");
    }

    #[test]
    fn sem_kernelspecs_e_um_problema_global() {
        assert!(diagnose_global(&[]).iter().any(|p| p.code == "no_kernelspecs"));
    }

    #[test]
    fn nome_do_pacote_pip() {
        assert_eq!(pip_package("ipykernel_launcher"), "ipykernel");
        assert_eq!(pip_package("sage.repl.ipython_kernel"), "sage");
    }

    #[test]
    fn prazo_estourado_nao_trava() {
        let t0 = Instant::now();
        assert!(run_capture("sleep", &["5"], Duration::from_millis(200)).is_none());
        assert!(t0.elapsed() < Duration::from_secs(2));
    }
}
