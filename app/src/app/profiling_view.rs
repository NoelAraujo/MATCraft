// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use egui::{pos2, vec2, Align2, FontId, Rect, Sense, Ui, Vec2};
use std::collections::{BTreeMap, BTreeSet};

const HOT_LINE_LIMIT: usize = 5;

const BAND: Color32 = Color32::from_rgb(25, 49, 79);
const TABLE_HEADER: Color32 = Color32::from_rgb(225, 233, 243);
const TABLE_STRIPE: Color32 = Color32::from_rgb(245, 248, 252);
const TOTAL_BAR: Color32 = Color32::from_rgb(215, 204, 236);
const SELF_BAR: Color32 = Color32::from_rgb(105, 76, 158);

// Dimensões do desenho do relatório e do ribbon do profiler. São do desenho do próprio
// componente (docs/craft-framework.md §5.4), não da escala do tema: por isso consts e não
// tokens. O rótulo de cada uma diz o papel que ela cumpre nos pixels.

/// Largura do traço de 1 pt das bordas e dos separadores do relatório.
const HAIRLINE: f32 = 1.0;
/// Respiro horizontal interno da faixa de título do relatório.
const BAND_MARGIN_X: i8 = 14;
/// Respiro vertical interno da faixa de título do relatório.
const BAND_MARGIN_Y: i8 = 8;
/// Corpo do título da faixa do relatório.
const BAND_TITLE_PT: f32 = 17.0;
/// Respiro curto de 6 pt entre blocos do resumo e dentro da célula de "% Time".
const GAP_6: f32 = 6.0;
/// Respiro de 8 pt entre grupos do ribbon e antes do gráfico do benchmark.
const GAP_8: f32 = 8.0;
/// Respiro de 12 pt antes da tabela de linhas mais lentas.
const GAP_12: f32 = 12.0;
/// Respiro interno de 4 pt dos grupos do ribbon.
const RIBBON_MARGIN: i8 = 4;
/// Altura reservada para um grupo do ribbon.
const RIBBON_GROUP_H: f32 = 46.0;
/// Lado da caixa em que o ícone do botão do ribbon é desenhado.
const RIBBON_ICON_SIZE: f32 = 24.0;
/// Corpo do rótulo do grupo desenhado sob o ribbon.
const GROUP_LABEL_PT: f32 = 9.0;
/// Corpo do rótulo do botão do ribbon.
const ICON_LABEL_PT: f32 = 10.0;
/// Corpo do rótulo desenhado por cima das barras do flame graph.
const BAR_LABEL_PT: f32 = 11.0;
/// Tamanho do campo de busca do ribbon.
const SEARCH_FIELD_SIZE: Vec2 = vec2(300.0, 22.0);
/// Traço principal dos ícones do ribbon.
const ICON_STROKE: f32 = 1.5;
/// Traço das barras dentro do ícone de resumo.
const ICON_STROKE_BOLD: f32 = 2.0;
/// Traço das linhas realçadas no ícone de destaque.
const ICON_STROKE_FINE: f32 = 1.3;
/// Traço do relógio do ícone de execução.
const ICON_STROKE_CLOCK: f32 = 1.2;
/// Raio de 1 pt dos cantos das folhas do ícone de impressão.
const RADIUS_1: f32 = 1.0;
/// Raio de 2 pt dos cantos das caixas desenhadas dentro dos ícones.
const RADIUS_2: f32 = 2.0;
/// Raio de 3 pt dos cantos das barras de tempo e do realce dos botões do ribbon.
const RADIUS_3: f32 = 3.0;
/// Raio de 4 pt dos cantos das barras do gráfico de duração.
const RADIUS_4: f32 = 4.0;
/// Tamanho da folha do ícone de impressão.
const PRINT_PAPER: Vec2 = vec2(12.0, 8.0);
/// Tamanho do corpo da impressora no ícone de impressão.
const PRINT_BODY: Vec2 = vec2(20.0, 11.0);
/// Tamanho da folha do ícone de resumo.
const SUMMARY_SHEET: Vec2 = vec2(15.0, 19.0);
/// Tamanho da folha do ícone de destaque.
const HIGHLIGHT_SHEET: Vec2 = vec2(16.0, 18.0);
/// Deslocamento horizontal das linhas de texto do ícone de destaque.
const HIGHLIGHT_TEXT_X: f32 = -5.0;
/// Deslocamento do mostrador do relógio no ícone de execução.
const RUN_DIAL_OFFSET: Vec2 = vec2(-4.0, 3.0);
/// Ponteiro do relógio apontando para cima.
const CLOCK_HAND_UP: Vec2 = vec2(0.0, -4.0);
/// Ponteiro do relógio apontando para o lado.
const CLOCK_HAND_SIDE: Vec2 = vec2(-3.0, 2.0);
/// Ponta do triângulo do ícone de execução.
const PLAY_TIP: Vec2 = vec2(0.0, -10.0);
/// Vértice direito do triângulo de execução.
const PLAY_RIGHT: Vec2 = vec2(10.0, -5.0);
/// Tamanho da barra de tempo das tabelas do relatório.
const TIMING_BAR: Vec2 = vec2(120.0, 9.0);
/// Altura da barra dos gráficos de duração.
const CHART_BAR_H: f32 = 14.0;
/// Altura da célula das listagens por linha.
const LINE_CELL_H: f32 = 22.0;

/// O branco das superfícies do relatório (`surface.panel` no tema em vigor).
pub(super) fn report_surface(ctx: &egui::Context) -> Color32 {
    craft::ui::style::StyleCx::with_root(ctx, |style| {
        let surface = style.tokens.color.surface.panel;
        style.color(surface).egui()
    })
}

/// A tinta do rótulo desenhado por cima das barras do flame graph (`text.on_accent` no tema
/// em vigor): as barras são chapas escuras do desenho, e o texto sobre elas é o do tema.
fn flame_bar_ink(ctx: &egui::Context) -> Color32 {
    craft::ui::style::StyleCx::with_root(ctx, |style| {
        let ink = style.tokens.color.text.on_accent;
        style.color(ink).egui()
    })
}

pub(super) fn report_band(ui: &mut Ui, title: &str, report: &ProfileReport, current_file: &str) {
    let fill = report_surface(ui.ctx());
    egui::Frame::new().fill(fill).stroke(egui::Stroke::new(HAIRLINE, TABLE_HEADER))
        .inner_margin(egui::Margin::symmetric(BAND_MARGIN_X, BAND_MARGIN_Y)).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(BAND_TITLE_PT).strong().color(BAND));
            ui.label(RichText::new(format!("{}  ·  {}", current_file, report.lang.name()))
                .color(crate::theme::muted()));
        });
    });
}

