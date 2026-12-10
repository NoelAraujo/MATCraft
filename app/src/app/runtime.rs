// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ciclo de vida dos kernels e processamento dos eventos de execução.

use super::*;

impl MATCraft {
    pub(super) fn lang_of(&self, kernel: &str) -> Lang {
        self.kernels.iter().find(|k| k.name == kernel).map(|k| Lang::from_kernel_language(&k.language)).unwrap_or(Lang::Other)
    }

    pub(super) fn kernel_cd_command(&self, kernel: &str) -> Option<String> {
        if self.kernel_is_octave(kernel) {
            let path = super::script_execution::octave_path_expr(&self.cwd);
            return Some(format!("cd({path});"));
        }
        self.lang_of(kernel).cd(&self.cwd.to_string_lossy())
    }

    pub(super) fn active_lang(&self) -> Lang {
        self.active.as_deref().map(|k| self.lang_of(k)).unwrap_or(Lang::Julia)
    }

    pub(super) fn status(&self, k: &str) -> KStatus {
        *self.kstate.get(k).unwrap_or(&KStatus::Off)
    }

    /// Execução feita por outro cliente do mesmo kernel (o console no terminal): marca ocupado,
    /// recolhe as figuras e atualiza o Workspace quando termina. Entradas e saídas também vão para o
    /// Command History e para a lista do app, de onde saem o `-logfile` e a abertura da linha de um erro.
    fn foreign_event(&mut self, kernel: &str, msg_type: &str, parent: Option<String>, content: &serde_json::Value) {
        let Some(id) = parent else { return };
        match msg_type {
            "execute_input" => {
                let code = content["code"].as_str().unwrap_or_default().trim_end().to_string();
                if !code.trim().is_empty() {
                    if self.history.last() != Some(&code) {
                        self.history.push(code.clone());
                    }
                    self.hist_pos = None;
                    let prompt = self.lang_of(kernel).prompt();
                    self.console.push(Line { kind: LineKind::Prompt, text: format!("{prompt} {code}"), run: Some(id.clone()) });
                }
                self.foreign_runs.insert(id, kernel.to_string());
            }
            "stream" if self.foreign_runs.contains_key(&id) => {
                let kind = if content["name"] == "stderr" { LineKind::Err } else { LineKind::Out };
                self.append(kind, &crate::kernel::strip_ansi(content["text"].as_str().unwrap_or_default()), &id);
            }
            "execute_result" if self.foreign_runs.contains_key(&id) => {
                if let Some(text) = content["data"]["text/plain"].as_str() {
                    self.console.push(Line { kind: LineKind::Result, text: crate::kernel::strip_ansi(text), run: Some(id) });
                }
            }
            "error" if self.foreign_runs.contains_key(&id) => {
                let trace: Vec<&str> = content["traceback"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
                let text = if trace.is_empty() { format!("{}: {}", content["ename"].as_str().unwrap_or_default(), content["evalue"].as_str().unwrap_or_default()) } else { trace.join("\n") };
                self.console.push(Line { kind: LineKind::Err, text: crate::kernel::strip_ansi(&text), run: Some(id) });
            }
            "display_data" if self.foreign_runs.contains_key(&id) => {
                let data = &content["data"];
                if data["image/png"].is_string() || data["image/svg+xml"].is_string() {
                    self.bundle(data, &id, false);
                }
            }
            "status" if content["execution_state"] == "idle" => {
                if self.foreign_runs.remove(&id).is_some() && self.active.as_deref() == Some(kernel) && !self.busy(kernel) {
                    self.bridge.workspace(kernel);
                }
            }
            _ => {}
        }
    }

    pub(super) fn busy(&self, k: &str) -> bool {
        if self.foreign_runs.values().any(|x| x == k) { return true; }
        self.runs.values().any(|x| x == k) || self.pending.iter().any(|run| run.kernel == k)
    }

    pub(super) fn process_figure_render_requests(&mut self, ctx: &egui::Context) {
        self.figwin.detect_render_changes();
        let active: std::collections::HashSet<_> = self.figwin.figs.iter().map(|fig| fig.number).collect();
        self.figure_render_targets.retain(|number, _| active.contains(number));

        if self.plot_job.is_some() || !self.fig_jobs.is_empty() {
            if self.figwin.has_render_requests() {
                // crate::plog!("queue", "BLOQUEADO: plot_job={:?} fig_jobs={:?} pedidos pendentes; {}", self.plot_job.as_ref().map(|j| (j.run.clone(), j.request.figure.number, j.request.revision)), self.fig_jobs.keys().collect::<Vec<_>>(), self.figwin.debug_state());
            }
            return;
        }

        const DEBOUNCE: Duration = Duration::from_millis(180);
        let Some(number) = self.figwin.ready_render_request(Instant::now(), DEBOUNCE) else {
            if self.figwin.has_render_requests() {
                ctx.request_repaint_after(DEBOUNCE);
            }
            return;
        };

        // crate::plog!("queue", "pedido pronto fig#{number}; alvo={:?}; {}", self.figure_render_targets.get(&number), self.figwin.debug_state());
        let Some((kernel, lang)) = self.figure_render_targets.get(&number).cloned() else {
            self.fail_queued_figure_render(
                number,
                "Não há um kernel associado à figura. Selecione um kernel compatível ou use Rust.",
            );
            return;
        };
        match self.status(&kernel) {
            KStatus::Starting => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            KStatus::Off => {
                self.fail_queued_figure_render(
                    number,
                    &format!("O kernel {kernel} está parado. Reinicie-o e tente novamente ou selecione Rust."),
                );
                return;
            }
            KStatus::Idle if self.busy(&kernel) => {
                ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            KStatus::Idle => {}
        }

        let renderer = self.figwin.figs.iter().find(|fig| fig.number == number).map(|fig| {
            if fig.renderer.is_makie() { crate::figure::FigureRenderer::for_kind(lang, fig.kind) } else { fig.renderer }
        });
        let Some(renderer) = renderer.filter(|renderer| {
            renderer.code_lang() == Some(lang) && *renderer != crate::figure::FigureRenderer::Kernel
        }) else {
            self.fail_queued_figure_render(
                number,
                "O kernel associado não oferece um renderer compatível. Selecione novamente o renderer ou use Rust.",
            );
            return;
        };

        let request = {
            let Some(fig) = self.figwin.figs.iter_mut().find(|fig| fig.number == number) else {
                self.figwin.remove_render_request(number);
                return;
            };
            let revision = fig.begin_render(renderer);
            FigureRenderRequest { kernel, figure: fig.clone(), renderer, revision, plot_area: None }
        };
        self.figwin.remove_render_request(number);

        let code = if renderer.is_makie() {
            crate::figure::cairo_makie_code(&request.figure, None)
        } else if lang == Lang::Julia {
            crate::figure::julia_render_code(&request.figure)
        } else if lang == Lang::Python {
            crate::figure::python_render_code(&request.figure)
        } else {
            crate::figure::code(&request.figure, lang, false)
        };
        self.run_kernel_plot(request, code);
    }

    fn fail_queued_figure_render(&mut self, number: usize, message: &str) {
        self.figwin.remove_render_request(number);
        if let Some(fig) = self.figwin.figs.iter_mut().find(|fig| fig.number == number) {
            let revision = fig.begin_render(fig.renderer);
            if fig.fail_render(revision, message.to_string()) {
                self.err(message);
            }
        }
    }

    /// Kernel para uma linguagem: o ativo se combinar, senão o primeiro disponível dela.
    pub(super) fn kernel_for(&self, lang: Lang) -> Option<String> {
        if let Some(a) = &self.active {
            if self.lang_of(a) == lang || lang == Lang::Other {
                return Some(a.clone());
            }
        }

        self.kernels.iter().find(|k| k.available && Lang::from_kernel_language(&k.language) == lang).map(|k| k.name.clone())
    }

    fn finish_figure_package_install(&mut self, install: FigurePackageInstall) {
        let still_targeted = install.renderer.install_package().is_some_and(|(_, lang)| {
            self.figure_render_targets.get(&install.figure_number)
                .is_some_and(|(kernel, target_lang)| kernel == &install.kernel && *target_lang == lang)
        });
        let still_failed = self.figwin.figs.iter().find(|fig| fig.number == install.figure_number).is_some_and(|fig| {
            fig.renderer == install.renderer
                && matches!(
                    &fig.render_state,
                    crate::figure::FigureRenderState::Failed { install_package: Some(package), .. }
                        if package.as_str() == install.package.as_str()
                )
        });
        if still_targeted && still_failed {
            self.figwin.select_renderer(install.figure_number, install.renderer);
            self.info(&format!(
                "{} instalado; renderizando novamente a Figure {}.",
                install.package, install.figure_number
            ));
        }
    }

    pub(super) fn select_kernel(&mut self, name: &str) {
        if self.active.as_deref() != Some(name) {
            self.state_dirty = true;
            self.active = Some(name.to_string());
            self.file_view.search_paths = None;
            self.file_view.paths_requested = false;
            self.vars.clear();
            self.var_sel = None;
            self.var_selection.clear();
            self.open_variables.clear();
            self.variable_views.clear();
            self.show_var_tab = false;
            if matches!(&self.doc, Doc::Variable(_)) {
                self.doc = Doc::Script(0);
            }
            let l = self.lang_of(name);
            self.info(&format!("Kernel ativo: {} ({})", self.display_name(name), l.name()));
        }
        if self.status(name) == KStatus::Off {
            self.start_kernel(name);
        } else {
            self.bridge.workspace(name);
        }
    }

    pub(super) fn display_name(&self, k: &str) -> String {
        self.kernels.iter().find(|x| x.name == k).map(|x| x.display_name.clone()).unwrap_or_else(|| k.to_string())
    }

    pub(super) fn start_kernel(&mut self, name: &str) {
        if self.status(name) != KStatus::Off {
            return;
        }
        self.kstate.insert(name.to_string(), KStatus::Starting);
        self.info(&format!("Iniciando {}...", self.display_name(name)));
        self.bridge.start(name);
    }

    /// Executa código no kernel `k` (inicia o kernel se preciso). `echo`: mostra o comando no console.
    /// Devolve o id da execução quando ela saiu na hora (`None` = ficou na fila esperando o kernel).
    pub(super) fn run_in(&mut self, k: &str, code: &str, echo: Option<String>) -> Option<String> {
        self.run_in_with_profile(k, code, echo, None)
    }

    /// Manda ao kernel o que esperava por ele.
    pub(super) fn flush_pending(&mut self, name: &str) {
        let (pend, remaining): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending).into_iter().partition(|run| run.kernel == name);
        self.pending = remaining;
        for run in pend {
            self.run_in_with_profile(&run.kernel, &run.code, None, run.profile);
        }
        if pend_none(&self.runs, name) {
            self.bridge.workspace(name);
        }
    }

    pub(super) fn run_profiled_in(&mut self, k: &str, code: &str, echo: Option<String>, request: profiling::ProfileRequest) {
        self.run_in_with_profile(k, code, echo, Some(profiling::ProfileCapture::new(request)));
    }

    fn run_in_with_profile(
        &mut self,
        k: &str,
        code: &str,
        echo: Option<String>,
        profile: Option<profiling::ProfileCapture>,
    ) -> Option<String> {
        if let Some(e) = echo {
            let p = self.lang_of(k).prompt();
            self.console.push(Line { kind: LineKind::Prompt, text: format!("{p} {e}"), run: None });
        }
        match self.status(k) {
            KStatus::Off => {
                self.pending.push(PendingRun { kernel: k.to_string(), code: code.to_string(), profile });
                self.start_kernel(k);
                None
            }
            KStatus::Starting => {
                self.pending.push(PendingRun { kernel: k.to_string(), code: code.to_string(), profile });
                None
            }
            // o que chega enquanto a fila espera pelo REPL entra atrás dela
            KStatus::Idle if self.terminals.holds(k) => {
                self.pending.push(PendingRun { kernel: k.to_string(), code: code.to_string(), profile });
                None
            }
            KStatus::Idle => {
                self.run_counter += 1;
                let id = format!("matcraft-run-{}-{}", self.run_counter, crate::platform::process_id());
                self.runs.insert(id.clone(), k.to_string());
                if let Some(profile) = profile {
                    self.profile_runs.insert(id.clone(), profile);
                }
                self.bridge.execute(k, code, id.clone());
                Some(id)
            }
        }
    }

    pub(super) fn run_active(&mut self, code: &str, echo: Option<String>) -> Option<String> {
        let k = match self.active.clone().or_else(|| self.default_kernel()) {
            Some(k) => k,
            None => {
                self.err("Nenhum kernel Jupyter disponível. Instale um (IJulia, ipykernel ou IRkernel) e use Apps ▸ Kernel Manager.");
                return None;
            }
        };
        if self.active.is_none() {
            self.active = Some(k.clone());
        }
        self.run_in(&k, code, echo)
    }

    pub(super) fn default_kernel(&self) -> Option<String> {
        for want in SPEC_ORDER {
            if let Some(k) = self.kernels.iter().find(|k| k.available && k.language.eq_ignore_ascii_case(want)) {
                return Some(k.name.clone());
            }
        }
        self.kernels.iter().find(|k| k.available).map(|k| k.name.clone())
    }

    pub(super) fn handle_event(&mut self, ev: UiEvent) {
        match ev {
            UiEvent::Kernels(list) => {
                self.kernels_seen = true;
                let first = self.kernels.is_empty();
                self.kernels = list;
                for k in &self.kernels {
                    if k.running {
                        // o kernel sobreviveu à queda do socket ou ao recarregar: já está pronto
                        if self.status(&k.name) != KStatus::Idle {
                            self.kstate.insert(k.name.clone(), KStatus::Idle);
                        }
                    } else if self.status(&k.name) != KStatus::Off {
                        self.kstate.insert(k.name.clone(), KStatus::Off);
                    }
                }
                if first {
                    if self.kernels.is_empty() {
                        self.err("Nenhum kernel Jupyter encontrado (jupyter kernelspec list). Veja Apps ▸ Kernel Manager.");
                    } else {
                        let names: Vec<String> = self.kernels.iter().map(|k| format!("{}{}", k.display_name, if k.available { "" } else { " (indisponível)" })).collect();
                        self.info(&format!("Kernels encontrados: {}", names.join(", ")));
                    }
                    let valid = self.active.as_ref().is_some_and(|a| self.kernels.iter().any(|k| &k.name == a && k.available));
                    if !valid {
                        self.active = self.default_kernel();
                    }
                    if self.scripts.is_empty() {
                        let l = self.active_lang();
                        self.new_script(l, true);
                    }
                    if self.autostart {
                        if let Some(a) = self.active.clone() {
                            self.start_kernel(&a);
                        }
                    }
                    // `-r comando` do lançador: roda uma vez, quando os kernels são conhecidos
                    if self.screenshot.is_none() {
                        if let Some(c) = crate::startup().run.clone() {
                            if !self.kernels.is_empty() {
                                self.submit_command(c);
                            }
                        }
                    }
                }
                // Retomar o kernel guardado (página recarregada) ou o que estava pronto quando o
                // socket caiu: se ainda corre, só se pede o Workspace; se parou, inicia-se de novo.
                let wanted = self.resume_kernel.take().or_else(|| self.recover_kernel.take());
                if let Some(want) = wanted {
                    if let Some(spec) = self.kernels.iter().find(|kernel| kernel.name == want && kernel.available) {
                        self.active = Some(want.clone());
                        if spec.running {
                            self.bridge.workspace(&want);
                        } else {
                            self.start_kernel(&want);
                        }
                    }
                }
                // Último passo da abertura no navegador: com os kernels conhecidos, a pasta.
                if self.boot == Boot::Kernels {
                    self.boot = Boot::Folder;
                    self.refresh_files();
                }
            }
            UiEvent::Started { name, result } => match result {
                Ok(k) => {
                    self.kstate.insert(name.clone(), KStatus::Idle);
                    let banner: Vec<&str> = k.banner.lines().filter(|l| !l.trim().is_empty()).take(3).collect();
                    self.info(&format!("{} {} pronto (pid {}).", self.display_name(&name), k.version, k.pid));
                    for b in banner {
                        self.info(b);
                    }
                    if let Some(cd) = self.kernel_cd_command(&name) {
                        self.run_counter += 1;
                        self.bridge.execute(&name, &cd, format!("matcraft-cd-{}", self.run_counter));
                    }
                    if !self.hold_runs_for_repl(&name) {
                        self.flush_pending(&name);
                    }
                }
                Err(e) => {
                    self.kstate.insert(name.clone(), KStatus::Off);
                    let profile_failed = self.pending.iter().any(|run| run.kernel == name && run.profile.is_some());
                    self.pending.retain(|run| run.kernel != name);
                    self.err(&format!("Não foi possível iniciar {}: {e}", self.display_name(&name)));
                    if profile_failed {
                        self.profile_running = false;
                        self.profile_error = Some(format!("Não foi possível iniciar o kernel {name} para executar o profiling."));
                        self.profiler_open = true;
                    }
                }
            },
            UiEvent::Iopub { kernel, foreign, msg_type, parent, content } => {
                if foreign {
                    self.foreign_event(&kernel, &msg_type, parent, &content);
                    return;
                }
                let Some(run) = parent.filter(|p| self.runs.contains_key(p)) else { return };
                match msg_type.as_str() {
                    "stream" => {
                        let kind = if content["name"] == "stderr" { LineKind::Err } else { LineKind::Out };
                        let text = strip_ansi(content["text"].as_str().unwrap_or_default());
                        let text = self
                            .plot_job
                            .as_mut()
                            .filter(|job| job.run == run)
                            .map_or(text.clone(), |job| consume_plot_area_metadata(job, &text));
                        let visible = self.profile_runs.get_mut(&run).map_or(text.clone(), |capture| capture.consume(&text));
                        if !visible.is_empty() {
                            self.append(kind, &visible, &run);
                        }
                    }
                    "execute_result" | "display_data" | "update_display_data" => self.bundle(&content["data"], &run, msg_type == "execute_result"),
                    "error" => {
                        // Kernel sem biblioteca de gráficos (matplotlib/Plots): troca o traceback
                        // por uma mensagem de ambiente e mantém a seleção para escolha explícita.
                        let sem_biblioteca = self
                            .plot_job
                            .as_ref()
                            .is_some_and(|j| j.run == run && missing_plot_library(&content));
                        if sem_biblioteca {
                            if let Some(j) = self.plot_job.as_mut() {
                                j.missing_library = true;
                            }
                            return;
                        }
                        let tb: Vec<String> = content["traceback"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(strip_ansi).collect()).unwrap_or_default();
                        let text = if tb.is_empty() {
                            format!("{}: {}", content["ename"].as_str().unwrap_or("Error"), content["evalue"].as_str().unwrap_or(""))
                        } else {
                            tb.join("\n")
                        };
                        self.console.push(Line { kind: LineKind::Err, text: text.trim_end().to_string(), run: Some(run) });
                    }
                    _ => {}
                }
            }
            UiEvent::InputRequest { kernel, id, prompt, password, parent: _ } => {
                self.input_req = Some((kernel, id, prompt, password));
                self.input_text.clear();
                self.bottom_tab = Panel::Console;
                self.focus_cmd = true;
            }
            UiEvent::Alive { kernel, alive } => {
                if !alive { self.foreign_runs.retain(|_, k| *k != kernel); }
                if !alive && self.status(&kernel) == KStatus::Idle && !self.busy(&kernel) {
                    self.err(&format!("O kernel {} não está respondendo.", self.display_name(&kernel)));
                }
            }
            UiEvent::ExecDone { kernel, run_id, result } => {
                if self.runs.remove(&run_id).is_none() {
                    return;
                }
                if let Some(capture) = self.profile_runs.remove(&run_id) {
                    let (visible, report) = capture.finish();
                    if !visible.is_empty() {
                        self.append(LineKind::Out, &visible, &run_id);
                    }
                    self.profile_running = false;
                    self.profiler_open = true;
                    match report {
                        Ok(report) => {
                            self.profile_error = None;
                            self.profile_report = Some(std::sync::Arc::new(report));
                        }
                        Err(_) if result.as_ref().is_ok_and(|r| r.interrupted) => {
                            self.profile_error = Some("Medição interrompida.".into());
                        }
                        Err(error) => {
                            self.profile_error = Some(error.clone());
                            self.err(&format!("Profiler: {error}"));
                        }
                    }
                }
                if self.input_req.as_ref().is_some_and(|r| r.0 == kernel) {
                    self.input_req = None;
                }
                let plot_stream_tail = self.plot_job.as_mut().filter(|job| job.run == run_id).map(|job| std::mem::take(&mut job.stream_tail));
                if let Some(tail) = plot_stream_tail.filter(|tail| !tail.is_empty()) {
                    self.append(LineKind::Out, &tail, &run_id);
                }
                let interactive_job = self.plot_job.as_ref().filter(|job| job.run == run_id && job.interactive).map(|job| (job.request.figure.number, job.got_html, job.missing_library));
                let plot_job = self.plot_job.as_ref().filter(|job| job.run == run_id && !job.interactive).map(|job| {
                    (
                        job.request.figure.number,
                        job.request.revision,
                        job.request.renderer,
                        job.missing_library,
                        job.request.figure.var.clone(),
                    )
                });
                match &result {
                    Ok(r) if r.interrupted => self.info("Operação interrompida pelo usuário."),
                    Ok(_) => {}
                    Err(_) if plot_job.as_ref().is_some_and(|job| job.3) => {}
                    Err(e) => self.err(e),
                }
                let package_install = self.figure_package_runs.contains_key(&run_id);
                let missing_figure_package = plot_job.as_ref().is_some_and(|job| job.3);
                if self.active.as_deref() == Some(&kernel)
                    && !self.busy(&kernel)
                    && !package_install
                    && !missing_figure_package
                {
                    self.bridge.workspace(&kernel);
                }
                if let Some((figure_number, got_html, missing_library)) = interactive_job {
                    self.plot_job = None;
                    if missing_library {
                        self.err("Instale Plots.jl neste kernel Julia para usar a visualização interativa.");
                    } else if !got_html {
                        self.err(&format!("A figura interativa {figure_number} não foi gerada: o kernel não devolveu HTML (Plots.jl com backend plotly)."));
                    }
                }
                // crate::plog!("done", "ExecDone run={run_id} ok={} plot_job={:?}", result.is_ok(), plot_job);
                if let Some((figure_number, revision, renderer, missing_library, var)) = plot_job {
                    self.plot_job = None;
                    let mut render_error = None;
                    if let Some(fig) = self.figwin.figs.iter_mut().find(|fig| fig.number == figure_number) {
                        if missing_library {
                            let message = match renderer.install_package() {
                                Some((package, _)) => format!(
                                    "{} não está instalado neste kernel. Instale {package} ou escolha Rust.",
                                    renderer.label()
                                ),
                                None => format!(
                                    "{} não está instalado neste kernel. Escolha Rust ou instale a dependência manualmente.",
                                    renderer.label()
                                ),
                            };
                            let failed = if let Some((package, _)) = renderer.install_package() {
                                fig.fail_render_missing_package(revision, message.clone(), package.to_string())
                            } else {
                                fig.fail_render(revision, message.clone())
                            };
                            if failed {
                                render_error = Some(message);
                            }
                        } else if matches!(&fig.render_state, crate::figure::FigureRenderState::Rendering { revision: current } if *current == revision) {
                            let message = match &result {
                                Err(error) => error.clone(),
                                Ok(result) if result.interrupted => "Renderização interrompida.".into(),
                                Ok(_) if renderer == crate::figure::FigureRenderer::WGLMakie => "O kernel não retornou a cena HTML do WGLMakie.".into(),
                                Ok(_) => "O kernel não retornou uma imagem SVG ou PNG para a figura.".into(),
                            };
                            fig.fail_render(revision, message.clone());
                            if result.is_ok() {
                                render_error = Some(message);
                            }
                        }
                    }
                    // crate::plog!("done", "fim do plot_job fig#{figure_number} rev={revision} erro={render_error:?}; {}", self.figwin.figs.iter().find(|f| f.number == figure_number).map(|f| f.debug_line()).unwrap_or_else(|| "FIGURA NÃO EXISTE".into()));
                    if let Some(error) = render_error {
                        self.err(&error);
                    }
                    if !missing_library && matches!(&result, Ok(r) if !r.interrupted) {
                        if self.figwin.figs.iter().any(|fig| fig.number == figure_number && matches!(fig.render_state, crate::figure::FigureRenderState::Ready { revision: current } if current == revision)) {
                            self.info(&format!("Figure {figure_number} renderizada por {} ({var}).", renderer.label()));
                        }
                    }
                }
                if let Some(install) = self.figure_package_runs.remove(&run_id) {
                    if result.as_ref().is_ok_and(|result| result.error.is_none() && !result.interrupted) {
                        self.finish_figure_package_install(install);
                    }
                }
            }
            UiEvent::Workspace { kernel, result } => {
                if self.active.as_deref() == Some(&kernel) {
                    match result {
                        Ok(ws) => {
                            self.vars = ws.variables;
                            self.sync_var_ids();
                            self.var_selection.retain(|name| self.vars.iter().any(|v| &v.name == name));
                            if self.var_sel.as_ref().is_some_and(|name| !self.vars.iter().any(|v| &v.name == name)) {
                                self.var_sel = None;
                            }
                            self.open_variables.retain(|name| self.vars.iter().any(|v| &v.name == name));
                            // Data Linking: as figuras ligadas releem a variável a cada atualização do Workspace
                            let linked: Vec<(usize, String)> = self.figwin.figs.iter()
                                .filter(|f| f.linked && self.vars.iter().any(|v| v.name == f.var))
                                .map(|f| (f.number, f.var.clone()))
                                .collect();
                            for (number, var) in linked {
                                self.uid += 1;
                                let token = self.uid;
                                self.fig_jobs.insert(
                                    token,
                                    figures_window::FigJob {
                                        var: var.clone(),
                                        kind: crate::figure::FigKind::Plot,
                                        target: Some(number),
                                        refresh: true,
                                        kernel_render: None,
                                    },
                                );
                                self.bridge.plot_data(&kernel, &var, FIG_ROWS, FIG_COLS, token);
                            }
                            self.variable_views.retain(|name, _| self.vars.iter().any(|v| &v.name == name));
                            self.show_var_tab = !self.open_variables.is_empty();
                            if let Doc::Variable(name) = &self.doc {
                                if !self.open_variables.contains(name) {
                                    self.doc = self.open_variables.last().cloned()
                                        .map(Doc::Variable)
                                        .unwrap_or(Doc::Script(0));
                                }
                            }
                        }
                        Err(e) => self.toast(format!("Workspace: {e}")),
                    }
                }
            }
            UiEvent::Slice { name, result } => {
                if self.open_variables.contains(&name) {
                    self.variable_views.insert(name, Some(result));
                }
            }
            UiEvent::PlotData { token, result } => {
                // crate::plog!("data", "PlotData token={token} conhecido={} resultado={}", self.fig_jobs.contains_key(&token), match &result { Ok(sl) => format!("ok name={} shape={:?} linhas={} cols0={}", sl.name, sl.shape, sl.rows.len(), sl.rows.first().map(Vec::len).unwrap_or(0)), Err(e) => format!("erro {e}") });
                if let Some(job) = self.fig_jobs.remove(&token) {
                    // crate::plog!("data", "job: var={} kind={:?} target={:?} refresh={} kernel_render={:?}", job.var, job.kind, job.target, job.refresh, job.kernel_render);
                    match result {
                        Ok(sl) => {
                            let use_kernel_variable = job.kernel_render.as_ref().is_some_and(|(_, lang)| {
                                *lang == Lang::Julia && can_reuse_julia_variable(&sl)
                            });
                            let data = crate::figure::FigData::from_slice(&sl);
                            if !data.has_numbers() {
                                if !job.refresh {
                                    self.err(&format!("{} não tem números para desenhar.", job.var));
                                }
                                return;
                            }
                            if job.refresh {
                                if let Some(f) = self.figwin.figs.iter_mut().find(|f| Some(f.number) == job.target) {
                                    let (var, kind) = (f.var.clone(), f.kind);
                                    f.set_data(&var, kind, data);
                                }
                                return;
                            }
                            let figure_index = self.figwin.place(&job.var, job.kind, data, job.target);
                            // crate::plog!("data", "após place: {}", self.figwin.figs[figure_index].debug_line());
                            self.figwin.open = true;
                            self.figwin.pick = None;
                            if let Some((kernel, lang)) = job.kernel_render {
                                let renderer = crate::figure::FigureRenderer::for_kind(lang, job.kind);
                                let request = {
                                    let fig = &mut self.figwin.figs[figure_index];
                                    let revision = fig.begin_render(renderer);
                                    FigureRenderRequest { kernel: kernel.clone(), figure: fig.clone(), renderer, revision, plot_area: None }
                                };
                                // crate::plog!("data", "begin_render fig#{} rev={} renderer={:?}", request.figure.number, request.revision, renderer);
                                self.figwin.remember_render_inputs(request.figure.number);
                                self.figure_render_targets.insert(request.figure.number, (kernel, lang));
                                let code = if renderer.is_makie() {
                                    crate::figure::cairo_makie_code(&request.figure, use_kernel_variable.then_some(job.var.as_str()))
                                } else if lang == Lang::Julia {
                                    if use_kernel_variable {
                                        crate::figure::julia_render_code_from_variable(&request.figure, &job.var)
                                    } else {
                                        crate::figure::julia_render_code(&request.figure)
                                    }
                                } else if lang == Lang::Python {
                                    crate::figure::python_render_code(&request.figure)
                                } else {
                                    crate::figure::code(&request.figure, lang, false)
                                };
                                self.run_kernel_plot(request, code);
                            }
                            if sl.shape[0] > sl.rows.len() as u64 || sl.shape[1] > sl.rows.iter().map(Vec::len).max().unwrap_or(0) as u64 {
                                self.info(&format!("{} é grande: a figura mostra as primeiras {} × {} posições.", job.var, FIG_ROWS, FIG_COLS));
                            }
                        }

                        Err(e) => {
                            if !job.refresh {
                                self.err(&format!("Ler os valores de {}: {e}", job.var));
                            }
                        }
                    }
                    return;
                }
            }
            UiEvent::Unconfirmed { run_id: _, message } => {
                // A execução pode ainda terminar e mandar `ExecDone`; só se avisa que o resultado
                // não foi confirmado, e o pedido não é repetido.
                self.info(&message);
            }
            UiEvent::MatNames { token, result } => self.receive_mat_names(token, result),
            UiEvent::Completion { token, result } => self.receive_completion(token, result),
            UiEvent::Packages { kernel, result } => self.receive_packages(kernel, result),
            UiEvent::Paths { kernel, result } => {
                if self.active.as_deref() != Some(&kernel) { return; }
                self.file_view.paths_requested = true;
                self.file_view.search_paths = result.as_ref().ok().cloned();
                if self.paths.is_some() {
                    self.paths = Some(Some(result));
                }
            }
            UiEvent::Diagnostics(d) => self.diag = Some(Some(d)),
            UiEvent::Info(s) => {
                // No navegador o reinício não manda `Started`: a ponte avisa por `Info`. O console
                // do kernel foi fechado ao reiniciar, por isso abre-se outro aqui, como em `Started`.
                #[cfg(target_arch = "wasm32")]
                {
                    if let Some(name) = s.strip_prefix("Kernel ").and_then(|rest| rest.strip_suffix(" reiniciado.")) {
                        if self.status(name) == KStatus::Starting {
                            self.kstate.insert(name.to_string(), KStatus::Idle);
                            self.hold_runs_for_repl(name);
                        }
                    } else if s.starts_with("reiniciar:") {
                        if let Some(name) = self.active.clone().filter(|name| self.status(name) == KStatus::Starting) {
                            self.kstate.insert(name, KStatus::Off);
                        }
                    }
                }
                self.info(&s)
            }
            UiEvent::Stopped { name } => {
                self.kstate.insert(name.clone(), KStatus::Off);
                let stopped_profiles: Vec<String> = self.runs.iter()
                    .filter(|(_, kernel)| *kernel == &name)
                    .filter_map(|(run_id, _)| self.profile_runs.contains_key(run_id).then_some(run_id.clone()))
                    .collect();
                if !stopped_profiles.is_empty() {
                    for run_id in stopped_profiles {
                        self.profile_runs.remove(&run_id);
                    }
                    self.profile_running = false;
                    self.profile_error = Some(format!("O kernel {name} foi encerrado antes de concluir o profiling."));
                    self.profiler_open = true;
                }
                self.runs.retain(|_, k| *k != name);
                self.foreign_runs.retain(|_, k| *k != name);
                if self.active.as_deref() == Some(&name) {
                    self.vars.clear();
                }
                self.info(&format!("Kernel {} encerrado.", self.display_name(&name)));
            }
        }
    }

    /// Pede ao kernel ativo as sugestões para o texto do Command Window com o cursor em `cursor` (só com o kernel livre).
    pub(super) fn request_completion(&mut self, cursor: usize) {
        let Some(kernel) = self.active.clone().filter(|k| self.status(k) == KStatus::Idle && !self.busy(k)) else { return };
        self.completion_token += 1;
        self.completion_req = Some((self.completion_token, self.cmd.clone(), cursor));
        self.bridge.complete(&kernel, &self.cmd, cursor, self.completion_token);
    }

    /// Aplica as sugestões do kernel ao texto do Command Window, se ele não mudou desde o pedido.
    fn receive_completion(&mut self, token: u64, result: Result<wire::Completion, String>) {
        let Some((_, text, _)) = self.completion_req.take().filter(|(t, ..)| *t == token) else { return };
        if text != self.cmd {
            return;
        }
        let Ok(completion) = result else { return };
        let id = egui::Id::new("cmdline");
        match crate::repl::suggest(&text, completion.cursor_start, completion.cursor_end, &completion.matches) {
            crate::repl::Suggest::Nothing => {}
            crate::repl::Suggest::Insert { text, cursor } => {
                self.cmd = text;
                set_text_cursor(&self.bridge_ctx(), id, cursor);
            }
            crate::repl::Suggest::Choose { prefix, matches, start, end } => {
                let (shown, end) = match prefix {
                    Some((text, cursor)) => {
                        self.cmd = text.clone();
                        set_text_cursor(&self.bridge_ctx(), id, cursor);
                        (text, start + crate::repl::common_prefix(&matches).chars().count())
                    }
                    None => (text, end),
                };
                self.completion_list = Some(CompletionList { text: shown, matches, selected: 0, start, end });
            }
        }
        self.focus_cmd = true;
    }

    fn append(&mut self, kind: LineKind, text: &str, run: &str) {
        if let Some(last) = self.console.last_mut() {
            if last.kind == kind && last.run.as_deref() == Some(run) && !last.text.ends_with('\n') || (last.kind == kind && last.run.as_deref() == Some(run) && kind != LineKind::Result) {
                last.text.push_str(text);
                return;
            }
        }
        self.console.push(Line { kind, text: text.to_string(), run: Some(run.to_string()) });
    }

    /// Exibe a imagem SVG ou PNG do kernel, ou apresenta sua saída textual.
    fn bundle(&mut self, data: &serde_json::Value, run: &str, is_result: bool) {
        if let Some(html) = data["text/html"].as_str() {
            if let Some(job) = self.plot_job.as_mut().filter(|job| job.run == run) {
                let number = job.request.figure.number;
                let renderer = job.request.renderer;
                let matched = if renderer == crate::figure::FigureRenderer::WGLMakie {
                    self.figwin.figs.iter_mut().find(|fig| fig.number == number)
                        .is_some_and(|fig| html.contains("matcraft-wgl") && fig.complete_interactive_render(job.request.revision))
                } else {
                    job.interactive && self.figwin.figs.iter().any(|fig| fig.number == number)
                };
                if matched {
                    job.got_html = true;
                    self.open_interactive(number, renderer, html);
                    return;
                }
                if job.interactive || renderer == crate::figure::FigureRenderer::WGLMakie {
                    return;
                }
            }
        }
        let plot_job = self.plot_job.as_ref().filter(|job| job.run == run && !job.interactive).map(|job| {
            (
                job.request.figure.number,
                job.request.revision,
                job.request.renderer,
                job.request.figure.var.clone(),
                job.request.plot_area,
            )
        });
        // crate::plog!("bundle", "run={run} is_result={is_result} mime={:?} plot_job={:?} atual={:?}", data.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), plot_job, self.plot_job.as_ref().map(|j| (j.run.clone(), j.request.figure.number, j.request.revision)));
        let svg = data["image/svg+xml"].as_str();
        if svg.is_some() || data["image/png"].is_string() {
            use base64::Engine;
            let decoded = match svg {
                Some(svg) => Ok(svg.as_bytes().to_vec()),
                None => {
                    let clean: String = data["image/png"].as_str().unwrap_or_default()
                        .chars().filter(|c| !c.is_whitespace()).collect();
                    base64::engine::general_purpose::STANDARD.decode(clean)
                }
            };
            match decoded {
                Ok(bytes) => {
                    // crate::plog!("bundle", "Imagem decodificada {} bytes hash={}", bytes.len(), crate::plotlog::hash(&bytes));
                    if let Some((figure_number, revision, renderer, var, plot_area)) = plot_job {
                        let result = self
                            .figwin
                            .figs
                            .iter_mut()
                            .find(|fig| fig.number == figure_number)
                            .map(|fig| {
                                if svg.is_some() {
                                    fig.complete_image_output(revision, bytes, true, plot_area)
                                } else {
                                    fig.complete_render_with_plot_area(revision, bytes, plot_area)
                                }
                            });
                        // crate::plog!("bundle", "complete_render fig#{figure_number} rev={revision} -> {result:?}; {}", self.figwin.figs.iter().find(|f| f.number == figure_number).map(|f| f.debug_line()).unwrap_or_else(|| "FIGURA NÃO EXISTE".into()));
                        match result {
                            Some(Ok(true)) => self.info(&format!("Figure {figure_number} atualizada por {} ({var}).", renderer.label())),
                            Some(Ok(false)) => {}
                            Some(Err(error)) => {
                                if let Some(fig) = self.figwin.figs.iter_mut().find(|fig| fig.number == figure_number) {
                                    fig.fail_render(revision, error.clone());
                                }
                                self.err(&error);
                            }
                            None => self.err(&format!("A Figure {figure_number} foi fechada antes de concluir a renderização.")),
                        }
                        return;
                    }
                    // imagem do código do usuário (REPL ou editor): vira uma figura da janela Figures
                    match self.figwin.add_image_output("imagem do kernel", bytes, svg.is_some()) {
                        Ok(number) => {
                            self.console.push(Line { kind: LineKind::Figure(number), text: format!("Figure {number} criada"), run: Some(run.to_string()) });
                            self.bridge_ctx().send_viewport_cmd_to(egui::ViewportId::from_hash_of("matcraft-figures"), egui::ViewportCommand::Focus);
                        }
                        Err(_) => self.err("O kernel retornou uma imagem que não pôde ser decodificada."),
                    }
                    return;
                }
                Err(error) => {
                    if let Some((figure_number, revision, _, _, _)) = plot_job {
                        if let Some(fig) = self.figwin.figs.iter_mut().find(|fig| fig.number == figure_number) {
                            fig.fail_render(revision, format!("PNG em base64 inválido: {error}"));
                        }
                    }
                    self.err(&format!("Não foi possível decodificar a imagem do kernel: {error}"));
                    return;
                }
            }
        }
        if let Some(t) = data["text/plain"].as_str() {
            if !is_result && t.starts_with("<Figure size") {
                return;
            }
            let kind = if is_result { LineKind::Result } else { LineKind::Out };
            self.console.push(Line { kind, text: strip_ansi(t), run: Some(run.to_string()) });
        } else if data.get("text/html").is_some() {
            self.console.push(Line { kind: LineKind::Info, text: "(saída HTML: ainda não exibida nesta versão)".into(), run: Some(run.to_string()) });
        }
    }

    pub(super) fn bridge_ctx(&self) -> egui::Context {
        self.ctx_handle.clone().expect("contexto")
    }

    pub(super) fn info(&mut self, s: &str) {
        self.console.push(Line { kind: LineKind::Info, text: s.to_string(), run: None });
    }

    pub(super) fn err(&mut self, s: &str) {
        self.console.push(Line { kind: LineKind::Err, text: s.to_string(), run: None });
    }

    pub(super) fn toast(&mut self, s: String) {
        self.toast = Some((s, Instant::now()));
    }
}

const PLOT_AREA_MARKER: &str = "__MATCRAFT_PLOT_AREA_V1__=";

fn consume_plot_area_metadata(job: &mut KernelPlotJob, text: &str) -> String {
    let mut pending = std::mem::take(&mut job.stream_tail);
    pending.push_str(text);

    if let Some(start) = pending.find(PLOT_AREA_MARKER) {
        if let Some(line_end) = pending[start..].find('\n').map(|offset| start + offset) {
            let line = pending[start..line_end].trim_end_matches('\r');
            if let Some(plot_area) = parse_plot_area(line) {
                job.request.plot_area = Some(plot_area);
                return format!("{}{}", &pending[..start], &pending[line_end + 1..]);
            }
            return pending;
        }
        job.stream_tail = pending[start..].to_string();
        return pending[..start].to_string();
    }

    let keep = (1..=PLOT_AREA_MARKER.len().min(pending.len()))
        .rev()
        .find(|length| pending.ends_with(&PLOT_AREA_MARKER[..*length]));
    if let Some(length) = keep {
        job.stream_tail = pending[pending.len() - length..].to_string();
        pending.truncate(pending.len() - length);
    }
    pending
}

fn parse_plot_area(line: &str) -> Option<[f32; 4]> {
    let values = line.strip_prefix(PLOT_AREA_MARKER)?.trim().split(',').map(str::parse::<f32>).collect::<Result<Vec<_>, _>>().ok()?;
    let [x, y, width, height]: [f32; 4] = values.try_into().ok()?;
    (x.is_finite()
        && y.is_finite()
        && width.is_finite()
        && height.is_finite()
        && x >= 0.0
        && y >= 0.0
        && width > 0.0
        && height > 0.0
        && x + width <= 1.001
        && y + height <= 1.001)
        .then_some([x, y, width, height])
}

fn can_reuse_julia_variable(slice: &VarSlice) -> bool {
    let supported_kind = slice.kind == wire::SliceKind::Vector || slice.kind == wire::SliceKind::Matrix;
    let complete_shape = slice.row_offset == 0
        && slice.col_offset == 0
        && u64::try_from(slice.rows.len()).ok() == Some(slice.shape[0])
        && slice.rows.iter().all(|row| u64::try_from(row.len()).ok() == Some(slice.shape[1]));
    let numeric_values = slice.rows.iter().flatten().all(|value| {
        matches!(value, serde_json::Value::Number(number) if number.as_f64().is_some_and(f64::is_finite))
    });
    supported_kind && complete_shape && numeric_values
}

#[cfg(test)]
mod tests {
    use super::*;
    use wire::{SliceKind, VarSlice};

