// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runtime do Craft Framework: um `Host` instalado uma vez e os hooks `embed`.
//!
//! O `Host` leva os serviços (jobs, settings, arquivos, comandos) que as features do
//! framework leem com `Host::of(ui)`. Os hooks `embed` são o que o runtime precisa de um app
//! que tem o seu próprio `eframe::App`: `before_input` a cada quadro, `logic` a cada quadro e
//! `before_ui` a cada passo (nativo). Ver `craft-framework.md` §2.2.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use craft::host::{self, AppInfo, Host};
use craft::i18n::{CatalogSource, I18n, Lang};

use crate::app::Action;

#[cfg(not(target_arch = "wasm32"))]
use craft::automation::args::{ControlOptions, EnvNames};
#[cfg(not(target_arch = "wasm32"))]
use craft::automation::control::{ControlChannel, Reply};
#[cfg(not(target_arch = "wasm32"))]
use craft::automation::server::{self, Listening};
#[cfg(not(target_arch = "wasm32"))]
use craft::ui::runtime::windows::WindowHost;
use craft::ui::runtime::env::RootEnv;

/// O tema do app. JSON validado no primeiro teste deste módulo: `parse` roda `ThemeDef::validate`.
const THEME_JSON: &[u8] = include_bytes!("../themes/matcraft.json");
/// Os overrides de tamanho do app (`AppSizes::parse`).
const SIZES_JSON: &[u8] = include_bytes!("../themes/sizes.json");

/// O que fica vivo enquanto o app roda.
pub(crate) struct Runtime {
    host: Arc<Host>,
    /// O `Env` raiz: tema, tamanhos e as escolhas de aparência. Vai no `FrameInput` a cada quadro;
    /// é dele que o `StyleCx` tira os `Tokens`.
    root: RootEnv,
    /// Comandos que o runtime disparou desde o último quadro (os chords do keymap do framework).
    fired: Mutex<Vec<Action>>,
    /// Ações pedidas de fora por `ui.set`: não são teclas, então o foco no terminal não as barra.
    pending: Mutex<Vec<Action>>,
    /// Abas que `ui.set` pediu para ativar sem mudar seu lugar no dock.
    pending_focus: Mutex<Vec<crate::dock::Panel>>,
    /// Código pedido de fora por `engine.execute`, à espera de o app o mandar ao kernel.
    engine: Mutex<Vec<String>>,
    /// Cliques pedidos por `ui.click`, à espera do próximo `raw_input_hook`.
    clicks: Mutex<Vec<egui::Pos2>>,
    /// Soltas pendentes: um clique é pressa num quadro e solta no seguinte, como a entrada real
    /// (com pressa e solta juntas, um popup abre e fecha no mesmo gesto).
    releases: Mutex<Vec<egui::Pos2>>,
    /// O canal de controle (`--control`), que traz pedidos de fora para o app responder (P0.5).
    #[cfg(not(target_arch = "wasm32"))]
    control: Mutex<Option<ControlChannel>>,
    /// O servidor do canal: vive enquanto o app roda.
    #[cfg(not(target_arch = "wasm32"))]
    control_server: Mutex<Option<Listening>>,
    /// Capturas pedidas pelo canal que ainda não voltaram do backend.
    #[cfg(not(target_arch = "wasm32"))]
    pending_shots: Mutex<Vec<PendingShot>>,
}

/// Um `ui.screenshot` à espera da imagem: o pedido, o destino e onde o callback deixa o resultado.
#[cfg(not(target_arch = "wasm32"))]
struct PendingShot {
    request: craft::automation::control::ControlRequest,
    path: std::path::PathBuf,
    result: Arc<Mutex<Option<Result<(), String>>>>,
}

/// Os `--control`/`--control-token`/`--control-token-file` da linha de comando.
#[cfg(not(target_arch = "wasm32"))]
fn control_flags() -> ControlOptions {
    let mut options = ControlOptions::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--control" => options.port = args.next().and_then(|value| value.parse().ok()),
            "--control-token" => options.token = args.next(),
            "--control-token-file" => options.token_file = args.next().map(std::path::PathBuf::from),
            _ => {}
        }
    }
    options
}