fn report_table(id: &str, columns: usize) -> egui::Grid {
    egui::Grid::new(id).num_columns(columns).min_row_height(22.0).spacing([16.0, 3.0]).with_row_color(|row, _| {
        if row == 0 { Some(TABLE_HEADER) } else if row % 2 == 0 { Some(TABLE_STRIPE) } else { None }
    })
}

fn time_label(ui: &mut Ui, ns: u64) {
    ui.label(RichText::new(format_benchmark_time(ns as f64)).monospace());
}

#[derive(Clone, Default)]
struct Measure {
    count: u64,
    total: u64,
    own: u64,
}

impl Measure {
    fn add(&mut self, count: u64, total: u64, own: u64) {
        self.count = self.count.saturating_add(count);
        self.total = self.total.saturating_add(total);
        self.own = self.own.saturating_add(own);
    }
}

#[derive(Clone, Default)]
struct Function {
    measure: Measure,
    lines: BTreeSet<(String, usize)>,
    parents: BTreeMap<String, Measure>,
    children: BTreeMap<String, Measure>,
}

#[derive(Clone, Default)]
struct Frame {
    total: u64,
    children: BTreeMap<String, Frame>,
}

#[derive(Clone, Default)]
pub(super) struct ProfileDetails {
    functions: BTreeMap<String, Function>,
    root: Frame,
    pub(super) sample_buffer_full: bool,
}

impl ProfileDetails {
    pub(super) fn is_empty(&self) -> bool {
        self.functions.is_empty()
    }

