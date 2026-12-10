// SPDX-License-Identifier: AGPL-3.0-or-later
//! O painel Terminal com a IDE sem janela. Os cenários com kernel são ignorados por padrão:
//! `POC_KERNEL=python3 MATCRAFT_CONSOLE_PYTHON=... cargo test --bin matcraft console_ -- --ignored --nocapture`
use super::*;

fn pump(app: &mut MATCraft, secs: f32) {
    let t = Instant::now();
    while t.elapsed().as_secs_f32() < secs {
        while let Ok(ev) = app.bridge.try_recv() { app.handle_event(ev); }
        app.terminals.cleanup_exited();
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn until(app: &mut MATCraft, secs: u64, mut f: impl FnMut(&mut MATCraft) -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed().as_secs() < secs { pump(app, 0.2); if f(app) { return true; } }
    false
}

fn say(app: &mut MATCraft, c: usize, bytes: &[u8]) {
    app.terminals.list[c].term.write(bytes.to_vec());
}
fn screen(app: &MATCraft, c: usize) -> String {
    app.terminals.list[c].term.text()
}
fn exited(app: &MATCraft, c: usize) -> bool {
    app.terminals.list[c].term.exited().is_some()
}
fn line(app: &mut MATCraft, c: usize, s: &str) {
    say(app, c, s.as_bytes());
    pump(app, 0.5);
    say(app, c, b"\r");
    pump(app, 1.5);
}
fn has_var(app: &mut MATCraft, n: &str) -> bool {
    let k = app.active.clone().unwrap();
    if k != "octave" { return app.vars.iter().any(|v| v.name == n); }
    // o app ainda não tem Workspace para Octave: pergunta ao kernel
    if app.busy(&k) { return false; }
    let start = app.console.len();
    app.run_in(&k, &format!("printf('HAS=%d\\n', exist('{n}'))"), None);
    until(app, 20, |a| !a.busy(&a.active.clone().unwrap()));
    app.console[start..].iter().any(|l| l.text.contains("HAS=1"))
}

fn check(fails: &mut u32, name: &str, ok: bool) { println!("{} {name}", if ok { "PASSOU " } else { "FALHOU " }); if !ok { *fails += 1; } }
fn open(app: &mut MATCraft) -> usize {
    app.new_console(&egui::Context::default());
    let c = app.terminals.active;
    assert!(until(app, 60, |a| screen(a, c).contains(">>")), "console não abriu: {:?}\n{}", app.terminals.error, app.terminals.list.get(c).map(|s| s.term.text()).unwrap_or_default());
    pump(app, 2.0);
    c
}
fn child_pid(k: &str) -> u32 {
    // kernel atual: o filho deste processo que tem um arquivo de conexão na linha de comando
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc").unwrap().flatten().filter_map(|e| e.file_name().to_string_lossy().parse::<u32>().ok()).filter(|p| {
        let stat = std::fs::read_to_string(format!("/proc/{p}/stat")).unwrap_or_default();
        let parent = stat.rsplit(") ").next().and_then(|r| r.split(' ').nth(1)).unwrap_or("");
        let cmd = String::from_utf8_lossy(&std::fs::read(format!("/proc/{p}/cmdline")).unwrap_or_default()).into_owned();
        parent == me && cmd.contains("kernel-") && cmd.contains(".json")
    }).max().unwrap_or_else(|| panic!("sem kernel {k}"))
}

fn new_app(cc: &eframe::CreationContext<'_>) -> MATCraft {
    let session = crate::platform::desktop_session(cc.egui_ctx.clone());
    MATCraft::new(cc, Some(std::env::temp_dir().join("teste-nao-usado.png")), session, crate::platform::Platform::new())
}

#[test]
fn restaurar_tamanho_e_maximizacao_da_janela() {
    let ctx = egui::Context::default();
    let mut saved = Saved::default();
    for (size, maximized) in [(vec2(1200.0, 940.0), false), (vec2(1920.0, 1200.0), true)] {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), size)),
            ..Default::default()
        };
        input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().maximized = Some(maximized);
        let _ = crate::test_run_frame(&ctx, input, |_ui| ctx.input(|input| saved.window.capture(input)));
    }
    let json = serde_json::to_string(&saved).unwrap();
    let restored = serde_json::from_str::<Saved>(&json).unwrap();
    let viewport = restored.window.apply(egui::ViewportBuilder::default());
    assert_eq!(viewport.inner_size, Some(vec2(1200.0, 940.0)));
    assert_eq!(viewport.maximized, Some(true));
}