/// Sobe o servidor de controle, se a linha de comando pediu.
#[cfg(not(target_arch = "wasm32"))]
fn start_control(ctx: &egui::Context) -> (Option<ControlChannel>, Option<Listening>) {
    let options = match ControlOptions::resolve(control_flags(), &EnvNames::for_app("MATCRAFT")) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("MATCraft: opções do canal de controle: {error:?}");
            return (None, None);
        }
    };
    let Some(port) = options.port else { return (None, None) };
    let token = match options.server_token() {
        Ok(token) => token,
        Err(error) => {
            eprintln!("MATCraft: token do canal de controle: {error:?}");
            return (None, None);
        }
    };
    eprintln!("MATCraft: {}", options.token_notice(&token));
    match server::listen(port, token, WindowHost::of(ctx)) {
        Ok((requests, listening)) => {
            eprintln!("MATCraft: control server listening on {}", listening.addr);
            (Some(ControlChannel::new(requests)), Some(listening))
        }
        Err(error) => {
            eprintln!("MATCraft: canal de controle indisponível: {error}");
            (None, None)
        }
    }
}

/// O catálogo do app, no formato do `craft-i18n`: contexto vazio, inglês como fonte.
const CATALOG_PT_BR: &str = include_str!("../i18n/pt-br.tsv");

thread_local! {
    /// O tradutor do app, para código que não tem um `Ui` à mão (é o mesmo `I18n` que vai no
    /// `Host`; nenhum segundo catálogo).
    static TRANSLATOR: RefCell<Option<(Arc<I18n>, Lang)>> = const { RefCell::new(None) };
}

/// Monta o `I18n` com o catálogo pt-BR do app e o idioma padrão.
fn build_i18n() -> Option<(Arc<I18n>, Lang)> {
    let source: CatalogSource = Box::new(|| Ok(CATALOG_PT_BR.to_string()));
    let (i18n, problems) = I18n::from_sources(
        [("pt-br".to_string(), Some("Português (Brasil)".to_string()), source)],
        &["pt-br"],
    );
    for problem in problems {
        eprintln!("MATCraft: catálogo de tradução: {problem}");
    }
    let lang = i18n.from_code("pt-br")?;
    Some((Arc::new(i18n), lang))
}

/// A palavra da interface, traduzida para o idioma em vigor.
///
/// A fonte é o **inglês**: é a coluna de origem do catálogo do framework, e é o que o app
/// escreve no código (`tr("Close")`). Sem tradutor instalado (testes que não montam o runtime)
/// devolve a própria fonte.
pub(crate) fn tr(source: &str) -> String {
    TRANSLATOR.with(|slot| match &*slot.borrow() {
        Some((i18n, lang)) => i18n.t(*lang, source).to_string(),
        None => source.to_string(),
    })
}

/// O `Env` raiz com o tema `matcraft` e os tamanhos do app.
fn root_env() -> RootEnv {
    let mut root = RootEnv::default();
    match craft::theme::format::parse(THEME_JSON) {
        Ok(file) => root = root.library_theme(Arc::new(file.theme)),
        // Um tema que não valida não derruba o app: ele abre com o tema do suite.
        Err(errors) => eprintln!("MATCraft: tema matcraft inválido, usando o do suite: {errors:?}"),
    }
    root.sizes = Arc::new(craft::theme::AppSizes::parse_or_default(SIZES_JSON));
    root
}

