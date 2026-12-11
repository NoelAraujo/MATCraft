// SPDX-License-Identifier: AGPL-3.0-or-later
//! Figuras interativas (Plotly): pedido ao kernel Julia e o webview que ocupa o canvas da janela Figures.

use super::*;
use egui::Rect;

/// Altura da barra de ações acima do webview (desenho do componente).
const ACTION_BAR_H: f32 = 26.0;
/// Respiro interno da barra de ações: horizontal e vertical.
const ACTION_BAR_PAD: egui::Vec2 = egui::vec2(6.0, 2.0);
/// Altura da barra de edição de título/rótulo, logo abaixo da de ações.
const EDIT_BAR_H: f32 = 28.0;
/// Respiro interno da barra de edição: horizontal e vertical.
const EDIT_BAR_PAD: egui::Vec2 = egui::vec2(6.0, 3.0);
/// Corpo do aviso de que a visualização interativa não está disponível.
const UNAVAILABLE_PT: f32 = 13.0;

/// Janela do app que hospeda o webview.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum WebHost {
    /// a janela principal (a Figures está embutida nela, como nas capturas com --screenshot)
    Root,
    /// a janela Figures (viewport secundário, localizado pelo título no X11)
    Figures,
}

/// Aviso injetado no fim do HTML: o Plots.jl carrega o plotly.js por CDN, então sem internet a página ficaria em branco.
/// Também informa ao app, por IPC, quantos gráficos foram desenhados.
const OFFLINE_NOTICE: &str = r##"<style>html,body{margin:0;height:100%;overflow:hidden}</style><script>
// o Plots.jl fixa 600x400; aqui o gráfico passa a ocupar todo o webview e acompanha o redimensionamento da janela
function sdSay(t){if(window.ipc){window.ipc.postMessage(t)}}
function sdFit(){var d=document.querySelector('.js-plotly-plot');if(!d){return false}
if(!window.require){sdSay('fit:sem-require');return false}
d.style.width='100vw';d.style.height='100vh';
sdSay('fit:inicio '+d.offsetWidth+'x'+d.offsetHeight);
try{require(['plotly'],function(P){try{P.relayout(d,{width:d.offsetWidth,height:d.offsetHeight});sdSay('fit:ok '+d.offsetWidth+'x'+d.offsetHeight)}catch(e){sdSay('fit:erro-relayout '+e)}},function(e){sdSay('fit:erro-require '+e)})}catch(e){sdSay('fit:erro '+e)}return true}
window.addEventListener('resize',sdFit);
var sdTimer=setInterval(function(){if(sdFit()){clearInterval(sdTimer)}},300);
setTimeout(function(){var n=document.querySelectorAll('.js-plotly-plot').length;
if(window.ipc){window.ipc.postMessage('plotly:graficos='+n+' titulos='+document.querySelectorAll('.gtitle').length+' divs='+document.querySelectorAll('.js-plotly-plot').length+' tamanho='+window.innerWidth+'x'+window.innerHeight)}
if(n===0){document.body.insertAdjacentHTML('afterbegin','<p style="font-family:sans-serif;color:#b03333;padding:12px">O gráfico não carregou (sem acesso à internet para o plotly.js?). Conecte-se e use Atualizar.</p>')}},6000);
</script>"##;

/// Título do viewport da janela Figures (usado para achar a janela nativa); `MATCRAFT_FIGURES_TITLE` o troca nos testes.
pub(super) fn figures_title() -> String {
    crate::app_env::var("MATCRAFT_FIGURES_TITLE").unwrap_or_else(|_| "Figures".to_string())
}

impl MATCraft {
    /// Pede ao kernel Julia o HTML interativo (Plotly) da figura `number` da janela Figures.
    pub(super) fn request_interactive(&mut self, number: usize) -> bool {
        let Some(fig) = self.figwin.figs.iter().find(|fig| fig.number == number).cloned() else {
            self.err("A figura não existe mais.");
            return false;
        };
        let target = self.figure_render_targets.get(&number).cloned()
            .or_else(|| self.kernel_figure_renderer().map(|(kernel, lang, _)| (kernel, lang)));
        let Some((kernel, _)) = target.filter(|(_, lang)| *lang == Lang::Julia) else {
            self.info("A visualização interativa (Plotly) usa o Plots.jl: ative um kernel Julia.");
            return false;
        };
        if self.plot_job.is_some() || !self.fig_jobs.is_empty() || self.status(&kernel) != KStatus::Idle || self.busy(&kernel) {
            return false;
        }
        let code = crate::figure::julia_plotly_code(&fig);
        let Some(run) = self.run_in(&kernel, &code, Some(format!("% figura interativa (Plotly) de {}", fig.var))) else {
            self.err("Não foi possível iniciar a figura interativa no kernel.");
            return false;
        };
        self.plot_job = Some(KernelPlotJob {
            request: FigureRenderRequest { kernel, figure: fig, renderer: crate::figure::FigureRenderer::PlotsJl, revision: 0, plot_area: None },
            run,
            missing_library: false,
            stream_tail: String::new(),
            interactive: true,
            got_html: false,
        });
        true
    }