// P0.2: no fork 0.37 o `PanelState` de um painel é guardado sob `Panel::id(ui_pai)`, derivado
// do Ui que o contém, e não sob o `Id` que o app passa como sal. O divisor do dock é
// substituído pelo dock do framework em B1, e este teste é reescrito lá.
#[ignore = "P0.2: PanelState deriva do Ui pai; reescrever com o dock em B1"]
#[test]
fn restaurar_altura_da_divisoria_entre_files_e_workspace() {
    use egui::containers::panel::PanelState;

    let draw = |app: &mut MATCraft, ctx: &egui::Context, window_height, events| {
        let mut frame = eframe::Frame::_new_kittest();
        let _ = crate::test_run_frame(&ctx, egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, window_height))),
            events,
            ..Default::default()
        }, |ui| eframe::App::ui(app, ui, &mut frame));
    };
    let ctx = egui::Context::default();
    let mut app = new_app(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let key = "split/Left/Panel(Files)";
    let id = egui::Id::new(key);
    let column = egui::Id::new("dock_left");
    draw(&mut app, &ctx, 880.0, vec![]);
    let before = PanelState::load(&ctx, id).unwrap().outer_rect;
    let start = pos2(before.center().x, before.bottom());
    let end = start + vec2(0.0, 90.0);
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    draw(&mut app, &ctx, 880.0, vec![egui::Event::PointerMoved(start), button(start, true)]);
    draw(&mut app, &ctx, 880.0, vec![egui::Event::PointerMoved(end)]);
    draw(&mut app, &ctx, 880.0, vec![button(end, false)]);
    let adjusted = PanelState::load(&ctx, id).unwrap().outer_rect.height();
    assert_eq!(adjusted, before.height() + 90.0);
    let fraction = app.dock_sizes[&format!("fraction/{key}")];
    assert!((fraction - 0.5).abs() > 0.1);

    let json = serde_json::to_string(&Saved { dock_sizes: app.dock_sizes, ..Default::default() }).unwrap();
    let ctx = egui::Context::default();
    let mut reopened = new_app(&eframe::CreationContext::_new_kittest(ctx.clone()));
    reopened.apply_saved_state(Ok(Some(json)));
    draw(&mut reopened, &ctx, 880.0, vec![]);
    assert_eq!(PanelState::load(&ctx, id).unwrap().outer_rect.height(), adjusted);

    draw(&mut reopened, &ctx, 1080.0, vec![]);
    let available_height = PanelState::load(&ctx, column).unwrap().outer_rect.height() - 6.0;
    let restored = PanelState::load(&ctx, id).unwrap().outer_rect.height();
    assert!((restored - available_height * fraction).abs() <= 1.0);
}

fn start(k: &str) -> MATCraft {
    let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    let mut app = new_app(&cc);
    assert!(until(&mut app, 60, |a| !a.kernels.is_empty()), "sem kernels");
    app.select_kernel(k);
    if app.status(k) == KStatus::Off { app.start_kernel(k); }
    assert!(until(&mut app, 150, |a| a.status(k) == KStatus::Idle && !a.busy(k)), "kernel não iniciou");
    pump(&mut app, 4.0);
    app
}