    pub(super) fn add_stack(&mut self, mut fields: std::str::Split<'_, char>, has_file: bool) -> Result<(), String> {
        let invalid = || "Pilha do profiler inválida.".to_string();
        let mut number = || fields.next().and_then(|v| v.parse().ok()).ok_or_else(invalid);
        let (count, total, own) = (number()?, number()?, number()?);
        let frames = fields
            .map(|field| {
                if has_file {
                    let mut parts = field.splitn(3, ':');
                    let file = super::decode_profile_text(parts.next()?).ok()?;
                    let line = parts.next()?.parse::<usize>().ok()?;
                    let name = parts.next()?;
                    Some((file, line, name))
                } else {
                    let (line, name) = field.split_once(':')?;
                    Some((PROFILE_SCRIPT_FILE.into(), line.parse::<usize>().ok()?, name))
                }
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(invalid)?;
        let Some((leaf_file, _, leaf)) = frames.last() else { return Err(invalid()); };
        let mut visited = BTreeSet::new();
        let mut edges = BTreeSet::new();
        let mut node = &mut self.root;
        node.total = node.total.saturating_add(total);
        for (i, (file, line, name)) in frames.iter().enumerate() {
            let id = function_id(file, name);
            let function = self.functions.entry(id.clone()).or_default();
            function.lines.insert((file.clone(), *line));
            if visited.insert(id.clone()) {
                function.measure.add(count, total, if file == leaf_file && *name == *leaf { own } else { 0 });
            }
            if let Some((child_file, _, child)) = frames.get(i + 1) {
                let child_id = function_id(child_file, child);
                if edges.insert((id.clone(), child_id.clone())) {
                    function.children.entry(child_id.clone()).or_default().add(count, total, 0);
                    self.functions.entry(child_id).or_default().parents.entry(id.clone()).or_default().add(count, total, 0);
                }
            }
            node = node.children.entry(id).or_default();
            node.total = node.total.saturating_add(total);
        }
        Ok(())
    }
}

fn function_id(file: &str, name: &str) -> String {
    if file == PROFILE_SCRIPT_FILE { name.into() } else { format!("{file}\0{name}") }
}

#[derive(Clone, Default, PartialEq, Eq, Hash, Debug)]
enum Page {
    #[default]
    Summary,
    Script,
    Function(String),
    FlamePath(Vec<String>),
}

impl Page {
    fn function_name(&self) -> Option<&str> {
        match self {
            Self::Function(name) => Some(name),
            Self::FlamePath(path) => path.last().map(String::as_str),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Sort {
    Name,
    Count,
    #[default]
    Total,
    Own,
}

#[derive(Default)]
pub(in crate::app) struct ProfileView {
    page: Page,
    back: Vec<Page>,
    forward: Vec<Page>,
    search: String,
    sort: Sort,
    reverse: bool,
    highlight: bool,
    find_cursor: Option<usize>,
    find_query: String,
}

impl ProfileView {
    pub(super) fn current_file(&self, report: &ProfileReport) -> String {
        self.page.function_name().and_then(|name| name.split_once('\0'))
            .map_or_else(|| report.script_name.clone(), |(file, _)| file_label(file, report))
    }

    fn open(&mut self, page: Page) {
        if page != self.page {
            self.back.push(std::mem::replace(&mut self.page, page));
            self.forward.clear();
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, report: &ProfileReport, can_benchmark: bool, can_run: bool) -> (Option<(String, usize)>, bool, bool) {
        let mut open = None;
        let mut jump = None;
        let mut benchmark = false;
        let mut run_timed = false;
        let current_file = self.current_file(report);
        profiler_ribbon(ui, self, report, can_run, &mut run_timed);
        report_band(ui, "Profiler", report, &current_file);
        if report.details.sample_buffer_full {
            ui.colored_label(RED, "O buffer de amostras Julia ficou cheio. As medições podem estar incompletas.");
        }
        let search = self.search.trim().to_lowercase();
        ui.add_space(GAP_6);

        egui::ScrollArea::both().id_salt(self.page.clone()).auto_shrink([false, false]).show(ui, |ui| {
            let page = self.page.clone();
            if page == Page::Summary {
                ui.horizontal_wrapped(|ui| {
                    ui.heading("Profile Summary");
                    ui.label(RichText::new(format!("Total time: {}", format_benchmark_time(report.elapsed_ns as f64)))
                        .strong().color(BAND));
                });
                ui.label(RichText::new(format!("{}{}", report.method, report.compile_ns.map_or(String::new(), |ns|
                    format!("  ·  Compilation: {}", format_benchmark_time(ns as f64))))).small().color(crate::theme::muted()));
                ui.add_space(GAP_6);
                if !report.details.is_empty() {
                    section(ui, "Flame Graph", "summary_flame_graph", |ui| flame(ui, report, &page, &search, false, &mut open));
                    section(ui, "Function Summary", "summary_functions", |ui| self.functions(ui, report, &mut open));
                } else if !report.lines.is_empty() {
                    let source: Vec<_> = report.source.lines().collect();
                    let mut lines: Vec<_> = report.lines.iter().collect();
                    lines.sort_by_key(|line| std::cmp::Reverse(line.total_ns));
                    section(ui, "Lines that take the most time", "summary_lines", |ui| {
                        line_grid(ui, report, PROFILE_SCRIPT_FILE, &source, lines.into_iter().take(HOT_LINE_LIMIT).map(|line| (line.line, Some(line))),
                            "summary_lines_table", &BTreeMap::new(), 0, false, &mut jump);
                    });
                } else {
                    elapsed_chart(ui, report);
                    ui.label("This run did not capture call stacks for the flame graph.");
                    if report.lang == Lang::Julia {
                        if !can_benchmark {
                            ui.label("Select code in the editor to measure its execution time.");
                        }
                        benchmark = ui.add_enabled(can_benchmark, egui::Button::new("Benchmark Selection…"))
                            .on_hover_text("Executa o trecho selecionado várias vezes no kernel Julia.")
                            .clicked();
                    }
                }
                if !report.blocks.is_empty() {
                    ui.add_space(GAP_12);
                    section(ui, "Lines that take the most time", "summary_blocks", |ui| {
                        block_table(ui, report, HOT_LINE_LIMIT, &mut jump);
                    });
                }
                if ui.link("Abrir listagem completa do script").clicked() {
                    open = Some(Page::Script);
                }
            } else {
                detail(ui, report, &page, &search, self.highlight, &mut open, &mut jump);
            }
        });
        if let Some(page) = open {
            self.open(page);
        }
        (jump, benchmark, run_timed)
    }

    fn sort_header(&mut self, ui: &mut Ui, label: &str, sort: Sort) {
        let active = self.sort == sort;
        let label = if active {
            format!("{label} {}", if self.reverse == matches!(sort, Sort::Name) { "↓" } else { "↑" })
        } else {
            label.into()
        };
        if ui.selectable_label(active, RichText::new(label).strong()).clicked() {
            self.reverse = if active { !self.reverse } else { false };
            self.sort = sort;
        }
    }

    fn functions(&mut self, ui: &mut Ui, report: &ProfileReport, open: &mut Option<Page>) {
        let query = self.search.trim().to_lowercase();
        let mut functions: Vec<_> = report.details.functions.iter()
            .filter(|(name, _)| display_name(name, report).to_lowercase().contains(&query))
            .collect();
        functions.sort_by(|(a, left), (b, right)| {
            let order = match self.sort {
                Sort::Name => a.cmp(b),
                Sort::Count => right.measure.count.cmp(&left.measure.count),
                Sort::Total => right.measure.total.cmp(&left.measure.total),
                Sort::Own => right.measure.own.cmp(&left.measure.own),
            };
            (if self.reverse { order.reverse() } else { order }).then_with(|| a.cmp(b))
        });
        if functions.is_empty() {
            ui.label("No functions match the search.");
        }
        report_table("profile_functions", 6).show(ui, |ui| {
            self.sort_header(ui, "Function Name", Sort::Name);
            ui.strong("Function Type");
            self.sort_header(ui, "Calls", Sort::Count);
            self.sort_header(ui, "Total Time (s)", Sort::Total);
            self.sort_header(ui, "Self Time (s)", Sort::Own);
            ui.label("Time Plot");
            ui.end_row();
            for (name, function) in functions {
                let measurement = &function.measure;
                if ui.link(display_name(name, report)).clicked() {
                    *open = Some(Page::Function(name.clone()));
                }
                ui.label(if name.starts_with('<') || *name == "top-level scope" { "Script" } else { "Function" });
                ui.label(measurement.count.to_string());
                time_label(ui, measurement.total);
                time_label(ui, measurement.own);
                timing_bar(ui, measurement, report.details.root.total);
                ui.end_row();
            }
        });
    }
}

fn profiler_ribbon(ui: &mut Ui, view: &mut ProfileView, report: &ProfileReport, can_run: bool, run_timed: &mut bool) {
    let frame = egui::Frame::new()
        .fill(Color32::from_rgb(245, 248, 252))
        .stroke(egui::Stroke::new(HAIRLINE, TABLE_HEADER))
        .inner_margin(egui::Margin::symmetric(RIBBON_MARGIN, RIBBON_MARGIN));
    frame.show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        egui::ScrollArea::horizontal().id_salt("profiler_ribbon").show(ui, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let row_top = ui.cursor().top();
                ui.set_min_height(64.0);
                ribbon_group(ui, row_top, "FILE", |ui| {
                    ribbon_icon_button(ui, RibbonIcon::Print, "Print", 44.0, false, false)
                        .on_hover_text("Impressão de relatórios ainda não está disponível.");
                });
                ribbon_group(ui, row_top, "NAVIGATE", |ui| {
                    ui.horizontal(|ui| {
                        if ribbon_icon_button(ui, RibbonIcon::Summary, "Profile\nSummary", 62.0,
                            view.page != Page::Summary, false).clicked() {
                            view.open(Page::Summary);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let back = ribbon_icon_button(ui, RibbonIcon::Back, "Back", 73.0,
                                !view.back.is_empty(), false)
                                .on_hover_text("Back");
                            if back.clicked() {
                                if let Some(page) = view.back.pop() {
                                    view.forward.push(std::mem::replace(&mut view.page, page));
                                }
                            }
                            let forward = ribbon_icon_button(ui, RibbonIcon::Forward, "Forward", 73.0,
                                !view.forward.is_empty(), false)
                                .on_hover_text("Forward");
                            if forward.clicked() {
                                if let Some(page) = view.forward.pop() {
                                    view.back.push(std::mem::replace(&mut view.page, page));
                                }
                            }
                        });
                    });
                });
                ribbon_group(ui, row_top, "SEARCH", |ui| {
                    ui.horizontal(|ui| {
                        let field = ui.add_sized(SEARCH_FIELD_SIZE,
                            egui::TextEdit::singleline(&mut view.search)
                                .hint_text("Find...")
                                .min_size(SEARCH_FIELD_SIZE));
                        if field.changed() || view.find_query != view.search {
                            view.find_query.clone_from(&view.search);
                            view.find_cursor = None;
                        }
                        let matches = find_matches(report, &view.search);
                        let find = ribbon_icon_button(ui, RibbonIcon::Search, "", 26.0,
                            !matches.is_empty(), false).on_hover_text("Find next match");
                        let enter = (field.has_focus() || field.lost_focus())
                            && ui.input(|input| input.key_pressed(egui::Key::Enter));
                        if !matches.is_empty() && (find.clicked() || enter) {
                            let index = view.find_cursor.map_or(0, |index| (index + 1) % matches.len());
                            view.find_cursor = Some(index);
                            view.open(Page::Function(matches[index].clone()));
                            if enter {
                                field.request_focus();
                            }
                        }
                        let count = if view.search.trim().is_empty() {
                            String::new()
                        } else if matches.is_empty() {
                            "0 matches".into()
                        } else if let Some(index) = view.find_cursor {
                            format!("{}/{}", index + 1, matches.len())
                        } else {
                            format!("{} matches", matches.len())
                        };
                        ui.label(RichText::new(count).small().color(crate::theme::muted()));
                    });
                });
                ribbon_group(ui, row_top, "VIEW", |ui| {
                    let response = ribbon_icon_button(ui, RibbonIcon::Highlight, "Highlight", 62.0,
                        view.page != Page::Summary, view.highlight)
                        .on_hover_text("Highlight linhas de maior tempo e resultados da busca");
                    if response.clicked() {
                        view.highlight = !view.highlight;
                    }
                });
                ribbon_group(ui, row_top, "PROFILE", |ui| {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("profiler_report_target")
                            .selected_text(&report.script_name)
                            .width(175.0)
                            .show_ui(ui, |ui| {
                                ui.label(&report.script_name);
                            });
                        if ribbon_icon_button(ui, RibbonIcon::Run, "Run and\nTime", 76.0,
                            can_run, false)
                            .on_disabled_hover_text("Abra no editor o script deste relatório.")
                            .clicked()
                        {
                            *run_timed = true;
                        }
                    });
                });
            });
        });
    });
}

