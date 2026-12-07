// SPDX-License-Identifier: AGPL-3.0-or-later
//! kernel-spike: prova de conceito da Fase 1.
//!   kernel-spike list
//!   kernel-spike run <kernel> "<código>"
//!   kernel-spike report [kernel ...]     (suíte de capacidades; código de saída 1 se algo falhar)

use kernel_core::{discover, ExecuteOptions, KernelClient, KernelSpec, StartOptions};
use std::sync::{Arc, Mutex};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

struct Snip {
    result: &'static str,
    result_expect: &'static str,
    error: &'static str,
    error_expect: &'static str,
    display: &'static str,
    set: &'static str,
    expr: &'static str,
    long: &'static str,
    complete: &'static str,
    complete_expect: &'static str,
    inspect: &'static str,
    gone: &'static str,
    stdout: &'static str,
    ask: &'static str, // pede uma entrada ao usuário (stdin) e imprime "oi <nome>"
    json: &'static str, // imprime {"v": 42} no stdout (introspecção sem user_expressions)
}

fn snippets(lang: &str) -> Option<Snip> {
    match lang {
        "python" => Some(Snip {
            result: "1+1", result_expect: "2",
            stdout: "print('olá ✓')",
            error: "raise ValueError('boom')", error_expect: "ValueError",
            display: "from IPython.display import HTML, display; display(HTML('<b>x</b>'))",
            set: "x = 21", expr: "x*2",
            long: "import time; time.sleep(60)",
            complete: "prin", complete_expect: "print", inspect: "print",
            gone: "x",
            ask: "print('oi', input('nome? '))",
            json: "import json; print(json.dumps({'v': x*2}))",
        }),
        "julia" => Some(Snip {
            result: "1+1", result_expect: "2",
            stdout: "println(\"olá ✓\")",
            error: "error(\"boom\")", error_expect: "", // IJulia: ename=LoadError, o erro real vem em evalue
            display: "display(HTML(\"<b>x</b>\"))",
            set: "x = 21", expr: "x*2",
            long: "sleep(60)",
            complete: "prin", complete_expect: "println", inspect: "sin",
            gone: "x",
            ask: "println(\"oi \", readline())",
            json: "println(\"{\\\"v\\\": $(x*2)}\")",
        }),
        "r" => Some(Snip {
            result: "1+1", result_expect: "2",
            stdout: "cat('olá ✓\\n')",
            error: "stop('boom')", error_expect: "",
            display: "IRdisplay::display_html('<b>x</b>')",
            set: "x <- 21", expr: "x*2",
            long: "Sys.sleep(60)",
            complete: "prin", complete_expect: "print", inspect: "print",
            gone: "x",
            ask: "nm <- readline('nome? '); cat('oi', nm, '\\n')",
            json: "cat(sprintf('{\"v\": %s}\\n', x*2))",
        }),
        // Octave (octave_kernel): imprime resultados como stdout (não envia execute_result)
        "octave" => Some(Snip {
            result: "1+1", result_expect: "2",
            stdout: "disp('olá ✓')",
            error: "error('boom')", error_expect: "",
            display: "%html <b>x</b>",
            set: "x = 21;", expr: "x*2",
            long: "pause(60)", complete: "dis", complete_expect: "disp", inspect: "sin",
            gone: "x",
            ask: "nm = input('nome? ', 's'); disp(['oi ', nm])",
            json: "printf('{\"v\": %d}\\n', x*2)",
        }),
        // SageMath: `x` já é uma variável simbólica, então usa outro nome para testar estado
        "sage" => Some(Snip {
            result: "1+1", result_expect: "2",
            stdout: "print('olá ✓')",
            error: "raise ValueError('boom')", error_expect: "ValueError",
            display: "from IPython.display import HTML, display; display(HTML('<b>x</b>'))",
            set: "qq = 21", expr: "qq*2",
            long: "import time; time.sleep(60)", complete: "prin", complete_expect: "print", inspect: "factor",
            gone: "qq",
            ask: "print('oi', input('nome? '))",
            json: "import json; print(json.dumps({'v': int(qq*2)}))",
        }),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum St { Pass, Fail, Skip }

struct Report { rows: Vec<(String, St, String)> }
impl Report {
    fn add(&mut self, name: &str, r: Result<String, String>) {
        let (st, d) = match r { Ok(d) => (St::Pass, d), Err(d) => (St::Fail, d) };
        println!("  [{}] {name}: {d}", if st == St::Pass { "PASS" } else { "FAIL" });
        self.rows.push((name.into(), st, d));
    }
    fn skip(&mut self, name: &str, why: &str) {
        println!("  [SKIP] {name}: {why}");
        self.rows.push((name.into(), St::Skip, why.into()));
    }
}

/// O valor aparece como resultado estruturado ou, em kernels que só imprimem (Octave), no stdout.
fn has(o: &kernel_core::ExecuteOutput, want: &str) -> bool {
    o.result_text().map_or(false, |t| t.contains(want)) || o.stdout.contains(want)
}

/// Erro estruturado (`error`/`status=error`) ou, em kernels que só imprimem (Octave), `error:` no texto da saída.
fn errored(o: &kernel_core::ExecuteOutput, needle: &str) -> Option<String> {
    if let Some(e) = &o.error {
        if o.status == "error" && e.evalue.contains(needle) { return Some(format!("{}: {}", e.ename, e.evalue)); }
    }
    let text = format!("{}{}", o.stdout, o.stderr);
    if text.to_lowercase().contains("error") && text.contains(needle) {
        return Some(format!("sem erro estruturado (status={}); detectado no texto: {}", o.status, short(text.trim())));
    }
    None
}

fn pid_alive(pid: u32) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

fn short(s: &str) -> String {
    let s = s.replace('\n', "⏎");
    if s.chars().count() > 70 { format!("{}…", s.chars().take(70).collect::<String>()) } else { s }
}

async fn suite(spec: KernelSpec) -> Report {
    let mut rep = Report { rows: vec![] };
    println!("\n== {} ({}) ==", spec.display_name, spec.name);

    // 1. iniciar
    let t0 = Instant::now();
    let c = match KernelClient::start(spec.clone(), StartOptions::default()).await {
        Ok(c) => c,
        Err(e) => { rep.add("iniciar + pronto", Err(e.to_string())); return rep; }
    };
    let info = c.kernel_info();
    rep.add("iniciar + pronto", Ok(format!(
        "{:.1}s, {} {}", t0.elapsed().as_secs_f32(),
        info["language_info"]["name"].as_str().unwrap_or("?"), info["language_info"]["version"].as_str().unwrap_or("?"))));

    // heartbeat
    let mut hb = c.watch_alive();
    let ok = tokio::time::timeout(Duration::from_secs(8), async { while !*hb.borrow() { if hb.changed().await.is_err() { break; } } }).await.is_ok();
    rep.add("heartbeat", if ok { Ok("vivo".into()) } else { Err("sem resposta em 8s".into()) });

    let Some(s) = snippets(&spec.language) else {
        rep.skip("suíte de código", &format!("sem snippets para a linguagem '{}'", spec.language));
        let _ = c.shutdown().await;
        return rep;
    };

    // 2. resultado
    match c.run(s.result).await {
        Ok(o) => {
            let t = o.result_text().unwrap_or("").to_string();
            if t.contains(s.result_expect) { rep.add("execute_result (1+1)", Ok(short(&t))) }
            else if o.stdout.contains(s.result_expect) { rep.add("execute_result (1+1)", Ok(format!("via stdout (kernel não envia execute_result): {}", short(&o.stdout)))) }
            else { rep.add("execute_result (1+1)", Err(format!("recebi {:?} / stdout {:?} / {:?}", t, o.stdout, o.error))) }
        }
        Err(e) => rep.add("execute_result (1+1)", Err(e.to_string())),
    }
    // 3. stdout + unicode
    match c.run(s.stdout).await {
        Ok(o) => rep.add("stream stdout + unicode", if o.stdout.contains("olá ✓") { Ok(short(&o.stdout)) } else { Err(format!("stdout={:?} err={:?}", o.stdout, o.error)) }),
        Err(e) => rep.add("stream stdout + unicode", Err(e.to_string())),
    }
    // 4. erro
    match c.run(s.error).await {
        Ok(o) => rep.add("error (ename/traceback)", match errored(&o, "boom") {
            Some(d) if s.error_expect.is_empty() || d.contains(s.error_expect) || !d.contains(": ") => Ok(d),
            Some(d) => Err(format!("ename inesperado: {d}")),
            None => Err(format!("status={} error={:?} stdout={:?}", o.status, o.error, o.stdout)),
        }),
        Err(e) => rep.add("error (ename/traceback)", Err(e.to_string())),
    }
    // 5. display_data
    match c.run(s.display).await {
        Ok(o) => rep.add("display_data (text/html)", match o.displays.first().and_then(|d| d.get("text/html")) {
            Some(h) => Ok(short(&h.to_string())),
            None => Err(format!("sem display_data; err={:?} stdout={:?}", o.error, o.stdout)),
        }),
        Err(e) => rep.add("display_data (text/html)", Err(e.to_string())),
    }
    // 6. estado persistente
    let _ = c.run(s.set).await;
    match c.run(s.expr).await {
        Ok(o) => rep.add("estado persistente", if o.result_text().map_or(false, |t| t.contains("42")) || o.stdout.contains("42") { Ok("valor = 42".into()) } else { Err(format!("{:?} stdout={:?} {:?}", o.result_text(), o.stdout, o.error)) }),
        Err(e) => rep.add("estado persistente", Err(e.to_string())),
    }
    // 6b. stdin: o código pede entrada (input/readline) e a IDE responde
    let prompts: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![]));
    let pr = prompts.clone();
    let opts = ExecuteOptions {
        allow_stdin: true,
        on_input: Some(Arc::new(move |r| { pr.lock().unwrap().push(r.prompt.clone()); Some("Noel".to_string()) })),
        timeout: Some(Duration::from_secs(30)),
        ..Default::default()
    };
    match c.execute(s.ask, &opts).await {
        Ok(o) => {
            let seen = prompts.lock().unwrap().clone();
            rep.add("stdin (input/readline)", if o.stdout.contains("oi") && o.stdout.contains("Noel") { Ok(format!("prompt {:?} → {}", seen, short(o.stdout.trim()))) } else { Err(format!("prompts={:?} stdout={:?} err={:?}", seen, o.stdout, o.error)) });
        }
        Err(e) => rep.add("stdin (input/readline)", Err(e.to_string())),
    }
    // 7. user_expressions silencioso (base do Workspace, ADR-005)
    let mut ue = BTreeMap::new();
    ue.insert("v".to_string(), s.expr.to_string());
    let opts = ExecuteOptions { silent: true, store_history: false, user_expressions: ue.into_iter().collect(), ..Default::default() };
    match c.execute("", &opts).await {
        Ok(o) => {
            let t = o.user_expressions["v"]["data"]["text/plain"].as_str().unwrap_or("");
            let unsupported = o.user_expressions.as_object().map_or(true, |m| m.is_empty());
            if unsupported {
                // capacidade opcional: o IRkernel ignora user_expressions; o plano B (execute + JSON) cobre
                rep.skip("user_expressions silencioso (ADR-005)", "não suportado por este kernel — usar o plano B");
            } else {
                rep.add("user_expressions silencioso (ADR-005)", if t.contains("42") && o.stdout.is_empty() && o.results.is_empty() { Ok(format!("v = {t}")) } else { Err(format!("{}", o.user_expressions)) });
            }
        }
        Err(e) => rep.add("user_expressions silencioso (ADR-005)", Err(e.to_string())),
    }
    // 7b. plano B do Workspace: execute (store_history=false) imprimindo JSON — funciona mesmo sem user_expressions
    let before = c.run(s.result).await.ok().and_then(|o| o.execution_count);
    let opts = ExecuteOptions { store_history: false, ..Default::default() };
    match c.execute(s.json, &opts).await {
        Ok(o) => {
            let parsed: Option<serde_json::Value> = serde_json::from_str(o.stdout.trim()).ok();
            let ok_json = parsed.as_ref().map_or(false, |v| v["v"] == 42);
            let after = c.run(s.result).await.ok().and_then(|o| o.execution_count);
            let hist_ok = match (before, after) { (Some(b), Some(a)) => a == b + 1, _ => true };
            // o contador In[n] é cosmético (a IDE não o exibe): o IJulia o incrementa mesmo com store_history=false
            let nota = if hist_ok { "histórico preservado" } else { "contador In[n] avança (cosmético)" };
            rep.add("introspecção via execute + JSON (plano B)", if ok_json { Ok(format!("{} ; {nota} (count {:?}→{:?})", o.stdout.trim(), before, after)) } else { Err(format!("stdout={:?} err={:?}", o.stdout, o.error)) });
        }
        Err(e) => rep.add("introspecção via execute + JSON (plano B)", Err(e.to_string())),
    }
    // 8. completions e inspect
    match c.complete(s.complete, s.complete.len()).await {
        Ok(m) => rep.add("complete_request", if m.iter().any(|x| x == s.complete_expect) { Ok(format!("{} opções", m.len())) } else { Err(format!("sem '{}' em {:?}", s.complete_expect, &m[..m.len().min(5)])) }),
        Err(e) => rep.add("complete_request", Err(e.to_string())),
    }
    match c.inspect(s.inspect, s.inspect.len()).await {
        Ok(Some(d)) => rep.add("inspect_request", Ok(format!("MIME: {:?}", d.keys().collect::<Vec<_>>()))),
        Ok(None) => rep.add("inspect_request", Err("kernel não encontrou documentação".into())),
        Err(e) => rep.add("inspect_request", Err(e.to_string())),
    }
    // 9. interromper execução longa; o kernel segue vivo
    let t0 = Instant::now();
    let (r, _) = tokio::join!(c.run(s.long), async { tokio::time::sleep(Duration::from_millis(1500)).await; let _ = c.interrupt().await; });
    match r {
        // a execução durava 60 s: terminar em poucos segundos prova que o interrupt funcionou
        Ok(o) if t0.elapsed() < Duration::from_secs(20) => rep.add("interrupt (Ctrl+C)", Ok(format!("{:.1}s → status={} {}{}", t0.elapsed().as_secs_f32(), o.status,
            o.error.as_ref().map(|e| format!("{} {}", e.ename, e.evalue)).unwrap_or_default(),
            if o.was_interrupted() { "" } else { " (kernel não sinaliza interrupção)" }))),
        Ok(o) => rep.add("interrupt (Ctrl+C)", Err(format!("{:.1}s status={} err={:?}", t0.elapsed().as_secs_f32(), o.status, o.error))),
        Err(e) => rep.add("interrupt (Ctrl+C)", Err(e.to_string())),
    }
    match c.run(s.result).await {
        Ok(o) => rep.add("kernel responde após interrupt", if has(&o, s.result_expect) { Ok("ok".into()) } else { Err(format!("{:?}", o.error)) }),
        Err(e) => rep.add("kernel responde após interrupt", Err(e.to_string())),
    }
    if spec.language.eq_ignore_ascii_case("julia") {
        let profile = c.run("using Profile\nProfile.@profile sum(sin, 1:10_000_000)").await;
        let lost = tokio::time::timeout(Duration::from_secs(7), hb.wait_for(|alive| !*alive)).await.is_ok();
        let responds = c.run(s.result).await.is_ok_and(|output| has(&output, s.result_expect));
        rep.add("kernel responde após Profile", match profile {
            Ok(output) if output.status == "ok" && !lost && responds => Ok("ok".into()),
            Ok(output) => Err(format!("status={} aviso de desconexão={lost} responde={responds}", output.status)),
            Err(error) => Err(error.to_string()),
        });
    }
    // 10. restart: perde o estado, novo processo
    let pid0 = c.pid().await;
    match c.restart().await {
        Ok(()) => {
            let pid1 = c.pid().await;
            let gone = c.run(s.gone).await.map(|o| o.status == "error" || o.stdout.to_lowercase().contains("undefined") || o.stderr.to_lowercase().contains("undefined")).unwrap_or(false);
            rep.add("restart", if pid0 != pid1 && gone && !pid_alive(pid0) { Ok(format!("pid {pid0} → {pid1}; estado limpo")) } else { Err(format!("pid {pid0}→{pid1} gone={gone}")) });
        }
        Err(e) => rep.add("restart", Err(e.to_string())),
    }
    // 11. kernel morto (SIGKILL) detectado pelo heartbeat, depois recuperação
    let pid = c.pid().await;
    unsafe { libc::kill(pid as i32, libc::SIGKILL) };
    let mut hb = c.watch_alive();
    let detected = tokio::time::timeout(Duration::from_secs(10), async { while *hb.borrow() { if hb.changed().await.is_err() { break; } } }).await.is_ok();
    rep.add("crash (SIGKILL) detectado", if detected { Ok("heartbeat caiu".into()) } else { Err("não detectado em 10s".into()) });
    match c.restart().await {
        Ok(()) => rep.add("recuperação após crash", match c.run(s.result).await { Ok(o) if has(&o, s.result_expect) => Ok("novo kernel executa".into()), o => Err(format!("{:?}", o.map(|o| o.error))) }),
        Err(e) => rep.add("recuperação após crash", Err(e.to_string())),
    }
    // 12. encerramento limpo
    let pid = c.pid().await;
    match c.shutdown().await {
        Ok(()) => rep.add("shutdown", if !pid_alive(pid) { Ok(format!("pid {pid} encerrado")) } else { Err(format!("pid {pid} ainda vivo")) }),
        Err(e) => rep.add("shutdown", Err(e.to_string())),
    }
    rep
}