    #[test]
    fn missing_graphics_library_detection_distinguishes_other_kernel_errors() {
        assert!(missing_plot_library(&serde_json::json!({
            "ename": "LoadError",
            "evalue": "Package Plots not found in current path"
        })));
        assert!(missing_plot_library(&serde_json::json!({
            "ename": "ArgumentError",
            "evalue": "Package CairoMakie not found in current path"
        })));
        assert!(missing_plot_library(&serde_json::json!({
            "ename": "ModuleNotFoundError",
            "evalue": "No module named 'matplotlib'"
        })));
        assert!(!missing_plot_library(&serde_json::json!({
            "ename": "DimensionMismatch",
            "evalue": "x and y have different lengths"
        })));
    }

    #[test]
    fn plot_area_metadata_is_removed_from_split_kernel_output() {
        let figure = crate::figure::Fig::new(1, "values", crate::figure::FigKind::Plot, crate::figure::FigData::default());
        let mut job = KernelPlotJob {
            interactive: false,
            got_html: false,
            request: FigureRenderRequest {
                kernel: "julia".into(),
                figure,
                renderer: crate::figure::FigureRenderer::PlotsJl,
                revision: 1,
                plot_area: None,
            },
            run: "render-1".into(),
            missing_library: false,
            stream_tail: String::new(),
        };

        assert_eq!(consume_plot_area_metadata(&mut job, "output __MATCRAFT_PLOT_AREA_V1__="), "output ");
        assert_eq!(consume_plot_area_metadata(&mut job, "0.1,0.2,0.7,0.6"), "");
        assert_eq!(consume_plot_area_metadata(&mut job, "\nnext output\n"), "next output\n");
        assert_eq!(job.request.plot_area, Some([0.1, 0.2, 0.7, 0.6]));
        assert!(job.stream_tail.is_empty());
        assert!(parse_plot_area("__MATCRAFT_PLOT_AREA_V1__=0.8,0.2,0.4,0.6").is_none());
    }