fn ribbon_group(ui: &mut Ui, row_top: f32, label: &str, add: impl FnOnce(&mut Ui)) {
    let group = ui.allocate_ui_with_layout(
        vec2(0.0, RIBBON_GROUP_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(GAP_8);
            add(ui);
            ui.add_space(GAP_8);
        },
    );
    let rect = group.response.rect;
    let painter = ui.painter();
    painter.text(pos2(rect.center().x, row_top + 56.0),
        Align2::CENTER_CENTER, label, FontId::proportional(GROUP_LABEL_PT), crate::theme::muted());
    painter.line_segment(
        [pos2(rect.right(), row_top + 2.0), pos2(rect.right(), row_top + 63.0)],
        egui::Stroke::new(HAIRLINE, Color32::from_rgb(205, 215, 227)),
    );
}

#[derive(Clone, Copy)]
enum RibbonIcon {
    Print,
    Summary,
    Back,
    Forward,
    Search,
    Highlight,
    Run,
}

fn ribbon_icon_button(
    ui: &mut Ui,
    icon: RibbonIcon,
    label: &str,
    width: f32,
    enabled: bool,
    selected: bool,
) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let inline = matches!(icon, RibbonIcon::Back | RibbonIcon::Forward);
        let compact = inline || label.is_empty();
        let height = if compact { 20.0 } else { 42.0 };
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        let visuals = ui.style().interact(&response);
        if selected || response.hovered() {
            let fill = if selected { Color32::from_rgb(220, 234, 250) } else { visuals.bg_fill };
            ui.painter().rect_filled(rect, RADIUS_3, fill);
        }
        let color = visuals.fg_stroke.color;
        let center_x = rect.center().x;
        let icon_center = if inline {
            pos2(rect.left() + 12.0, rect.center().y)
        } else {
            pos2(center_x, if compact { rect.center().y } else { rect.top() + 11.0 })
        };
        let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(RIBBON_ICON_SIZE));
        paint_ribbon_icon(ui.painter(), icon_rect, icon, color, enabled);
        let font = FontId::proportional(ICON_LABEL_PT);
        if inline {
            ui.painter().text(pos2(rect.left() + 25.0, rect.center().y),
                Align2::LEFT_CENTER, label, font, color);
        } else if !label.is_empty() {
            let midpoint = (label.lines().count() - 1) as f32 / 2.0;
            for (index, line) in label.lines().enumerate() {
                let y = rect.top() + 31.0 + (index as f32 - midpoint) * 11.0;
                ui.painter().text(pos2(center_x, y), Align2::CENTER_CENTER,
                    line, font.clone(), color);
            }
        }
        response
    }).inner
}

