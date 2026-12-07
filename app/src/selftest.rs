// SPDX-License-Identifier: AGPL-3.0-or-later
//! `--selftest [linguagem]`: sem janela, inicia um kernel de verdade, executa código, lê o Workspace e imprime o resultado.

use crate::kernel::{Bridge, UiEvent};
use std::time::{Duration, Instant};

pub fn run(lang: &str) -> i32 {
    let b = Bridge::new(egui::Context::default());
    b.startup();
    let wait = |pred: &mut dyn FnMut(&UiEvent) -> bool, secs: u64| -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if let Ok(ev) = b.rx.recv_timeout(Duration::from_millis(200)) {
                if pred(&ev) {
                    return true;
                }
            }
        }
        false
    };
    let mut kernel = None;
    wait(
        &mut |ev| {
            if let UiEvent::Kernels(list) = ev {
                for k in list {
                    println!("kernel: {} ({}) disponível={}", k.name, k.language, k.available);
                }
                kernel = list.iter().find(|k| k.available && k.language.eq_ignore_ascii_case(if lang == "rplot" { "r" } else { lang })).map(|k| k.name.clone());
                return true;
            }
            false
        },
        20,
    );
    let Some(k) = kernel else {
        println!("nenhum kernel para {lang}");
        return 2;
    };
    b.start(&k);
    let mut ok = false;
    wait(
        &mut |ev| {
            if let UiEvent::Started { result, .. } = ev {
                println!("iniciado: {:?}", result.as_ref().map(|s| (&s.language, &s.version)));
                ok = result.is_ok();
                return true;
            }
            false
        },
        120,
    );
    if !ok {
        b.shutdown_all();
        return 3;
    }
    let code = match lang {
        "python" => "import numpy as np\nx = np.arange(10.0)\nA = np.eye(3)\nprint('soma =', x.sum())\nx.mean()",
        "julia" => "x = collect(1.0:10.0)\nA = [1 2; 3 4]\nprintln(\"soma = \", sum(x))\nsum(x) / length(x)",
        "rplot" => "plot(1:10)",
        _ => "x <- 1:10\nA <- matrix(1:4, 2)\ncat('soma =', sum(x), '\\n')\nmean(x)",
    };
    b.execute(&k, code, "selftest-1".into());
    wait(
        &mut |ev| match ev {
            UiEvent::Iopub { msg_type, parent, content, .. } if parent.as_deref() == Some("selftest-1") && msg_type != "status" => {
                let keys: Vec<String> = content["data"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
                println!("iopub {msg_type} {keys:?}: {}", content.to_string().chars().take(160).collect::<String>());
                false
            }
            UiEvent::ExecDone { result, .. } => {
                println!("fim: {:?}", result.as_ref().map(|r| (&r.status, &r.result_text)));
                true
            }
            _ => false,
        },
        120,
    );
    b.workspace(&k);
    wait(
        &mut |ev| {
            if let UiEvent::Workspace { result, .. } = ev {
                match result {
                    Ok(ws) => {
                        for v in &ws.variables {
                            println!("var {} : {} {:?} = {}", v.name, v.type_name, v.shape, v.summary);
                        }
                    }
                    Err(e) => println!("workspace erro: {e}"),
                }
                return true;
            }
            false
        },
        60,
    );
    b.shutdown_all();
    0
}