    /// O kernel devolveu o HTML: a figura passa a ser mostrada no modo interativo, na própria janela Figures.
    pub(super) fn open_interactive(&mut self, number: usize, renderer: crate::figure::FigureRenderer, html: &str) {
        if crate::app_env::var_os("MATCRAFT_DEBUG_WEBVIEW").is_some() {
            eprintln!("webview: open_interactive {number} ({} bytes)", html.len());
        }
        let html = if renderer == crate::figure::FigureRenderer::PlotsJl {
            let html = html.replace("plotly-2.6.3.min", "plotly-2.35.2.min");
            format!("{html}{OFFLINE_NOTICE}")
        } else {
            html.to_owned()
        };
        self.figwin.interactive.insert(number, (renderer, html));
        self.web_reload |= self.web_shown == Some(number);
        if renderer == crate::figure::FigureRenderer::PlotsJl {
            if let Some(i) = self.figwin.figs.iter().position(|fig| fig.number == number) {
                self.figwin.cur = i;
            }
            self.figwin.open = true;
            self.info(&format!("Figure {number}: figura interativa (Plotly) aberta na janela Figures."));
        }
        self.bridge_ctx().send_viewport_cmd_to(egui::ViewportId::from_hash_of("matcraft-figures"), egui::ViewportCommand::Focus);
    }

    /// Salva o HTML num arquivo temporário e o abre no navegador padrão.
    pub(super) fn open_html_in_browser(&mut self, number: usize) {
        let Some((_, html)) = self.figwin.interactive.get(&number) else { return };
        let path = std::env::temp_dir().join(format!("matcraft-figure-{number}.html"));
        match std::fs::write(&path, html).map_err(|e| e.to_string()).and_then(|_| {
            std::process::Command::new("xdg-open").arg(&path).spawn().map(|_| ()).map_err(|e| e.to_string())
        }) {
            Ok(()) => self.info(&format!("Figure {number}: aberta no navegador ({}).", path.display())),
            Err(e) => self.err(&format!("Não consegui abrir o navegador: {e}")),
        }
    }

