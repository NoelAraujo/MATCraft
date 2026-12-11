// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame principal, atalhos, abas do topo e ribbon.

use super::menus::*;
use super::*;

// Dimensões do desenho próprio (§5.4): o que pertence ao desenho de um componente mora numa const
// nomeada com doc comment, não num literal no ponto de desenho.

/// Altura da faixa de abas do topo.
const TAB_STRIP_H: f32 = 30.0;
/// Tamanho do rótulo das abas do topo.
const TAB_LABEL_PT: f32 = 12.0;
/// Raio dos cantos de cima da aba ativa; os de baixo ficam retos.
const TAB_RADIUS: egui::CornerRadius = egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 };
/// Folga sob um painel dividido da faixa de baixo, até o divisor seguinte.
const DOCK_SPLIT_MARGIN: egui::Margin = egui::Margin { left: 0, right: 0, top: 0, bottom: 3 };
/// Recuo interno do ribbon: 6 pt nas laterais, 4 pt acima e 2 pt abaixo.
const RIBBON_MARGIN: egui::Margin = egui::Margin { left: 6, right: 6, top: 4, bottom: 2 };
/// Espessura do traço fino que o chrome desenha (linhas e contornos).
const HAIRLINE: f32 = 1.0;
/// Espessura do caret que recolhe e expande uma categoria da galeria.
const CARET_STROKE: f32 = 1.4;
/// Meia largura do caret que recolhe e expande uma categoria.
const CARET_HALF_W: f32 = 4.5;
/// Recuo do caret a partir da borda direita do cabeçalho da categoria.
const CARET_INSET: f32 = 14.0;
/// Altura do cabeçalho de uma categoria da galeria de gráficos.
const GALLERY_HEAD_H: f32 = 22.0;
/// Recuo interno do popup da galeria de gráficos.
const GALLERY_POPUP_MARGIN: i8 = 8;
/// Altura do quadro do seletor de tipos de gráfico no ribbon Plots.
const PLOT_SELECTOR_H: f32 = 72.0;
/// Altura de uma miniatura de tipo de gráfico.
const PLOT_TILE_H: f32 = 66.0;
/// Raio dos cantos do quadro e das miniaturas de tipo de gráfico.
const PLOT_TILE_RADIUS: f32 = 3.0;
/// Raio do realce da seta que abre a galeria de gráficos.
const PLOT_ARROW_RADIUS: f32 = 2.0;
/// Tamanho da miniatura desenhada dentro do quadro do tipo de gráfico.
const PLOT_THUMB: egui::Vec2 = vec2(46.0, 36.0);
/// Tamanho do rótulo de uma miniatura de tipo de gráfico.
const PLOT_LABEL_PT: f32 = 11.5;
/// Recuo interno do aviso "Select variable to plot", em volta do texto.
const PLOT_HINT_PAD: egui::Vec2 = vec2(22.0, 8.0);
/// Raio do aviso "Select variable to plot".
const PLOT_HINT_RADIUS: f32 = 12.0;
/// Tamanho do aviso "Select variable to plot".
const PLOT_HINT_PT: f32 = 14.0;
/// Deslocamento da segunda passada do aviso, que engrossa o texto.
const PLOT_HINT_EMBOLDEN: f32 = 0.5;
/// Lado do ícone da variável selecionada no grupo Selection.
const SELECTION_ICON: f32 = 16.0;
/// Recuo interno do campo de busca da barra do topo.
const SEARCH_MARGIN: egui::Vec2 = vec2(6.0, 2.0);
/// Folga de 1 pt entre a aba de contexto e a seguinte.
const GAP_1: f32 = 1.0;
/// Folga de 4 pt entre partes do chrome (ribbon, popup da galeria).
const GAP_4: f32 = 4.0;
/// Folga de 6 pt entre partes da barra do topo.
const GAP_6: f32 = 6.0;
/// Folga de 8 pt entre partes do chrome.
const GAP_8: f32 = 8.0;
/// Folga de 12 pt entre as opções do rodapé da galeria.
const GAP_12: f32 = 12.0;
/// Folga de 14 pt acima do grupo Options do ribbon.
const GAP_14: f32 = 14.0;
/// Folga de 24 pt acima do resumo da variável no grupo Selection.
const GAP_24: f32 = 24.0;

fn disabled_ribbon_button(ui: &mut egui::Ui, label: &str, icon: Icon, color: Color32, reason: &str) {
    ui.add_enabled_ui(false, |ui| large_button(ui, label, icon, color, false, false, false))
        .inner
        .on_disabled_hover_text(reason);
}

impl MATCraft {
    pub(super) fn dock_size(&self, key: &str, default: f32) -> f32 {
        self.dock_sizes.get(key).copied()
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or(default)
    }

    pub(super) fn remember_dock_size(&mut self, key: &str, size: f32) {
        if size.is_finite() && size > 0.0 && self.dock_sizes.get(key) != Some(&size) {
            self.dock_sizes.insert(key.to_owned(), size);
            self.state_dirty = true;
        }
    }

    fn bottom_panels(&mut self, ui: &mut egui::Ui, lower: &[Panel]) {
        let shared_bottom = lower.contains(&Panel::Console) && lower.contains(&Panel::Terminal);
        let lower: Vec<_> = lower.iter().copied().filter(|p| !shared_bottom || *p != Panel::Terminal).collect();
        let h = ui.available_height();
        let n = lower.len();
        for (i, panel) in lower.iter().copied().enumerate() {
            let panel = if shared_bottom && panel == Panel::Console {
                self.bottom_tab
            } else {
                panel
            };
            if i + 1 == n {
                widgets::panel_frame().show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.panel_body(ui, panel)
                });
            } else {
                let key = format!("split/Bottom/{:?}", lower[i]);
                let response = egui::Panel::top(egui::Id::new(&key))
                    .resizable(true)
                    .default_size(self.dock_size(&key, h / n as f32))
                    .size_range(70.0..=(h - 70.0).max(80.0))
                    .frame(egui::Frame::new().fill(crate::theme::bg()).inner_margin(DOCK_SPLIT_MARGIN))
                    .show_inside(ui, |ui| {
                        widgets::panel_frame().show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            self.panel_body(ui, panel);
                        });
                    });
                self.remember_dock_size(&key, response.response.rect.height());
            }
        }
    }
}

impl eframe::App for MATCraft {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        crate::theme::bg().to_normalized_gamma_f32()
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.runtime.before_input(ctx);
        // O clique do canal de controle entra no `RawInput` **antes** de o egui processar o
        // quadro: a injeção sintética do framework só é consumida num pass do Craft, que um app
        // em `embed` não executa (P1.6b).
        //
        // A pressa é deste quadro e a solta do seguinte: com as duas juntas, um popup abre e
        // fecha no mesmo gesto (o release conta como clique fora do popup que acabou de abrir).
        for at in self.runtime.take_releases() {
            input.events.push(egui::Event::PointerMoved(at));
            input.events.push(pointer_button(at, false));
        }
        for at in self.runtime.take_clicks() {
            input.events.push(egui::Event::PointerMoved(at));
            input.events.push(pointer_button(at, true));
            self.runtime.hold_release(at);
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.runtime.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        #[cfg(not(target_arch = "wasm32"))]
        self.runtime.before_ui(&ctx, frame);
        self.frame_ui(&ctx, ui, frame);
    }
}