fn paint_ribbon_icon(painter: &egui::Painter, rect: Rect, icon: RibbonIcon, color: Color32, enabled: bool) {
    let stroke = egui::Stroke::new(ICON_STROKE, color);
    let center = rect.center();
    let accent = |color, muted| if enabled { color } else { muted };
    let blue = accent(Color32::from_rgb(54, 114, 169), Color32::from_rgb(164, 183, 201));
    let sheet_fill = Color32::from_rgb(251, 252, 254);
    match icon {
        RibbonIcon::Print => {
            let paper = Rect::from_min_size(pos2(center.x - 6.0, rect.top() + 1.0), PRINT_PAPER);
            let body = Rect::from_min_size(pos2(center.x - 10.0, center.y - 2.0), PRINT_BODY);
            let sheet = Rect::from_min_size(pos2(center.x - 6.0, center.y + 3.0), PRINT_PAPER);
            painter.rect_stroke(paper, RADIUS_1, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(body, RADIUS_2, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(sheet, RADIUS_1, stroke, egui::StrokeKind::Inside);
            painter.line_segment([pos2(center.x - 4.0, center.y + 6.0), pos2(center.x + 4.0, center.y + 6.0)], stroke);
        }
        RibbonIcon::Summary => {
            let sheet = Rect::from_center_size(center, SUMMARY_SHEET);
            painter.rect_filled(sheet, RADIUS_2, sheet_fill);
            painter.rect_stroke(sheet, RADIUS_2, stroke, egui::StrokeKind::Inside);
            for (offset, height) in [(-4.0, 3.0), (0.0, 6.0), (4.0, 4.0)] {
                let bottom = center + vec2(offset, 0.0);
                painter.line_segment([bottom, bottom - vec2(0.0, height)], egui::Stroke::new(ICON_STROKE_BOLD, blue));
            }
            for y in [3.0, 6.0] {
                painter.line_segment([pos2(sheet.left() + 3.0, center.y + y), pos2(sheet.right() - 3.0, center.y + y)], stroke);
            }
        }
        RibbonIcon::Back | RibbonIcon::Forward => {
            let stroke = egui::Stroke::new(ICON_STROKE, blue);
            let direction = if matches!(icon, RibbonIcon::Back) { -1.0 } else { 1.0 };
            let tip = pos2(center.x + direction * 7.0, center.y);
            let tail = pos2(center.x - direction * 7.0, center.y);
            painter.line_segment([tail, tip], stroke);
            painter.line_segment([tip, pos2(tip.x - direction * 5.0, center.y - 5.0)], stroke);
            painter.line_segment([tip, pos2(tip.x - direction * 5.0, center.y + 5.0)], stroke);
        }
        RibbonIcon::Search => {
            painter.circle_stroke(pos2(center.x - 2.0, center.y - 2.0), 6.0, stroke);
            painter.line_segment([pos2(center.x + 2.0, center.y + 2.0), pos2(center.x + 8.0, center.y + 8.0)], stroke);
        }
        RibbonIcon::Highlight => {
            let sheet = Rect::from_center_size(center, HIGHLIGHT_SHEET);
            painter.rect_filled(sheet, RADIUS_2, sheet_fill);
            painter.rect_stroke(sheet, RADIUS_2, stroke, egui::StrokeKind::Inside);
            let gold = accent(Color32::from_rgb(216, 153, 39), Color32::from_rgb(216, 202, 163));
            for (offset, width, ink) in [(-4.0, 8.0, color), (0.0, 11.0, gold), (4.0, 6.0, color)] {
                let start = center + vec2(HIGHLIGHT_TEXT_X, offset);
                painter.line_segment([start, start + vec2(width, 0.0)], egui::Stroke::new(ICON_STROKE_FINE, ink));
            }
        }
        RibbonIcon::Run => {
            let dial = center + RUN_DIAL_OFFSET;
            let clock = egui::Stroke::new(ICON_STROKE_CLOCK, blue);
            painter.circle_filled(dial, 6.0, sheet_fill);
            painter.circle_stroke(dial, 6.0, clock);
            painter.line_segment([dial, dial + CLOCK_HAND_UP], clock);
            painter.line_segment([dial, dial + CLOCK_HAND_SIDE], clock);
            let green = accent(Color32::from_rgb(54, 147, 89), Color32::from_rgb(166, 188, 174));
            painter.add(egui::Shape::convex_polygon(
                vec![center + PLAY_TIP, center + PLAY_RIGHT, center + vec2(0.0, 0.0)],
                green, egui::Stroke::NONE,
            ));
        }
    }
}

fn find_matches(report: &ProfileReport, query: &str) -> Vec<String> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Vec::new();
    }
    report.details.functions.keys()
        .filter(|name| display_name(name, report).to_lowercase().contains(&query))
        .cloned()
        .collect()
}

fn section(ui: &mut Ui, title: &str, id: &str, add_contents: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new(RichText::new(title).strong().color(BAND))
        .id_salt(id)
        .default_open(true)
        .show(ui, add_contents);
}

fn display_name(name: &str, report: &ProfileReport) -> String {
    let (file, function) = name.split_once('\0').unwrap_or((PROFILE_SCRIPT_FILE, name));
    let function = if matches!(function, "<module>" | "top-level scope") && file == PROFILE_SCRIPT_FILE {
        report.script_name.as_str()
    } else {
        function
    };
    if file == PROFILE_SCRIPT_FILE {
        function.into()
    } else {
        let filename = std::path::Path::new(file).file_name().and_then(|name| name.to_str()).unwrap_or(file);
        format!("{function} ({filename})")
    }
}

fn timing_bar(ui: &mut Ui, measure: &Measure, max: u64) {
    let (rect, _) = ui.allocate_exact_size(TIMING_BAR, Sense::hover());
    let width = |time| rect.width() * (time as f32 / max.max(1) as f32).clamp(0.0, 1.0);
    ui.painter().rect_filled(rect, RADIUS_3, crate::theme::panel_head());
    for (time, color) in [(measure.total, TOTAL_BAR), (measure.own, SELF_BAR)] {
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(width(time), rect.height())), RADIUS_3, color);
    }
}

fn chart_bar(ui: &mut Ui, ns: f64, max: f64, color: Color32) {
    let width = ui.available_width().clamp(1.0, 240.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, CHART_BAR_H), Sense::hover());
    ui.painter().rect_filled(rect, RADIUS_4, crate::theme::panel_head());
    if ns > 0.0 {
        let width = (rect.width() * (ns / max.max(1.0)) as f32).clamp(1.0, rect.width());
        ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(width, rect.height())), RADIUS_4, color);
    }
}

fn duration_chart(ui: &mut Ui, title: &str, values: [(&str, Option<f64>, Color32); 2]) {
    section(ui, title, title, |ui| {
        let max = values.iter().filter_map(|(_, value, _)| *value).fold(0.0, f64::max);
        egui::Grid::new(title).spacing([16.0, 6.0]).show(ui, |ui| {
            for (label, value, color) in values {
                if let Some(ns) = value {
                    ui.label(label);
                    chart_bar(ui, ns, max, color);
                    ui.label(RichText::new(format_benchmark_time(ns)).monospace());
                    ui.end_row();
                }
            }
        });
    });
}

fn elapsed_chart(ui: &mut Ui, report: &ProfileReport) {
    duration_chart(ui, "Duração da execução", [
        ("Tempo total", Some(report.elapsed_ns as f64), BLUE),
        ("Compilação", report.compile_ns.map(|ns| ns as f64), SELF_BAR),
    ]);
}

fn block_table(ui: &mut Ui, report: &ProfileReport, limit: usize, jump: &mut Option<(String, usize)>) {
    let mut blocks: Vec<_> = report.blocks.iter().collect();
    blocks.sort_by_key(|block| (std::cmp::Reverse(block.elapsed_ns), block.line));
    let max = blocks.first().map_or(1, |block| block.elapsed_ns.max(1)) as f64;
    let source: Vec<_> = report.source.lines().collect();
    report_table("profile_blocks", 6).show(ui, |ui| {
        for title in ["Line Number", "Code", "Calls", "Total Time (s)", "% Time", "Time Plot"] {
            ui.strong(title);
        }
        ui.end_row();
        for block in blocks.into_iter().take(limit) {
            if ui.link(block.line.to_string()).clicked() {
                *jump = Some((PROFILE_SCRIPT_FILE.into(), block.line));
            }
            let code = source.get(block.line.saturating_sub(1)).copied().unwrap_or("");
            ui.add(egui::Label::new(editor::highlight(code, report.lang, 12.0)).extend());
            ui.label(block.count.to_string());
            time_label(ui, block.elapsed_ns);
            ui.label(format!("{:.1}%", 100.0 * block.elapsed_ns as f64 / report.elapsed_ns.max(1) as f64));
            chart_bar(ui, block.elapsed_ns as f64, max, SELF_BAR);
            ui.end_row();
        }
    });
}