    /// Canvas de uma figura no modo interativo: uma barra de ações e, abaixo, o retângulo do webview.
    pub(super) fn interactive_canvas(&mut self, ui: &mut egui::Ui, canvas: Rect, number: usize) {
        let wgl = self.figwin.interactive.get(&number).is_some_and(|(renderer, _)| *renderer == crate::figure::FigureRenderer::WGLMakie);
        let bar = Rect::from_min_size(canvas.min, vec2(canvas.width(), ACTION_BAR_H));
        ui.painter().rect_filled(canvas, 0.0, crate::theme::canvas());
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar.shrink2(ACTION_BAR_PAD)).layout(Layout::left_to_right(Align::Center)), |ui| {
            ui.label(RichText::new(if wgl { "WGLMakie: arraste para girar, role para ampliar" } else { "Plotly: arraste para girar, role para ampliar" }).small().color(crate::theme::muted()));
            if !wgl && self.figwin.figs.iter().find(|fig| fig.number == number).is_some_and(|fig| fig.colorbar && !fig.kind.plotly_colorscale()) {
                ui.label(RichText::new("· este tipo não tem escala de cores").small().color(Color32::from_rgb(0xb4, 0x53, 0x09)));
            }
            if ui.small_button(if wgl { "Usar Rust" } else { "Voltar à imagem" }).clicked() {
                self.figwin.interactive.remove(&number);
                if wgl {
                    self.figwin.select_renderer(number, crate::figure::FigureRenderer::Rust);
                }
            }
            if ui.small_button("Atualizar").clicked() {
                if wgl {
                    self.figwin.select_renderer(number, crate::figure::FigureRenderer::WGLMakie);
                } else if !self.request_interactive(number) {
                    self.info("O kernel está ocupado com outra figura; tente de novo em instantes.");
                }
            }
            if ui.small_button("Abrir no navegador").clicked() {
                self.open_html_in_browser(number);
            }
        });
        let mut top = bar.bottom();
        // título, subtítulo e rótulos: o campo de texto do canvas Rust fica atrás do webview, então a edição vem para esta barra
        if let Some((what, mut text, focus)) = self.figwin.editing.clone() {
            let edit_bar = Rect::from_min_size(pos2(canvas.left(), top), vec2(canvas.width(), EDIT_BAR_H));
            top = edit_bar.bottom();
            ui.painter().rect_filled(edit_bar, 0.0, Color32::from_rgb(0xea, 0xf3, 0xfb));
            let name = match what {
                crate::figure::Annot::Title => "Título",
                crate::figure::Annot::Subtitle => "Subtítulo",
                crate::figure::Annot::XLabel => "Rótulo do eixo X",
                crate::figure::Annot::ZLabel => "Rótulo do eixo Z",
                _ => "Rótulo do eixo Y",
            };
            let (mut commit, mut cancel) = (false, false);
            ui.scope_builder(egui::UiBuilder::new().max_rect(edit_bar.shrink2(EDIT_BAR_PAD)).layout(Layout::left_to_right(Align::Center)), |ui| {
                ui.label(RichText::new(format!("{name}:")).color(crate::theme::text()));
                let te = ui.add(egui::TextEdit::singleline(&mut text).desired_width((canvas.width() - 230.0).max(120.0)));
                if focus {
                    te.request_focus();
                }
                commit = ui.small_button("OK").clicked() || (te.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                cancel = ui.small_button("Cancelar").clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            });
            if cancel {
                self.figwin.editing = None;
            } else if commit {
                self.figwin.checkpoint();
                if let Some(f) = self.figwin.fig_mut() {
                    match what {
                        crate::figure::Annot::Title => f.title = text,
                        crate::figure::Annot::Subtitle => f.subtitle = text,
                        crate::figure::Annot::XLabel => f.xlabel = text,
                        crate::figure::Annot::ZLabel => f.zlabel = text,
                        _ => f.ylabel = text,
                    }
                }
                self.figwin.editing = None;
            } else {
                self.figwin.editing = Some((what, text, false));
            }
        }
        let rect = Rect::from_min_max(pos2(canvas.left(), top), canvas.max);
        match &self.web_unavailable {
            Some(reason) => {
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, format!("{reason}\nUse \"Abrir no navegador\"."), FontId::proportional(UNAVAILABLE_PT), crate::theme::muted());
            }
            None => {
                let host = if self.figwin.embedded { WebHost::Root } else { WebHost::Figures };
                self.web_want = Some((number, rect, host));
            }
        }
    }

    /// Propaga ao Plotly o que mudou na figura: título, rótulos, legenda, colorbar, grades, colormap e fonte vão ao vivo
    /// (a câmera e o zoom do usuário ficam); tipo, variável, dados e estilo das linhas geram o HTML de novo.
    pub(super) fn process_interactive_changes(&mut self) {
        let live = std::mem::take(&mut self.figwin.interactive_live);
        for number in live {
            #[cfg(target_os = "linux")]
            {
                let Some(fig) = self.figwin.figs.iter().find(|fig| fig.number == number) else { continue };
                let script = crate::figure::plotly_live_script(fig);
                if self.web_shown == Some(number) {
                    if let Some((_, pane)) = self.webpane.as_ref() {
                        pane.eval(&script);
                    }
                }
            }
            #[cfg(not(target_os = "linux"))]
            let _ = number;
        }
        let regen: Vec<usize> = self.figwin.interactive_regen.iter().copied().collect();
        for number in regen {
            if self.request_interactive(number) {
                self.figwin.interactive_regen.remove(&number);
            }
        }
    }

    /// Página do webview: o HTML do Plotly, o ajuste de tamanho e o estilo atual da figura (fundo branco, grades cinza,
    /// título, rótulos, colorbar…), aplicado assim que o gráfico existe. Vale também ao recarregar a página.
    fn page_for(&self, number: usize) -> Option<String> {
        let (renderer, html) = self.figwin.interactive.get(&number)?;
        if *renderer == crate::figure::FigureRenderer::WGLMakie {
            return Some(html.clone());
        }
        let tail = self.figwin.figs.iter().find(|fig| fig.number == number).map(|fig| {
            format!("<script>var sdLiveTimer=setInterval(function(){{if({}){{clearInterval(sdLiveTimer)}}}},400)</script>", crate::figure::plotly_live_script(fig))
        }).unwrap_or_default();
        Some(format!("{html}{tail}"))
    }

    /// Cria, move ou esconde o webview conforme a figura interativa visível neste quadro.
    #[cfg(target_os = "linux")]
    pub(super) fn sync_webpane(&mut self, frame: &eframe::Frame) {
        let want = self.web_want.take();
        if crate::app_env::var_os("MATCRAFT_DEBUG_WEBVIEW").is_some() && self.frame % 60 == 0 {
            eprintln!("webview: quadro {} want={:?} pane={:?} indisponivel={:?}", self.frame, want.map(|w| (w.0, w.1.size(), w.2)), self.webpane.as_ref().map(|p| p.0), self.web_unavailable);
        }
        if let Some((_, pane)) = self.webpane.as_ref() {
            for message in pane.messages.borrow_mut().drain(..) {
                if crate::app_env::var_os("MATCRAFT_DEBUG_WEBVIEW").is_some() {
                    eprintln!("webview: {message}");
                }
            }
        }
        // menus e popups do egui não aparecem por cima de uma janela filha: some com o webview enquanto houver um aberto
        let covered = self.plots_gallery || self.menu.is_some() || egui::Popup::is_any_open(&self.bridge_ctx());
        let Some((number, rect, host)) = want.filter(|_| !covered) else {
            if !self.figwin.open || self.figwin.interactive.is_empty() {
                // a janela Figures fechou (ou nenhuma figura é interativa): o webview filho some junto com ela
                self.webpane = None;
                self.web_shown = None;
            } else if let Some((_, pane)) = self.webpane.as_mut() {
                pane.set_visible(false);
            }
            return;
        };
        // se o pai mudou (por exemplo a janela Figures foi fechada e reaberta), o webview antigo não vale mais
        if self.webpane.as_ref().is_some_and(|(h, _)| *h != host) {
            self.webpane = None;
        }
        let reload = std::mem::take(&mut self.web_reload) || self.web_shown != Some(number);
        let html = if reload || self.webpane.is_none() { self.page_for(number) } else { None };
        match self.webpane.as_mut() {
            Some((_, pane)) => {
                if let Some(html) = html {
                    pane.load_html(&html);
                }
                pane.set_bounds(rect);
                pane.set_visible(true);
            }
            None => {
                let Some(html) = html else { return };
                let opened = match host {
                    WebHost::Root => crate::interactive::WebPane::open(frame, &html, rect),
                    WebHost::Figures => match crate::interactive::find_x11_window(&figures_title()) {
                        Some(id) => crate::interactive::WebPane::open(&crate::interactive::XlibParent(id), &html, rect),
                        None => Err("não achei a janela Figures no X11".to_string()),
                    },
                };
                match opened {
                    Ok(pane) => self.webpane = Some((host, pane)),
                    Err(reason) => {
                        self.web_unavailable = Some(format!("Webview embutido indisponível: {reason}."));
                        self.open_html_in_browser(number);
                    }
                }
            }
        }
        self.web_shown = Some(number);
    }

    /// No navegador a figura interativa é um `iframe` isolado sobre o canvas, sem origem da
    /// página e sem a credencial da sessão (ver `platform::show_interactive_frame`).
    #[cfg(target_arch = "wasm32")]
    pub(super) fn sync_webpane(&mut self, _frame: &eframe::Frame) {
        let want = self.web_want.take();
        // menus e popups do egui não podem ficar por baixo do iframe
        let covered = self.plots_gallery || self.menu.is_some() || egui::Popup::is_any_open(&self.bridge_ctx());
        let Some((number, rect, _host)) = want.filter(|_| !covered) else {
            crate::platform::hide_interactive_frame();
            self.web_shown = None;
            return;
        };
        let reload = std::mem::take(&mut self.web_reload) || self.web_shown != Some(number);
        let html = if reload { self.page_for(number) } else { None };
        let screen = self.bridge_ctx().content_rect().size();
        match crate::platform::show_interactive_frame(number as u64, html.as_deref(), rect, screen) {
            Ok(()) => {
                self.web_shown = Some(number);
                self.web_unavailable = None;
            }
            Err(error) => {
                crate::platform::hide_interactive_frame();
                self.web_unavailable = Some(format!("Figura interativa: {error}"));
            }
        }
    }

    #[cfg(all(not(target_os = "linux"), not(target_arch = "wasm32")))]
    pub(super) fn sync_webpane(&mut self, _frame: &eframe::Frame) {
        self.web_want = None;
        self.web_unavailable = Some("Webview embutido indisponível nesta plataforma.".into());
    }
}
