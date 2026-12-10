// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tarefas de casa do MATCraft.
//!
//! Sem dependências de propósito: os portões do port têm de rodar com `cargo run -p xtask`
//! numa árvore recém-clonada, sem baixar nada, e sem competir por memória com o build do app.
//!
//!   cargo xtask check-lockfile     # o egui e o winit vêm todos do mesmo fork?
//!   cargo xtask hygiene            # contadores do §7 do docs/port/PLAN.md
//!   cargo xtask screens --states docs/port/states/chrome.json
//!   cargo xtask help

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const FORK_EGUI: &str = "github.com/storytold/egui";
const FORK_WINIT: &str = "github.com/storytold/winit";

/// Pacotes que o fork do egui substitui. Um deles vindo de crates.io com outro vindo do fork
/// dá dois `Tokens`/`Ui` incompatíveis: é o estado que este portão recusa.
const EGUI_PACKAGES: &[&str] = &[
    "egui",
    "eframe",
    "egui-winit",
    "egui_glow",
    "egui-wgpu",
    "egui_kittest",
    "epaint",
    "emath",
    "ecolor",
    "epaint_default_fonts",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("help");
    let root = workspace_root();

    let result = match command {
        "check-lockfile" => check_lockfile(&root),
        "hygiene" => hygiene(&root),
        "screens" => screens(&args),
        "help" | "--help" | "-h" => {
            help();
            Ok(())
        }
        other => Err(format!("comando desconhecido: {other}")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("xtask: {message}");
            ExitCode::FAILURE
        }
    }
}

fn help() {
    println!(
        "xtask — tarefas de casa do MATCraft\n\
         \n\
         check-lockfile   confere a origem do egui/winit no Cargo.lock (todas do fork ou todas de crates.io)\n\
         hygiene          conta os resíduos do port (cor literal, janela egui, Key::, unsafe, use super::*)\n\
         screens          captura os estados de docs/port/states/*.json (exige a tarefa P0.5)\n\
         help             esta mensagem"
    );
}

fn workspace_root() -> PathBuf {
    // `cargo run -p xtask` roda com o diretório do workspace como cwd.
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

// ───────────────────────────── check-lockfile ─────────────────────────────

fn check_lockfile(root: &Path) -> Result<(), String> {
    let path = root.join("Cargo.lock");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;

    // Cada bloco `[[package]]` do lock é simples o bastante para ler linhas.
    let mut names = vec![];
    let mut sources: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            current = None;
            continue;
        }
        if let Some(rest) = line.strip_prefix("name = ") {
            let name = rest.trim_matches('"').to_string();
            current = Some(name.clone());
            names.push(name);
            continue;
        }
        // `source = "git+https://github.com/storytold/egui?rev=…#rev"` ou ausente (pacote local)
        if let Some(rest) = line.strip_prefix("source = ") {
            let source = rest.trim_matches('"').to_string();
            if let Some(name) = &current {
                sources
                    .entry(name.clone())
                    .and_modify(|slot| *slot = Some(source.clone()))
                    .or_insert(Some(source));
            }
        }
    }

    let mut from_fork = vec![];
    let mut from_registry = vec![];
    let mut missing = vec![];
    for package in EGUI_PACKAGES.iter().chain(["winit"].iter()) {
        match sources.get(*package) {
            None => missing.push(*package),
            Some(Some(source)) => {
                let fork = source.contains(FORK_EGUI) || source.contains(FORK_WINIT);
                if fork {
                    from_fork.push((*package, source.clone()));
                } else {
                    from_registry.push((*package, source.clone()));
                }
            }
            Some(None) => missing.push(*package),
        }
    }

    println!("check-lockfile: {} pacotes no lock", names.len());
    for (name, source) in &from_fork {
        println!("  fork    {name:<20} {source}");
    }
    for (name, source) in &from_registry {
        println!("  registry{name:<19} {source}");
    }
    for name in &missing {
        println!("  ausente {name}");
    }

    if !from_fork.is_empty() && !from_registry.is_empty() {
        return Err(format!(
            "estado misturado: {} pacote(s) do fork e {} de crates.io — dois egui no mesmo build. \
             Acerte o [patch.crates-io] inteiro (P0.2).",
            from_fork.len(),
            from_registry.len()
        ));
    }
    if from_fork.is_empty() {
        println!("check-lockfile: egui/winit ainda vêm de crates.io (esperado antes da P0.2)");
    } else {
        println!("check-lockfile: tudo do fork ({})", from_fork.len());
    }
    if !missing.is_empty() {
        println!("check-lockfile: aviso — {} pacote(s) não estão no lock ainda", missing.len());
    }
    Ok(())
}

// ───────────────────────────── hygiene ─────────────────────────────

/// Contadores do §7 do PLAN. O número é o sinal: o port só termina quando eles zeram
/// (fora dos `app-only` justificados no MAP).
fn hygiene(root: &Path) -> Result<(), String> {
    let src = root.join("src");
    if !src.is_dir() {
        return Err(format!("rode dentro de app/ ({} não existe)", src.display()));
    }

    let patterns: &[(&str, &str)] = &[
        ("cor literal", "Color32::from_rgb"),
        ("janela egui", "egui::Window::new"),
        ("tecla solta", "Key::"),
        ("unsafe", "unsafe"),
        ("import coringa", "use super::*"),
        ("todo!/unimplemented!", "todo!("),
    ];

    let mut counts: Vec<(&str, usize)> = patterns.iter().map(|(label, _)| (*label, 0)).collect();
    let mut files = 0usize;

    for entry in walk(&src)? {
        let Ok(text) = std::fs::read_to_string(&entry) else { continue };
        files += 1;
        for (slot, (_, needle)) in counts.iter_mut().zip(patterns) {
            slot.1 += text.matches(needle).count();
        }
    }

    println!("hygiene: {files} arquivos .rs em src/");
    for (label, count) in &counts {
        println!("  {label:<22} {count}");
    }

    for legacy in ["src/dock.rs", "src/icons.rs", "src/widgets.rs", "src/look.rs", "src/shot.rs"] {
        let path = root.join(legacy);
        println!(
            "  {:<22} {}",
            legacy,
            if path.exists() { "existe" } else { "deletado" }
        );
    }
    Ok(())
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = vec![];
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path)?);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(out)
}

// ───────────────────────────── screens ─────────────────────────────

fn screens(args: &[String]) -> Result<(), String> {
    let states = args
        .iter()
        .position(|arg| arg == "--states")
        .and_then(|index| args.get(index + 1));
    match states {
        Some(path) => Err(format!(
            "screens: {path} pedido, mas o canal de controle só existe depois da tarefa P0.5 \
             (craft-automation). Nada foi capturado."
        )),
        None => Err("screens: falta --states <arquivo.json>".into()),
    }
}
