// SPDX-License-Identifier: AGPL-3.0-or-later
//! `-batch "código"`: executa um comando sem abrir janela e sai, como `matlab -batch`.
//!
//! O comando vai para o kernel da linguagem pedida (`-lang python|julia|r`; sem ela, Python) e a
//! saída do programa aparece no terminal tal como sairia na Command Window. Se houver `-logfile`,
//! a mesma saída é copiada para esse arquivo.
//!
//! Códigos de saída: 0 correu sem erro, 1 o kernel devolveu erro, 2 não há kernel para a
//! linguagem, 3 o kernel não iniciou, 4 o tempo acabou.

use crate::kernel::{strip_ansi, Bridge, UiEvent};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// Escrita da saída: terminal e, quando pedido, um arquivo (`-logfile`).
struct Out {
    file: Option<std::fs::File>,
}

impl Out {
    fn new(path: Option<&Path>) -> Out {
        let file = path.and_then(|p| match std::fs::File::create(p) {
            Ok(file) => Some(file),
            Err(error) => {
                eprintln!("não consegui escrever o -logfile {}: {error}", p.display());
                None
            }
        });
        Out { file }
    }

    fn text(&mut self, text: &str, err: bool) {
        if err {
            eprint!("{text}");
            let _ = std::io::stderr().flush();
        } else {
            print!("{text}");
            let _ = std::io::stdout().flush();
        }
        if let Some(file) = self.file.as_mut() {
            let _ = file.write_all(text.as_bytes());
            let _ = file.flush();
        }
    }

    fn line(&mut self, text: &str, err: bool) {
        let mut out = String::with_capacity(text.len() + 1);
        out.push_str(text);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        self.text(&out, err);
    }
}

/// Escolhe o kernel: a linguagem pedida; sem ela, Python; sem Python, o primeiro que existir.
fn choose<'a>(kernels: &'a [host_core::KernelInfo], lang: Option<&str>) -> Option<&'a host_core::KernelInfo> {
    let usable: Vec<&host_core::KernelInfo> = kernels.iter().filter(|k| k.available).collect();
    match lang {
        Some(wanted) => {
            let wanted = if wanted.eq_ignore_ascii_case("rplot") { "r" } else { wanted };
            usable
                .iter()
                .copied()
                .find(|k| k.language.eq_ignore_ascii_case(wanted))
                .or_else(|| usable.iter().copied().find(|k| k.name.to_lowercase().contains(&wanted.to_lowercase())))
        }
        None => usable
            .iter()
            .copied()
            .find(|k| k.language.eq_ignore_ascii_case("python"))
            .or_else(|| usable.first().copied()),
    }
}