impl MATCraft {
    fn frame_ui(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        // O tema manda nas cores: resolve a paleta do `Tokens` antes de desenhar qualquer coisa.
        crate::theme::refresh(ctx);
        self.accept_fired(ctx);
        // §3.6: os passos de descarte não contam; o desenho da UI segue fora do guard.
        if !craft::ui::runtime::frame::will_rerun(ctx) {
            self.frame += 1;
            self.sync_window_state(ctx);
            self.platform.sync_display();
            #[cfg(target_os = "linux")]
            crate::interactive::pump();
            self.figwin.collect_capture_screenshot(ctx);
            if self.frame == 1 && self.screenshot.is_some() {
                match crate::app_env::var("MATCRAFT_SCREENSHOT_PANEL").as_deref() {
                    Ok("find") => self.select_tool_sidebar(true),
                    Ok("addons") => self.select_tool_sidebar(false),
                    Ok("files-history") => self.place_panel(Panel::History, Zone::Left),
                    Ok("terminal") => self.show_terminal(),
                    _ => {}
                }
            }
            if self.frame % 20 == 0
                && (crate::app_env::var_os("MATCRAFT_DEBUG").is_some() || std::env::var_os("SCI_DEBUG").is_some())
            {
                eprintln!("frame {}", self.frame);
            }
            if self.frame == 1 {
                self.demo_setup();
            }
            if self.frame == 10 {
                if let Some(html) = crate::app_env::var_os("MATCRAFT_INTERACTIVE_HTML").and_then(|p| std::fs::read_to_string(p).ok()) {
                    let renderer = if html.contains("matcraft-wgl") {
                        crate::figure::FigureRenderer::WGLMakie
                    } else {
                        crate::figure::FigureRenderer::PlotsJl
                    };
                    self.open_interactive(1, renderer, &html);
                }
            }
            if self.frame == 300 && crate::app_env::var("MATCRAFT_TEST_EDIT").as_deref() == Ok("bar") {
                self.figwin.editing = Some((crate::figure::Annot::XLabel, "digite aqui".into(), true));
            }
            if self.frame == 400 && crate::app_env::var_os("MATCRAFT_TEST_EDIT").is_some() && crate::app_env::var("MATCRAFT_TEST_EDIT").as_deref() != Ok("bar") {
                // conferência da integração: edita a figura como os botões do ribbon fariam
                if let Some(f) = self.figwin.fig_mut() {
                    f.title = "Titulo editado ao vivo".into();
                    f.xlabel = "eixo X (coluna)".into();
                    f.ylabel = "eixo Y (linha)".into();
                    f.zlabel = "altura (Z)".into();
                    let on = crate::app_env::var("MATCRAFT_TEST_GRID").as_deref() == Ok("on");
                    (f.xgrid, f.ygrid, f.zgrid) = (on, on, on);
                    f.minor_grid = crate::app_env::var("MATCRAFT_TEST_MINOR").as_deref() == Ok("on");
                    f.colorbar = on;
                    f.colormap = crate::figure::Colormap::Jet;
                }
            }
            if crate::app_env::var("MATCRAFT_TEST_EDIT").as_deref() == Ok("kernel") {
                // edita a primeira figura do matplotlib que aparecer, como os botões do ribbon fariam
                static EDITED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
                if !EDITED.load(std::sync::atomic::Ordering::SeqCst) {
                    if let Some(f) = self.figwin.figs.iter_mut().find(|f| f.kernel_ref.is_some()) {
                        f.title = "Título editado".into();
                        f.xlabel = "tempo (s)".into();
                        f.ylabel = "amplitude".into();
                        f.xgrid = true;
                        f.ygrid = true;
                        f.legend = true;
                        if let Some(l) = f.lines.first_mut() {
                            l.color = egui::Color32::from_rgb(0xd9, 0x53, 0x19);
                            l.width = 3.0;
                        }
                        EDITED.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                }
            }
            if self.frame == 2 {
                if let Ok(text) = crate::app_env::var("MATCRAFT_TEST_CMD") {
                    self.cmd = text;
                }
            }
            if let Ok(lang) = crate::app_env::var("MATCRAFT_TEST_REPL") {
                let start_only = lang.ends_with("-start");
                let keep = lang.ends_with("-keep");
                let lang = lang.trim_end_matches("-start").trim_end_matches("-keep").to_string();
                // conferência do REPL: envia blocos de várias linhas pelo caminho do Command Window e sai ao terminar
                static STAGE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                use std::sync::atomic::Ordering::SeqCst;
                let custom = crate::app_env::var("MATCRAFT_TEST_CODE").ok();
                let (block, call) = if let Some(code) = custom.as_deref() { (code, "1 + 1") } else if lang == "julia" { ("function f(x)\n    x * 2\nend", "f(21)") } else { ("def f(x):\n    if x:\n        return x * 2\n", "f(21)") };
                let stage = STAGE.load(SeqCst);
                if stage == 0 && self.frame > 10 {
                    if let Some(kernel) = self.kernels.iter().find(|k| k.available && k.language.eq_ignore_ascii_case(&lang)).map(|k| k.name.clone()) {
                        self.select_kernel(&kernel);
                        self.start_kernel(&kernel);
                        STAGE.store(1, SeqCst);
                    }
                } else if stage > 0 {
                    let ready = self.active.as_ref().is_some_and(|k| self.status(k) == KStatus::Idle && !self.busy(k));
                    if let Ok(text) = crate::app_env::var("MATCRAFT_TEST_TAB") {
                        // simula o Tab: com o kernel pronto, pede as sugestões para o texto dado e, ao fim, grava o resultado
                        if ready && stage == 1 {
                            self.cmd = text.clone();
                            self.request_completion(text.chars().count());
                            STAGE.store(2, SeqCst);
                        } else if stage == 2 && self.completion_req.is_none() {
                            let shown = self.completion_list.as_ref().map(|l| format!("lista={:?}", l.matches.iter().take(6).collect::<Vec<_>>())).unwrap_or_else(|| "sem lista".into());
                            self.console.push(Line { kind: LineKind::Info, text: format!("TAB {text:?} -> {:?} ({shown})", self.cmd), run: None });
                            self.mirror_log();
                            if !start_only {
                                std::process::exit(0);
                            }
                            STAGE.store(3, SeqCst);
                        }
                    } else if start_only {
                        // só deixa o kernel pronto (para capturas de tela)
                    } else if ready && stage == 1 {
                        self.submit_command(block.to_string());
                        STAGE.store(2, SeqCst);
                    } else if ready && stage == 2 {
                        self.submit_command(call.to_string());
                        STAGE.store(3, SeqCst);
                    } else if ready && stage == 3 {
                        self.mirror_log();
                        if !keep {
                            std::process::exit(0);
                        }
                    }
                }
            }
            if crate::app_env::var_os("MATCRAFT_AUTO_INTERACTIVE").is_some() && self.frame >= 10 {
                // conferência ponta a ponta: figura de demonstração + kernel Julia + pedido do HTML do Plotly
                if self.figwin.figs.is_empty() {
                    if let Some(kernel) = self.kernels.iter().find(|k| k.available && Lang::from_kernel_language(&k.language) == Lang::Julia).map(|k| k.name.clone()) {
                        let data = self.demo_data.get("M").cloned().or_else(|| self.demo_data.get("x").cloned());
                        if let Some(data) = data {
                            self.figwin.place("M", crate::figure::FigKind::Surf, data, None);
                            self.figure_render_targets.insert(1, (kernel.clone(), Lang::Julia));
                            self.active = Some(kernel.clone());
                            self.start_kernel(&kernel);
                        }
                    }
                }
                if self.frame > 10 && self.figwin.interactive.is_empty() && self.plot_job.is_none() {
                    if let Some((kernel, _)) = self.figure_render_targets.get(&1).cloned() {
                        if self.status(&kernel) == KStatus::Idle && !self.busy(&kernel) && self.frame % 60 == 0 {
                            self.request_interactive(1);
                        }
                    }
                }
            }
        }
        self.terminals.cleanup_exited();
        // no navegador os retratos e o teclado do console passam pelo socket; aplica-se antes de
        // decidir se a primeira execução já pode seguir
        #[cfg(target_arch = "wasm32")]
        self.terminals.pump_web_consoles(&self.platform, ctx);
        self.release_held_runs(ctx);
        while let Ok(ev) = self.bridge.try_recv() {
            self.handle_event(ev);
        }
        self.pump_platform();
        if self.figwin.embedded && (self.screenshot.is_some() || crate::app_env::var_os("MATCRAFT_DEMO_EMBED").is_some()) {
            // conferência da janela Figures com --screenshot: ela ocupa a janela principal
            // (no navegador `embedded` desenha a janela dentro da página, sem ocupar a tela toda)
            egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_rgb(0xf5, 0xf5, 0xf5))).show(ui, |ui| self.figure_ui(ui));
            self.figure_dialogs_embedded(ctx);
            for a in std::mem::take(&mut self.actions) {
                self.apply(a, ctx);
            }
            self.process_figure_render_requests(ctx);
            self.process_interactive_changes();
            self.sync_webpane(frame);
            self.web_autosave();
            if self.figwin.open && !self.figwin.interactive.is_empty() {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            self.screenshot_step(ctx);
            #[cfg(target_arch = "wasm32")]
            self.publish_ui_state();
            return;
        }
        self.shortcuts(ctx);

        self.top_tabs(ctx, ui);
        if self.show_ribbon {
            self.ribbon(ctx, ui);
        }
        self.address_bar(ctx, ui);
        self.status_bar(ctx, ui);

        // Encaixe pelo framework: a `DockArea` desenha a árvore do `Workspace` (colunas laterais,
        // faixa de baixo e o centro, com os documentos como corpo do painel `Documents`).
        // A faixa de ícones das ferramentas fica à esquerda do dock (D30 em aberto: vira
        // `IconicColumn` do framework quando o painel de ferramentas for `Panel::Tools`).
        if !self.editor_maximized {
            self.sidebar_icons(ctx, ui);
        }
        if !self.editor_maximized {
            self.dock_area(ui);
        }
        let floating_tool = self.tool_panels.floating_open();
        self.mirror_log();

        self.draw_menu(ctx);
        self.windows(ctx);
        self.profiler_window(ctx);
        if floating_tool && self.tool_panels.floating_open() {
            self.tool_sidebar(ctx, ui);
        }

        for a in std::mem::take(&mut self.actions) {
            self.apply(a, ctx);
        }

        if self.toast.as_ref().is_some_and(|(_, t)| t.elapsed().as_secs() > 6) {
            self.toast = None;
        }

        self.figures_window(ctx);
        self.process_figure_render_requests(ctx);
        self.process_interactive_changes();
        self.sync_webpane(frame);
        #[cfg(target_os = "linux")]
        if self.webpane.is_some() {
            // o GTK do webview precisa do seu loop bombeado mesmo sem eventos do egui
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        self.web_autosave();
        self.screenshot_step(ctx);
        #[cfg(target_arch = "wasm32")]
        self.publish_ui_state();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.mirror_log();
        self.save_state();
        #[cfg(target_arch = "wasm32")]
        self.terminals.close_web_consoles(&self.platform);
        self.terminals.close_all();
        self.bridge.shutdown_all();
    }
}

impl MATCraft {
    pub(super) fn act(&mut self, a: Action) {
        self.actions.push(a);
    }

