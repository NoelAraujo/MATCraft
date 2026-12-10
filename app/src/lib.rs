// SPDX-License-Identifier: AGPL-3.0-or-later
//! MATCraft: interface compartilhada no estilo MATLAB sobre kernels Jupyter.
//! O binário desktop chama `run_desktop`. O navegador chama `web::WebHandle::start`.
// A interface é a mesma nos dois alvos, mas há trechos que só o desktop usa (lote, capturas,
// PTY). Enquanto eles existirem, o wasm continua sem o aviso de código não usado.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

mod app;
mod app_env;
#[cfg(not(target_arch = "wasm32"))]
mod batch;
mod chart;
mod commands;
mod console;
mod craft_runtime;
pub(crate) use craft_runtime::tr;
#[allow(dead_code)]
mod dock;
mod dockmodel;
mod editor;
mod figure;
mod icons;
#[cfg(all(not(target_arch = "wasm32"), target_os = "linux"))]
mod interactive;
mod kernel;
mod lang;
#[cfg(not(target_arch = "wasm32"))]
mod look;
mod platform;
mod repl;
// log de diagnóstico dos gráficos: as chamadas `plog!` ficam comentadas no código e se reativam tirando o `// `
#[allow(dead_code)]
mod png;
mod plotlog;
#[cfg(not(target_arch = "wasm32"))]
mod selftest;
#[cfg(not(target_arch = "wasm32"))]
pub mod serve;
mod session;
#[cfg(not(target_arch = "wasm32"))]
mod shot;
mod terminal;
mod theme;
mod wake;
mod widgets;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
use getrandom as _;

/// Roda um passo de egui em teste e descarta as texturas com `clear`.
///
/// O fork 0.37 (P0.2) passou a entrar em pânico quando um `TexturesDelta` é descartado sem
/// ser aplicado. Num teste headless ninguém aplica texturas, então todo passo de teste passa
/// por aqui.
#[cfg(test)]
pub(crate) fn test_run_frame(
    ctx: &egui::Context,
    input: egui::RawInput,
    run: impl FnMut(&mut egui::Ui),
) -> egui::FullOutput {
    let mut output = ctx.run_ui(input, run);
    output.textures_delta.clear();
    output
}

/// Opções de inicialização no estilo do lançador do MATLAB (`-sd pasta`, `-r comando`, `-batch comando`,
/// `-logfile arquivo`, `-lang linguagem`).
#[derive(Default)]
pub struct Startup {
    pub folder: Option<std::path::PathBuf>,
    pub run: Option<String>,
    /// `-batch`: corre um comando, mostra a saída no terminal e sai (sem janela).
    pub batch: Option<String>,
    /// `-lang`: a linguagem do kernel para `-batch` (python, julia, r).
    pub lang: Option<String>,
    /// `-logfile`: cópia da Command Window (ou da saída de `-batch`) para este arquivo.
    pub logfile: Option<std::path::PathBuf>,
}

static STARTUP: std::sync::OnceLock<Startup> = std::sync::OnceLock::new();

pub fn startup() -> &'static Startup {
    STARTUP.get_or_init(Startup::default)
}

fn parse_startup(args: &[String]) -> Startup {
    let mut s = Startup::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-sd" => {
                s.folder = args.get(i + 1).map(std::path::PathBuf::from);
                i += 1;
            }
            "-r" => {
                s.run = args.get(i + 1).cloned().filter(|c| !c.trim().is_empty());
                i += 1;
            }
            "-batch" => {
                s.batch = args.get(i + 1).cloned().filter(|c| !c.trim().is_empty());
                i += 1;
            }
            "-lang" => {
                s.lang = args.get(i + 1).cloned().filter(|c| !c.trim().is_empty());
                i += 1;
            }
            "-logfile" => {
                s.logfile = args.get(i + 1).cloned().filter(|c| !c.trim().is_empty()).map(std::path::PathBuf::from);
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    s
}