#[test]
#[ignore]
fn console_poc() {
    let k = std::env::var("POC_KERNEL").unwrap();
    let mut app = start(&k);
    let (define, sleeper, after, plot, quits, internal): (&str, &str, &str, &str, Vec<&str>, &str) = match k.as_str() {
        "python3" => ("con_var = 7", "import time; time.sleep(20); print('done-' + 'sleep')", "again = 1", "import matplotlib.pyplot as plt; plt.plot([1,2]); plt.show()", vec!["exit", "quit()"], "print('from-' + 'app')"),
        "ir" => ("con_var <- 7", "{Sys.sleep(20); cat(paste0('done-', 'sleep'), '\\n')}", "again <- 1", "plot(1:3)", vec!["quit()", "q()"], "cat(paste0('from-', 'app'), '\\n')"),
        "octave" => ("con_var = 7", "pause(20); disp(['done-' 'sleep'])", "again = 1", "plot([1 2 3])", vec!["exit", "quit()"], "disp(['from-' 'app'])"),
        _ => ("con_var = 7", "sleep(20); println(\"done-\" * \"sleep\")", "again = 1", "display(\"image/svg+xml\", \"<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><rect width='40' height='40'/></svg>\")", vec!["exit()", "quit()"], "println(\"from-\" * \"app\")"),
    };
    let mut f = 0;
    let pid = child_pid(&k);
    let c = open(&mut app);

    line(&mut app, c, define);
    check(&mut f, "5  Workspace atualiza após comando do console", until(&mut app, 30, |a| has_var(a, "con_var")));
    pump(&mut app, 3.0);
    check(&mut f, "5  sem ciclo: app fica ocioso e sem execuções externas pendentes", app.foreign_runs.is_empty() && !app.busy(&k));

    let figs = app.figwin.figs.len();
    line(&mut app, c, plot);
    check(&mut f, "4  figura do console entra em Figures", until(&mut app, 45, |a| a.figwin.figs.len() == figs + 1));
    pump(&mut app, 4.0);
    check(&mut f, "4  uma figura só (sem duplicar)", app.figwin.figs.len() == figs + 1);

    line(&mut app, c, sleeper);
    check(&mut f, "5  app mostra ocupado durante comando do console", app.busy(&k));
    say(&mut app, c, b"\x03");
    let t = Instant::now();
    let stopped = until(&mut app, 12, |a| !a.busy(&k)) && t.elapsed().as_secs() < 12;
    let text = screen(&app, c);
    check(&mut f, "1  Ctrl+C no console interrompe", stopped && !text.contains("done-sleep") && !text.contains("Cannot interrupt"));
    line(&mut app, c, after);
    check(&mut f, "1  console e kernel continuam depois do Ctrl+C", until(&mut app, 30, |a| has_var(a, "again")));

    for q in &quits {
        let c = open(&mut app);
        let connection = app.terminals.list[c].connection.clone().expect("conexão do console");
        line(&mut app, c, q);
        let left = until(&mut app, 15, |a| exited(a, c));
        pump(&mut app, 2.0);
        check(&mut f, "arquivo de conexão removido ao encerrar", !connection.exists());
        let alive = std::path::Path::new(&format!("/proc/{pid}")).exists() && child_pid(&k) == pid;
        check(&mut f, &format!("2  `{q}` fecha o console e mantém o kernel"), left && alive);
    }

    // 6: com a saída externa ligada
    let c6 = open(&mut app);
    app.run_in(&k, internal, Some("eco".into()));
    pump(&mut app, 8.0);
    let t6 = screen(&app, c6);
    check(&mut f, "6  comando do app aparece no console", t6.contains("from-app"));
    check(&mut f, "6  consulta do Workspace não vaza", !t6.contains("sci-ide"));
    if !t6.contains("from-app") || t6.contains("sci-ide") { println!("{t6}"); }
    app.terminals.list.remove(c6);

    // 3: reinício pelo app com o console aberto
    app.apply(Action::RestartKernel, &egui::Context::default());
    assert!(until(&mut app, 150, |a| a.console.iter().any(|l| l.text.contains("reiniciado"))), "não reiniciou");
    pump(&mut app, 6.0);
    app.vars.clear();
    line(&mut app, c, "after_restart = 3");
    check(&mut f, "3  o mesmo console continua ligado após reiniciar", until(&mut app, 45, |a| has_var(a, "after_restart")));
    check(&mut f, "3  o kernel é de fato novo (variável antiga sumiu)", !has_var(&mut app, "con_var"));
    // 1 depois do reinício: o pid mudou
    line(&mut app, c, sleeper);
    say(&mut app, c, b"\x03");
    let stopped = until(&mut app, 12, |a| !a.busy(&k));
    check(&mut f, "1+3 Ctrl+C no console antigo após reiniciar", stopped && !screen(&app, c).contains("done-sleep"));
    if f > 0 { println!("--- tela do console\n{}", screen(&app, c)); }
    app.terminals.list.clear();
    app.bridge.shutdown_all();
    println!("falhas: {f}");
    assert_eq!(f, 0);
}