    /// Aceita os comandos que o keymap do framework disparou (P1.6).
    ///
    /// Com o teclado no terminal, os chords são do programa que roda nele, como antes da
    /// migração: o disparo é descartado.
    pub(super) fn accept_fired(&mut self, ctx: &egui::Context) {
        // Código pedido de fora (`engine.execute`): vai ao kernel ativo como se tivesse sido
        // escrito na Command Window.
        for code in self.runtime.take_engine() {
            self.submit_command(code);
        }
        // As ações pedidas de fora (`ui.set`) não são teclas: o foco no terminal não as barra.
        // Entram na fila normal e são aplicadas no fim do quadro, como as da UI.
        self.actions.extend(self.runtime.take_pending());
        let fired = self.runtime.take_actions();
        // Com o teclado no terminal, os chords são do programa que roda nele: o disparo é
        // descartado. Fora dele, um quadro com comando do runtime desliga a resolução local.
        self.runtime_fired = !fired.is_empty() && !self.terminal_focused(ctx);
        if crate::app_env::var_os("MATCRAFT_DEBUG").is_some() {
            eprintln!("aceitos {} comandos do runtime (terminal_focused={})", fired.len(), self.terminal_focused(ctx));
        }
        if self.runtime_fired {
            self.actions.extend(fired);
        }
    }

    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        // Os chords globais (Cmd+`, Cmd+1..4, F5/F9, Cmd+S/N/O, …) são comandos do
        // framework: `commands.rs` declara e o runtime resolve. Aqui só ficam os contextuais
        // e os alternativos do navegador (decisão D26).
        // O navegador reserva Ctrl+N, Ctrl+T e Ctrl+W. Na web a interface oferece Ctrl+Alt+
        // como alternativa; no desktop os atalhos de sempre continuam iguais.
        if self.platform.is_web() {
            let alt = egui::Modifiers::ALT | egui::Modifiers::COMMAND;
            let (new, terminal, close, run) = ctx.input_mut(|input| {
                (
                    input.consume_key(alt, Key::N),
                    input.consume_key(alt, Key::T),
                    input.consume_key(alt, Key::W),
                    input.consume_key(alt, Key::R),
                )
            });
            if new {
                self.act(Action::NewScript);
            }
            if terminal {
                self.act(Action::ToggleTerminal);
            }
            if close {
                if let Doc::Script(i) = self.doc {
                    self.act(Action::CloseDoc(Doc::Script(i)));
                }
            }
            if run {
                self.act(Action::RunScript);
            }
        }
        // com o teclado no terminal, o resto dos atalhos é do programa que roda nele
        if self.terminal_focused(ctx) {
            return;
        }
        // Os comandos globais. O runtime do Craft ainda não roda o key stage do keymap em `embed`
        // (P1.6b), então o app resolve os chords aqui — da **mesma** declaração (`Cmd::shortcut`),
        // não de uma tabela paralela. Quando o runtime entregar algum comando no quadro, ele
        // manda: esta resolução é pulada para não executar a ação duas vezes.
        if !self.runtime_fired {
            for command in Cmd::ALL {
                let Some((mods, key)) = command.shortcut() else { continue };
                if ctx.input_mut(|input| input.consume_key(mods, key)) {
                    self.act(command.action());
                }
            }
        }
        let editor_has_focus = self.cur_script().is_some_and(|i| {
            ctx.memory(|memory| memory.has_focus(egui::Id::new(("script", self.scripts[i].uid))))
        });
        if editor_has_focus || self.editor_find.has_focus(ctx) || (self.tab == Tab::Editor && self.cur_script().is_some()) {
            for (modifiers, key, action) in [
                (egui::Modifiers::COMMAND, Key::F, Action::EditorFind(false)),
                (egui::Modifiers::COMMAND, Key::H, Action::EditorFind(true)),
                (egui::Modifiers::COMMAND, Key::F3, Action::EditorFindSelection),
                (egui::Modifiers::SHIFT, Key::F3, Action::EditorFindStep(false)),
                (egui::Modifiers::NONE, Key::F3, Action::EditorFindStep(true)),
            ] {
                if ctx.input_mut(|input| input.consume_key(modifiers, key)) {
                    self.act(action);
                }
            }
        }
        if editor_has_focus || (self.tab == Tab::Editor && self.cur_script().is_some()) {
            for (modifiers, action) in [
                (egui::Modifiers::COMMAND, Action::ToggleBookmark),
                (egui::Modifiers::SHIFT, Action::JumpBookmark(false)),
                (egui::Modifiers::NONE, Action::JumpBookmark(true)),
            ] {
                if ctx.input_mut(|input| input.consume_key(modifiers, Key::F2)) {
                    self.act(action);
                    break;
                }
            }
        }
        // Esc fecha o menu suspenso. (O Esc como `Intent::Cancel` é do runtime; aqui é a
        // parte do app que ainda desenha o menu.)
        if ctx.input(|input| input.key_pressed(Key::Escape)) {
            self.menu = None;
        }
    }