/// Espera um evento que satisfaça `pred`, até `secs` segundos.
fn wait_for(b: &Bridge, secs: u64, mut pred: impl FnMut(&UiEvent) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        match b.rx.recv_timeout(Duration::from_millis(200)) {
            Ok(ev) => {
                if pred(&ev) {
                    return true;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return false,
        }
    }
    false
}

pub fn run(lang: Option<&str>, folder: Option<&Path>, code: &str, logfile: Option<&Path>) -> i32 {
    let mut out = Out::new(logfile);
    if let Some(folder) = folder.filter(|p| p.is_dir()) {
        if let Err(error) = std::env::set_current_dir(folder) {
            eprintln!("não consegui entrar em {}: {error}", folder.display());
        }
    }

    let b = Bridge::new(egui::Context::default());
    b.startup();
    let mut kernels = Vec::new();
    if !wait_for(&b, 20, |ev| {
        if let UiEvent::Kernels(list) = ev {
            kernels = list.clone();
            true
        } else {
            false
        }
    }) {
        eprintln!("não consegui listar os kernels Jupyter");
        b.shutdown_all();
        return 2;
    }
    let Some(kernel) = choose(&kernels, lang) else {
        eprintln!(
            "nenhum kernel disponível para {}",
            lang.unwrap_or("python")
        );
        b.shutdown_all();
        return 2;
    };

    let name = kernel.name.clone();
    b.start(&name);
    let mut started = false;
    wait_for(&b, 120, |ev| {
        if let UiEvent::Started { result, .. } = ev {
            started = result.is_ok();
            if let Err(error) = result {
                eprintln!("o kernel {name} não iniciou: {error}");
            }
            true
        } else {
            false
        }
    });
    if !started {
        b.shutdown_all();
        return 3;
    }

    let run_id = "batch-1".to_string();
    b.execute(&name, code, run_id.clone());
    let mut status = String::from("ok");
    let mut failed = false;
    let mut finished = false;
    // O mesmo texto chega duas vezes (pelo iopub e dentro do resultado final): imprime-se só uma.
    let mut saw_result = false;
    let mut saw_stderr = false;
    let deadline = Instant::now() + Duration::from_secs(600);
    while Instant::now() < deadline {
        let ev = match b.rx.recv_timeout(Duration::from_millis(200)) {
            Ok(ev) => ev,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        match ev {
            UiEvent::Iopub { msg_type, parent, content, .. } if parent.as_deref() == Some(run_id.as_str()) => {
                match msg_type.as_str() {
                    "stream" => {
                        let err = content["name"].as_str() == Some("stderr");
                        saw_stderr |= err;
                        out.text(&strip_ansi(content["text"].as_str().unwrap_or_default()), err);
                    }
                    "execute_result" | "display_data" | "update_display_data" => {
                        if let Some(text) = content["data"]["text/plain"].as_str().filter(|t| !t.is_empty()) {
                            saw_result = true;
                            out.line(&strip_ansi(text), false);
                        } else if content["data"].get("text/html").is_some() || content["data"].get("image/svg+xml").is_some() {
                            out.line("(saída HTML/SVG: não é mostrada em -batch)", false);
                        } else if content["data"].get("image/png").is_some() {
                            out.line("(figura: não é mostrada em -batch)", false);
                        }
                    }
                    "error" => {
                        failed = true;
                        let traceback: Vec<String> = content["traceback"]
                            .as_array()
                            .map(|list| list.iter().filter_map(|v| v.as_str()).map(strip_ansi).collect())
                            .unwrap_or_default();
                        if traceback.is_empty() {
                            out.line(
                                &format!(
                                    "{}: {}",
                                    content["ename"].as_str().unwrap_or("erro"),
                                    content["evalue"].as_str().unwrap_or_default()
                                ),
                                true,
                            );
                        } else {
                            for line in traceback {
                                out.line(&line, true);
                            }
                        }
                    }
                    _ => {}
                }
            }
            UiEvent::ExecDone { result, run_id: done, .. } if done == run_id => {
                match result {
                    Ok(result) => {
                        status = result.status.clone();
                        if !saw_stderr && !result.stderr.is_empty() {
                            out.line(&strip_ansi(&result.stderr), true);
                        }
                        if !saw_result {
                            if let Some(text) = result.result_text.as_deref().filter(|t| !t.is_empty()) {
                                out.line(&strip_ansi(text), false);
                            }
                        }
                        if let Some(error) = &result.error {
                            failed = true;
                            if error.traceback.is_empty() {
                                out.line(&format!("{}: {}", error.ename, error.evalue), true);
                            }
                        }
                    }
                    Err(error) => {
                        failed = true;
                        out.line(&format!("erro ao executar: {error}"), true);
                    }
                }
                finished = true;
                break;
            }
            UiEvent::InputRequest { .. } => {
                out.line("(pedido de entrada interativa: não há teclado em -batch)", true);
                failed = true;
            }
            _ => {}
        }
    }
    b.shutdown_all();
    if !finished {
        eprintln!("o comando não terminou em 10 minutos");
        return 4;
    }
    if failed || status != "ok" { 1 } else { 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, language: &str, available: bool) -> host_core::KernelInfo {
        host_core::KernelInfo {
            name: name.into(),
            display_name: name.into(),
            language: language.into(),
            available,
            running: false,
        }
    }

    #[test]
    fn sem_linguagem_escolhe_python() {
        let kernels = [info("julia", "julia", true), info("python3", "python", true)];
        assert_eq!(choose(&kernels, None).map(|k| k.name.as_str()), Some("python3"));
    }

    #[test]
    fn a_linguagem_pedida_ganha_ao_python() {
        let kernels = [info("python3", "python", true), info("ir", "r", true)];
        assert_eq!(choose(&kernels, Some("r")).map(|k| k.name.as_str()), Some("ir"));
    }

    #[test]
    fn linguagem_pedida_sem_kernel_disponivel_nao_cai_para_outra() {
        // Pedir Python e só haver R tem de falhar (sair com 2), não correr R em silêncio.
        let kernels = [info("python3", "python", false), info("ir", "r", true)];
        assert_eq!(choose(&kernels, Some("python")).map(|k| k.name.as_str()), None);
    }

    #[test]
    fn a_saida_acaba_sempre_em_nova_linha() {
        let dir = std::env::temp_dir().join(format!("matcraft-batch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log.txt");
        let mut out = Out::new(Some(&path));
        out.line("sem fim de linha", false);
        out.line("com fim de linha\n", false);
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, "sem fim de linha\ncom fim de linha\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