#[cfg(not(target_arch = "wasm32"))]
fn selftest_exit_code(args: &[String]) -> Option<i32> {
    let index = args.iter().position(|arg| arg == "--selftest")?;
    let mode = args.get(index + 1).map(String::as_str).unwrap_or("python");

    Some(match mode {
        "chart" => selftest::chart(),
        "figure" => selftest::figure(),
        #[cfg(target_os = "linux")]
        "xshot" => match interactive::capture_window(args.get(index + 2).map(String::as_str).unwrap_or("Figures"), args.get(index + 3).map(String::as_str).unwrap_or("xshot.png")) {
            Ok(()) => 0,
            Err(e) => {
                println!("xshot: {e}");
                1
            }
        },
        "kfigure" => selftest::kernel_figure(),
        "plotly" => selftest::plotly(args.get(index + 2).map(String::as_str)),
        "shot" => shot::shot(args.get(index + 2).map(String::as_str).unwrap_or("shots/now.png")),
        "look" => look::run(args.get(index + 2).map(String::as_str).unwrap_or("shots/now.png")),
        other => selftest::run(other),
    })
}

fn screenshot_path(args: &[String]) -> Option<std::path::PathBuf> {
    let index = args.iter().position(|arg| arg == "--screenshot")?;
    Some(std::path::PathBuf::from(
        args.get(index + 1).cloned().unwrap_or_else(|| "screenshot.png".into()),
    ))
}

/// `--install-plots`: instala o matplotlib numa pasta do próprio app e diz ao kernel para a usar.
/// Não mexe no Python do sistema: fica tudo em `target/debug/kernel-runtime/pylibs`.
#[cfg(not(target_arch = "wasm32"))]
fn install_plots() -> i32 {
    let libs = kernel_core::sandbox::pylibs_dir();
    if libs.is_dir() && libs.join("matplotlib").is_dir() {
        println!("matplotlib já está em {}", libs.display());
        return 0;
    }
    println!("A instalar matplotlib em {} (pode demorar um minuto)…", libs.display());
    let _ = std::fs::create_dir_all(&libs);
    let mut cmd = kernel_core::sandbox::std_command("python3");
    let out = cmd
        .arg("-m")
        .arg("pip")
        .arg("install")
        .arg("--quiet")
        .arg("--disable-pip-version-check")
        .arg("--target")
        .arg(&libs)
        .arg("matplotlib")
        .output();
    match out {
        Ok(o) if o.status.success() => {
            println!("pronto: matplotlib em {}", libs.display());
            0
        }
        Ok(o) => {
            println!("pip falhou ({}):\n{}", o.status, String::from_utf8_lossy(&o.stderr));
            1
        }
        Err(e) => {
            println!("não consegui correr o pip: {e}");
            1
        }
    }
}

