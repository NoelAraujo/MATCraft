// SPDX-License-Identifier: AGPL-3.0-or-later
//! Despacho das ações da interface.

use super::*;

impl MATCraft {
    pub(super) fn apply(&mut self, a: Action, ctx: &egui::Context) {
        // A execução pelo editor traz o Command Window para a frente.
        if matches!(a, Action::RunScript | Action::RunSelection | Action::RunSection | Action::RunAndAdvance | Action::RunToEnd | Action::RunFile(_)) {
            self.show_command_window(ctx);
        }
        match a {
            Action::NewScript => {
                let l = self.active_lang();
                self.new_script(l, false)
            }
            Action::OpenDialog => {
                let request = DialogRequest::open()
                    .directory(self.cwd.clone())
                    .filter("Scripts", &["jl", "py", "R", "r", "m", "txt", "md", "csv"])
                    .filter("Todos", &["*"]);
                self.file_dialog(request, |app, path| app.open_file(path));
            }
            Action::OpenFile(p) => self.open_file(p),
            Action::Save => {
                if let Some(i) = self.cur_script() {
                    self.save(i, false);
                }
            }
            Action::SaveAs => {
                if let Some(i) = self.cur_script() {
                    self.save(i, true);
                }
            }
            Action::NewVariable => self.new_variable = Some((String::new(), String::new())),
            Action::NewUnnamedVariable => self.new_unnamed_variable(),
            Action::RequestDeleteWorkspace => {
                if let Some(kernel) = self.active.clone().filter(|kernel| self.workspace_kernel_ready(kernel)) {
                    if self.skip_delete_workspace_prompt {
                        self.delete_workspace(&kernel);
                    } else {
                        self.confirm_delete_workspace = Some((kernel, false));
                    }
                }
            }
            Action::DeleteWorkspace(kernel) => self.delete_workspace(&kernel),
            Action::DeleteWorkspaceSelection { kernel, names } => {
                self.delete_workspace_variables(&kernel, &names);
            }
            Action::SaveWorkspace => self.save_workspace(None),
            Action::SaveSelectedVariables(names) => self.save_workspace(Some(&names)),
            Action::RefreshWorkspace => {
                if let Some(kernel) = self.active.as_ref().filter(|k| self.status(k) == KStatus::Idle && !self.busy(k)) {
                    self.bridge.workspace(kernel);
                }
            }
            Action::CleanVariable => self.clean_variable(),
            Action::RunTimed => self.run_timing(false),
            Action::BenchmarkSelection => self.run_timing(true),
            Action::ImportMat => self.import_octave_mat(),
            Action::ImportData => {
                let request = DialogRequest::open()
                    .directory(self.cwd.clone())
                    .filter("Dados", &["csv", "tsv", "txt", "npy", "mat"]);
                self.file_dialog(request, |app, path| app.import_data_path(path));
            }
            Action::ClearWorkspace => self.clear_workspace(),
            Action::RequestWorkspaceClear(all) => {
                if let Some(kernel) = self.active.clone().filter(|k| self.status(k) == KStatus::Idle && !self.busy(k)) {
                    self.confirm_workspace_clear = Some((kernel, all));
                }
            }
            Action::ClearWorkspaceVariables => {
                if let Some(kernel) = self.active.clone() {
                    self.clear_workspace_variables(&kernel);
                }
            }
            Action::ClearCommands => self.clear_command_window(),
            Action::ClearHistory => {
                self.history.clear();
                self.history_marks.clear();
                self.hist_pos = None;
                self.history_result = None;
            }
            Action::RunScript => self.run_script(),
            Action::RunSelection => self.run_selection(),
            Action::ToggleTerminal => {
                // O painel Terminal abre também quando o servidor não ligou `--shell`: é ali que
                // aparece a explicação do servidor. O desktop, com PTY, não passa por esse caso.
                self.toggle_terminal(ctx)
            }
            Action::SendToTerminal => {
                if self.terminal_ok() {
                    self.send_to_terminal(ctx)
                } else {
                    self.toast("O terminal do sistema não existe no navegador; use o Command Window.".to_string())
                }
            }
            Action::RunSection => self.run_section(false, false),
            Action::RunAndAdvance => self.run_section(true, false),
            Action::RunToEnd => self.run_section(false, true),
            Action::RunFile(p) => {
                if p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("m")) {
                    self.run_octave_file(p);
                    return;
                }
                let lang = Lang::from_path(&p.to_string_lossy()).unwrap_or(Lang::Other);
                if let (Some(k), Some(code)) = (self.kernel_for(lang), lang.run_file(&p.to_string_lossy())) {
                    if self.active.as_deref() != Some(&k) {
                        self.select_kernel(&k);
                    }
                    self.run_in(&k, &code, Some(code.clone()));
                }
            }
            Action::Interrupt => {
                if let Some(k) = self.active.clone() {
                    self.bridge.interrupt(&k);
                }
            }
            Action::SetPath => {
                if let Some(k) = self.active.clone().filter(|k| self.status(k) == KStatus::Idle) {
                    self.paths = Some(None);
                    self.bridge.paths(&k);
                } else {
                    self.paths = Some(Some(Err("Inicie um kernel para ver o caminho de busca dele.".into())));
                }
            }
            Action::Preferences => self.prefs = true,
            Action::About => self.about = true,
            Action::Diagnose => {
                self.diag = Some(None);
                self.bridge.diagnose();
            }
            Action::ShowOctaveHelp => self.show_octave_help(),
            Action::Layout(p) => {
                self.leave_sidebar_group();
                self.preset = p;
                self.detached_panels.clear();
                self.apply_layout(p);
                if let Doc::Panel(panel) = self.doc {
                    if !self.panel_shown(panel) {
                        self.doc = Doc::Script(0);
                    }
                }
            }
            Action::TogglePanel(p) => {
                // o painel Terminal só funciona no servidor com `--shell`; abrir mostra a
                // explicação que o servidor manda em vez de esconder o recurso
                if p == Panel::History { self.sidebar_history = false; }
                if let Some(zone) = self.detached_panels.remove(&p) {
                    self.place_panel(p, zone);
                } else {
                    self.toggle_panel(p, None);
                }
                if p == Panel::Terminal && self.panel_shown(p) { self.show_terminal(); }
            }
            Action::UndockPanel(panel) => {
                if panel == Panel::History { self.sidebar_history = false; }
                if let Some(zone) = self.zone_of(panel) {
                    self.detached_panels.insert(panel, zone);
                    self.hide_panel(panel);
                    if self.doc == Doc::Panel(panel) {
                        self.doc = Doc::Script(0);
                    }
                }
            }
            Action::RedockPanel(panel) => {
                if let Some(zone) = self.detached_panels.remove(&panel) {
                    self.place_panel(panel, zone);
                    if zone == Zone::Center {
                        self.doc = Doc::Panel(panel);
                    }
                }
            }
            Action::DockTo(p, z) => {
                self.detached_panels.remove(&p);
                if p == Panel::Figures && z == Zone::Center {
                    self.hide_panel(p);
                    self.show_fig_tab = true;
                    self.doc = Doc::Figures;
                } else {
                self.place_panel(p, z);
                if z == Zone::Center {
                    self.doc = Doc::Panel(p);
                } else if matches!(&self.doc, Doc::Panel(q) if *q == p) {
                    self.doc = Doc::Script(0);
                }
                }
            }
            Action::ToggleRibbon => self.show_ribbon = !self.show_ribbon,
            Action::ShowTab(tab) => self.tab = tab,
            Action::PlotKernelFig(kind) => self.plot_kernel_figure(kind),
            Action::PlotFig(kind) => self.plot_figure(kind),
            Action::NewScriptWith(text) => {
                let l = self.active_lang().plot_lang();
                self.new_script(l, false);
                if let Some(s) = self.scripts.last_mut() {
                    s.text = text;
                    s.dirty = true;
                }
            }
            Action::OpenVariable(v) => {
                if let Some(k) = self.active.clone() {
                    self.var_sel = Some(v.clone());
                    if !self.open_variables.contains(&v) {
                        self.open_variables.push(v.clone());
                    }
                    self.variable_views.insert(v.clone(), None);
                    self.show_var_tab = true;
                    self.doc = Doc::Variable(v.clone());
                    self.bridge.slice(&k, &v, 200, 50);
                }
            }
            Action::SelectKernel(k) => self.select_kernel(&k),
            Action::StartKernel => {
                if let Some(k) = self.active.clone().or_else(|| self.default_kernel()) {
                    self.select_kernel(&k);
                }
            }
            Action::RestartKernel => {
                if let Some(k) = self.active.clone() {
                    self.bridge.restart(&k);
                    self.vars.clear();
                    // No navegador o console ligado ao kernel não sobrevive ao reinício: fecha-se já
                    // e `hold_runs_for_repl` abre outro quando a ponte avisar que o kernel voltou.
                    #[cfg(target_arch = "wasm32")]
                    {
                        self.kstate.insert(k.clone(), KStatus::Starting);
                        self.terminals.close_web_repl(&self.platform);
                    }
                }
            }
            Action::ShutdownKernel => {
                if let Some(k) = self.active.clone() {
                    self.bridge.shutdown(&k);
                }
            }
            Action::ChangeDir(p) => self.change_dir(p, true),
            Action::FolderBack => {
                if let Some(p) = self.back.pop() {
                    self.fwd.push(self.cwd.clone());
                    self.change_dir(p, false);
                }
            }
            Action::FolderForward => {
                if let Some(p) = self.fwd.pop() {
                    self.back.push(self.cwd.clone());
                    self.change_dir(p, false);
                }
            }
            Action::FolderUp => {
                if let Some(p) = self.cwd.parent().map(Path::to_path_buf) {
                    self.change_dir(p, true);
                }
            }
            Action::NewFolderInline => self.new_folder_inline(),
            Action::NewTextFile => self.file_prompt = Some(file_ops::FilePrompt::new(self.cwd.clone(), false)),
            Action::NewTemplate(kind) => {
                let lang = self.active_lang();
                if let Some(text) = lang.template(kind) {
                    self.new_script(lang, false);
                    if let Some(i) = self.cur_script() {
                        self.scripts[i].text = text.into();
                        self.scripts[i].dirty = true;
                    }
                }
            }
            Action::ShowShortcuts => self.shortcut_window = true,
            Action::FocusPanel(panel) => {
                self.leave_sidebar_group();
                self.active_pane = ActivePane::Docked(panel);
                if self.zone_of(panel).is_none() && !self.detached_panels.contains_key(&panel) {
                    self.place_panel(panel, panel.home());
                }
                if self.zone_of(panel) == Some(Zone::Center) {
                    self.doc = Doc::Panel(panel);
                }
                match panel {
                    Panel::Console => self.show_command_window(ctx),
                    Panel::Terminal => self.show_terminal(),
                    Panel::History => {
                        self.tool_panels.find_open = false;
                        self.tool_panels.addons_open = false;
                        self.history_focus = true;
                    }
                    Panel::Files | Panel::Workspace => {
                        self.tool_panels.find_open = false;
                        self.tool_panels.addons_open = false;
                        self.leave_history_sidebar();
                    }
                    Panel::Figures | Panel::Documents | Panel::Tools => {}
                }
            }
            Action::SaveCurrentLayout => self.layout_name = Some(String::new()),
            Action::PanelHeadersOnHover(on_hover) => self.panel_headers_on_hover = on_hover,
            Action::ApplyNamedLayout(name) => {
                self.leave_sidebar_group();
                if let Some(text) = self.named_layouts.get(&name) {
                    self.workspace = std::sync::Arc::new(crate::dockmodel::load(text));
                    self.detached_panels.clear();
                    self.sidebar_history = false;
                    self.state_dirty = true;
                }
            }
            Action::CopyFilePath(path) => self.platform.copy_text(ctx, &path.to_string_lossy()),
            Action::ToggleEditorFilePaths => self.editor_file_paths = !self.editor_file_paths,
            Action::OpenExternal(path, reveal) => {
                if self.open_external_ok() {
                    self.open_file_external(&path, reveal)
                } else {
                    self.toast("Abrir no sistema não existe no navegador.".to_string())
                }
            }
            Action::ChangeSearchPath { folder, add, recursive } => {
                self.change_search_path(&folder, add, recursive);
            }
            Action::GoToLine => {
                if self.cur_script().is_some() {
                    self.go_to_line = Some(String::new());
                }
            }
            Action::EditorFind(replace) => self.open_editor_find(ctx, replace, false),
            Action::EditorFindStep(forward) => self.step_editor_find(ctx, forward),
            Action::EditorFindSelection => self.open_editor_find(ctx, false, true),
            Action::DuplicateLine => {
                if let Some(i) = self.cur_script() {
                    let script = &mut self.scripts[i];
                    let line = editor::line_of(&script.text, script.sel.1);
                    let start = editor::line_start_char(&script.text, line);
                    let content = script.text.lines().nth(line).unwrap_or_default();
                    let end = start + content.chars().count();
                    let byte = script.text.char_indices().nth(end).map_or(script.text.len(), |(index, _)| index);
                    let duplicate = format!("\n{content}");
                    script.text.insert_str(byte, &duplicate);
                    script.dirty = true;
                    script.sel = (end + 1, end + 1);
                    set_cursor(ctx, script.uid, end + 1, end + 1);
                }
            }
            Action::ToggleBookmark => {
                if let Some(i) = self.cur_script() {
                    let script = &self.scripts[i];
                    let line = editor::line_of(&script.text, script.sel.1);
                    let marks = self.bookmarks.entry(script.uid).or_default();
                    if !marks.remove(&line) {
                        marks.insert(line);
                    }
                }
            }
            Action::JumpBookmark(next) => {
                if let Some(i) = self.cur_script() {
                    let script = &mut self.scripts[i];
                    let current = editor::line_of(&script.text, script.sel.1);
                    if let Some(marks) = self.bookmarks.get(&script.uid) {
                        let line = if next {
                            marks.range(current.saturating_add(1)..).next().or_else(|| marks.first())
                        } else {
                            marks.range(..current).next_back().or_else(|| marks.last())
                        };
                        if let Some(&line) = line {
                            let pos = editor::line_start_char(&script.text, line);
                            script.sel = (pos, pos);
                            set_cursor(ctx, script.uid, pos, pos);
                            ctx.memory_mut(|memory| memory.request_focus(egui::Id::new(("script", script.uid))));
                        }
                    }
                }
            }
            Action::RunToCursor => {
                if let Some(i) = self.cur_script() {
                    let script = &self.scripts[i];
                    let line = editor::line_of(&script.text, script.sel.1);
                    let code = script.text.lines().take(line + 1).collect::<Vec<_>>().join("\n");
                    if !code.trim().is_empty() {
                        if let Some(kernel) = self.script_kernel(i) {
                            self.run_in(&kernel, &code, Some("% executar até o cursor".into()));
                        }
                    }
                }
            }
            Action::BrowseFolder => {
                let request = DialogRequest::folder().directory(self.cwd.clone());
                self.file_dialog(request, |app, path| app.change_dir(path, true));
            }
            Action::SectionBreak => {
                if let Some(i) = self.cur_script() {
                    let s = &mut self.scripts[i];
                    let line = editor::line_of(&s.text, s.sel.0);
                    let at = editor::char_to_byte(&s.text, editor::line_start_char(&s.text, line));
                    s.text.insert_str(at, &format!("{} \n", s.lang.section_break()));
                    s.dirty = true;
                }
            }
            Action::Comment | Action::SetComment(_) | Action::Indent(_) | Action::SmartIndent => self.edit_lines(a),
            Action::Zoom(steps) => {
                if let Some(i) = self.cur_script() {
                    self.zoom_editor(ctx, i, steps);
                }
            }
            Action::ZoomReset => {
                if let Some(i) = self.cur_script() {
                    self.zoom_editor(ctx, i, 0.0);
                }
            }
            Action::ToggleLineNumbers => self.line_numbers = !self.line_numbers,
            Action::ToggleAlphabetizeTabs => self.alphabetize_tabs = !self.alphabetize_tabs,
            Action::ToggleEditorMaximized => self.editor_maximized = !self.editor_maximized,
            Action::UndockScript(uid) => { self.undocked.insert(uid); }
            Action::TileTabs(rows, columns) => self.tile_tabs = (rows, columns),
            Action::SetTabPosition(position) => self.tab_position = position,
            Action::CloseScriptsToRight(index) => {
                if self.confirm_close.is_none() && matches!(self.tab_position, TabPosition::Top | TabPosition::Bottom) {
                    let tabs = self.docked_script_order();
                    if let Some(position) = tabs.iter().position(|&item| item == index) {
                        self.close_queue = tabs[position + 1..].to_vec();
                        self.close_queue.sort_unstable();
                        self.continue_close_scripts();
                    }
                }
            }
            Action::RequestClearCommands => {
                if self.skip_clear_console_prompt || self.console.is_empty() {
                    self.clear_command_window();
                } else {
                    self.confirm_clear_console = true;
                }
            }
            Action::FindFiles => self.select_tool_sidebar(true),
            Action::GoToFile => self.open_quick_file(),
            Action::OpenAsText => {
                let request = DialogRequest::open().directory(self.cwd.clone());
                self.file_dialog(request, |app, path| app.open_file(path));
            }
            Action::ReopenClosed => {
                if let Some(path) = self.closed_files.pop() {
                    self.open_file(path);
                }
            }
            Action::SaveCopy => {
                if let Some(i) = self.cur_script() {
                    let script = &self.scripts[i];
                    let request = DialogRequest::save().directory(self.cwd.clone()).file_name(&script.name);
                    let uid = script.uid;
                    self.file_dialog(request, move |app, path| app.save_copy_to(uid, path));
                }
            }
            Action::SaveAll => {
                for i in 0..self.scripts.len() {
                    if self.scripts[i].dirty && !self.save(i, false) {
                        break;
                    }
                }
            }
            Action::ManagePackage { kernel, name, install } => {
                if self.active.as_deref() != Some(&kernel) || self.status(&kernel) != KStatus::Idle || self.busy(&kernel) {
                    self.toast("O kernel selecionado precisa estar pronto.".into());
                } else if let Some(code) = self.lang_of(&kernel).package_command(&name, install) {
                    self.run_in(&kernel, &code, Some(if install {
                        format!("% instalar pacote {name}")
                    } else {
                        format!("% remover pacote {name}")
                    }));
                }
            }
            Action::InstallFigurePackage(request) => self.install_figure_package(request),
            Action::OpenAtLine(path, line) => {
                self.open_file(path.clone());
                if let Some(i) = self.cur_script().filter(|&i| self.scripts[i].path.as_ref() == Some(&path)) {
                    let script = &mut self.scripts[i];
                    let pos = editor::line_start_char(&script.text, line);
                    script.sel = (pos, pos);
                    set_cursor(ctx, script.uid, pos, pos);
                    ctx.memory_mut(|memory| memory.request_focus(egui::Id::new(("script", script.uid))));
                }
            }
            Action::AddOns => self.select_tool_sidebar(false),
            Action::ToggleFullscreen => {
                let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
            }
            Action::CloseScripts(keep) => {
                if self.confirm_close.is_none() {
                    self.close_queue = (0..self.scripts.len()).filter(|i| Some(*i) != keep).collect();
                    self.continue_close_scripts();
                }
            }
            Action::CloseDoc(d) => match d {
                Doc::Script(i) => {
                    if i < self.scripts.len() && self.confirm_close.is_none() {
                        if self.scripts[i].dirty {
                            self.confirm_close = Some(i);
                        } else {
                            self.close_script(i);
                        }
                    }
                }
                Doc::Figures => {
                    self.show_fig_tab = false;
                    self.hide_panel(Panel::Figures);
                    self.doc = Doc::Script(0);
                }
                Doc::Variable(name) => {
                    self.open_variables.retain(|v| v != &name);
                    self.variable_views.remove(&name);
                    self.show_var_tab = !self.open_variables.is_empty();
                    self.doc = self.open_variables.last().cloned()
                        .map(Doc::Variable)
                        .or_else(|| self.scripts.first().map(|_| Doc::Script(0)))
                        .unwrap_or(Doc::Script(0));
                }
                Doc::Panel(p) => {
                    self.hide_panel(p);
                    self.doc = Doc::Script(0);
                }
            },
            Action::ShowDoc(d) => self.doc = d,
            Action::ShowFigure(number) => {
                if !self.figwin.show_number(number) {
                    self.info(&format!("A Figure {number} já foi fechada."));
                }
            }
            Action::RunCommand(c) => self.submit_command(c),
            Action::RefreshFiles => self.refresh_files(),
        }
        let _ = ctx;
    }

    fn plot_kernel_figure(&mut self, kind: crate::figure::FigKind) {
        // crate::plog!("click", "plot_kernel_figure kind={kind:?} var_sel={:?} active={:?} plot_job={} fig_jobs={} | {}", self.var_sel, self.active, self.plot_job.is_some(), self.fig_jobs.len(), self.figwin.debug_state());
        let Some(var) = self.var_sel.clone().and_then(|name| self.vars.iter().find(|v| v.name == name).cloned()) else {
            self.info("Selecione uma variável no Workspace e clique de novo no tipo de gráfico.");
            return;
        };
        if !crate::figure::plottable(&var) {
            self.info(&format!("{} não é plotável: escolha um vetor ou uma matriz de números.", var.name));
            return;
        }

        let kernel = self.active.clone().or_else(|| self.default_kernel());
        let lang = kernel.as_deref().map(|kernel| self.lang_of(kernel)).unwrap_or(Lang::Other);
        if self.active.is_none() {
            self.active = kernel.clone();
        }
        if kernel.as_deref().is_some_and(|kernel| self.kernel_is_octave(kernel)) {
            let Some(kernel) = kernel else { return };
            let Some(code) = super::workspace::octave_plot_code(kind, &var.name) else {
                self.info("Este tipo ainda não tem comando no Octave. A figura, quando existe, entra como imagem; a edição interativa fica para uma etapa própria.");
                return;
            };
            self.run_in(&kernel, &code, Some(format!("% gráfico Octave de {}", var.name)));
            return;
        }
        if lang == Lang::Other {
            if !self.demo_data.contains_key(&var.name) {
                self.info("Este kernel não tem geração de gráficos; usando o renderizador interno.");
            }
            self.plot_figure(kind);
            return;
        }

        let Some(kernel) = kernel else {
            self.info("Sem kernel disponível; usando o renderizador interno.");
            self.plot_figure(kind);
            return;
        };
        let target = self.figwin.plot_target();
        self.uid += 1;
        let token = self.uid;
        // crate::plog!("click", "pede dados token={token} var={} kind={kind:?} target={target:?} kernel={kernel} lang={lang:?} status={:?} busy={}", var.name, self.status(&kernel), self.busy(&kernel));
        self.fig_jobs.insert(
            token,
            figures_window::FigJob {
                var: var.name.clone(),
                kind,
                target,
                refresh: false,
                kernel_render: Some((kernel.clone(), lang)),
            },
        );
        self.bridge.plot_data(&kernel, &var.name, FIG_ROWS, FIG_COLS, token);
    }

    pub(super) fn run_kernel_plot(
        &mut self,
        request: FigureRenderRequest,
        code: String,
    ) {
        if self.status(&request.kernel) != KStatus::Idle || self.busy(&request.kernel) {
            self.fail_kernel_figure_render(
                request.figure.number,
                request.revision,
                "Kernel ocupado; não foi possível renderizar a figura. Tente novamente ou selecione Rust.",
            );
            return;
        }
        // crate::plog!("render", "run_kernel_plot fig#{} rev={} renderer={:?} kernel={} status={:?} busy={} code_hash={} code_len={} kind={:?}\n--- código ---\n{}\n--- fim ---", request.figure.number, request.revision, request.renderer, request.kernel, self.status(&request.kernel), self.busy(&request.kernel), crate::plotlog::hash(code.as_bytes()), code.len(), request.figure.kind, code.chars().take(1500).collect::<String>());
        let Some(run) = self.run_in(&request.kernel, &code, Some(format!("% gráfico de {}", request.figure.var))) else {
            // crate::plog!("render", "run_in devolveu None (kernel Starting/Off): fig#{} rev={}", request.figure.number, request.revision);
            self.fail_kernel_figure_render(
                request.figure.number,
                request.revision,
                "Não foi possível iniciar a renderização no kernel. Selecione Rust ou tente novamente.",
            );
            return;
        };
        // crate::plog!("render", "plot_job criado run={run} (substitui: {:?})", self.plot_job.as_ref().map(|j| (j.run.clone(), j.request.figure.number, j.request.revision)));
        if self.figwin.interactive.get(&request.figure.number).is_some_and(|(renderer, _)| {
            *renderer != request.renderer && (*renderer == crate::figure::FigureRenderer::WGLMakie
                || request.renderer == crate::figure::FigureRenderer::WGLMakie)
        })
        {
            self.figwin.interactive.remove(&request.figure.number);
        }
        self.plot_job = Some(KernelPlotJob { request, run, missing_library: false, stream_tail: String::new(), interactive: false, got_html: false });
    }

    fn fail_kernel_figure_render(&mut self, figure_number: usize, revision: u64, message: &str) {
        // crate::plog!("render", "FALHA fig#{figure_number} rev={revision}: {message}");
        if let Some(fig) = self.figwin.figs.iter_mut().find(|fig| fig.number == figure_number) {
            if fig.fail_render(revision, message.to_string()) {
                self.err(message);
            }
        }
    }

    fn install_figure_package(&mut self, request: FigurePackageInstall) {
        let Some((expected_package, lang)) = request.renderer.install_package() else {
            self.err("Este renderer não tem uma dependência instalável conhecida.");
            return;
        };
        if request.package != expected_package {
            self.err("O pacote solicitado não corresponde ao renderer da figura.");
            return;
        }
        let target_matches = self.figure_render_targets.get(&request.figure_number)
            .is_some_and(|(kernel, target_lang)| kernel == &request.kernel && *target_lang == lang);
        let failure_matches = self.figwin.figs.iter().find(|fig| fig.number == request.figure_number).is_some_and(|fig| {
            fig.renderer == request.renderer
                && matches!(
                    &fig.render_state,
                    crate::figure::FigureRenderState::Failed { install_package: Some(package), .. } if package == &request.package
                )
        });
        if !target_matches || !failure_matches {
            self.err("A figura ou o kernel mudou antes da instalação; tente novamente.");
            return;
        }
        if self.status(&request.kernel) != KStatus::Idle || self.busy(&request.kernel) {
            self.err("Aguarde o kernel ficar ocioso antes de instalar o pacote.");
            return;
        }
        let Some(code) = lang.package_command(&request.package, true) else {
            self.err("Não foi possível montar o comando de instalação para este pacote.");
            return;
        };
        let Some(run) = self.run_in(
            &request.kernel,
            &code,
            Some(format!("% instalar {} para a Figure {}", request.package, request.figure_number)),
        ) else {
            self.err("Não foi possível iniciar a instalação do pacote.");
            return;
        };
        self.figure_package_runs.insert(run, request.clone());
        self.info(&format!(
            "Instalando {} no kernel {}; a Figure {} será renderizada novamente se a instalação concluir.",
            request.package, request.kernel, request.figure_number
        ));
    }

    /// Galeria do PLOTS: só variáveis plotáveis; os valores vêm do kernel e a figura abre na janela Figures.
    fn plot_figure(&mut self, kind: crate::figure::FigKind) {
        if self.active_lang() == Lang::Julia {
            self.plot_kernel_figure(kind);
            return;
        }
        // crate::plog!("click", "plot_figure (Rust/dados locais) kind={kind:?} var_sel={:?} | {}", self.var_sel, self.figwin.debug_state());
        let var = self.var_sel.clone().and_then(|n| self.vars.iter().find(|v| v.name == n).cloned());
        let Some(v) = var else {
            self.info("Selecione uma variável no Workspace: a galeria do PLOTS só fica ativa com uma variável plotável.");
            return;
        };
        if !crate::figure::plottable(&v) {
            self.info(&format!("{} não é plotável: escolha um vetor ou uma matriz de números.", v.name));
            return;
        }
        let target = self.figwin.plot_target();
        let prompt = self.active_lang().prompt();
        self.console.push(Line { kind: LineKind::Prompt, text: format!("{prompt} {}({})", kind.label(), v.name), run: None });
        if let Some(data) = self.demo_data.get(&v.name).cloned() {
            self.figwin.place(&v.name, kind, data, target);
            self.figwin.open = true;
            self.figwin.pick = None;
            return;
        }
        let Some(k) = self.active.clone() else {
            self.err("Sem kernel ativo para ler a variável.");
            return;
        };
        self.uid += 1;
        let token = self.uid;
        self.fig_jobs.insert(token, figures_window::FigJob { var: v.name.clone(), kind, target, refresh: false, kernel_render: None });
        self.bridge.plot_data(&k, &v.name, FIG_ROWS, FIG_COLS, token);
    }
}