#[test]
#[ignore]
fn console_morte() {
    let k = std::env::var("POC_KERNEL").unwrap();
    let mut app = start(&k);
    let die = match k.as_str() {
        "python3" => "import os; os._exit(0)",
        "ir" => "tools::pskill(Sys.getpid(), 9L)",
        _ => "if true; exit(); end",
    };
    let c = open(&mut app);
    line(&mut app, c, die);
    let mut f = 0;
    check(&mut f, "kernel morto pelo console: app não fica preso em ocupado", until(&mut app, 40, |a| !a.busy(&k)));
    pump(&mut app, 3.0);
    for l in app.console.iter().rev().take(2) { println!("app avisa: {}", l.text); }
    app.bridge.restart(&k);
    let ok = until(&mut app, 120, |a| a.console.iter().any(|l| l.text.contains("reiniciado") || l.text.starts_with("reiniciar:")));
    println!("reinício após morte: {ok} / {}", app.console.last().map(|l| l.text.clone()).unwrap_or_default());
    pump(&mut app, 6.0);
    app.vars.clear();
    line(&mut app, c, "after_death = 1");
    check(&mut f, "mesmo console volta a funcionar depois do reinício", until(&mut app, 45, |a| has_var(a, "after_death")));
    app.terminals.list.clear();
    app.bridge.shutdown_all();
    println!("falhas: {f}");
    assert_eq!(f, 0);
}

#[test]
#[ignore]
fn console_extra() {
    let k = std::env::var("POC_KERNEL").unwrap();
    let mut app = start(&k);
    let mut f = 0;
    let (ask, plots, indirect): (&str, Vec<(&str, &str)>, &str) = match k.as_str() {
        "python3" => ("typed = input('name? ')", vec![], "_ = [exit() for _i in [0]]"),
        "ir" => ("typed <- readline('name? ')", vec![], "if (TRUE) quit()"),
        "octave" => ("typed = input('name? ', 's')", vec![], "if true, exit(), end"),
        _ => ("print(\"name? \"); typed = readline()", vec![("Plots.jl", "using Plots; display(plot([1,2,3]))"), ("CairoMakie", "using CairoMakie; display(lines([1,2,3]))")], "if true; exit(); end"),
    };
    let pid = child_pid(&k);
    let c = open(&mut app);
    line(&mut app, c, ask);
    pump(&mut app, 3.0);
    line(&mut app, c, "bob");
    check(&mut f, "input() respondido no console", until(&mut app, 30, |a| has_var(a, "typed")));
    for (name, code) in plots {
        let n = app.figwin.figs.len();
        line(&mut app, c, code);
        until(&mut app, 200, |a| !a.busy(&k));
        let ok = until(&mut app, 30, |a| a.figwin.figs.len() > n);
        pump(&mut app, 3.0);
        check(&mut f, &format!("figura {name} entra em Figures ({} nova)", app.figwin.figs.len() - n), ok);
    }
    if f > 0 { println!("--- tela\n{}", screen(&app, c)); }
    line(&mut app, c, indirect);
    pump(&mut app, 8.0);
    let alive = std::path::Path::new(&format!("/proc/{pid}")).exists() && !std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default().contains(") Z ");
    check(&mut f, &format!("saída indireta `{indirect}` mantém o kernel (console fechou: {})", exited(&app, c)), alive);
    check(&mut f, "app não fica preso em ocupado", until(&mut app, 30, |a| !a.busy(&k)));
    app.terminals.list.clear();
    app.bridge.shutdown_all();
    println!("falhas: {f}");
    assert_eq!(f, 0);
}