impl Runtime {
    /// Instala o `Host` e (no nativo) o runtime do framework sobre o contexto do egui.
    pub(crate) fn install(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let i18n = build_i18n();
        if let Some((i18n, lang)) = &i18n {
            TRANSLATOR.with(|slot| *slot.borrow_mut() = Some((Arc::clone(i18n), *lang)));
        }
        let mut builder = Host::builder(AppInfo {
            id: "matcraft",
            name: "MATCraft",
            version: env!("CARGO_PKG_VERSION"),
        })
        .jobs(host::default_jobs());
        if let Some((i18n, lang)) = &i18n {
            builder = builder.i18n(Arc::clone(i18n)).lang(*lang);
        }
        let host = Arc::new(builder.build());
        // `install` consome um `Host`; o clone copia os `Arc`s e a geração, então o host que
        // fica instalado e o que vai no `FrameInput` são o mesmo em tudo o que importa.
        (*host).clone().install(ctx);

        #[cfg(not(target_arch = "wasm32"))]
        {
            use craft::ui::fonts::{FontRef, I18nScripts, UiFonts};
            use craft::ui::{shell::embed, InstallSpec};

            let spec = InstallSpec::new(
                craft::host::target::ShellInfo::current(),
                Arc::new(craft::window::system::NoWindows),
            );
            let scripts = I18nScripts;
            let fonts = UiFonts::new(&scripts).app_face(
                "Liberation Sans",
                egui::FontData::from_static(include_bytes!("../assets/fonts/LiberationSans-Regular.ttf")),
                &[FontRef::proportional()],
            );
            if let Err(error) = embed::install(ctx, spec, &fonts) {
                eprintln!("MATCraft: runtime do Craft não instalou: {error:?}");
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        let (control, server) = start_control(ctx);
        Self {
            host,
            root: root_env(),
            fired: Mutex::new(Vec::new()),
            pending: Mutex::new(Vec::new()),
            pending_focus: Mutex::new(Vec::new()),
            engine: Mutex::new(Vec::new()),
            clicks: Mutex::new(Vec::new()),
            releases: Mutex::new(Vec::new()),
            #[cfg(not(target_arch = "wasm32"))]
            control: Mutex::new(control),
            #[cfg(not(target_arch = "wasm32"))]
            control_server: Mutex::new(server),
            #[cfg(not(target_arch = "wasm32"))]
            pending_shots: Mutex::new(Vec::new()),
        }
    }

    /// A cada quadro, antes do input do egui: entrega ao runtime o que ele acumulou e o `Host`.
    pub(crate) fn before_input(&self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use craft::ui::runtime::frame::FrameInput;
            use craft::ui::shell::embed;

            let host = Arc::clone(&self.host);
            let root = self.root.clone();
            let fired = &self.fired;
            embed::before_input(ctx, move |output| {
                // Os comandos que o keymap do framework resolveu viram `Action` para o app
                // executar no quadro (P1.6). O resto do `FrameOutput` ainda não é lido.
                if !output.fired.is_empty() {
                    if let Ok(mut queue) = fired.lock() {
                        for event in &output.fired {
                            if let Some(action) = crate::commands::Cmd::action_of(&event.command) {
                                queue.push(action);
                            }
                        }
                    }
                }
                FrameInput::new(root.clone()).host(Arc::clone(&host))
            });
            self.poll_control(ctx);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }

    /// A cada quadro: o caminho de fecho da janela raiz.
    pub(crate) fn logic(&self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        craft::ui::shell::embed::logic(ctx, || craft::ui::shell::embed::CloseDecision::Close);
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }

    /// Responde os pedidos do canal de controle que chegaram desde o último quadro (P0.5).
    ///
    /// A tabela é a do app: o que não está nela responde erro em vez de fingir sucesso. O
    /// `ui.resize` já vale; captura, inspeção e `ui.set` entram nas próximas passadas.
    #[cfg(not(target_arch = "wasm32"))]
    fn poll_control(&self, ctx: &egui::Context) {
        let mut guard = match self.control.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        let Some(channel) = guard.as_mut() else { return };
        // Primeiro, as capturas que já voltaram do backend.
        let finished = {
            let mut pending = match self.pending_shots.lock() {
                Ok(pending) => pending,
                Err(_) => return,
            };
            let mut finished = Vec::new();
            let mut waiting = Vec::with_capacity(pending.len());
            for shot in pending.drain(..) {
                match shot.result.lock().ok().and_then(|mut slot| slot.take()) {
                    Some(outcome) => finished.push((shot, outcome)),
                    None => waiting.push(shot),
                }
            }
            *pending = waiting;
            finished
        };
        for (shot, outcome) in finished {
            let reply = Reply::from_result(match outcome {
                Ok(()) => Ok(serde_json::json!({ "path": shot.path.display().to_string() })),
                Err(error) => Err(error),
            });
            channel.settle(shot.request, reply, None, 0.0);
        }

        // Entrada sintética primeiro (o `next_request_if` só tira do topo da fila): um passo por
        // pass, como a entrada de verdade. A resposta sai quando o host terminar de aplicar
        // (`Reply::AfterInput`), o que o `poll_input` fecha.
        let host = WindowHost::of(ctx);
        while let Some(request) = channel.next_request_if(craft::automation::synthetic::is_input_method) {
            let method = request.method.clone();
            // O app não tem canvas: coordenada de documento não mapeia para a tela.
            let no_map: craft::automation::synthetic::DocumentMap<'_> = &|_, _| None;
            let outcome = craft::automation::synthetic::input_method(
                &method,
                &request.params,
                &host,
                egui::ViewportId::ROOT,
                no_map,
            );
            let reply = match outcome {
                Some(Ok(())) => Reply::AfterInput,
                Some(Err(error)) => Reply::from_result(Err(error)),
                None => Reply::from_result(Err(format!("método não implementado: {method}"))),
            };
            channel.settle(request, reply, None, 0.0);
        }
        channel.poll_input(&host);

        while let Some(request) = channel.next_request() {
            let method = request.method.clone();
            let reply = match method.as_str() {
                "ui.resize" => match resize_params(&request.params) {
                    Ok(size) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
                        Reply::from_result(Ok(serde_json::json!({
                            "width": size.x,
                            "height": size.y,
                        })))
                    }
                    Err(error) => Reply::from_result(Err(error)),
                },
                // `ui.click`: um clique de verdade no próximo quadro, em pontos da janela.
                "ui.click" => match click_point(&request.params) {
                    Ok(point) => {
                        if let Ok(mut queue) = self.clicks.lock() {
                            queue.push(point);
                        }
                        Reply::from_result(Ok(serde_json::json!({ "clicked": [point.x, point.y] })))
                    }
                    Err(error) => Reply::from_result(Err(error)),
                },
                // `engine.execute`: manda o código ao kernel ativo no próximo quadro. A resposta
                // é imediata (`submitted`): o kernel corre em segundo plano, e quem captura espera
                // com `ui.wait`.
                "engine.execute" => match request.params.get("code").and_then(|code| code.as_str()).filter(|code| !code.trim().is_empty()) {
                    Some(code) => {
                        if let Ok(mut queue) = self.engine.lock() {
                            queue.push(code.to_string());
                        }
                        Reply::from_result(Ok(serde_json::json!({ "submitted": true })))
                    }
                    None => Reply::from_result(Err("`engine.execute` espera `code`".into())),
                },
                "ui.set" => match crate::commands::set_actions(&request.params) {
                    Ok(set) => {
                        let applied = set.actions.len() + set.focus.len();
                        if let Ok(mut queue) = self.pending.lock() {
                            queue.extend(set.actions);
                        }
                        if let Ok(mut queue) = self.pending_focus.lock() {
                            queue.extend(set.focus);
                        }
                        Reply::from_result(Ok(serde_json::json!({ "applied": applied })))
                    }
                    Err(error) => Reply::from_result(Err(error)),
                },
                "ui.screenshot" => match shot_params(&request.params) {
                    Ok(path) => {
                        let result: Arc<Mutex<Option<Result<(), String>>>> = Arc::new(Mutex::new(None));
                        let written = Arc::clone(&result);
                        let target = path.clone();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(
                            move |image| {
                                let outcome = crate::png::write_png(&target, &image);
                                if let Ok(mut slot) = written.lock() {
                                    *slot = Some(outcome);
                                }
                            },
                        )));
                        if let Ok(mut pending) = self.pending_shots.lock() {
                            pending.push(PendingShot { request, path, result });
                        }
                        // A resposta sai quando a imagem chegar, no próximo quadro.
                        continue;
                    }
                    Err(error) => Reply::from_result(Err(error)),
                },
                // `ui.find` (e o que mais o módulo de acesso responder) sobre a árvore de acesso
                // que o `poll_input` mantém.
                other => match craft::automation::access::access_method(other, &request.params, &host, egui::ViewportId::ROOT) {
                    Some(result) => Reply::from_result(result),
                    None => Reply::from_result(Err(format!("método não implementado: {other}"))),
                },
            };
            channel.settle(request, reply, None, 0.0);
        }
    }

    /// Põe um comando na fila como se o keymap o tivesse disparado (só em teste).
    #[cfg(test)]
    pub(crate) fn queue_action(&self, action: Action) {
        if let Ok(mut queue) = self.fired.lock() {
            queue.push(action);
        }
    }

    /// Os comandos que o runtime disparou desde a última chamada.
    pub(crate) fn take_actions(&self) -> Vec<Action> {
        self.fired.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
    }

    /// Os cliques pedidos por `ui.click`, para o `raw_input_hook` pôr no `RawInput`.
    pub(crate) fn take_clicks(&self) -> Vec<egui::Pos2> {
        self.clicks.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
    }

    /// As soltas pendentes dos cliques do quadro anterior.
    pub(crate) fn take_releases(&self) -> Vec<egui::Pos2> {
        self.releases.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
    }

    /// Guarda a solta de um clique para o quadro seguinte.
    pub(crate) fn hold_release(&self, at: egui::Pos2) {
        if let Ok(mut queue) = self.releases.lock() {
            queue.push(at);
        }
    }

    /// O código pedido de fora (por `engine.execute`), para o app mandar ao kernel.
    pub(crate) fn take_engine(&self) -> Vec<String> {
        self.engine.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
    }

    /// As ações pedidas de fora (por `ui.set`), que não passam pelo guard de foco.
    pub(crate) fn take_pending(&self) -> Vec<Action> {
        self.pending.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
    }

    /// Abas a ativar no dock sem passar por `place_panel`.
    pub(crate) fn take_pending_focus(&self) -> Vec<crate::dock::Panel> {
        self.pending_focus.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
    }

    /// A cada passo (nativo): entrega a janela nativa ao runtime antes da UI do app.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn before_ui(&self, ctx: &egui::Context, frame: &eframe::Frame) {
        craft::ui::shell::embed::before_ui(ctx, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_file_is_valid_and_pins_the_matlab_surface() {
        let file = craft::theme::format::parse(THEME_JSON).expect("o tema do app precisa validar");
        assert_eq!(file.theme.id.as_str(), "matcraft");

        let app = craft::theme::AppId::parse("matcraft").expect("id do app válido");
        let appearance = craft::theme::Appearance {
            mode: craft::theme::Mode::Light,
            contrast: craft::theme::Contrast::Standard,
            size: craft::theme::Size::Compact,
            text_size: craft::theme::TextSize::Small,
            reduced_motion: false,
        };
        let resolved = craft::theme::resolve(&file.theme, appearance, Some(&app));
        // O corpo do painel no MATLAB é branco; o cinza do desktop é `surface.background`
        // (o dock pinta o corpo do grupo com `SurfaceKind::Panel` — D35).
        assert_eq!(
            resolved.tokens.color.surface.panel,
            craft::theme::Rgba([0xff, 0xff, 0xff, 0xff]),
            "surface.panel é o branco do corpo do painel"
        );
        assert_eq!(
            resolved.tokens.color.surface.background,
            craft::theme::Rgba([0xe6, 0xe6, 0xe6, 0xff]),
            "surface.background é o cinza do desktop"
        );
        assert_eq!(
            resolved.tokens.color.text.normal,
            craft::theme::Rgba([0x21, 0x21, 0x21, 0xff]),
            "text.normal é o crate::theme::text() do MATLAB"
        );
        assert!(
            resolved.warnings.is_empty(),
            "o tema não pode ter par de contraste abaixo do mínimo: {:?}",
            resolved.warnings
        );
    }

    #[test]
    fn the_size_overrides_parse() {
        assert!(craft::theme::AppSizes::parse(SIZES_JSON).is_ok(), "sizes.json precisa passar no parser");
    }
}