pub(super) fn benchmark_chart(ui: &mut Ui, benchmark: &BenchmarkSummary) {
    ui.add_space(GAP_8);
    duration_chart(ui, "Tempo por execução", [
        ("Mediana", Some(benchmark.median_ns), BLUE),
        ("Mínimo", Some(benchmark.minimum_ns), SELF_BAR),
    ]);
}

// Functions opened from a table have no call path. Use the heaviest occurrence.
fn heaviest_path(root: &Frame, target: &str) -> Vec<String> {
    let mut best = Vec::new();
    let mut best_time = None;
    let mut path = Vec::new();
    let mut levels = vec![root.children.iter()];
    while let Some(children) = levels.last_mut() {
        if let Some((name, child)) = children.next() {
            path.push(name);
            if name == target && best_time.is_none_or(|time| child.total > time) {
                best_time = Some(child.total);
                best = path.iter().map(|name| (*name).clone()).collect();
            }
            levels.push(child.children.iter());
        } else {
            levels.pop();
            path.pop();
        }
    }
    best
}

struct FlameBar<'a> {
    name: &'a str,
    time: u64,
    level: usize,
    left: f32,
    span: f32,
    parent: Option<usize>,
}

fn flame(ui: &mut Ui, report: &ProfileReport, page: &Page, search: &str, highlight: bool, open: &mut Option<Page>) {
    const MAX_DEPTH: usize = 120;
    const MAX_BARS: usize = 20_000;
    let root = &report.details.root;
    let fallback;
    let path = match page {
        Page::FlamePath(path) => path.as_slice(),
        Page::Function(name) => {
            fallback = heaviest_path(root, name);
            &fallback
        }
        _ => &[],
    };
    let mut bars = vec![FlameBar {
        name: "Profile Summary", time: root.total, level: 0, left: 0.0, span: 1.0, parent: None,
    }];
    let mut focus = root;
    for name in path.iter().take(MAX_DEPTH - 1) {
        let Some((name, child)) = focus.children.get_key_value(name) else { break };
        let level = bars.len();
        bars.push(FlameBar {
            name, time: child.total, level, left: 0.0, span: 1.0, parent: Some(level - 1),
        });
        focus = child;
    }
    let selected = bars.len() - 1;
    let width = ui.available_width().clamp(360.0, 1300.0);
    let mut depth = bars.len();
    let mut truncated = selected < path.len();
    let mut queue = vec![(focus, selected)];
    'layout: while let Some((node, parent)) = queue.pop() {
        let level = bars[parent].level + 1;
        if level >= MAX_DEPTH {
            truncated |= !node.children.is_empty();
            continue;
        }
        let mut left = bars[parent].left;
        let parent_span = bars[parent].span;
        for (name, child) in &node.children {
            let span = parent_span * (child.total as f32 / node.total.max(1) as f32);
            if span * width >= 2.0 {
                if bars.len() >= MAX_BARS {
                    truncated = true;
                    break 'layout;
                }
                queue.push((child, bars.len()));
                bars.push(FlameBar { name, time: child.total, level, left, span, parent: Some(parent) });
                depth = depth.max(level + 1);
            }
            left += span;
        }
    }
    if truncated {
        ui.label(RichText::new("A visualização atingiu o limite de barras ou profundidade.").small().color(crate::theme::muted()));
    }
    let row = 23.0;
    let (rect, _) = ui.allocate_exact_size(vec2(width, depth as f32 * row + 12.0), Sense::hover());
    ui.painter().rect_filled(rect, RADIUS_3, TABLE_STRIPE);
    let colors = [BAND, Color32::from_rgb(59, 97, 142), Color32::from_rgb(98, 115, 150), SELF_BAR];
    let ink = flame_bar_ink(ui.ctx());
    for (index, frame) in bars.iter().enumerate() {
        let top = rect.bottom() - 4.0 - (frame.level + 1) as f32 * row;
        let bar = Rect::from_min_size(pos2(rect.left() + frame.left * width, top),
            vec2(frame.span * width - 1.0, row - 2.0));
        if !ui.is_rect_visible(bar) {
            continue;
        }
        let label = if index == 0 { frame.name.to_owned() } else { display_name(frame.name, report) };
        let percent = 100.0 * frame.time as f64 / root.total.max(1) as f64;
        let response = ui.interact(bar, ui.id().with(("profiler_frame", index)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(format!("{label} · {} · {percent:.2}% do tempo capturado nas pilhas",
                format_benchmark_time(frame.time as f64)));
        let color = if highlight && index != 0 && !search.is_empty() && label.to_lowercase().contains(search) {
            Color32::from_rgb(156, 79, 16)
        } else if index < selected {
            crate::theme::muted()
        } else {
            colors[frame.level % colors.len()]
        };
        ui.painter().rect_filled(bar, RADIUS_3, if response.hovered() { color.gamma_multiply(1.25) } else { color });
        if bar.width() > 26.0 {
            ui.painter().with_clip_rect(bar.intersect(ui.clip_rect())).text(pos2(bar.left() + 5.0, bar.center().y),
                Align2::LEFT_CENTER, label, FontId::proportional(BAR_LABEL_PT), ink);
        }
        if response.clicked() {
            let mut path = Vec::new();
            let mut current = index;
            while let Some(parent) = bars[current].parent {
                path.push(bars[current].name.to_owned());
                current = parent;
            }
            path.reverse();
            *open = Some(if path.is_empty() { Page::Summary } else { Page::FlamePath(path) });
        }
    }
}

fn detail(ui: &mut Ui, report: &ProfileReport, page: &Page, search: &str, highlight: bool, open: &mut Option<Page>, jump: &mut Option<(String, usize)>) {
    let selected_file = page.function_name().and_then(|name| name.split_once('\0'))
        .map_or(PROFILE_SCRIPT_FILE, |(file, _)| file);
    let (name, function) = page.function_name().map_or_else(
        || (report.script_name.clone(), None),
        |name| (display_name(name, report), report.details.functions.get(name)),
    );
    ui.heading(format!("{name}{}", function.map_or(String::new(), |f|
        format!("  (Calls: {})", f.measure.count))));
    if let Some(function) = function {
        ui.label(format!("{} · Total time {} · Self time {}", report.script_name,
            format_benchmark_time(function.measure.total as f64), format_benchmark_time(function.measure.own as f64)));
        section(ui, "Flame Graph", "detail_flame_graph", |ui| flame(ui, report, page, search, highlight, open));
        connections(ui, report, "Parents (calling functions)", &function.parents, open);
    }
    let mut measured: Vec<_> = report.lines.iter().filter(|line| {
        line.file == selected_file
            && function.is_none_or(|function| function.lines.contains(&(line.file.clone(), line.line)))
    }).collect();
    measured.sort_by_key(|line| std::cmp::Reverse(line.total_ns));
    let maximum = measured.first().map_or(0, |line| line.total_ns);
    section(ui, "Lines that take the most time", "detail_hot_lines", |ui| {
        if measured.is_empty() && function.is_none() && !report.blocks.is_empty() {
            block_table(ui, report, HOT_LINE_LIMIT, jump);
        } else if measured.is_empty() {
            ui.label("Sem medições por linha para esta seleção.");
        } else {
            for (file, file_lines) in lines_by_file(&measured[..measured.len().min(HOT_LINE_LIMIT)]) {
                ui.label(file_label(&file, report));
                let Some(source) = profile_source(&file, report) else { continue };
                let source_lines: Vec<_> = source.lines().collect();
                line_grid(ui, report, &file, &source_lines, file_lines.iter().map(|line| (line.line, Some(*line))),
                    &format!("hot_lines_{file}"), &BTreeMap::new(), maximum, highlight, jump);
            }
        }
    });
    if let Some(function) = function {
        connections(ui, report, "Children (called functions)", &function.children, open);
    }
    section(ui, "Function Listing", "function_listing", |ui| {
        let files = BTreeSet::from([selected_file.to_string()]);
        for file in files {
            let Some(source) = profile_source(&file, report) else { continue };
            let source_lines: Vec<_> = source.lines().collect();
            let rows: BTreeMap<_, _> = measured.iter().filter(|line| line.file == file)
                .map(|line| (line.line, *line)).collect();
            let blocks: BTreeMap<_, _> = if file == PROFILE_SCRIPT_FILE && function.is_none() {
                report.blocks.iter().map(|block| (block.line, block)).collect()
            } else {
                BTreeMap::new()
            };
            let measured_count = rows.len() + blocks.keys().filter(|line| !rows.contains_key(line)).count();
            section(ui, &file_label(&file, report), &format!("source_{file}"), |ui| {
                ui.label(RichText::new(format!("{} linhas com medições · {} linhas no arquivo", measured_count, source_lines.len())).color(crate::theme::muted()));
                line_grid(ui, report, &file, &source_lines, (1..=source_lines.len()).map(|n| (n, rows.get(&n).copied())),
                    &format!("source_listing_{file}"), &blocks, maximum, highlight, jump);
            });
        }
    });
}

fn profile_source<'a>(file: &str, report: &'a ProfileReport) -> Option<&'a str> {
    if file == PROFILE_SCRIPT_FILE { Some(&report.source) }
    else { report.external_sources.get(file).map(String::as_str) }
}

