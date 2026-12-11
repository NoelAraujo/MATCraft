// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tarefas de casa do MATCraft.
//!
//! Sem dependências de propósito: os portões do port têm de rodar com `cargo run -p xtask`
//! numa árvore recém-clonada, sem baixar nada, e sem competir por memória com o build do app.
//!
//!   cargo xtask check-lockfile     # o egui e o winit vêm todos do mesmo fork?
//!   cargo xtask hygiene            # contadores do §7 do docs/port/PLAN.md
//!   cargo xtask hygiene --baseline docs/port/hygiene.baseline.tsv
//!                                  # falha se algum contador subir acima da linha de base
//!   cargo xtask hygiene --baseline <arquivo> --update
//!                                  # reescreve a linha de base com os valores de agora
//!   cargo xtask screens --states docs/port/states/chrome.json
//!   cargo xtask lint               # o design lint do craft contra design-lint.baseline.toml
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
        "hygiene" => hygiene(&root, &args),
        "screens" => screens(&args),
        "lint" => lint(&root, &args[1..]),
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
         hygiene          conta os resíduos do port; com --baseline <arquivo> falha se algum subir\n\
                          (--update reescreve a linha de base)\n\
         screens          captura os estados de docs/port/states/*.json (exige a tarefa P0.5)\n\
         lint             roda o design lint do craft contra design-lint.baseline.toml\n\
                          (os argumentos extras vão para o craft-design-lint, ex.: --summary)\n\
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
///
/// Com `--baseline <arquivo>`, cada contador é comparado à linha de base e um valor **acima**
/// falha o portão; `--update` reescreve a linha de base. O baseline é o que impede uma área de
/// reintroduzir cor literal, `unsafe` ou `Key::` sem ninguém ver.
fn hygiene(root: &Path, args: &[String]) -> Result<(), String> {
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
        // `src/theme.rs` é o adaptador tokens → `Color32`: o `Palette::DEFAULT` guarda os valores
        // do tema para o primeiro quadro (o teste do módulo prova a igualdade com os tokens). É a
        // única exceção ao contador de cor literal; o resto do app pede o papel em `theme::*()`.
        let palette_file = entry.file_name().is_some_and(|name| name == "theme.rs");
        for (slot, (label, needle)) in counts.iter_mut().zip(patterns) {
            if palette_file && *label == "cor literal" {
                continue;
            }
            slot.1 += text.matches(needle).count();
        }
    }

    println!("hygiene: {files} arquivos .rs em src/");
    for (label, count) in &counts {
        println!("  {label:<22} {count}");
    }

    let mut legacy = Vec::new();
    for name in ["src/dock.rs", "src/icons.rs", "src/widgets.rs", "src/look.rs", "src/shot.rs"] {
        let exists = root.join(name).exists();
        println!("  {name:<22} {}", if exists { "existe" } else { "deletado" });
        legacy.push((name, exists));
    }

    let Some(baseline) = flag_value(args, "--baseline") else {
        return Ok(());
    };
    let path = PathBuf::from(&baseline);

    if args.iter().any(|arg| arg == "--update") {
        write_baseline(&path, &counts, &legacy)?;
        println!("hygiene: linha de base escrita em {baseline}");
        return Ok(());
    }

    let rows = read_baseline(&path)?;
    let mut regressions = Vec::new();
    for (label, count) in &counts {
        match rows.get(*label) {
            Some(before) if count > before => {
                regressions.push(format!("{label}: {before} -> {count} (subiu {})", count - before));
            }
            Some(_) => {}
            None => regressions.push(format!("{label}: sem linha na base (agora {count})")),
        }
    }
    for (name, exists) in &legacy {
        if *exists && rows.get(*name) == Some(&0) {
            regressions.push(format!("{name}: a base diz que foi deletado, mas ele existe"));
        }
    }

    if regressions.is_empty() {
        println!("hygiene: dentro da linha de base ({baseline})");
        return Ok(());
    }
    for line in &regressions {
        eprintln!("hygiene: regressão — {line}");
    }
    Err(format!("{} contador(es) acima da linha de base", regressions.len()))
}

/// O valor de `--flag <valor>`, se o par existir.
fn flag_value(args: &[String], flag: &str) -> Option<String> {
    args.iter().position(|arg| arg == flag).and_then(|index| args.get(index + 1)).cloned()
}

/// A linha de base como `nome<TAB>valor` (contadores e "1/0" para os arquivos legados).
fn read_baseline(path: &Path) -> Result<BTreeMap<String, usize>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut rows = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, value)) = line.split_once('\t') else {
            return Err(format!("{}:{}: falta o TAB", path.display(), index + 1));
        };
        let value: usize = value
            .trim()
            .parse()
            .map_err(|_| format!("{}:{}: valor não numérico", path.display(), index + 1))?;
        rows.insert(name.to_string(), value);
    }
    Ok(rows)
}

fn write_baseline(path: &Path, counts: &[(&str, usize)], legacy: &[(&str, bool)]) -> Result<(), String> {
    let mut text = String::from("# Contadores do docs/port/PLAN.md §7 na forma `nome<TAB>valor`.\n");
    text.push_str("# `cargo xtask hygiene --baseline <este arquivo>` falha se algum contador subir.\n");
    text.push_str("# Regere com: cargo xtask hygiene --baseline <este arquivo> --update\n");
    for (label, count) in counts {
        text.push_str(&format!("{label}\t{count}\n"));
    }
    for (name, exists) in legacy {
        text.push_str(&format!("{name}\t{}\n", usize::from(*exists)));
    }
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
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
        .and_then(|index| args.get(index + 1))
        .ok_or("screens: falta --states <arquivo.json>")?;
    if !std::path::Path::new(states).is_file() {
        return Err(format!("screens: {states} não existe"));
    }
    // A captura é o teste de integração `screens` (abre uma janela de verdade): o xtask só o
    // conduz, para não haver um segundo caminho que abre o app por conta própria.
    let prefix = args
        .iter()
        .position(|arg| arg == "--prefix")
        .and_then(|index| args.get(index + 1))
        .map_or("old", String::as_str);
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("screens: sem pasta do app")?;
    eprintln!("screens: {states} (prefixo {prefix}) — abre a janela do app");
    let status = std::process::Command::new("cargo")
        .current_dir(manifest)
        .args(["test", "--test", "screens", "--", "--ignored", "--nocapture"])
        .env("MATCRAFT_SHOT_PREFIX", prefix)
        .status()
        .map_err(|error| format!("screens: não consegui correr o cargo: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("screens: o teste de captura falhou ({status})"))
    }
}

// ───────────────────────────── lint ─────────────────────────────

/// O rev do craft-libs em `app/Cargo.toml` (`craft = { git = ".../craft-libs", rev = … }`).
/// O design lint é uma ferramenta do framework, não dependência do app, então este é o único
/// lugar onde a versão aparece: ao repinar o craft, repine este número.
const DESIGN_LINT_REV: &str = "bd743607618fb75dd502b546b4d5a57db2c40887";

/// `cargo xtask lint [args…]` — o design lint do craft contra `design-lint.baseline.toml`.
///
/// O app não tem o `craft-design-lint` como dependência (ele depende de `syn`): o xtask acha o
/// binário do craft-libs e o conduz. Os argumentos extras vão para o binário (`--summary`, …);
/// `--config`/`--baseline` são fixos para ninguém rodar o portão errado sem ver.
fn lint(root: &Path, extra: &[String]) -> Result<(), String> {
    let app = app_dir(root)?;
    let config = app.join("design-lint.toml");
    let baseline = app.join("design-lint.baseline.toml");
    if !baseline.is_file() {
        return Err(format!(
            "lint: {} não existe — regenere com `craft-design-lint check --config {} --write-baseline {}`",
            baseline.display(),
            config.display(),
            baseline.display()
        ));
    }

    let binary = design_lint_binary()?;
    // Equivale, da raiz do repo, a `craft-design-lint check --config app/design-lint.toml
    // --baseline app/design-lint.baseline.toml`. As duas pontas vão absolutas e o comando roda
    // de app/, então funciona de qualquer diretório (o root do lint é a pasta do config).
    println!(
        "lint: {} check --config {} --baseline {}",
        binary.display(),
        config.display(),
        baseline.display()
    );
    let status = std::process::Command::new(&binary)
        .current_dir(&app)
        .args(["check", "--config"])
        .arg(&config)
        .arg("--baseline")
        .arg(&baseline)
        .args(extra)
        .status()
        .map_err(|error| format!("lint: não consegui correr {}: {error}", binary.display()))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("lint: o design lint falhou ({status})"))
    }
}

/// A pasta do app (a que tem o `design-lint.toml`): o cwd ou um `app/` abaixo dele.
fn app_dir(root: &Path) -> Result<PathBuf, String> {
    if root.join("design-lint.toml").is_file() {
        return Ok(root.to_path_buf());
    }
    if root.join("app").join("design-lint.toml").is_file() {
        return Ok(root.join("app"));
    }
    Err(format!(
        "lint: design-lint.toml não encontrado em {} nem em {}/app — rode de app/ (`cargo run -p xtask -- lint`)",
        root.display(),
        root.display()
    ))
}

/// O binário do `craft-design-lint`, nesta ordem: `$CRAFT_DESIGN_LINT` e um passeio por
/// `~/.cargo/git/checkouts/craft-libs-*`.
fn design_lint_binary() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("CRAFT_DESIGN_LINT") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "lint: CRAFT_DESIGN_LINT aponta para {} — que não existe; aponte para o binário ou desfaça a variável",
            path.display()
        ));
    }

    if let Some(found) = checkout_binaries().first() {
        return Ok(found.clone());
    }

    Err(format!(
        "lint: não achei o craft-design-lint. Compile-o do craft-libs pinado (rev {DESIGN_LINT_REV}):\n  \
         cargo build --manifest-path <craft-libs>/Cargo.toml -p craft-design-lint\n  \
         # ou aponte o binário: CRAFT_DESIGN_LINT=<caminho>/craft-design-lint cargo xtask lint\n  \
         procurei em $CRAFT_DESIGN_LINT e \
         ~/.cargo/git/checkouts/craft-libs-*/**/target/*/craft-design-lint"
    ))
}

/// Os binários deixados pelos checkouts do cargo: `craft-libs-<hash>/<rev>/target/<perfil>/`.
/// O mais recente vem primeiro — é o que um build do craft-libs acabou de deixar.
fn checkout_binaries() -> Vec<PathBuf> {
    let Some(home) = home_dir() else { return Vec::new() };
    let checkouts = home.join(".cargo").join("git").join("checkouts");
    let Ok(entries) = std::fs::read_dir(&checkouts) else { return Vec::new() };

    let mut found = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("craft-libs-") {
            continue;
        }
        let Ok(revisions) = std::fs::read_dir(entry.path()) else { continue };
        for revision in revisions.flatten() {
            let Ok(profiles) = std::fs::read_dir(revision.path().join("target")) else { continue };
            for profile in profiles.flatten() {
                let candidate = profile.path().join("craft-design-lint");
                if candidate.is_file() {
                    found.push(candidate);
                }
            }
        }
    }
    found.sort_by(|a, b| modified(b).cmp(&modified(a)));
    found
}

fn modified(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}