/// Janela nativa. O `src/main.rs` só encaminha para cá.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_desktop() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let _ = STARTUP.set(parse_startup(&args));
    if args.iter().any(|a| a == "--install-plots") {
        std::process::exit(install_plots());
    }
    if let Some(code) = selftest_exit_code(&args) {
        std::process::exit(code);
    }
    install_panic_log();
    if let Err(error) = crate::platform::migrate_config() {
        eprintln!("MATCraft: falha ao importar as configurações anteriores: {error}");
    }
    let startup = startup();
    if let Some(code) = startup.batch.clone() {
        std::process::exit(batch::run(
            startup.lang.as_deref(),
            startup.folder.as_deref(),
            &code,
            startup.logfile.as_deref(),
        ));
    }
    let screenshot = screenshot_path(&args);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(crate::app_env::var("MATCRAFT_WINDOW_TITLE").unwrap_or_else(|_| "MATCraft".to_string()))
        .with_inner_size([1440.0, 880.0])
        .with_min_inner_size([640.0, 560.0])
        .with_app_id("matcraft");
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    } else if crate::app_env::var_os("MATCRAFT_LAYOUT").is_none() {
        viewport = app::restore_desktop_window(viewport);
    }
    // On Wayland, a synchronized EGL swap can hold the UI thread while
    // the compositor throttles one of our native windows.
    let wayland = cfg!(target_os = "linux")
        && std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty());
    #[allow(unused_mut)]
    // O fork do egui (P0.2) tirou `vsync` de `NativeOptions`: o relógio é do runtime.
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    if wayland
        && std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
            desktop.split(':').any(|name| name.eq_ignore_ascii_case("GNOME"))
        })
        && std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty())
        && crate::app_env::var_os("MATCRAFT_NATIVE_WAYLAND").is_none()
    {
        // Mutter draws system decorations for XWayland windows.
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::x11::EventLoopBuilderExtX11;
            builder.with_x11();
        }));
    }
    #[cfg(target_os = "macos")]
    if screenshot.is_some() {
        options.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native("MATCraft", options, Box::new(move |cc| {
        let ctx = cc.egui_ctx.clone();
        let session = crate::platform::desktop_session(ctx);
        Ok(Box::new(app::MATCraft::new(cc, screenshot, session, crate::platform::Platform::new())))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        std::iter::once("matcraft")
            .chain(values.iter().copied())
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn parse_startup_preserves_folder_and_nonempty_command() {
        let startup = parse_startup(&args(&["-sd", "/tmp/work", "-r", "print(1)"]));
        assert_eq!(startup.folder, Some("/tmp/work".into()));
        assert_eq!(startup.run.as_deref(), Some("print(1)"));
    }

    #[test]
    fn parse_startup_ignores_empty_command() {
        let startup = parse_startup(&args(&["-r", "  "]));
        assert_eq!(startup.run, None);
    }

    #[test]
    fn parse_startup_reads_batch_language_and_logfile() {
        let startup = parse_startup(&args(&[
            "-batch",
            "print(6*7)",
            "-lang",
            "julia",
            "-logfile",
            "/tmp/sessao.log",
        ]));
        assert_eq!(startup.batch.as_deref(), Some("print(6*7)"));
        assert_eq!(startup.lang.as_deref(), Some("julia"));
        assert_eq!(startup.logfile, Some("/tmp/sessao.log".into()));
    }

    #[test]
    fn parse_startup_ignores_empty_batch() {
        let startup = parse_startup(&args(&["-batch", "   ", "-logfile"]));
        assert_eq!(startup.batch, None);
        assert_eq!(startup.logfile, None);
    }

    #[test]
    fn screenshot_path_uses_default_when_path_is_missing() {
        assert_eq!(
            screenshot_path(&args(&["--screenshot"])),
            Some("screenshot.png".into())
        );
    }

    #[test]
    fn screenshot_path_is_absent_without_option() {
        assert_eq!(screenshot_path(&args(&[])), None);
    }
}

/// Grava um panic em `logs/panic.log` (ou `$MATCRAFT_PANIC_LOG`) antes de o app morrer.
///
/// Uma janela que fecha sozinha não diz nada: sem a mensagem do panic e o sítio, a única coisa
/// que se sabe é que fechou. Este hook existe para que a próxima vez deixe a evidência no disco —
/// mesmo quando o app foi aberto pelo gestor de janelas, sem terminal à vista.
pub fn install_panic_log() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = crate::app_env::var_os("MATCRAFT_PANIC_LOG")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from("logs/panic.log"));
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut text = String::new();
        text.push_str("=== panic ===\n");
        text.push_str(&format!("quando: {:?}\n", web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).unwrap_or_default().as_secs()));
        text.push_str(&format!("thread: {}\n", std::thread::current().name().unwrap_or("<sem nome>")));
        text.push_str(&format!("mensagem: {info}\n"));
        if let Some(location) = info.location() {
            text.push_str(&format!("local: {}:{}:{}\n", location.file(), location.line(), location.column()));
        }
        text.push_str("--- backtrace ---\n");
        let backtrace = std::backtrace::Backtrace::force_capture();
        text.push_str(&format!("{backtrace}\n"));
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            use std::io::Write as _;
            let _ = file.write_all(text.as_bytes());
            let _ = file.flush();
        }
        eprintln!("MATCraft: panic registado em {}", path.display());
        previous(info);
    }));
}