#[test]
#[ignore]
fn console_ocupado() {
    // digitar no console enquanto o app mantém o kernel ocupado
    let k = std::env::var("POC_KERNEL").unwrap();
    let mut app = start(&k);
    let busy = match k.as_str() { "python3" => "import time; time.sleep(6)", "ir" => "Sys.sleep(6)", "octave" => "pause(6)", _ => "sleep(6)" };
    let c = open(&mut app);
    line(&mut app, c, "first = 1");
    until(&mut app, 30, |a| has_var(a, "first"));
    app.run_in(&k, busy, None);
    pump(&mut app, 1.0);
    line(&mut app, c, "during = 2");
    pump(&mut app, 14.0);
    let mut f = 0;
    check(&mut f, "comando digitado com o kernel ocupado é executado", until(&mut app, 20, |a| has_var(a, "during")));
    line(&mut app, c, "later = 3");
    check(&mut f, "o Enter continua enviando depois", until(&mut app, 20, |a| has_var(a, "later")));
    let print = if k == "octave" { "disp(['HIS' 'TORICO'])" } else if k == "ir" { "cat(paste0('HIS', 'TORICO'))" } else if k == "python3" { "print('HIS' + 'TORICO')" } else { "println(\"HIS\" * \"TORICO\")" };
    line(&mut app, c, print);
    check(&mut f, "comando do console entra no Command History", until(&mut app, 20, |a| a.history.iter().any(|h| h == print)));
    check(&mut f, "entrada e saída do console vão para o -logfile", until(&mut app, 20, |a| a.console.iter().any(|l| l.text.contains(print)) && a.console.iter().any(|l| l.kind == LineKind::Out && l.text.contains("HISTORICO"))));
    line(&mut app, c, "clc");
    pump(&mut app, 2.0);
    check(&mut f, "clc limpa o console sem erro", !screen(&app, c).contains("HISTORICO") && !screen(&app, c).to_lowercase().contains("error"));
    if f > 0 { println!("--- tela\n{}", screen(&app, c)); }
    app.terminals.list.clear();
    app.bridge.shutdown_all();
    println!("falhas: {f}");
    assert_eq!(f, 0);
}

#[test]
fn o_editor_envia_para_o_shell_e_fechar_limpa() {
    let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    let mut app = new_app(&cc);
    let ctx = egui::Context::default();
    app.new_script(Lang::Other, false);
    let i = app.cur_script().expect("sem script");
    app.scripts[i].text = "echo DO_ED''ITOR\n".into();
    app.scripts[i].sel = (0, 0);
    app.send_to_terminal(&ctx);
    assert!(app.dock.is_shown(Panel::Terminal) && app.bottom_tab == Panel::Terminal);
    let c = app.terminals.active;
    assert!(until(&mut app, 10, |a| screen(a, c).contains("DO_EDITOR\n") || screen(a, c).ends_with("DO_EDITOR")), "{}", screen(&app, c));
    app.show_command_window(&ctx);
    assert!(app.bottom_tab == Panel::Console);
    app.terminals.list.clear();
}

#[test]
#[ignore]
fn shell_do_painel() {
    let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    let mut app = new_app(&cc);
    app.new_shell(&egui::Context::default());
    let c = app.terminals.active;
    pump(&mut app, 2.0);
    let mut f = 0;
    line(&mut app, c, "test -t 0 && test ! -e /.flatpak-info && echo SHELL''_DE_FORA");
    check(&mut f, "shell com terminal, no sistema de fora", until(&mut app, 8, |a| screen(a, c).contains("SHELL_DE_FORA")));
    app.terminals.list[c].term.resize(61, 17);
    pump(&mut app, 1.0);
    line(&mut app, c, "stty size");
    check(&mut f, "redimensiona", until(&mut app, 8, |a| screen(a, c).contains("17 61")));
    line(&mut app, c, "sleep 9872 &");
    line(&mut app, c, "jobs; sleep 9873");
    check(&mut f, "controle de jobs", screen(&app, c).contains("sleep 9872 &") && !screen(&app, c).contains("no job control"));
    say(&mut app, c, b"\x03");
    line(&mut app, c, "echo VOL''TOU");
    check(&mut f, "Ctrl+C interrompe o programa em primeiro plano", until(&mut app, 8, |a| screen(a, c).contains("VOLTOU")));
    if f > 0 { println!("{}", screen(&app, c)); }
    app.terminals.close_all();
    pump(&mut app, 2.0);
    println!("falhas: {f}");
    assert_eq!(f, 0);
}

fn headless() -> MATCraft {
    let cc = eframe::CreationContext::_new_kittest(egui::Context::default());
    new_app(&cc)
}