#[cfg(test)]
mod i18n_tests {
    use super::*;

    #[test]
    fn the_catalog_translates_an_english_source_and_keeps_the_rest() {
        let (i18n, lang) = build_i18n().expect("catálogo pt-BR monta");
        assert_eq!(i18n.t(lang, "Close"), "Fechar");
        // Uma fonte sem linha no catálogo volta como veio (o inglês do framework).
        assert_eq!(i18n.t(lang, "A word this app never wrote"), "A word this app never wrote");
    }

    #[test]
    fn without_a_translator_the_source_is_returned() {
        assert_eq!(tr("Close"), "Close");
    }
}

/// `ui.resize`: `{ "width": f32, "height": f32 }` em pontos.
#[cfg(not(target_arch = "wasm32"))]
fn resize_params(params: &serde_json::Value) -> Result<egui::Vec2, String> {
    let width = params.get("width").and_then(serde_json::Value::as_f64).ok_or("falta `width` numérico")?;
    let height = params.get("height").and_then(serde_json::Value::as_f64).ok_or("falta `height` numérico")?;
    if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
        return Err("largura e altura precisam ser positivas".into());
    }
    Ok(egui::vec2(width as f32, height as f32))
}

/// O canal de controle, de ponta a ponta: cliente real, servidor real, autenticação e resposta.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod control_tests {
    use super::{resize_params, shot_params, ControlChannel, Reply, WindowHost};
    use craft::automation::client::ControlClient;
    use craft::automation::security::generate_token;
    use craft::automation::server;
    use std::time::Duration;

    #[test]
    fn resize_params_reads_the_two_numbers_and_refuses_the_rest() {
        let size = resize_params(&serde_json::json!({ "width": 900.0, "height": 700.0 })).expect("válido");
        assert_eq!((size.x, size.y), (900.0, 700.0));
        assert!(resize_params(&serde_json::json!({ "width": 900.0 })).is_err());
        assert!(resize_params(&serde_json::json!({ "width": 0.0, "height": 10.0 })).is_err());
    }

    #[test]
    fn a_screenshot_request_names_a_path_and_the_writer_makes_a_readable_png() {
        assert!(shot_params(&serde_json::json!({})).is_err());
        assert!(shot_params(&serde_json::json!({ "path": "   " })).is_err());
        let path = shot_params(&serde_json::json!({ "path": "/tmp/x.png" })).expect("path válido");

        let dir = std::env::temp_dir().join(format!("matcraft-shot-{}", std::process::id()));
        let nested = dir.join("nested");
        let target = nested.join("shot.png");
        let image = egui::ColorImage::new([3, 2], vec![egui::Color32::from_rgb(10, 20, 30); 6]);
        crate::png::write_png(&target, &image).expect("grava o png");
        let decoded = image::open(&target).expect("lê o png").to_rgba8();
        assert_eq!(decoded.dimensions(), (3, 2));
        assert_eq!(decoded.get_pixel(1, 1).0, [10, 20, 30, 255]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(path.to_string_lossy(), "/tmp/x.png");
    }

    #[test]
    fn the_control_channel_answers_resize_and_refuses_what_it_does_not_know() {
        let ctx = egui::Context::default();
        let token = generate_token().expect("token novo");
        let (requests, listening) = server::listen(0, token.clone(), WindowHost::of(&ctx)).expect("servidor sobe");
        let addr = listening.addr;
        let mut channel = ControlChannel::new(requests);

        let client = std::thread::spawn(move || {
            let mut client = ControlClient::connect(addr, &token).expect("conecta e autentica");
            let resized = client.call("ui.resize", serde_json::json!({ "width": 900.0, "height": 700.0 }));
            let unknown = client.call("engine.execute", serde_json::json!({}));
            (resized, unknown)
        });

        // Serve os dois pedidos: o cliente bloqueia até a resposta.
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let mut served = 0;
        while served < 2 && std::time::Instant::now() < deadline {
            let Some(request) = channel.next_request() else {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            };
            let reply = match request.method.as_str() {
                "ui.resize" => Reply::from_result(
                    resize_params(&request.params).map(|size| serde_json::json!({ "width": size.x, "height": size.y })),
                ),
                other => Reply::from_result(Err(format!("método não implementado: {other}"))),
            };
            channel.settle(request, reply, None, 0.0);
            served += 1;
        }

        let (resized, unknown) = client.join().expect("a thread do cliente termina");
        assert!(resized.is_ok(), "ui.resize respondeu: {resized:?}");
        let error = unknown.expect_err("método desconhecido tem de falhar");
        assert!(error.contains("não implementado"), "erro inesperado: {error}");
    }
}

/// `ui.screenshot`: `{ "path": "…png" }` — onde a captura é gravada.
#[cfg(not(target_arch = "wasm32"))]
fn shot_params(params: &serde_json::Value) -> Result<std::path::PathBuf, String> {
    let path = params.get("path").and_then(serde_json::Value::as_str).ok_or("falta `path`")?;
    if path.trim().is_empty() {
        return Err("`path` vazio".into());
    }
    Ok(std::path::PathBuf::from(path))
}

/// `ui.click`: `{ "x": f32, "y": f32 }` em pontos da janela.
#[cfg(not(target_arch = "wasm32"))]
fn click_point(params: &serde_json::Value) -> Result<egui::Pos2, String> {
    let x = params.get("x").and_then(serde_json::Value::as_f64).ok_or("falta `x` numérico")?;
    let y = params.get("y").and_then(serde_json::Value::as_f64).ok_or("falta `y` numérico")?;
    Ok(egui::pos2(x as f32, y as f32))
}