/// `--selftest chart`: percorre o caminho inteiro do gráfico com um kernel Python de verdade —
/// executa `plt.plot` (falha, sem matplotlib), lê os números da variável pela fatia do workspace
/// e desenha as nove figuras com o renderizador interno, gravando cada uma em `shots/`.
pub fn chart() -> i32 {
    use crate::chart::{self, ChartData};
    use crate::lang::PlotKind;

    let b = Bridge::new(egui::Context::default());
    b.startup();
    let mut eventos: Vec<UiEvent> = vec![];
    let wait = |lote: &mut Vec<UiEvent>, pred: &mut dyn FnMut(&UiEvent) -> bool, secs: u64| -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if let Ok(ev) = b.rx.recv_timeout(Duration::from_millis(200)) {
                if pred(&ev) {
                    return true;
                }
                lote.push(ev);
            }
        }
        false
    };

    let mut kernel = None;
    wait(
        &mut eventos,
        &mut |ev| {
            if let UiEvent::Kernels(list) = ev {
                kernel = list.iter().find(|k| k.available && k.language.eq_ignore_ascii_case("python")).map(|k| k.name.clone());
                return true;
            }
            false
        },
        20,
    );
    let Some(k) = kernel else {
        println!("chart: nenhum kernel Python disponível");
        return 2;
    };
    println!("chart: kernel {k}");
    b.start(&k);
    let mut pronto = false;
    wait(
        &mut eventos,
        &mut |ev| {
            if let UiEvent::Started { result, .. } = ev {
                pronto = result.is_ok();
                return true;
            }
            false
        },
        180,
    );
    if !pronto {
        println!("chart: kernel não iniciou");
        b.shutdown_all();
        return 3;
    }

    // 1) matplotlib de verdade: se o pacote estiver disponível ao kernel, o PNG tem de voltar
    let mut tem_mpl = String::new();
    let mut png_do_kernel = 0;
    let codigo_plot = crate::lang::Lang::Python.plot_code(crate::lang::PlotKind::Line, "y").expect("codigo de plot");
    println!("chart: código de plot do app = {}", codigo_plot.replace('\n', " | "));
    b.execute(
        &k,
        &format!("import matplotlib\nprint('mpl', matplotlib.__version__)\nimport numpy as np\ny = np.arange(1.0, 10.0) ** 2\n{codigo_plot}"),
        "selftest-mpl".into(),
    );
    wait(
        &mut eventos,
        &mut |ev| {
            if let UiEvent::Iopub { msg_type, content, .. } = ev {
                if msg_type == "stream" {
                    if let Some(t) = content["text"].as_str() {
                        if let Some(v) = t.trim().strip_prefix("mpl ") {
                            tem_mpl = v.trim().to_string();
                        }
                    }
                }
                if msg_type == "error" {
                    let e = content["evalue"].as_str().unwrap_or_default();
                    println!("chart: o código de plot do app falhou: {}", &e.chars().take(120).collect::<String>());
                }
                if matches!(msg_type.as_str(), "display_data" | "execute_result") && !content["data"]["image/png"].is_null() {
                    png_do_kernel += 1;
                }
            }
            matches!(ev, UiEvent::ExecDone { .. })
        },
        180,
    );
    if tem_mpl.is_empty() {
        println!("chart: kernel sem matplotlib — as figuras saem do renderizador do app");
    } else {
        println!("chart: kernel com matplotlib {tem_mpl}; PNG vindo do kernel: {png_do_kernel}");
        if png_do_kernel == 0 {
            println!("chart: ATENÇÃO — matplotlib existe mas o kernel não devolveu imagem");
        }
    }

    // 2) a execução de um `plot` que falha por falta de biblioteca também tem de ser reconhecida
    let mut ename = String::new();
    b.execute(&k, "import matplotlib.pyplot as plt\nplt.plot([1, 2, 3])", "selftest-fallback".into());
    wait(
        &mut eventos,
        &mut |ev| {
            if let UiEvent::Iopub { msg_type, content, .. } = ev {
                if msg_type == "error" {
                    ename = content["ename"].as_str().unwrap_or_default().to_string();
                    let detectado = crate::app::missing_plot_library(content);
                    let evalue = content["evalue"].as_str().unwrap_or_default();
                    println!("chart: plot do kernel falhou com {ename}: {}. Detecção de 'sem biblioteca' = {detectado}", &evalue.chars().take(90).collect::<String>());
                }
            }
            matches!(ev, UiEvent::ExecDone { .. })
        },
        120,
    );

    // 2) os dados que o renderizador desenha
    let codigo = "import numpy as np\ny = np.sin(np.linspace(0.0, 12.0, 400))\nA = np.sin(np.linspace(-3, 3, 40))[:, None] * np.cos(np.linspace(-3, 3, 40))[None, :]";
    b.execute(&k, codigo, "selftest-data".into());
    wait(&mut eventos, &mut |ev| matches!(ev, UiEvent::ExecDone { .. }), 120);

    let mut falhas = 0;
    for (var, kinds) in [
        ("y", vec![PlotKind::Line, PlotKind::Area, PlotKind::Bar, PlotKind::Scatter, PlotKind::Histogram, PlotKind::Pie]),
        ("A", vec![PlotKind::Heatmap, PlotKind::Contour, PlotKind::Surf]),
    ] {
        let token = 7;
        match wait(
            &mut eventos,
            &mut |ev| {
                if let UiEvent::PlotData { result, .. } = ev {
                    if let Ok(sl) = result {
                        let data = ChartData::from_rows(&sl.name, sl.shape, &sl.rows);
                        for kind in &kinds {
                            match chart::render(*kind, &data) {
                                Some(png) => {
                                    let _ = std::fs::create_dir_all("shots");
                                    let path = format!("shots/selftest-{var}-{}.png", format!("{kind:?}").to_lowercase());
                                    let _ = std::fs::write(&path, &png);
                                    let (tons, tinta, altura) = stats(&png);
                                    println!("chart: {kind:?} de {var} ({}×{}) -> {path}: {tons} tons, {tinta} px de tinta, traço de {altura} px de altura", data.shape[1], data.shape[0]);
                                }
                                None => {
                                    println!("chart: {kind:?} de {var} NÃO desenhou");
                                    falhas += 1;
                                }
                            }
                        }
                    } else if let Err(e) = &result {
                        println!("chart: leitura de {var} falhou: {e}");
                        falhas += 1;
                    }
                    return true;
                }
                false
            },
            {
                let var = var.to_string();
                b.plot_data(&k, &var, 400, 120, token);
                120
            },
        ) {
            true => {}
            false => {
                println!("chart: sem resposta de dados para {var}");
                falhas += 1;
            }
        }
    }
    b.shutdown_all();
    println!("chart: fim com {falhas} falha(s)");
    if falhas > 0 {
        4
    } else {
        0
    }
}