#[test]
fn com_o_teclado_no_terminal_os_atalhos_da_ide_nao_roubam_as_teclas() {
    let mut app = headless();
    let ctx = egui::Context::default();
    app.new_shell(&ctx);
    let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let mut frame = |app: &mut MATCraft, events: Vec<egui::Event>, shortcuts: bool, focus: bool| {
        let mut left = 0;
        let _ = crate::test_run_frame(&ctx, egui::RawInput { events, ..Default::default() }, |ui| {
            if shortcuts {
                app.shortcuts(ui.ctx());
                left = ui.ctx().input(|i| i.events.iter().filter(|e| matches!(e, egui::Event::Key { .. })).count());
            }
            egui::CentralPanel::default().show(ui, |ui| {
                app.terminals.list[0].term.show(ui, 13.0, focus);
            });
        });
        left
    };
    let run = || vec![key(egui::Key::F5, egui::Modifiers::NONE), key(egui::Key::R, egui::Modifiers::COMMAND)];
    // F5 e Ctrl+` passaram a ser comandos do framework (P1.6): o app aceita o disparo do
    // keymap quando o teclado não está no terminal. `shortcuts()` só ficou com os contextuais.
    app.actions.clear();
    app.runtime.queue_action(Action::RunScript);
    app.runtime.queue_action(Action::ToggleTerminal);
    app.accept_fired(&ctx);
    assert!(app.actions.iter().any(|a| matches!(a, Action::RunScript)), "sem foco, o F5 é da IDE");
    assert!(app.actions.iter().any(|a| matches!(a, Action::ToggleTerminal)), "Ctrl+` precisa continuar valendo");
    frame(&mut app, vec![], false, true);
    frame(&mut app, vec![], false, false);
    app.actions.clear();
    // `left`: o que os atalhos deixaram para o terminal
    assert_eq!(frame(&mut app, run(), true, false), 2);
    assert!(app.actions.is_empty(), "o atalho roubou a tecla do terminal");
    // Com o teclado no terminal, o disparo do keymap é descartado.
    frame(&mut app, vec![], false, true);
    app.actions.clear();
    app.runtime.queue_action(Action::RunScript);
    app.accept_fired(&ctx);
    assert!(app.actions.is_empty(), "com o teclado no terminal, o comando é do programa");
    app.apply(Action::ToggleTerminal, &ctx);
    assert!(app.bottom_tab == Panel::Terminal);
    app.apply(Action::ToggleTerminal, &ctx);
    assert!(app.bottom_tab == Panel::Console);
    app.terminals.close_all();
}

#[cfg(target_os = "linux")]
#[test]
fn varias_sessoes_sao_independentes_e_fechar_uma_encerra_so_ela() {
    let mut app = headless();
    let ctx = egui::Context::default();
    let mut pids = vec![];
    for n in 0..3 {
        app.new_shell(&ctx);
        line(&mut app, n, &format!("echo S{n}=$$."));
        let tag = format!("S{n}=");
        let pid = |a: &MATCraft| screen(a, n).lines().filter_map(|l| l.strip_prefix(&tag)).find_map(|r| r.split('.').next()?.parse::<u32>().ok());
        assert!(until(&mut app, 10, |a| pid(a).is_some()), "{}", screen(&app, n));
        pids.push(pid(&app).unwrap());
    }
    assert!(!screen(&app, 0).contains("S1="));
    app.terminals.active = 2;
    app.terminals.close(1);
    let alive = |p: u32| std::fs::read_to_string(format!("/proc/{p}/stat")).is_ok_and(|s| !s.contains(") Z "));
    assert!(until(&mut app, 5, |_| !alive(pids[1])), "a sessão fechada sobrou");
    assert!(alive(pids[0]) && alive(pids[2]));
    assert_eq!(app.terminals.active, 1);
    line(&mut app, 1, "echo AIN''DA");
    assert!(until(&mut app, 10, |a| screen(a, 1).contains("AINDA")));
    app.terminals.close_all();
    assert!(until(&mut app, 5, |_| !alive(pids[0]) && !alive(pids[2])));
}