    pub(super) fn open_menu(&mut self, key: &'static str, r: &egui::Response, above: bool) {
        if self.menu.as_ref().is_some_and(|m| m.0 == key) {
            self.menu = None;
        } else {
            let pos = if above { r.rect.left_top() } else { r.rect.left_bottom() };
            self.menu = Some((key, pos, self.frame));
        }
    }

    fn top_tabs(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui) {
        let mut acts = vec![];
        let mut open_search = None;
        egui::Panel::top("tabs").exact_size(TAB_STRIP_H).frame(egui::Frame::new().fill(crate::theme::header_blue())).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(GAP_6);
                let has_open_file = !self.scripts.is_empty();
                if !has_open_file && matches!(self.tab, Tab::Editor | Tab::View) {
                    self.tab = Tab::Home;
                }
                let tabs = [(Tab::Home, "HOME", false), (Tab::Plots, "PLOTS", false), (Tab::Apps, "APPS", false), (Tab::Editor, "EDITOR", true), (Tab::View, "VIEW", true)];
                for (t, label, context) in tabs {
                    if context && !has_open_file {
                        continue;
                    }
                    let font = FontId::proportional(TAB_LABEL_PT);
                    let g = ui.painter().layout_no_wrap(label.into(), font.clone(), crate::theme::on_accent());
                    let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 34.0, TAB_STRIP_H), Sense::click());
                    let active = self.tab == t;
                    let fill = if active {
                        crate::theme::panel_head()
                    } else if context || resp.hovered() {
                        crate::theme::context_blue()
                    } else {
                        crate::theme::header_blue()
                    };
                    let r2 = if active { r.with_min_y(r.top() + 3.0) } else { r };
                    ui.painter().rect_filled(r2, TAB_RADIUS, fill);
                    let tc = if active { crate::theme::text() } else { crate::theme::on_accent() };
                    ui.painter().text(r.center() + vec2(0.0, 1.0), Align2::CENTER_CENTER, label, font, tc);
                    if resp.clicked() {
                        self.tab = t;
                        self.menu = None;
                    }
                    if context {
                        ui.add_space(GAP_1);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(GAP_8);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    // Primeira palavra traduzida pelo catálogo (P1.5): a fonte é o inglês, como no framework.
                    if icon_button(ui, Icon::Help, BLUE, 20.0).on_hover_text(crate::tr("About / Help")).clicked() {
                        acts.push(Action::About);
                    }
                    if icon_button(ui, Icon::Save, crate::theme::select(), 20.0).on_hover_text("Salvar (Ctrl+S)").clicked() {
                        acts.push(Action::Save);
                    }
                    ui.add_space(GAP_6);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Search commands")
                            .desired_width(220.0)
                            .margin(SEARCH_MARGIN)
                            .background_color(crate::theme::sunken())
                            .text_color(crate::theme::text()),
                    );
                    if (r.changed() || r.gained_focus()) && !self.search.is_empty() {
                        open_search = Some(r.rect.left_bottom());
                    }
                });
            });
        });
        if let Some(p) = open_search {
            self.menu = Some(("search", p, self.frame));
        }
        self.actions.extend(acts);
    }

    fn ribbon(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui) {
        egui::Panel::top("ribbon")
            .exact_size(96.0)
            .frame(egui::Frame::new().fill(crate::theme::panel_head()).inner_margin(RIBBON_MARGIN).stroke(Stroke::new(HAIRLINE, crate::theme::border())))
            .show(ui, |ui| {
                egui::ScrollArea::horizontal().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        match self.tab {
                            Tab::Home => self.ribbon_home(ui),
                            Tab::Plots => self.ribbon_plots(ui),
                            Tab::Apps => self.ribbon_apps(ui),
                            Tab::Editor => self.ribbon_editor(ui),
                            Tab::View => self.ribbon_view(ui),
                        }
                    });
                });
            });
    }

    fn ribbon_home(&mut self, ui: &mut egui::Ui) {
        let ready = self.active.as_ref().is_some_and(|k| self.status(k) == KStatus::Idle && !self.busy(k));
        let octave = self.active.as_ref().is_some_and(|kernel| self.kernel_is_octave(kernel));
        let supported = ready && (self.active_lang() != Lang::Other || octave);
        let mut actions = Vec::new();
        let mut menus = Vec::new();
        widgets::main_ribbon_group(ui, "File", |ui| {
            let (primary, menu) = widgets::split_button(
                ui,
                "New\nScript",
                Icon::NewScript,
                BLUE,
                true,
                self.menu.is_some_and(|(key, _, _)| key == "home_new"),
            );
            if primary.clicked() {
                actions.push(Action::NewScript);
            }
            if menu.clicked() {
                menus.push(("home_new", menu));
            }
            for (label, icon, color, key) in [("Open", Icon::FolderOpen, AMBER, "open")] {
                let can_open = key != "open" || self.dialogs_ok();
                let response = large_button(ui, label, icon, color, can_open, true, false);
                if can_open && response.clicked() {
                    menus.push((key, response));
                } else if !can_open {
                    response.on_hover_text("No navegador, os arquivos abrem pelo painel Files.");
                }
            }
            widgets::main_ribbon_stack(ui, 2, |ui| {
                for (label, icon, action) in [
                    ("Go to File", Icon::GoToFile, Action::GoToFile),
                    ("Find Files", Icon::FindFiles, Action::FindFiles),
                ] {
                    if small_button(ui, label, icon, BLUE, true, false).clicked() {
                        actions.push(action);
                    }
                }
            });
        });
        widgets::main_ribbon_group(ui, "Variable", |ui| {
            for (label, icon, enabled, action) in [
                ("Import\nData", Icon::ImportData, self.dialogs_ok(), Action::ImportData),
                ("Save\nWorkspace", Icon::SaveWorkspace, supported && !self.vars.is_empty(), Action::SaveWorkspace),
                ("Clean\nData", Icon::CleanData, supported && self.var_sel.is_some(), Action::CleanVariable),
            ] {
                if large_button(ui, label, icon, BLUE, enabled, false, false).clicked() {
                    actions.push(action);
                }
            }
            widgets::main_ribbon_stack(ui, 3, |ui| {
                if small_button(ui, "New Variable", Icon::NewVariable, BLUE, supported, false).clicked() {
                    actions.push(Action::NewVariable);
                }
                for (label, icon, key) in [
                    ("Open Variable", Icon::OpenVariable, "home_open_variable"),
                    ("Clear Workspace", Icon::ClearWorkspace, "home_clear_workspace"),
                ] {
                    let response = small_button(ui, label, icon, BLUE, true, true);
                    if response.clicked() { menus.push((key, response)); }
                }
            });
        });
        widgets::main_ribbon_group(ui, "Code", |ui| {
            let response = large_button(ui, "Favorites", Icon::Favorites, AMBER, true, true, false);
            if response.clicked() { menus.push(("home_favorites", response)); }
            let julia_script = self.cur_script().is_some_and(|i| self.scripts[i].lang == Lang::Julia);
            widgets::main_ribbon_stack(ui, if julia_script { 3 } else { 2 }, |ui| {
                let can_time = self.can_run_timed();
                if small_button(ui, "Run and Time", Icon::RunTime, GREEN, can_time, false).clicked() {
                    actions.push(Action::RunTimed);
                }
                if julia_script
                    && small_button(ui, "Benchmark Selection", Icon::RunTime, GREEN, self.can_benchmark_selection(), false)
                        .on_hover_text("Executa o trecho selecionado várias vezes no kernel Julia.")
                        .clicked()
                {
                    actions.push(Action::BenchmarkSelection);
                }
                let response = small_button(ui, "Clear Commands", Icon::ClearCommands, GRAY, true, true);
                if response.clicked() { menus.push(("home_clear_commands", response)); }
            });
        });
        widgets::main_ribbon_group(ui, "Environment", |ui| {
            let response = large_button(ui, "Layout", Icon::Layout, BLUE, true, true, false);
            if response.clicked() { menus.push(("home_layout", response)); }
            if large_button(ui, "Set\nPath", Icon::PathTree, AMBER, true, false, false).clicked() {
                actions.push(Action::SetPath);
            }
            let response = large_button(ui, "Add-Ons", Icon::AddOns, BLUE, true, true, false);
            if response.clicked() { menus.push(("home_addons", response)); }
            widgets::main_ribbon_stack(ui, 3, |ui| {
                if small_button(ui, "Settings", Icon::Gear, GRAY, true, false).clicked() {
                    actions.push(Action::Preferences);
                }
                small_button(ui, "Connections", Icon::Connections, TEAL, false, false);
                let response = small_button(ui, "Parallel", Icon::Parallel, BLUE, true, true);
                if response.clicked() { menus.push(("home_parallel", response)); }
            });
        });
        widgets::main_ribbon_group(ui, "Resources", |ui| {
            let response = large_button(ui, "Help", Icon::Help, BLUE, true, true, false);
            if response.clicked() { menus.push(("home_help", response)); }
            widgets::main_ribbon_stack(ui, 3, |ui| {
                small_button(ui, "Request Support", Icon::Help, BLUE, false, false);
                small_button(ui, "Feedback", Icon::Comment, GRAY, false, false);
                small_button(ui, "Learn MATLAB", Icon::Script, TEAL, false, false);
            });
        });
        widgets::main_ribbon_group(ui, "Assistant", |ui| {
            large_button(ui, "Copilot\nChat", Icon::Star, icons::PURPLE, false, false, false);
        });
        self.actions.extend(actions);
        for (key, response) in menus {
            self.open_menu(key, &response, false);
        }
    }

    fn ribbon_plots(&mut self, ui: &mut egui::Ui) {
        use crate::figure::{self, FigKind};
        let sel_var = self.var_sel.as_ref().and_then(|v| self.vars.iter().find(|x| &x.name == v)).cloned();
        let plottable = sel_var.clone().filter(figure::plottable);
        let mut acts = vec![];
        widgets::main_ribbon_group(ui, "Selection", |ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                ui.add_space(GAP_24);
                match &sel_var {
                    None => {
                        ui.label(RichText::new("No Variable Selected").color(crate::theme::text()));
                    }
                    Some(v) => {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(SELECTION_ICON, SELECTION_ICON), Sense::hover());
                            icons::paint(ui.painter(), r, Icon::Table, if plottable.is_some() { AMBER } else { GRAY });
                            ui.add_space(GAP_4);
                            ui.label(RichText::new(&v.name).color(crate::theme::text()));
                        });
                        ui.label(RichText::new(format!("{} {}", shape_text(v), v.type_name)).small().color(crate::theme::muted()));
                        if plottable.is_none() {
                            ui.label(RichText::new("não é plotável").small().color(Color32::from_rgb(0xb4, 0x53, 0x09)));
                        }
                    }
                }
            });
        });
        let kinds: Vec<FigKind> = match &plottable {
            Some(v) => {
                let (r, c) = figure::var_shape(v);
                FigKind::available(r, c)
            }
            None => vec![FigKind::Plot, FigKind::Area, FigKind::Bar, FigKind::Scatter, FigKind::Pie, FigKind::Histogram, FigKind::Stairs, FigKind::Stem],
        };
        let on = plottable.is_some();
        let title = plottable.as_ref().map(|v| format!("Plots: {}", v.name)).unwrap_or_else(|| "Plots".into());
        let mut arrow_rect = None;
        let mut selector_rect = None;
        let options_width = 140.0;
        let figures_width = if !self.figwin.figs.is_empty() && !self.figwin.open { 78.0 } else { 0.0 };
        let mut shown = 0;
        widgets::main_ribbon_group(ui, &title, |ui| {
            let available_width = ui.ctx().content_rect().right() - ui.cursor().left() - options_width - figures_width;
            shown = kinds.len().min(8).min(((available_width - 26.0) / 64.0).floor().max(1.0) as usize);
            let item_w = ((available_width - 26.0) / shown.max(1) as f32).clamp(64.0, 88.0);
            let (frame, _) = ui.allocate_exact_size(vec2(shown as f32 * item_w + 26.0, PLOT_SELECTOR_H), Sense::hover());
            selector_rect = Some(frame);
            let p = ui.painter().clone();
            p.rect(frame, PLOT_TILE_RADIUS, Color32::from_rgb(0xf7, 0xf7, 0xf7), Stroke::new(HAIRLINE, Color32::from_rgb(0xc8, 0xc8, 0xc8)), egui::StrokeKind::Inside);
            for (i, k) in kinds.iter().take(shown).enumerate() {
                let r = egui::Rect::from_min_size(pos2(frame.left() + 3.0 + item_w * i as f32, frame.top() + 3.0), vec2(item_w - 2.0, PLOT_TILE_H));
                let resp = ui.interact(r, ui.id().with(("plotgal", i)), if on { Sense::click() } else { Sense::hover() });
                if on && resp.hovered() {
                    p.rect(r, PLOT_TILE_RADIUS, crate::theme::hover(), Stroke::new(HAIRLINE, Color32::from_rgb(0xa9, 0xc7, 0xe8)), egui::StrokeKind::Inside);
                }
                figure::paint_thumb(&p, egui::Rect::from_center_size(pos2(r.center().x, r.top() + 22.0), PLOT_THUMB), *k, on);
                p.with_clip_rect(r).text(pos2(r.center().x, r.bottom() - 9.0), Align2::CENTER_CENTER, k.label(), FontId::proportional(PLOT_LABEL_PT), if on { crate::theme::text() } else { crate::theme::disabled() });
                if resp.clicked() {
                    acts.push(Action::PlotKernelFig(*k));
                }
            }
            if !on {
                let msg = "Select variable to plot";
                let g = p.layout_no_wrap(msg.into(), FontId::proportional(PLOT_HINT_PT), crate::theme::text());
                let pill = egui::Rect::from_center_size(pos2(frame.left() + (frame.width() - 22.0) / 2.0, frame.center().y), g.size() + PLOT_HINT_PAD);
                p.rect_filled(pill, PLOT_HINT_RADIUS, Color32::from_rgb(0xe6, 0xe6, 0xe6));
                p.text(pill.center(), Align2::CENTER_CENTER, msg, FontId::proportional(PLOT_HINT_PT), crate::theme::text());
                p.text(pill.center() + vec2(PLOT_HINT_EMBOLDEN, 0.0), Align2::CENTER_CENTER, msg, FontId::proportional(PLOT_HINT_PT), crate::theme::text());
            }
            let ar = egui::Rect::from_min_max(pos2(frame.right() - 22.0, frame.top()), frame.max);
            let resp = ui.interact(ar, ui.id().with("plotgal_more"), Sense::click());
            if resp.hovered() {
                p.rect_filled(ar.shrink(1.0), PLOT_ARROW_RADIUS, crate::theme::hover());
            }
            p.line_segment([ar.left_top(), ar.left_bottom()], Stroke::new(HAIRLINE, Color32::from_rgb(0xdd, 0xdd, 0xdd)));
            widgets::caret(&p, ar.center(), crate::theme::text());
            if resp.on_hover_text("Todos os tipos de gráfico").clicked() {
                self.plots_gallery = !self.plots_gallery;
            }
            arrow_rect = Some(ar);
        });
        if self.plots_gallery {
            if let Some(ar) = arrow_rect {
                let avail = plottable.as_ref().map(|v| {
                    let (r, c) = figure::var_shape(v);
                    FigKind::available(r, c)
                });
                let selector = selector_rect.unwrap_or(ar);
                let screen = ui.ctx().content_rect();
                let available_width = (screen.width() - 16.0).max(1.0);
                let gallery_width = selector.width().max(430.0).min(available_width);
                let gallery_left = selector.left().clamp(
                    screen.left() + 8.0,
                    (screen.right() - gallery_width - 8.0).max(screen.left() + 8.0),
                );
                let columns = ((gallery_width - 32.0) / 86.0).floor().max(1.0) as usize;
                let tile_width = (gallery_width - 32.0) / columns as f32;
                let max_height = (screen.bottom() - selector.bottom() - 90.0).clamp(160.0, 520.0);
                let query = self.plots_search.trim().to_lowercase();
                let only_selection = !self.plots_all;
                let area = egui::Area::new(egui::Id::new("plots_gallery_all")).order(egui::Order::Foreground).fixed_pos(pos2(gallery_left, selector.bottom() - 1.0)).show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).fill(crate::theme::panel()).stroke(Stroke::new(HAIRLINE, Color32::from_rgb(0xc8, 0xc8, 0xc8))).inner_margin(GALLERY_POPUP_MARGIN).show(ui, |ui| {
                        ui.set_width(gallery_width - 16.0);
                        ui.add(egui::TextEdit::singleline(&mut self.plots_search).hint_text("Search").desired_width(f32::INFINITY));
                        ui.add_space(GAP_4);
                        egui::ScrollArea::vertical().max_height(max_height).auto_shrink([false, true]).show(ui, |ui| {
                            let mut any = false;
                            for category in figure::Category::ALL {
                                let tiles: Vec<FigKind> = FigKind::in_category(category)
                                    .into_iter()
                                    .filter(|k| query.is_empty() || k.label().to_lowercase().contains(&query))
                                    .filter(|k| !only_selection || avail.as_ref().is_some_and(|a| a.contains(k)))
                                    .collect();
                                if tiles.is_empty() {
                                    continue;
                                }
                                any = true;
                                let collapsed = self.plots_collapsed.contains(&category) && query.is_empty();
                                let (hr, hresp) = ui.allocate_exact_size(vec2(ui.available_width(), GALLERY_HEAD_H), Sense::click());
                                ui.painter().rect_filled(hr, 0.0, Color32::from_rgb(0xe4, 0xe4, 0xe4));
                                ui.painter().text(hr.left_center() + vec2(GAP_4, 0.0), Align2::LEFT_CENTER, category.label(), FontId::proportional(PLOT_LABEL_PT), crate::theme::text());
                                let ac = hr.right_center() - vec2(CARET_INSET, 0.0);
                                let (dy, st) = (if collapsed { 2.0 } else { -2.0 }, Stroke::new(CARET_STROKE, crate::theme::muted()));
                                ui.painter().line_segment([ac + vec2(-CARET_HALF_W, -dy), ac + vec2(0.0, dy)], st);
                                ui.painter().line_segment([ac + vec2(0.0, dy), ac + vec2(CARET_HALF_W, -dy)], st);
                                if hresp.on_hover_text(if collapsed { "Expandir" } else { "Recolher" }).clicked() {
                                    if collapsed {
                                        self.plots_collapsed.remove(&category);
                                    } else {
                                        self.plots_collapsed.insert(category);
                                    }
                                }
                                if collapsed {
                                    continue;
                                }
                                ui.add_space(GAP_4);
                                for row in tiles.chunks(columns) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        for k in row {
                                            let ok = avail.as_ref().is_some_and(|a| a.contains(k));
                                            let (r, resp) = ui.allocate_exact_size(vec2(tile_width, PLOT_TILE_H), if ok { Sense::click() } else { Sense::hover() });
                                            if ok && resp.hovered() {
                                                ui.painter().rect_filled(r, PLOT_TILE_RADIUS, crate::theme::hover());
                                            }
                                            figure::paint_thumb(ui.painter(), egui::Rect::from_center_size(pos2(r.center().x, r.top() + 22.0), PLOT_THUMB), *k, ok);
                                            ui.painter().with_clip_rect(r).text(pos2(r.center().x, r.bottom() - 9.0), Align2::CENTER_CENTER, k.label(), FontId::proportional(PLOT_LABEL_PT), if ok { crate::theme::text() } else { crate::theme::disabled() });
                                            if resp.clicked() {
                                                acts.push(Action::PlotKernelFig(*k));
                                                self.plots_gallery = false;
                                            }
                                        }
                                    });
                                }
                                ui.add_space(GAP_4);
                            }
                            if !any {
                                ui.add_space(GAP_8);
                                ui.label(RichText::new("Nenhum gráfico encontrado.").color(crate::theme::muted()));
                            }
                        });
                        ui.add_space(GAP_4);
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut self.plots_all, false, RichText::new("Plots for Selection").color(crate::theme::text()));
                            ui.add_space(GAP_12);
                            ui.radio_value(&mut self.plots_all, true, RichText::new("All Plots").color(crate::theme::text()));
                        });
                    });
                });
                if ui.input(|i| i.pointer.any_click()) && !area.response.hovered() && !ui.rect_contains_pointer(ar) {
                    self.plots_gallery = false;
                }
            }
        }
        widgets::main_ribbon_group(ui, "Options", |ui| {
            ui.vertical(|ui| {
                ui.set_width(118.0);
                ui.add_space(GAP_14);
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.radio_value(&mut self.figwin.reuse, true, RichText::new("Reuse Figure").color(crate::theme::text()));
                ui.radio_value(&mut self.figwin.reuse, false, RichText::new("New Figure").color(crate::theme::text()));
            });
        });
        if !self.figwin.figs.is_empty() && !self.figwin.open {
            widgets::main_ribbon_group(ui, "Figures", |ui| {
                if large_button(ui, "Show\nFigures", Icon::LineChart, GREEN, true, false, false).clicked() {
                    self.figwin.open = true;
                }
            });
        }
        self.actions.extend(acts);
    }

    fn ribbon_apps(&mut self, ui: &mut egui::Ui) {
        widgets::main_ribbon_group(ui, "File", |ui| {
            let _ = large_button(ui, "Design App", Icon::Layout, BLUE, true, false, false);
            let _ = large_button(ui, "Get More Apps", Icon::Database, BLUE, true, false, false);
            let _ = large_button(ui, "Install App", Icon::FolderOpen, BLUE, true, false, false);
        });
        widgets::main_ribbon_group(ui, "Apps", |ui| {
            let ready = self.active.as_ref().is_some_and(|kernel| {
                self.status(kernel) == KStatus::Idle && !self.busy(kernel)
            });
            let clean: Result<fn(&mut Self), &str> = if self.active_lang() != Lang::Julia {
                Err("A limpeza de dados está disponível no kernel Julia.")
            } else if !ready {
                Err("Aguarde o kernel Julia ficar pronto.")
            } else if self.var_sel.is_none() {
                Err("Selecione uma variável no Workspace.")
            } else {
                Ok(|app| app.act(Action::CleanVariable))
            };
            for (label, icon, color, tool) in [
                ("Class Diagram\nViewer", Icon::PathTree, GRAY, Err("O visualizador de diagramas de classes ainda não está disponível.")),
                ("Code Analyzer", Icon::Help, GREEN, Err("A análise estática de código ainda não está disponível.")),
                ("Code\nCompatibilit...", Icon::Help, GREEN, Err("A análise de compatibilidade ainda não está disponível.")),
                ("Data Cleaner", Icon::LineChart, ORANGE, clean),
                ("Dependency\nAnalyzer", Icon::PathTree, AMBER, Err("A análise de dependências ainda não está disponível.")),
                ("Experiment\nManager", Icon::Cpu, RED, Err("O gerenciador de experimentos ainda não está disponível.")),
                ("Hardware\nManager", Icon::Cpu, GREEN, Err("O gerenciamento de hardware ainda não está disponível.")),
                ("Profiler", Icon::Clock, BLUE, Ok(|app: &mut Self| app.profiler_open = true)),
                ("Test Browser", Icon::Script, GREEN, Err("O navegador de testes ainda não está disponível.")),
            ] {
                match tool {
                    Ok(open) => {
                        if large_button(ui, label, icon, color, true, false, false).clicked() {
                            open(self);
                        }
                    }
                    Err(reason) => disabled_ribbon_button(ui, label, icon, color, reason),
                }
            }

            let more = large_button(ui, "", Icon::Plus, GRAY, true, true, false)
                .on_hover_text("Mais ferramentas do MATCraft");
            egui::Popup::menu(&more).show(|ui| {
                for (label, action) in [
                    ("Workspace", Action::FocusPanel(Panel::Workspace)),
                    ("Command History", Action::FocusPanel(Panel::History)),
                    ("Plot Gallery", Action::ShowTab(Tab::Plots)),
                ] {
                    if ui.button(label).clicked() {
                        if matches!(action, Action::ShowTab(Tab::Plots)) {
                            self.plots_gallery = true;
                        }
                        self.act(action);
                        ui.close();
                    }
                }
                let figure = self.figwin.figs.get(self.figwin.cur).or_else(|| self.figwin.figs.first());
                if ui.add_enabled(figure.is_some(), egui::Button::new("Figures"))
                    .on_disabled_hover_text("Crie um gráfico para abrir a janela Figures.")
                    .clicked()
                {
                    if let Some(figure) = figure {
                        self.act(Action::ShowFigure(figure.number));
                        ui.close();
                    }
                }
            });
        });
    }

    fn ribbon_editor(&mut self, ui: &mut egui::Ui) {
        let busy = self.active.as_ref().is_some_and(|k| self.busy(k));
        let has = self.cur_script().is_some();
        let mut acts = vec![];
        let mut menus: Vec<(&'static str, egui::Response)> = vec![];
        widgets::main_ribbon_group(ui, "File", |ui| {
            let (primary, menu) = widgets::split_button(ui, "New", Icon::Plus, AMBER, true,
                self.menu.is_some_and(|(key, _, _)| key == "new"));
            if primary.clicked() {
                acts.push(Action::NewScript);
            }
            if menu.clicked() {
                menus.push(("new", menu));
            }
            let (primary, menu) = widgets::split_button(ui, "Open", Icon::FolderOpen, AMBER, true,
                self.menu.is_some_and(|(key, _, _)| key == "open"));
            if primary.clicked() {
                acts.push(Action::OpenDialog);
            }
            if menu.clicked() {
                menus.push(("open", menu));
            }
            let (primary, menu) = widgets::split_button(ui, "Save", Icon::Save, GRAY, has,
                self.menu.is_some_and(|(key, _, _)| key == "save"));
            if primary.clicked() {
                acts.push(Action::Save);
            }
            if menu.clicked() {
                menus.push(("save", menu));
            }
            disabled_ribbon_button(ui, "Print", Icon::Print, GRAY,
                "O editor ainda não oferece impressão de scripts.");
            disabled_ribbon_button(ui, "Compare", Icon::Layout, GRAY,
                "O editor ainda não oferece comparação entre scripts ou versões.");
        });
        widgets::main_ribbon_group(ui, "Navigate", |ui| {
            let (primary, menu) = widgets::split_button(ui, "Go To", Icon::GoTo, BLUE, has,
                self.menu.is_some_and(|(key, _, _)| key == "goto"));
            if primary.clicked() {
                acts.push(Action::GoToLine);
            }
            if menu.clicked() {
                menus.push(("goto", menu));
            }
            widgets::main_ribbon_stack(ui, 2, |ui| {
                let (find, find_menu) = widgets::small_split_button(ui, "Find", Icon::Search, GRAY, has,
                    self.menu.is_some_and(|(key, _, _)| key == "find"));
                let find = find.on_hover_text("Find in the active document (Ctrl+F)");
                if find.clicked() {
                    acts.push(Action::EditorFind(false));
                }
                if find_menu.clicked() {
                    menus.push(("find", find));
                }
                let (bookmark, bookmark_menu) = widgets::small_split_button(ui, "Bookmark", Icon::Bookmark, BLUE, has,
                    self.menu.is_some_and(|(key, _, _)| key == "bookmark"));
                if bookmark.clicked() {
                    acts.push(Action::ToggleBookmark);
                }
                if bookmark_menu.clicked() {
                    menus.push(("bookmark", bookmark));
                }
            });
        });
        widgets::main_ribbon_group(ui, "Code", |ui| {
            let r = large_button(ui, "Copilot", Icon::Assistant, BLUE, true, true, false);
            if r.clicked() {
                menus.push(("copilot", r));
            }
            let r = large_button(ui, "Refactor", Icon::Refactor, GREEN, has, true, false);
            if r.clicked() {
                menus.push(("refactor", r));
            }
            widgets::main_ribbon_stack(ui, 3, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if small_button(ui, "", Icon::CommentLine, GREEN, has, false).on_hover_text("Comment (Ctrl+R)").clicked() {
                        acts.push(Action::SetComment(true));
                    }
                    if small_button(ui, "", Icon::UncommentLine, BLUE, has, false).on_hover_text("Uncomment (Ctrl+Shift+R)").clicked() {
                        acts.push(Action::SetComment(false));
                    }
                    let _ = small_button(ui, "", Icon::WrapComment, GRAY, false, false).on_hover_text("Wrap comments (Ctrl+J)");
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let supported = self.cur_script().is_some_and(|i| self.scripts[i].lang != Lang::Other);
                    if small_button(ui, "", Icon::SmartIndent, BLUE, supported, false).on_hover_text("Smart Indent").clicked() {
                        acts.push(Action::SmartIndent);
                    }
                    if small_button(ui, "", Icon::IndentMore, GREEN, has, false).on_hover_text("Increase indent (Ctrl+])").clicked() {
                        acts.push(Action::Indent(false));
                    }
                    if small_button(ui, "", Icon::IndentLess, GREEN, has, false).on_hover_text("Decrease indent (Ctrl+[)").clicked() {
                        acts.push(Action::Indent(true));
                    }
                });
                ui.horizontal(|ui| {
                    let _ = small_button(ui, "fi", Icon::FixedPoint, BLUE, false, true)
                        .on_hover_text("Specify fixed-point data");
                });
            });
        });
        widgets::main_ribbon_group(ui, "Analyze", |ui| {
            widgets::main_ribbon_stack(ui, 3, |ui| {
                if small_button(ui, "Profiler", Icon::RunTime, BLUE, true, false).clicked() {
                    self.profiler_open = true;
                }
                let _ = small_button(ui, "Code Issues", Icon::Help, GREEN, false, false);
                let _ = small_button(ui, "Debugger", Icon::Debugger, RED, false, false);
            });
        });
        widgets::main_ribbon_group(ui, "Section", |ui| {
            if large_button(ui, "Run\nSection", Icon::RunSection, GREEN, has, false, false).on_hover_text("Ctrl+Enter").clicked() {
                acts.push(Action::RunSection);
            }
            widgets::main_ribbon_stack(ui, 3, |ui| {
                if small_button(ui, "Section Break", Icon::Section, GRAY, has, false).clicked() {
                    acts.push(Action::SectionBreak);
                }
                if small_button(ui, "Run and Advance", Icon::PlayStep, BLUE, has, false).on_hover_text("Ctrl+Shift+Enter").clicked() {
                    acts.push(Action::RunAndAdvance);
                }
                if small_button(ui, "Run to End", Icon::PlayEnd, BLUE, has, false).clicked() {
                    acts.push(Action::RunToEnd);
                }
            });
        });
        widgets::main_ribbon_group(ui, "Run", |ui| {
            let (primary, menu) = widgets::split_button(ui, "Run", Icon::Play, GREEN, has,
                self.menu.is_some_and(|(key, _, _)| key == "run_menu"));
            if primary.clicked() {
                acts.push(Action::RunScript);
            }
            if menu.clicked() {
                menus.push(("run_menu", menu));
            }
            disabled_ribbon_button(ui, "Step", Icon::StepOver, BLUE,
                "A execução passo a passo precisa de um depurador integrado.");
            if large_button(ui, "Stop", Icon::Stop, RED, busy, false, false).clicked() {
                acts.push(Action::Interrupt);
            }
        });
        self.actions.extend(acts);
        for (k, r) in menus {
            self.open_menu(k, &r, false);
        }
    }

    fn ribbon_view(&mut self, ui: &mut egui::Ui) {
        let mut acts = vec![];
        let ln = self.line_numbers;
        let tile = self.tile_tabs;
        widgets::main_ribbon_group(ui, "Split Document", |ui| {
            for (l, shape) in [("Off", (1, 1)), ("Left/Right", (1, 2)), ("Top/Bottom", (2, 1))] {
                if large_button(ui, l, Icon::Layout, BLUE, true, false, tile == shape).clicked() {
                    self.tile_tabs = shape;
                }
            }
        });
        widgets::main_ribbon_group(ui, "Display", |ui| {
            disabled_ribbon_button(ui, "Highlight\nCurrent Line", Icon::Script, AMBER,
                "O editor ainda não oferece destaque de fundo para a linha do cursor.");
            if large_button(ui, "Line\nNumbers", Icon::LineNumbers, GRAY, true, false, ln).clicked() {
                acts.push(Action::ToggleLineNumbers);
            }
            disabled_ribbon_button(ui, "Datatips", Icon::Help, BLUE,
                "O editor ainda não mostra valores do kernel ao passar sobre variáveis.");
            disabled_ribbon_button(ui, "Wrap Code\nLines", Icon::Indent, GRAY,
                "A numeração e o dobramento ainda precisam suportar linhas quebradas.");
            let fullscreen = ui.input(|input| input.viewport().fullscreen.unwrap_or(false));
            if large_button(ui, "Full Screen", Icon::Layout, BLUE, true, false, fullscreen).clicked() {
                acts.push(Action::ToggleFullscreen);
            }
        });
        widgets::main_ribbon_group(ui, "Zoom", |ui| {
            widgets::main_ribbon_stack(ui, 3, |ui| {
                if small_button(ui, "Zoom in", Icon::ZoomIn, GRAY, true, false).clicked() {
                    acts.push(Action::Zoom(1.0));
                }
                if small_button(ui, "Zoom out", Icon::ZoomOut, GRAY, true, false).clicked() {
                    acts.push(Action::Zoom(-1.0));
                }
                if small_button(ui, "Reset Zoom", Icon::Reset, GRAY, true, false).clicked() {
                    acts.push(Action::ZoomReset);
                }
            });
        });
        widgets::main_ribbon_group(ui, "Code Folding", |ui| {
            for l in ["Expand", "Collapse", "Expand\nAll", "Collapse\nAll"] {
                let _ = large_button(ui, l, Icon::FolderOpen, GREEN, false, false, false);
            }
        });
        widgets::main_ribbon_group(ui, "Review", |ui| {
            let _ = large_button(ui, "Spelling", Icon::Comment, GREEN, true, false, true);
        });
        widgets::main_ribbon_group(ui, "Tools", |ui| {
            let _ = large_button(ui, "Outline", Icon::PathTree, BLUE, true, false, false);
        });
        self.actions.extend(acts);
    }
}