impl MATCraft {
    /// Depois de escolher o arquivo em `Import Data`: roda o import no kernel ativo.
    fn import_data_path(&mut self, path: PathBuf) {
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("mat")) {
            self.start_octave_mat_import(path);
            return;
        }
        let stem: String = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "data".into())
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let name = if stem.chars().next().is_some_and(|c| c.is_ascii_digit()) { format!("d_{stem}") } else { stem };
        let echo = format!("% importando {} como {name}", path.file_name().unwrap_or_default().to_string_lossy());
        let octave = self.active.as_ref().is_some_and(|kernel| self.kernel_is_octave(kernel));
        if octave {
            if let Some(code) = super::workspace::octave_import_code(&path, &name) {
                self.run_active(&code, Some(echo));
            } else {
                self.err("O Octave importa csv, tsv e txt por aqui. Este formato não.");
            }
        } else if let Some(code) = self.active_lang().import_code(&path.to_string_lossy(), &name) {
            self.run_active(&code, Some(echo));
        }
    }

    /// `Save Copy As…`: grava uma cópia do documento no caminho escolhido.
    fn save_copy_to(&mut self, uid: u64, path: PathBuf) {
        let Some(script) = self.scripts.iter().find(|script| script.uid == uid) else { return };
        let text = script.text.clone();
        let shown = path.clone();
        self.write_text_async(path, text, move |app| {
            app.info(&format!("Cópia salva em {}", shown.display()));
            app.refresh_files();
        });
    }
}