#[test]
#[ignore]
fn primeira_execucao() {
    let k = std::env::var("POC_KERNEL").unwrap();
    let mut app = headless();
    let ctx = egui::Context::default();
    app.ctx_handle = Some(ctx.clone());
    assert!(until(&mut app, 30, |a| !a.kernels.is_empty()));
    let names: Vec<_> = app.kernels.iter().map(|spec| spec.name.clone()).collect();
    assert!(names.contains(&k), "kernel {k} não instalado; há {names:?}");
    app.select_kernel(&k);
    assert!(app.status(&k) != KStatus::Idle, "o kernel precisa ainda não estar pronto");
    app.frame = 1; // há janela: o Command Window vai mostrar o REPL
    let code = match k.as_str() { "python3" => "print('PRIM' + 'EIRA')", "ir" => "cat(paste0('PRIM', 'EIRA'), '\\n')", "octave" => "disp(['PRIM' 'EIRA'])", _ => "println(\"PRIM\" * \"EIRA\")" };
    // `POC_LOGO_APOS`: pede a execução no instante em que o kernel fica pronto, antes de o REPL ligar
    if std::env::var_os("POC_LOGO_APOS").is_some() {
        assert!(until(&mut app, 60, |a| a.status(&k) == KStatus::Idle));
    }
    app.run_in(&k, code, None);
    let seen = until(&mut app, 60, |a| { a.release_held_runs(&ctx); a.terminals.repl_text().contains("PRIMEIRA") });
    let mut f = 0;
    check(&mut f, "a primeira execução, com o kernel parado, aparece no REPL", seen);
    let (value, shown, error) = match k.as_str() {
        "python3" => ("6*7", "42", "raise ValueError('QUE' + 'BROU')"),
        "ir" => ("6*7", "[1] 42", "stop(paste0('QUE', 'BROU'))"),
        "octave" => ("6*7", "ans = 42", "error(['QUE' 'BROU'])"),
        _ => ("6*7", "42", "error(\"QUE\" * \"BROU\")"),
    };
    let line = |a: &MATCraft, want: &str| a.terminals.repl_text().lines().any(|l| l.trim_end() == want);
    check(&mut f, "a saída fica numa linha própria", line(&app, "PRIMEIRA"));
    assert!(until(&mut app, 30, |a| a.status(&k) == KStatus::Idle && a.runs.is_empty()));
    app.run_in(&k, value, None);
    check(&mut f, "o valor de uma expressão fica numa linha própria", until(&mut app, 30, |a| line(a, shown)));
    assert!(until(&mut app, 30, |a| a.status(&k) == KStatus::Idle && a.runs.is_empty()));
    app.run_in(&k, error, None);
    check(&mut f, "o erro aparece", until(&mut app, 30, |a| a.terminals.repl_text().contains("QUEBROU")));
    until(&mut app, 2, |_| false);
    let text = app.terminals.repl_text();
    check(&mut f, "sem `Remote` nem `Out[`", !text.contains("Remote") && !text.contains("Out["));
    check(&mut f, "o prompt volta depois da saída", text.trim_end().lines().last() == Some(">>"));
    // aparência do MATLAB no que se digita
    assert!(until(&mut app, 30, |a| a.status(&k) == KStatus::Idle && a.runs.is_empty()));
    let typed = match k.as_str() { "ir" => "x <- 4", _ => "x = 4" };
    let tail = |a: &MATCraft| a.terminals.repl_text().trim_end().to_string();
    for (cmd, want) in [(typed, format!(">> {typed}")), (value, shown.to_string()), (error, "QUEBROU".to_string())] {
        app.terminals.repl_type(cmd);
        until(&mut app, 1, |_| false);
        app.terminals.repl_type("\r");
        check(&mut f, &format!("digitado `{cmd}`: saída e prompt `>>`"), until(&mut app, 30, |a| tail(a).contains(&want) && tail(a).lines().last() == Some(">>")));
        until(&mut app, 2, |_| false);
    }
    let text = tail(&app);
    check(&mut f, "sem numeração nem banner", !text.contains("In [") && !text.contains("In[") && !text.contains("Out[") && !text.contains("Jupyter console"));
    println!("{text}");
    app.terminals.close_all();
    app.bridge.shutdown_all();
    println!("falhas: {f}");
    assert_eq!(f, 0);
}