fn file_label(file: &str, report: &ProfileReport) -> String {
    if file == PROFILE_SCRIPT_FILE { report.script_name.clone() } else { file.into() }
}

fn lines_by_file<'a>(lines: &[&'a ProfileLine]) -> BTreeMap<String, Vec<&'a ProfileLine>> {
    let mut grouped = BTreeMap::new();
    for line in lines {
        grouped.entry(line.file.clone()).or_insert_with(Vec::new).push(*line);
    }
    grouped
}

fn connections(ui: &mut Ui, report: &ProfileReport, heading: &str, edges: &BTreeMap<String, Measure>, open: &mut Option<Page>) {
    if edges.is_empty() {
        return;
    }
    section(ui, heading, heading, |ui| {
        report_table(heading, 5).show(ui, |ui| {
            ui.strong("Function Name");
            ui.strong("Function Type");
            ui.strong("Calls");
            ui.strong("Total Time (s)");
            ui.strong("Time Plot");
            ui.end_row();
            let mut sorted: Vec<_> = edges.iter().collect();
            sorted.sort_by_key(|(_, measure)| std::cmp::Reverse(measure.total));
            for (name, measure) in sorted {
                if ui.link(display_name(name, report)).clicked() {
                    *open = Some(Page::Function(name.clone()));
                }
                ui.label(if name.starts_with('<') || *name == "top-level scope" { "Script" } else { "Function" });
                ui.label(measure.count.to_string());
                time_label(ui, measure.total);
                timing_bar(ui, measure, report.details.root.total);
                ui.end_row();
            }
        });
    });
}