/// Quantos tons, quanta tinta e (para traços) que altura a serie azul ocupa na figura.
fn stats(png: &[u8]) -> (usize, usize, i32) {
    let Ok(img) = image::load_from_memory(png) else { return (0, 0, 0) };
    let img = img.to_rgba8();
    let mut tons = std::collections::HashSet::new();
    let mut tinta = 0;
    let (mut alto, mut baixo) = (i32::MAX, i32::MIN);
    for (x, y, p) in img.enumerate_pixels() {
        let _ = x;
        tons.insert([p[0], p[1], p[2]]);
        if p[0] < 235 || p[1] < 235 || p[2] < 235 {
            tinta += 1;
        }
        if p[2] > 150 && p[0] < 90 && p[1] < 150 {
            alto = alto.min(y as i32);
            baixo = baixo.max(y as i32);
        }
    }
    (tons.len(), tinta, if baixo >= alto { baixo - alto } else { 0 })
}

/// `--selftest figure`: o caminho do PLOTS com um kernel Python de verdade — cria variáveis, lê o
/// Workspace, confere quais são plotáveis (só `x`, `M` e `lista`), lê os valores de `x` como a
/// galeria faz, monta a figura e confere o ajuste linear (a equação das capturas: y = 0.1282*x + 4.872).
pub fn figure() -> i32 {
    use crate::figure::{self, Fig, FigData, FigKind, FitKind};
    let b = Bridge::new(egui::Context::default());
    b.startup();
    let recv = |secs: u64, pred: &mut dyn FnMut(UiEvent) -> bool| -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if let Ok(ev) = b.rx.recv_timeout(Duration::from_millis(200)) {
                if pred(ev) {
                    return true;
                }
            }
        }
        false
    };
    let mut kernel = None;
    recv(20, &mut |ev| {
        if let UiEvent::Kernels(list) = ev {
            kernel = list.iter().find(|k| k.available && k.language.eq_ignore_ascii_case("python")).map(|k| k.name.clone());
            return true;
        }
        false
    });
    let Some(k) = kernel else {
        println!("figure: nenhum kernel Python disponível");
        return 2;
    };
    b.start(&k);
    let mut ok = false;
    recv(180, &mut |ev| {
        if let UiEvent::Started { result, .. } = ev {
            ok = result.is_ok();
            return true;
        }
        false
    });
    if !ok {
        println!("figure: kernel não iniciou");
        b.shutdown_all();
        return 3;
    }
    b.execute(&k, "import numpy as np\nx = np.linspace(5, 10, 40)\nM = np.outer(np.arange(3.0), np.arange(4.0))\nnome = 'teste'\nn = 3.0\nlista = [1, 2, 3]", "selftest-fig".into());
    recv(120, &mut |ev| matches!(ev, UiEvent::ExecDone { .. }));
    b.workspace(&k);
    let mut vars = vec![];
    recv(60, &mut |ev| {
        if let UiEvent::Workspace { result: Ok(ws), .. } = ev {
            vars = ws.variables;
            return true;
        }
        false
    });
    let mut falhas = 0;
    for v in &vars {
        let p = figure::plottable(v);
        let esperado = matches!(v.name.as_str(), "x" | "M" | "lista");
        println!("figure: {} ({}, {:?}) plotável = {p}", v.name, v.type_name, v.shape);
        if p != esperado {
            falhas += 1;
        }
    }
    if vars.is_empty() {
        println!("figure: Workspace vazio");
        falhas += 1;
    }
    b.plot_data(&k, "x", 1000, 200, 1);
    let mut data = None;
    recv(60, &mut |ev| {
        if let UiEvent::PlotData { result, .. } = ev {
            data = result.ok().map(|sl| FigData::from_slice(&sl));
            return true;
        }
        false
    });
    match data {
        Some(d) => {
            let mut f = Fig::new(1, "x", FigKind::Plot, d);
            let ([x0, x1, y0, y1], _, _) = f.limits();
            println!("figure: x tem {} valores; eixos [{x0} {x1}] x [{y0} {y1}]", f.data.values().len());
            if (x0, x1, y0, y1) != (0.0, 40.0, 5.0, 10.0) {
                falhas += 1;
            }
            f.fits = vec![FitKind::Poly(1)];
            let eq = f.computed_fits().first().map(|ft| ft.equation(4)).unwrap_or_default();
            println!("figure: ajuste linear: {eq}");
            if eq != "y = 0.1282*x + 4.872" {
                falhas += 1;
            }
        }
        None => {
            println!("figure: não li os valores de x");
            falhas += 1;
        }
    }
    // 3) cada tipo da galeria deve voltar do kernel como uma imagem diferente
    {
        let mut hashes: Vec<(FigKind, u64)> = vec![];
        for kind in FigKind::ALL {
            let var = match kind.data_shape() { figure::DataShape::Matrix => "M2", figure::DataShape::Xyz => "M3", figure::DataShape::Vector => "x" };
            b.execute(&k, "M2 = np.sin(np.add.outer(np.arange(20.0), np.arange(20.0)) / 4)\nM3 = np.column_stack([np.cos(np.linspace(0, 12, 60)), np.sin(np.linspace(0, 12, 60)), np.linspace(0, 3, 60)])", "selftest-m2".into());
            recv(60, &mut |ev| matches!(ev, UiEvent::ExecDone { .. }));
            b.plot_data(&k, var, 1000, 200, 2);
            let mut data = None;
            recv(60, &mut |ev| {
                if let UiEvent::PlotData { result, .. } = ev {
                    data = result.ok().map(|sl| FigData::from_slice(&sl));
                    return true;
                }
                false
            });
            let Some(d) = data else { falhas += 1; continue };
            let fig = Fig::new(1, var, kind, d);
            b.execute(&k, &figure::python_render_code(&fig), "selftest-render".into());
            let mut png: Option<Vec<u8>> = None;
            recv(120, &mut |ev| match ev {
                UiEvent::Iopub { content, .. } => {
                    if let Some(s) = content["data"]["image/png"].as_str() {
                        use base64::Engine;
                        let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
                        png = base64::engine::general_purpose::STANDARD.decode(clean).ok();
                    }
                    false
                }
                UiEvent::ExecDone { .. } => true,
                _ => false,
            });
            match png {
                Some(bytes) => {
                    use std::hash::{Hash, Hasher};
                    let mut h = std::collections::hash_map::DefaultHasher::new();
                    bytes.hash(&mut h);
                    println!("figure: render {} -> {} bytes", kind.label(), bytes.len());
                    hashes.push((kind, h.finish()));
                }
                None => {
                    println!("figure: render {} SEM imagem", kind.label());
                    falhas += 1;
                }
            }
        }
        let distintos: std::collections::HashSet<_> = hashes.iter().map(|(_, h)| *h).collect();
        println!("figure: {} tipos, {} imagens distintas", hashes.len(), distintos.len());
        if distintos.len() != hashes.len() {
            falhas += 1;
        }
    }
    b.shutdown_all();
    println!("figure: fim com {falhas} falha(s)");
    if falhas > 0 {
        4
    } else {
        0
    }
}