fn print_table(reports: &[(String, Report)]) {
    println!("\n## Resumo\n");
    let names: Vec<&String> = reports.iter().flat_map(|(_, r)| r.rows.iter().map(|x| &x.0)).fold(vec![], |mut a, n| { if !a.contains(&n) { a.push(n) } a });
    print!("| Capacidade |");
    for (k, _) in reports { print!(" {k} |"); }
    println!();
    print!("|---|");
    for _ in reports { print!("---|"); }
    println!();
    for n in names {
        print!("| {n} |");
        for (_, r) in reports {
            let cell = match r.rows.iter().find(|x| &x.0 == n) { Some((_, St::Pass, _)) => "✅", Some((_, St::Fail, _)) => "❌", Some((_, St::Skip, _)) => "⏭️", None => "—" };
            print!(" {cell} |");
        }
        println!();
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let specs = discover();
    match args.first().map(String::as_str) {
        Some("list") => {
            for s in &specs { println!("{:<24} {:<10} {}{}", s.name, s.language, s.display_name, if s.is_available() { String::new() } else { format!("   ⚠ DESATUALIZADO: executável não encontrado ({})", s.argv[0]) }); }
            if specs.is_empty() { println!("nenhum kernelspec encontrado (veja JUPYTER_PATH)"); }
        }
        Some("run") if args.len() >= 3 => {
            let Some(spec) = specs.iter().find(|s| s.name == args[1] || s.language == args[1]).cloned() else { eprintln!("kernel '{}' não encontrado", args[1]); std::process::exit(2) };
            let c = KernelClient::start(spec, StartOptions::default()).await.unwrap_or_else(|e| { eprintln!("falha ao iniciar: {e}"); std::process::exit(1) });
            let o = c.run(&args[2]).await.unwrap_or_else(|e| { eprintln!("falha: {e}"); std::process::exit(1) });
            print!("{}", o.stdout);
            eprint!("{}", o.stderr);
            for r in &o.results { println!("=> {}", r.get("text/plain").and_then(|v| v.as_str()).unwrap_or("(sem text/plain)")); }
            for d in &o.displays { println!("[display: {:?}]", d.keys().collect::<Vec<_>>()); }
            if let Some(e) = &o.error { println!("ERRO {}: {}", e.ename, e.evalue); }
            let _ = c.shutdown().await;
        }
        // Mantém um kernel vivo e imprime o pid: usado para testar o que acontece quando a IDE é morta à força.
        Some("hold") if args.len() >= 2 => {
            let Some(spec) = specs.iter().find(|s| s.name == args[1] || s.language == args[1]).cloned() else { eprintln!("kernel '{}' não encontrado", args[1]); std::process::exit(2) };
            let c = KernelClient::start(spec, StartOptions::default()).await.unwrap_or_else(|e| { eprintln!("falha ao iniciar: {e}"); std::process::exit(1) });
            println!("KERNEL_PID={}", c.pid().await);
            use std::io::Write;
            let _ = std::io::stdout().flush();
            loop { tokio::time::sleep(Duration::from_secs(3600)).await; }
        }
        Some("report") => {
            let want: Vec<&String> = args.iter().skip(1).collect();
            let mut reports = vec![];
            for s in specs.into_iter().filter(|s| want.is_empty() || want.iter().any(|w| **w == s.name || **w == s.language)) {
                let name = s.name.clone();
                reports.push((name, suite(s).await));
            }
            if reports.is_empty() { println!("nenhum kernel selecionado"); std::process::exit(2) }
            print_table(&reports);
            let fails: usize = reports.iter().map(|(_, r)| r.rows.iter().filter(|x| x.1 == St::Fail).count()).sum();
            println!("\n{} falha(s)", fails);
            std::process::exit(if fails > 0 { 1 } else { 0 });
        }
        _ => { eprintln!("uso: kernel-spike list | run <kernel> \"<código>\" | report [kernel ...]"); std::process::exit(2) }
    }
}