impl MATCraft {
    fn screenshot_step(&mut self, ctx: &egui::Context) {
        // --screenshot: ~120 frames, salva a imagem e sai
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            static SINCE: std::sync::OnceLock<web_time::Instant> = std::sync::OnceLock::new();
            let wait: u64 = crate::app_env::var("MATCRAFT_SCREENSHOT_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
            let waited = SINCE.get_or_init(web_time::Instant::now).elapsed().as_secs() >= wait;
            if self.frame >= 120 && waited && !self.shot_requested {
                self.shot_requested = true;
                let slot: std::sync::Arc<std::sync::Mutex<Option<std::sync::Arc<egui::ColorImage>>>> = std::sync::Arc::new(std::sync::Mutex::new(None));
                let written = slot.clone();
                self.shot_slot = Some(slot);
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(
                    move |image| {
                        if let Ok(mut guard) = written.lock() {
                            *guard = Some(image);
                        }
                    },
                )));
            }
            let shot = self.shot_slot.as_ref().and_then(|slot| slot.lock().ok().and_then(|mut guard| guard.take()));
            if let Some(img) = shot {
                if let Err(error) = crate::png::write_png(&path, &img) {
                    eprintln!("screenshot: {error}");
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

/// Um evento de botão primário do ponteiro, em `at`.
fn pointer_button(at: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}