/// Roda o código do Plotly (`julia_plotly_code`) num kernel Julia real e confere que volta `text/html`.
/// Com um caminho como argumento, grava o HTML recebido nele (para abrir no webview do app).
pub fn plotly(save: Option<&str>) -> i32 {
    use crate::figure::{self, Fig, FigData, FigKind};
    let b = Bridge::new(egui::Context::default());
    b.startup();
    let recv = |secs: u64, pred: &mut dyn FnMut(UiEvent) -> bool| -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if let Ok(ev) = b.rx.recv_timeout(Duration::from_millis(200)) {
                if pred(ev) {
                    return true;
                }
            }
        }
        false
    };
    let mut kernel = None;
    recv(20, &mut |ev| {
        if let UiEvent::Kernels(list) = ev {
            kernel = list.iter().find(|k| k.available && k.language.eq_ignore_ascii_case("julia")).map(|k| k.name.clone());
            return true;
        }
        false
    });
    let Some(k) = kernel else {
        println!("plotly: nenhum kernel Julia disponível");
        return 2;
    };
    b.start(&k);
    let mut ok = false;
    recv(300, &mut |ev| {
        if let UiEvent::Started { result, .. } = ev {
            ok = result.is_ok();
            return true;
        }
        false
    });
    if !ok {
        println!("plotly: kernel não iniciou");
        b.shutdown_all();
        return 3;
    }
    let grid = FigData { grid: (0..20).map(|r| (0..20).map(|c| Some((r as f64 / 3.0).sin() * (c as f64 / 3.0).cos())).collect()).collect() };
    let mut falhas = 0;
    let wanted = crate::app_env::var("MATCRAFT_PLOTLY_KIND").ok().and_then(|l| FigKind::from_label(&l.replace('_', " ")));
    for kind in [wanted.unwrap_or(FigKind::Surf), FigKind::Plot, FigKind::Bar] {
        let data = if kind.data_shape() == figure::DataShape::Matrix { grid.clone() } else { FigData::from_vec(&[1.0, 3.0, 2.0, 5.0, 4.0]) };
        let fig = Fig::new(1, "v", kind, data);
        b.execute(&k, &figure::julia_plotly_code(&fig), format!("selftest-plotly-{}", kind.label()));
        let mut html: Option<String> = None;
        let mut erro: Option<String> = None;
        let mut avisos = 0;
        recv(300, &mut |ev| match ev {
            UiEvent::Iopub { msg_type, content, .. } => {
                if let Some(h) = content["data"]["text/html"].as_str() {
                    html = Some(h.to_string());
                }
                if msg_type == "stream" {
                    let text = content["text"].as_str().unwrap_or("");
                    if text.contains("Warning") || text.contains("PlotlyBase") {
                        avisos += 1;
                        println!("plotly: AVISO do kernel: {}", text.lines().next().unwrap_or(""));
                    }
                }
                false
            }
            UiEvent::ExecDone { result, .. } => {
                if let Err(e) = result {
                    erro = Some(e);
                }
                true
            }
            _ => false,
        });
        match html {
            Some(_) if avisos > 0 => {
                println!("plotly: {} -> {avisos} aviso(s) no stderr", kind.label());
                falhas += 1;
            }
            Some(h) if h.contains("Plotly") => {
                println!("plotly: {} -> HTML de {} bytes com Plotly", kind.label(), h.len());
                if Some(kind) == wanted.or(Some(FigKind::Surf)) {
                    if let Some(path) = save {
                        let _ = std::fs::write(path, &h);
                        println!("plotly: HTML da superfície salvo em {path}");
                    }
                }
            }
            Some(_) => {
                println!("plotly: {} -> HTML sem Plotly", kind.label());
                falhas += 1;
            }
            None => {
                println!("plotly: {} -> SEM HTML (erro: {erro:?})", kind.label());
                falhas += 1;
            }
        }
    }
    b.shutdown_all();
    println!("plotly: fim com {falhas} falha(s)");
    if falhas > 0 { 4 } else { 0 }
}