    fn slice(kind: SliceKind, shape: [u64; 2], rows: Vec<Vec<serde_json::Value>>) -> VarSlice {
        VarSlice {
            schema: 1,
            name: "values".into(),
            kind,
            shape,
            row_offset: 0,
            col_offset: 0,
            columns: vec![],
            row_labels: None,
            rows,
        }
    }

    #[test]
    fn julia_variable_is_reused_only_for_complete_finite_numeric_arrays() {
        let complete = slice(
            SliceKind::Matrix,
            [2, 2],
            vec![vec![serde_json::json!(1.0), serde_json::json!(2.0)], vec![serde_json::json!(3.0), serde_json::json!(4.0)]],
        );
        assert!(can_reuse_julia_variable(&complete));

        let truncated = slice(SliceKind::Vector, [3, 1], vec![vec![serde_json::json!(1.0)], vec![serde_json::json!(2.0)]]);
        assert!(!can_reuse_julia_variable(&truncated));

        let table = slice(SliceKind::Table, [2, 1], vec![vec![serde_json::json!(1.0)], vec![serde_json::json!(2.0)]]);
        assert!(!can_reuse_julia_variable(&table));

        let non_numeric = slice(SliceKind::Vector, [2, 1], vec![vec![serde_json::json!(1.0)], vec![serde_json::json!("2")]]);
        assert!(!can_reuse_julia_variable(&non_numeric));

        let non_finite = slice(SliceKind::Vector, [2, 1], vec![vec![serde_json::json!(1.0)], vec![serde_json::json!("Inf")]]);
        assert!(!can_reuse_julia_variable(&non_finite));
    }
}