fn line_cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, LINE_CELL_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn line_grid<'a>(ui: &mut Ui, report: &ProfileReport, file: &str, source: &[&str], rows: impl Iterator<Item = (usize, Option<&'a ProfileLine>)>,
    id: &str, blocks: &BTreeMap<usize, &ProfileBlock>, maximum: u64, highlight: bool, jump: &mut Option<(String, usize)>) {
    let rows: Vec<_> = rows.collect();
    let show_samples = !report.lines.is_empty();
    let longest_block = blocks.values().map(|block| block.elapsed_ns).max().unwrap_or(0);
    let longest_line = rows.iter().filter_map(|(_, line)| line.map(|line| line.total_ns)).max().unwrap_or(0);
    let plot_max = maximum.max(longest_block).max(longest_line).max(1);
    let metrics_width = 84.0 + 72.0 + 108.0 + 175.0 + if show_samples { 108.0 } else { 0.0 };
    let code_width = (ui.clip_rect().right() - ui.clip_rect().left().max(ui.cursor().left()) - metrics_width - 16.0)
        .max(150.0);
    let mut headers = vec![(84.0, "Line Number"), (code_width, "Code"),
        (72.0, "Calls"), (108.0, "Total Time (s)")];
    if show_samples {
        headers.push((108.0, "Self Time (s)"));
    }
    headers.push((175.0, "% Time / Plot"));
    let table_width: f32 = headers.iter().map(|(width, _)| width).sum();
    ui.push_id(id, |ui| {
        egui::Frame::new().fill(TABLE_HEADER).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (width, title) in headers {
                    line_cell(ui, width, |ui| { ui.strong(title); });
                }
            });
        });
    });
    // Reserve the full listing in the page scrollbar, but build only visible rows.
    let row_pitch = 25.0;
    let (row_id, rect) = ui.allocate_space(vec2(table_width, rows.len() as f32 * row_pitch));
    let clip = ui.clip_rect();
    let first = (((clip.top() - rect.top()) / row_pitch).floor() as usize).min(rows.len());
    let end = (((clip.bottom() - rect.top()) / row_pitch).ceil() as usize).min(rows.len());
    if first >= end {
        return;
    }
    let visible = first..end;
    let body_rect = Rect::from_min_max(
        pos2(rect.left(), rect.top() + first as f32 * row_pitch),
        pos2(ui.max_rect().right(), rect.top() + end as f32 * row_pitch),
    );
    let mut body = ui.new_child(egui::UiBuilder::new().id_salt(row_id).max_rect(body_rect));
    body.spacing_mut().item_spacing.y = 3.0;
    for index in visible {
        body.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (n, metric) = rows[index];
            line_cell(ui, 84.0, |ui| {
                if ui.link(n.to_string()).clicked() {
                    *jump = Some((file.into(), n));
                }
            });
            let block = blocks.get(&n).copied();
            let code = source.get(n.saturating_sub(1)).copied().unwrap_or("");
            let hot_sample = metric.is_some_and(|m| m.total_ns > 0 && m.total_ns >= maximum.div_ceil(4));
            let hot_block = block.is_some_and(|b| b.elapsed_ns > 0 && b.elapsed_ns >= longest_block.div_ceil(4));
            line_cell(ui, code_width, |ui| {
                let label = if highlight && (hot_sample || hot_block) {
                    egui::Label::new(RichText::new(code).monospace()
                        .background_color(Color32::from_rgb(255, 220, 193)))
                } else {
                    egui::Label::new(editor::highlight(code, report.lang, 12.0))
                };
                ui.add(label.truncate());
            });
            let calls = block.map_or_else(|| metric.map_or_else(|| "—".into(), |m| m.samples.to_string()), |b| b.count.to_string());
            line_cell(ui, 72.0, |ui| { ui.label(calls); });
            let total = block.map_or_else(|| metric.map_or(0, |m| m.total_ns), |b| b.elapsed_ns);
            line_cell(ui, 108.0, |ui| {
                if metric.is_some() || block.is_some() { time_label(ui, total); } else { ui.label("—"); }
            });
            if show_samples {
                line_cell(ui, 108.0, |ui| {
                    if let Some(ns) = metric.map(|m| m.self_ns) { time_label(ui, ns); } else { ui.label("—"); }
                });
            }
            let percent = 100.0 * total as f64 / report.elapsed_ns.max(1) as f64;
            line_cell(ui, 175.0, |ui| {
                ui.label(format!("{percent:.1}%"));
                ui.add_space(GAP_6);
                chart_bar(ui, total as f64, plot_max as f64, SELF_BAR);
            });
        });
    }
    ui.expand_to_include_rect(body.min_rect());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_grid_shows_measured_julia_time_without_samples() {
        let block = ProfileBlock { line: 2, count: 1, elapsed_ns: 73_052_000 };
        let report = ProfileRequest {
            token: "source-grid".into(), source: "# exemplo\nA = randn(4, 4)".into(),
            script_uid: 1, script_name: "sinal.jl".into(), lang: Lang::Julia,
        }.parse("META\t74000000\t1000000\n").unwrap();
        let blocks = BTreeMap::from([(2, &block)]);
        let ctx = egui::Context::default();
        let render = || crate::test_run_frame(&ctx, egui::RawInput::default(), |ui|{
            egui::CentralPanel::default().show(ui, |ui| {
                line_grid(ui, &report, PROFILE_SCRIPT_FILE, &["# exemplo", "A = randn(4, 4)"], [(1, None), (2, None)].into_iter(),
                    "source_listing", &blocks, 0, true, &mut None);
            });
        });
        let _ = render();
        let frame = render();
        let labels: Vec<_> = frame.shapes.iter().filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text) => Some(text.galley.job.text.as_str()),
            _ => None,
        }).collect();
        assert!(labels.contains(&"73.052 ms"));
        assert!(labels.contains(&"Calls"));
        assert!(!labels.contains(&"Amostras"));
    }

    #[test]
    fn julia_summary_draws_time_bars_without_any_samples() {
        let report = ProfileReport {
            script_uid: 1,
            script_name: "sinal.jl".into(),
            source: "println(1)".into(),
            external_sources: BTreeMap::new(),
            lang: Lang::Julia,
            elapsed_ns: 280_000_000,
            compile_ns: Some(220_000_000),
            benchmark: None,
            lines: Vec::new(),
            blocks: Vec::new(),
            details: ProfileDetails::default(),
            method: "Julia",
        };
        let ctx = egui::Context::default();
        let mut view = ProfileView::default();
        let mut render = || crate::test_run_frame(&ctx, egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(960.0, 600.0))),
            ..Default::default()
        }, |ui|{
            egui::CentralPanel::default().show(ui, |ui| {
                assert_eq!(view.show(ui, &report, false, false), (None, false, false));
            });
        });
        let _ = render();
        let frame = render();
        for color in [BLUE, SELF_BAR] {
            assert!(frame.shapes.iter().any(|shape| match &shape.shape {
                egui::Shape::Rect(bar) => bar.fill == color && shape.clip_rect.contains(bar.rect.center()),
                _ => false,
            }));
        }
    }

    #[test]
    fn recursive_stacks_keep_inclusive_time_and_render_summary_and_source() {
        let mut details = ProfileDetails::default();
        details.add_stack("3\t9000\t7000\t5:<module>\t3:work\t2:work".split('\t'), false).unwrap();
        let function = &details.functions["work"];
        assert_eq!((function.measure.count, function.measure.total, function.measure.own), (3, 9000, 7000));
        assert_eq!(function.parents["<module>"].total, 9000);
        assert_eq!(function.children["work"].total, 9000);

        let report = ProfileReport {
            script_uid: 1,
            script_name: "test.py".into(),
            source: "def work(n):\n    if n == 0: return 1\n    return n * work(n - 1)\n\nwork(3)".into(),
            external_sources: BTreeMap::new(),
            lang: Lang::Python,
            elapsed_ns: 10_000,
            compile_ns: None,
            benchmark: None,
            lines: vec![ProfileLine { file: PROFILE_SCRIPT_FILE.into(), line: 2, samples: 3, self_ns: 7000, total_ns: 9000 }],
            blocks: Vec::new(),
            details,
            method: "Python",
        };
        let ctx = egui::Context::default();
        let mut view = ProfileView::default();
        for page in [Page::Summary, Page::Function("work".into()), Page::Script] {
            view.open(page);
            let output = crate::test_run_frame(&ctx, egui::RawInput::default(), |ui|{
                egui::CentralPanel::default().show(ui, |ui| {
                    assert_eq!(view.show(ui, &report, false, false), (None, false, false));
                });
            });
            assert!(!output.shapes.is_empty());
        }
    }
}