/// O hook do matplotlib (`figure_hook.py`) num kernel Python real: a figura exibida chega com a marca
/// `application/vnd.matcraft.figure+json` (mesmo depois de `import pyplot`) e `matcraft_fig.apply` a edita e reexibe.
pub fn kernel_figure() -> i32 {
    let b = Bridge::new(egui::Context::default());
    b.startup();
    let recv = |secs: u64, pred: &mut dyn FnMut(UiEvent) -> bool| -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(secs) {
            if let Ok(ev) = b.rx.recv_timeout(Duration::from_millis(200)) {
                if pred(ev) {
                    return true;
                }
            }
        }
        false
    };
    let mut kernel = None;
    recv(20, &mut |ev| {
        if let UiEvent::Kernels(list) = ev {
            kernel = list.iter().find(|k| k.available && k.language.eq_ignore_ascii_case("python")).map(|k| k.name.clone());
            return true;
        }
        false
    });
    let Some(k) = kernel else {
        println!("kfigure: nenhum kernel Python disponível");
        return 2;
    };
    b.start(&k);
    let mut ok = false;
    recv(180, &mut |ev| {
        if let UiEvent::Started { result, .. } = ev {
            ok = result.is_ok();
            return true;
        }
        false
    });
    if !ok {
        println!("kfigure: kernel não iniciou");
        return 3;
    }
    let mut falhas = 0;
    let mut run = |code: &str, tag: &str| -> (Option<serde_json::Value>, Option<Vec<u8>>, Option<String>) {
        b.execute(&k, code, tag.to_string());
        let (mut marker, mut png, mut error) = (None, None, None);
        recv(120, &mut |ev| match ev {
            UiEvent::Iopub { content, .. } => {
                let data = &content["data"];
                if let Some(m) = data.get("application/vnd.matcraft.figure+json") {
                    marker = Some(m.clone());
                }
                if let Some(s) = data["image/png"].as_str() {
                    use base64::Engine;
                    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
                    png = base64::engine::general_purpose::STANDARD.decode(clean).ok();
                }
                false
            }
            UiEvent::ExecDone { result, .. } => {
                if let Err(e) = result {
                    error = Some(e);
                }
                true
            }
            _ => false,
        });
        (marker, png, error)
    };
    // o hook é instalado pelo app ao iniciar o kernel; aqui, como o selftest não é o app, instala-se igual
    run(include_str!("kernel_code/figure_hook.py"), "kfigure-hook");
    let (marker, first_png, error) = run("import matplotlib.pyplot as plt\nplt.plot([1, 3, 2, 5], label='serie')\nplt.title('original')\nplt.show()", "kfigure-plot");
    println!("kfigure: erro={error:?}");
    let id = marker.as_ref().and_then(|m| m["number"].as_u64());
    match (&marker, &first_png) {
        (Some(m), Some(png)) => println!("kfigure: figura {} com marca; título={:?}; PNG de {} bytes", m["number"], m["title"], png.len()),
        _ => {
            println!("kfigure: SEM marca ou sem PNG (marca={}, png={})", marker.is_some(), first_png.is_some());
            falhas += 1;
        }
    }
    if let Some(id) = id {
        let code = format!("import json, matcraft_fig\nmatcraft_fig.apply({id}, json.loads({}))", serde_json::to_string(r##"{"title":"editado","subtitle":"sub","xlabel":"X","legend":true,"xgrid":true,"lines":{"0":{"color":"#d95319","width":3.0}}}"##).unwrap());
        let (marker2, png2, error) = run(&code, "kfigure-apply");
        let changed = match (&first_png, &png2) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        };
        let m2 = marker2.unwrap_or_default();
        println!("kfigure: depois de editar: título={:?} xlabel={:?} legenda={} grade x={} cor={:?}; PNG mudou={changed}; erro={error:?}", m2["title"], m2["xlabel"], m2["legend"], m2["xgrid"], m2["lines"][0]["color"]);
        if !changed || m2["title"] != "editado\nsub" || m2["legend"] != true || m2["xgrid"] != true || m2["lines"][0]["color"] != "#d95319" {
            falhas += 1;
        }
    }
    b.shutdown_all();
    println!("kfigure: fim com {falhas} falha(s)");
    if falhas > 0 { 4 } else { 0 }
}
