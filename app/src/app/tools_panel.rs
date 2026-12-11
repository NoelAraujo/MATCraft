use super::*;
use super::menus::{
    copy_menu_item, dialog_button, dialog_close_button, dialog_escape, dialog_field, dialog_window, field_entered, initial_focus,
};

#[derive(Default)]
pub(super) struct ToolPanels {
    pub find_open: bool,
    pub addons_open: bool,
    placement: ToolPlacement,
    sidebar: SidebarLayout,
    query: String,
    replacement: String,
    names_only: bool,
    exclude_filenames: bool,
    whole_word: bool,
    hide_replace: bool,
    case_sensitive: bool,
    search: Option<SearchJob>,
    root: Option<PathBuf>,
    result_root: Option<PathBuf>,
    no_subfolders: bool,
    extensions: String,
    collapsed: bool,
    results: Vec<FileMatch>,
    quick: Option<QuickFile>,
    replace_preview: Option<Vec<ReplacementFile>>,
    preview_scan: Option<PreviewScan>,
    preview_skipped: usize,
    preview_close_requested: bool,
    preview_error: Option<&'static str>,
    apply_pending: usize,
    apply_changed: usize,
    apply_skipped: usize,
    replacing_one_file: bool,
    selected: Option<PathBuf>,
    searched: bool,
    package_filter: String,
    package_kernel: Option<String>,
    packages: Option<Result<Vec<String>, String>>,
    package_name: String,
    package_pending: Option<(String, String, bool)>,
}

#[derive(Serialize, Deserialize)]
struct SavedSearch {
    query: String,
    root: Option<PathBuf>,
    names_only: bool,
    #[serde(default)]
    exclude_filenames: bool,
    case_sensitive: bool,
    whole_word: bool,
    no_subfolders: bool,
    extensions: String,
}

struct FileMatch {
    path: PathBuf,
    lines: Vec<(usize, String)>,
}

struct ReplacementFile {
    path: PathBuf,
    original: String,
    matches: Vec<(std::ops::Range<usize>, bool)>,
    replacement: String,
}

struct PreviewScan {
    paths: std::collections::VecDeque<PathBuf>,
    pattern: regex::Regex,
    replacement: String,
    bytes: usize,
    reading: bool,
}

struct QuickFile {
    query: String,
    done: bool,
    opening: bool,
    close_after_search: bool,
    job: SearchJob,
}

/// Busca em andamento: as partes chegam pela plataforma e são agrupadas por arquivo.
struct SearchJob {
    token: u64,
    files: Vec<FileMatch>,
    index: std::collections::HashMap<PathBuf, usize>,
}

impl SearchJob {
    fn new(token: u64) -> Self {
        Self { token, files: Vec::new(), index: HashMap::new() }
    }

    /// Guarda uma ocorrência. `line` 0 é a casada no nome: o arquivo entra sem linha.
    fn push(&mut self, hit: crate::platform::SearchHit) {
        let index = match self.index.get(&hit.path) {
            Some(&index) => index,
            None => {
                self.files.push(FileMatch { path: hit.path.clone(), lines: Vec::new() });
                self.index.insert(hit.path.clone(), self.files.len() - 1);
                self.files.len() - 1
            }
        };
        if hit.line > 0 {
            self.files[index].lines.push((hit.line as usize - 1, hit.text));
        }
    }

    fn finish(mut self) -> Vec<FileMatch> {
        self.files.sort_by(|a, b| a.path.cmp(&b.path));
        self.files
    }
}

/// Recolhe as partes da busca em andamento e agrupa por arquivo.
fn collect_search(platform: &crate::platform::Platform, job: &mut SearchJob) -> (bool, Option<String>) {
    let mut done = false;
    let mut error = None;
    while let Some(update) = platform.search_poll(job.token) {
        for hit in update.hits {
            job.push(hit);
        }
        if update.error.is_some() {
            error = update.error;
        }
        done |= update.done;
        if done {
            break;
        }
    }
    (done, error)
}

#[derive(Clone, Copy, Default)]
struct ToolPlacement {
    right: bool,
    floating: bool,
    wide: bool,
    close_when_idle: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SidebarItem {
    Panel(Panel),
    AddOns,
    FindFiles,
}

impl SidebarItem {
    fn appearance(self) -> (&'static str, Icon) {
        match self {
            Self::Panel(panel) => (panel.label(), match panel {
                Panel::Files => Icon::SidebarFiles,
                Panel::Workspace => Icon::SidebarWorkspace,
                Panel::History => Icon::SidebarHistory,
                _ => panel.icon(),
            }),
            Self::AddOns => ("Add-Ons", Icon::SidebarAddOns),
            Self::FindFiles => ("Find Files", Icon::SidebarFindFiles),
        }
    }
}

struct SidebarLayout {
    groups: Vec<Vec<SidebarItem>>,
    active: Option<SidebarItem>,
    collapsed: bool,
    dragging: Option<SidebarItem>,
}

impl Default for SidebarLayout {
    fn default() -> Self {
        Self {
            groups: vec![
                vec![SidebarItem::Panel(Panel::Files), SidebarItem::Panel(Panel::Workspace)],
                vec![SidebarItem::Panel(Panel::History)],
                vec![SidebarItem::AddOns],
                vec![SidebarItem::FindFiles],
            ],
            active: None,
            collapsed: false,
            dragging: None,
        }
    }
}

#[derive(Clone, Copy)]
enum SidebarDrop {
    Before(usize),
    Into(SidebarItem),
}

impl SidebarLayout {
    fn group_of(&self, item: SidebarItem) -> Option<usize> {
        self.groups.iter().position(|group| group.contains(&item))
    }

    fn move_item(&mut self, item: SidebarItem, target: SidebarDrop) -> bool {
        let Some(source) = self.group_of(item) else { return false };
        match target {
            SidebarDrop::Into(other) => {
                if item == other {
                    return false;
                }
                let Some(destination) = self.group_of(other) else { return false };
                self.groups[source].retain(|&member| member != item);
                let group = &mut self.groups[destination];
                let index = group.iter().position(|&member| member == other).unwrap();
                group.insert(index + 1, item);
            }
            SidebarDrop::Before(index) => {
                if self.groups[source].len() == 1 && (index == source || index == source + 1) {
                    return false;
                }
                self.groups[source].retain(|&member| member != item);
                self.groups.insert(index, vec![item]);
            }
        }
        self.groups.retain(|group| !group.is_empty());
        true
    }
}

impl ToolPanels {
    fn sidebar_open(&self) -> bool {
        self.find_open || self.addons_open
    }

    pub(super) fn docked_in(&self, zone: Zone) -> bool {
        self.sidebar_open() && !self.placement.floating
            && zone == if self.placement.right { Zone::Right } else { Zone::Left }
    }

    pub(super) fn floating_open(&self) -> bool {
        self.sidebar_open() && self.placement.floating
    }
}

impl MATCraft {
    pub(super) fn select_tool_sidebar(&mut self, find: bool) {
        self.tool_panels.sidebar.active = None;
        self.tool_panels.sidebar.collapsed = false;
        if self.tool_panels.find_open != find || !self.tool_panels.sidebar_open() {
            self.tool_panels.placement = ToolPlacement::default();
        }
        self.tool_panels.find_open = find;
        self.tool_panels.addons_open = !find;
        // O painel de ferramentas é um painel do dock (D30): abre na coluna da esquerda.
        self.place_panel(Panel::Tools, self.zone_of(Panel::Tools).unwrap_or(Zone::Left));
        self.leave_history_sidebar();
    }

    pub(super) fn leave_history_sidebar(&mut self) {
        if self.sidebar_history {
            self.sidebar_history = false;
            self.hide_panel(Panel::History);
            if let Some((index, zone)) = self.sidebar_history_origin.take() {
                self.place_panel(Panel::History, zone);
            }
        }
    }

    pub(super) fn leave_sidebar_group(&mut self) {
        self.tool_panels.sidebar.collapsed = false;
        if self.tool_panels.sidebar.active.take().is_some() {
            self.tool_panels.find_open = false;
            self.tool_panels.addons_open = false;
        }
    }

    fn collapse_sidebar_group(&mut self) {
        self.tool_panels.sidebar.active = None;
        self.tool_panels.sidebar.collapsed = true;
        self.tool_panels.find_open = false;
        self.tool_panels.addons_open = false;
    }

    pub(super) fn left_sidebar_group(&self) -> Option<Vec<SidebarItem>> {
        let sidebar = &self.tool_panels.sidebar;
        if sidebar.collapsed {
            return Some(Vec::new());
        }
        let index = sidebar.group_of(sidebar.active?)?;
        Some(sidebar.groups[index].iter().copied().filter(|&item| self.sidebar_item_visible(item)).collect())
    }

    fn sidebar_item_visible(&self, item: SidebarItem) -> bool {
        let tools = &self.tool_panels;
        match item {
            SidebarItem::Panel(panel) => {
                !tools.sidebar.collapsed
                    && self.zone_of(panel) == Some(Zone::Left)
                    && (!self.sidebar_history || panel == Panel::History)
                    && (!tools.docked_in(Zone::Left) || tools.sidebar.active.is_some())
            }
            SidebarItem::AddOns => tools.addons_open,
            SidebarItem::FindFiles => tools.find_open,
        }
    }

    fn activate_sidebar_item(&mut self, item: SidebarItem, ctx: &egui::Context) {
        let sidebar = &self.tool_panels.sidebar;
        let Some(index) = sidebar.group_of(item) else { return };
        let group = sidebar.groups[index].clone();
        self.tool_panels.sidebar.collapsed = false;
        if group.len() == 1 && !matches!(item, SidebarItem::Panel(_)) {
            self.select_tool_sidebar(item == SidebarItem::FindFiles);
            return;
        }

        self.leave_history_sidebar();
        self.tool_panels.find_open = group.contains(&SidebarItem::FindFiles);
        self.tool_panels.addons_open = group.contains(&SidebarItem::AddOns);
        self.tool_panels.placement = ToolPlacement::default();
        for member in group {
            if let SidebarItem::Panel(panel) = member {
                if self.zone_of(panel) != Some(Zone::Left) {
                    self.apply(Action::DockTo(panel, Zone::Left), ctx);
                }
            }
        }
        if let SidebarItem::Panel(panel) = item {
            if panel == Panel::Workspace {
                self.workspace_collapsed = false;
            }
            self.active_pane = ActivePane::Docked(panel);
        }
        self.tool_panels.sidebar.active = Some(item);
        ctx.request_repaint();
    }

    pub(super) fn sidebar_icons(&mut self, ctx: &egui::Context, root: &mut egui::Ui) {
        let mut clicked = None;
        let mut started = None;
        let mut dropped = None;
        let groups = self.tool_panels.sidebar.groups.clone();
        let current = self.left_sidebar_group();
        let dragging = self.tool_panels.sidebar.dragging;

        egui::Panel::left("sidebar_icons").exact_size(34.0)
            .frame(egui::Frame::new().fill(crate::theme::bg()).inner_margin(SIDEBAR_FRAME_MARGIN))
            .show(root, |ui| {
                // design: allow(as linhas de ícones ficam a 5 pt; o tema separa por 4 e mudar aqui desloca o desenho)
                ui.spacing_mut().item_spacing.y = 5.0;
                let mut rows = Vec::new();
                let mut bounds = Vec::new();
                for group in &groups {
                    let (rect, _) = ui.allocate_exact_size(vec2(SIDEBAR_ROW_W, SIDEBAR_ROW_H * group.len() as f32), Sense::hover());
                    bounds.push(rect);
                    let is_visible = |item| current.as_ref().map_or_else(
                        || self.sidebar_item_visible(item), |members| members.contains(&item),
                    );
                    let selected = group.iter().any(|&item| is_visible(item));
                    if group.len() > 1 || selected {
                        let group_rect = rect.shrink2(vec2(1.0, 0.0));
                        if selected {
                            ui.painter().rect_filled(group_rect, SIDEBAR_RADIUS, crate::theme::panel());
                        }
                        ui.painter().rect_stroke(group_rect, SIDEBAR_RADIUS,
                            Stroke::new(HAIRLINE, if selected { crate::theme::muted() } else { crate::theme::border() }), egui::StrokeKind::Inside);
                        if selected && group.len() > 1 {
                            let stripe = egui::Rect::from_min_max(group_rect.min + SIDEBAR_STRIPE_OFFSET,
                                pos2(group_rect.left() + 3.0, group_rect.bottom() - 2.0));
                            ui.painter().rect_filled(stripe, 0.0, crate::theme::muted());
                        }
                    }
                    for (row_index, &item) in group.iter().enumerate() {
                        let row = egui::Rect::from_min_size(rect.min + vec2(0.0, SIDEBAR_ROW_H * row_index as f32), vec2(SIDEBAR_ROW_W, SIDEBAR_ROW_H));
                        rows.push((item, row));
                        let (label, icon) = item.appearance();
                        let response = ui.interact(row, ui.id().with(item), Sense::click_and_drag());
                        if response.hovered() && dragging.is_none() {
                            ui.painter().rect_filled(row.shrink(SIDEBAR_HOVER_INSET), SIDEBAR_RADIUS, crate::theme::hover());
                        }
                        let color = if is_visible(item) { crate::theme::text() } else { crate::theme::muted() };
                        icons::paint(ui.painter(), egui::Rect::from_center_size(row.center() + vec2(1.0, 0.0),
                            ICON_SIZE), icon, color);
                        if response.drag_started_by(egui::PointerButton::Primary) {
                            started = Some(item);
                        }
                        if response.on_hover_text(label).clicked() {
                            clicked = Some(item);
                        }
                    }
                }

                if let Some(item) = dragging.or(started) {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    let (pointer, release, cancel) = ui.input(|input| (
                        input.pointer.latest_pos(), input.pointer.primary_released(),
                        input.key_pressed(Key::Escape),
                    ));
                    if let Some(pos) = pointer.filter(|pos| ui.max_rect().contains(*pos) && !cancel) {
                        if let Some(&(other, row)) = rows.iter().find(|(_, row)| row.shrink2(SIDEBAR_DROP_INSET).contains(pos)) {
                            if other != item {
                                ui.painter().rect_stroke(row.shrink(1.0), SIDEBAR_RADIUS,
                                    Stroke::new(SIDEBAR_DROP_STROKE, BLUE), egui::StrokeKind::Inside);
                                if release { dropped = Some((item, SidebarDrop::Into(other))); }
                            }
                        } else if let Some(first) = bounds.first() {
                            let (index, y) = std::iter::once((0, first.top() - 1.0))
                                .chain(bounds.iter().enumerate().map(|(i, rect)| (i + 1, rect.bottom() + 2.0)))
                                .min_by(|(_, a), (_, b)| (pos.y - a).abs().total_cmp(&(pos.y - b).abs()))
                                .unwrap();
                            ui.painter().line_segment([pos2(first.left(), y), pos2(first.right(), y)], Stroke::new(SIDEBAR_DROP_LINE, BLUE));
                            if release { dropped = Some((item, SidebarDrop::Before(index))); }
                        }
                    }
                }
            });

        let ended = ctx.input(|input| input.pointer.primary_released() || !input.pointer.primary_down()
            || input.key_pressed(Key::Escape));
        if ended {
            self.tool_panels.sidebar.dragging = None;
        } else if let Some(item) = started {
            self.tool_panels.sidebar.dragging = Some(item);
        }
        if let Some((item, target)) = dropped {
            if self.tool_panels.sidebar.move_item(item, target) {
                self.activate_sidebar_item(item, ctx);
            }
        } else if dragging.is_none() && started.is_none() {
            if let Some(item) = clicked {
                let is_visible = current.as_ref().map_or_else(
                    || self.sidebar_item_visible(item),
                    |members| members.contains(&item),
                );
                if is_visible {
                    self.collapse_sidebar_group();
                } else {
                    self.activate_sidebar_item(item, ctx);
                }
                ctx.request_repaint();
            }
        }
    }

    pub(super) fn open_quick_file(&mut self) {
        // A lista de nomes é uma busca só no nome, feita pela plataforma como as demais.
        if self.tool_panels.quick.is_some() { return; }
        let mut options = crate::platform::search_options(false, false, true, true, true, Vec::new());
        options.max_results = 20_000;
        let token = self.platform.search_start(&self.cwd, "", &options);
        self.tool_panels.quick = Some(QuickFile { query: String::new(), done: false, opening: false, close_after_search: false, job: SearchJob::new(token) });
    }

    pub(super) fn quick_file_window(&mut self, ctx: &egui::Context) {
        let Some(mut quick) = self.tool_panels.quick.take() else { return };
        if !quick.done {
            let (done, error) = collect_search(&self.platform, &mut quick.job);
            quick.done = done;
            if let Some(error) = error {
                self.toast(format!("Falha ao listar arquivos: {error}"));
            }
            if done {
                if quick.close_after_search { return; }
                quick.job.files.sort_by(|a, b| a.path.cmp(&b.path));
            }
        }
        let pending = !quick.done || quick.opening;
        let mut open = true;
        let mut chosen = None;
        let mut close = false;
        let window = dialog_window("Go to File", 380.0);
        let window = if pending { window } else { window.open(&mut open) };
        window.show(ctx, |ui| {
            let escape = dialog_escape(ui);
            let field = dialog_field(ui, &mut quick.query, |value| egui::TextEdit::singleline(value).hint_text("Nome do arquivo"));
            initial_focus(&field);
            let query = quick.query.to_lowercase();
            let enter = field_entered(&field);
            if pending {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if quick.opening { "Abrindo arquivo..." } else { "Listando arquivos..." });
                    if !quick.done && ui.button("Stop").clicked() {
                        self.platform.search_cancel(quick.job.token);
                    }
                });
            }
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (i, result) in quick.job.files.iter().filter(|result| {
                    result.path.file_name().is_some_and(|name| name.to_string_lossy().to_lowercase().contains(&query))
                }).take(100).enumerate() {
                    let label = result.path.strip_prefix(&self.cwd).unwrap_or(&result.path).display().to_string();
                    let row = if pending {
                        ui.add(egui::Label::new(label).truncate().sense(Sense::click()))
                            .on_hover_text("Aguarde a operação atual.")
                    } else {
                        ui.add(egui::Button::new(label).truncate())
                    };
                    if !pending && (row.clicked() || (i == 0 && enter)) {
                        chosen = Some(result.path.clone());
                    }
                    row.context_menu(|ui| {
                        if dialog_button(ui, "Abrir", pending.then_some("Aguarde a operação atual.")).clicked() {
                            chosen = Some(result.path.clone());
                            ui.close();
                        }
                        copy_menu_item(ui, "Copiar caminho", &result.path.to_string_lossy());
                    });
                }
            });
            if !quick.done && escape && !quick.close_after_search {
                quick.close_after_search = true;
                self.platform.search_cancel(quick.job.token);
            }
            if !pending {
                close = ui.button("Fechar").clicked() || escape;
            }
            if enter && chosen.is_none() { field.request_focus(); }
        });
        if let Some(path) = chosen {
            if self.scripts.iter().any(|script| script.path.as_ref() == Some(&path)) {
                self.open_file(path);
            } else {
                quick.opening = true;
                self.tool_panels.quick = Some(quick);
                let file = path.clone();
                self.read_tool_file(path, move |app, result| match result {
                    Ok(text) => {
                        app.apply_opened_text(file, text);
                        app.tool_panels.quick = None;
                    }
                    Err(error) => {
                        if let Some(quick) = &mut app.tool_panels.quick {
                            quick.opening = false;
                        }
                        app.toast(format!("Não foi possível abrir {}: {error}", file.display()));
                    }
                });
            }
        } else if open && !close {
            self.tool_panels.quick = Some(quick);
            if pending {
                ctx.request_repaint();
            }
        }
    }

    pub(super) fn tool_sidebar(&mut self, ctx: &egui::Context, root: &mut egui::Ui) {
        if self.tool_panels.find_open {
            self.find_files_window(ctx, root, false);
        }
        if self.tool_panels.addons_open {
            self.addons_window(ctx, root, false);
        }
    }

    pub(super) fn sidebar_item_body(&mut self, ui: &mut egui::Ui, item: SidebarItem) {
        let ctx = ui.ctx().clone();
        match item {
            SidebarItem::Panel(panel) => self.panel_body(ui, panel),
            SidebarItem::FindFiles => self.find_files_window(&ctx, ui, true),
            SidebarItem::AddOns => self.addons_window(&ctx, ui, true),
        }
        if self.tool_panels.placement.right || self.tool_panels.placement.floating {
            if !matches!(item, SidebarItem::Panel(_)) {
                self.tool_panels.sidebar.active = None;
                self.tool_panels.find_open &= item == SidebarItem::FindFiles;
                self.tool_panels.addons_open &= item == SidebarItem::AddOns;
            }
        }
    }

    pub(super) fn poll_find_files(&mut self, ctx: &egui::Context) {
        let Some(job) = self.tool_panels.search.as_mut() else { return };
        let (done, error) = collect_search(&self.platform, job);
        if done {
            self.tool_panels.results = self.tool_panels.search.take().expect("busca em andamento").finish();
        } else {
            ctx.request_repaint();
        }
        if let Some(error) = error {
            self.toast(format!("Falha na busca: {error}"));
        }
    }

    fn find_files_window(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui, inline: bool) {
        let mut open = true;
        let mut replace = None;
        let mut export_error = None;
        let mut preview = false;
        let mut browse_folder = false;
        let mut save_settings: Option<SavedSearch> = None;
        let mut load_search = false;
        let mut export_results: Option<String> = None;
        let tools = &mut self.tool_panels;
        let busy = tools.search.is_some() || tools.replacing_one_file || tools.replace_preview.is_some() || tools.apply_pending > 0;
        tool_panel(ui, inline, "find_files", "Find Files", &mut open, &mut tools.placement, busy, |ui| {
            let field_width = (ui.available_width() - 166.0).max(44.0);
            let mut start_search = false;
            ui.horizontal(|ui| {
                // design: allow(os controlos da linha de busca ficam a 4 pt; o tema separa por 6 e o desenho mudaria)
                ui.spacing_mut().item_spacing.x = 4.0;
                let (arrow, toggle) = ui.allocate_exact_size(REPLACE_TOGGLE_SIZE, Sense::click());
                if toggle.on_hover_text("Mostrar ou recolher substituição").clicked() {
                    tools.hide_replace = !tools.hide_replace;
                }
                let center = arrow.center();
                let points = if tools.hide_replace {
                    ARROW_COLLAPSED
                } else {
                    ARROW_OPEN
                };
                ui.painter().add(egui::Shape::convex_polygon(
                    points.into_iter().map(|point| center + point).collect(), crate::theme::muted(), Stroke::NONE,
                ));
                let query = find_files_field(ui, &mut tools.query, "Find", field_width, 19);
                initial_focus(&query);
                let reason = if busy { Some("Aguarde a operação atual.") }
                    else if tools.query.trim().is_empty() { Some("Informe o texto da busca.") }
                    else if tools.exclude_filenames && tools.names_only { Some("Selecione onde buscar nos filtros.") }
                    else { None };
                let ready = reason.is_none();
                let glass = egui::Rect::from_center_size(pos2(query.rect.right() - 9.0, query.rect.center().y), SEARCH_ICON_SIZE);
                let search_icon = ui.interact(glass, query.id.with("search_icon"), if ready { Sense::click() } else { Sense::hover() });
                icons::paint(ui.painter(), glass, Icon::Search, crate::theme::muted());
                let search_button = find_files_button(ui, "Search", reason);
                let enter = field_entered(&query);
                if enter { query.request_focus(); }
                start_search = search_icon.on_hover_text(reason.unwrap_or("Search")).clicked()
                    || search_button.clicked()
                    || (ready && enter);
                ui.toggle_value(&mut tools.case_sensitive, "Aa").on_hover_text("Diferenciar maiúsculas e minúsculas");
                ui.toggle_value(&mut tools.whole_word, "Ab").on_hover_text("Buscar palavras inteiras");
                let (rect, filter) = ui.allocate_exact_size(ICON_SIZE, Sense::click());
                if filter.hovered() {
                    ui.painter().rect_filled(rect, FILTER_RADIUS, crate::theme::panel());
                }
                let center = rect.center();
                ui.painter().add(egui::Shape::closed_line(
                    FUNNEL.into_iter().map(|point| center + point).collect(),
                    Stroke::new(HAIRLINE, crate::theme::text()),
                ));
                let filter = filter.on_hover_text("Filtros de busca");
                let popup = egui::Popup::menu(&filter)
                    .align(egui::RectAlign::BOTTOM_END)
                    .gap(4.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .frame(egui::Frame::popup(ui.style()).fill(crate::theme::panel())
                        .stroke(Stroke::new(HAIRLINE, FIND_FILES_OUTLINE)).inner_margin(FILTER_POPUP_MARGIN));
                if popup.is_open() {
                    ui.painter().rect_stroke(rect, FILTER_RADIUS, Stroke::new(HAIRLINE, BLUE), egui::StrokeKind::Inside);
                }
                popup.show(|ui| {
                    egui::Grid::new("find_files_filters").spacing(FILTER_GRID_GAP).show(ui, |ui| {
                        ui.label("Search");
                        ui.vertical(|ui| {
                            let mut filename = !tools.exclude_filenames;
                            ui.checkbox(&mut filename, "Filename");
                            tools.exclude_filenames = !filename;
                            let mut content = !tools.names_only;
                            ui.checkbox(&mut content, "Content within files");
                            tools.names_only = !content;
                        });
                        ui.end_row();
                        ui.label("Look in");
                        let location = tools.root.as_deref().map_or_else(
                            || "Current folder".into(), |path| path.display().to_string(),
                        );
                        let scope = egui::ComboBox::from_id_salt("find_files_scope").width(148.0)
                            .truncate().selected_text(location)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(tools.root.is_none(), "Current folder").clicked() {
                                    tools.root = None;
                                }
                                if ui.button("Browse…").clicked() {
                                    browse_folder = true;
                                    ui.close();
                                }
                            });
                        ui.painter().rect_stroke(scope.response.rect, 0.0,
                            Stroke::new(HAIRLINE, FIND_FILES_OUTLINE), egui::StrokeKind::Inside);
                        ui.end_row();
                        ui.label("");
                        let mut recurse = !tools.no_subfolders;
                        ui.checkbox(&mut recurse, "Include subfolders");
                        tools.no_subfolders = !recurse;
                        ui.end_row();
                        ui.label("File types");
                        find_files_field(ui, &mut tools.extensions, "ex: *.m, *.mlx", 148.0, 4);
                        ui.end_row();
                    });
                    ui.menu_button("Search presets", |ui| {
                        if ui.button("Save Search…").clicked() {
                            save_settings = Some(SavedSearch {
                                query: tools.query.clone(), root: tools.root.clone(), names_only: tools.names_only,
                                exclude_filenames: tools.exclude_filenames,
                                case_sensitive: tools.case_sensitive, whole_word: tools.whole_word,
                                no_subfolders: tools.no_subfolders, extensions: tools.extensions.clone(),
                            });
                            ui.close();
                        }
                        if ui.button("Load Search…").clicked() {
                            load_search = true;
                            ui.close();
                        }
                    });
                });
            });
            if !tools.hide_replace {
                ui.horizontal(|ui| {
                    // design: allow(os botões de substituição ficam a 4 pt; o tema separa por 6 e o desenho mudaria)
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_space(REPLACE_INDENT);
                    let field = find_files_field(ui, &mut tools.replacement, "Replace", field_width, 4);
                    let reason = if busy { Some("Aguarde a operação atual.") }
                        else if tools.selected.is_none() { Some("Selecione um arquivo nos resultados.") }
                        else if tools.query.trim().is_empty() { Some("Informe o texto da busca.") }
                        else { None };
                    let enter = field_entered(&field);
                    if enter { field.request_focus(); }
                    if find_files_button(ui, "Replace", reason).on_hover_text("Substituir a primeira ocorrência no arquivo selecionado").clicked()
                        || (reason.is_none() && enter)
                    {
                        replace = Some(false);
                    }
                    if find_files_button(ui, "Replace All", reason).on_hover_text("Substituir todas as ocorrências no arquivo selecionado").clicked() {
                        replace = Some(true);
                    }
                });
            }
            ui.add_space(RESULTS_GAP);
            if start_search {
                let root = tools.root.clone().unwrap_or_else(|| self.cwd.clone());
                let query = tools.query.clone();
                let extensions = tools.extensions.split([',', ';', ' '])
                    .map(|part| part.trim_start_matches("*.").trim_start_matches('.').to_lowercase())
                    .filter(|part| !part.is_empty() && part != "*").collect();
                let mut options = crate::platform::search_options(
                    tools.case_sensitive,
                    tools.whole_word,
                    !tools.exclude_filenames,
                    tools.names_only,
                    !tools.no_subfolders,
                    extensions,
                );
                options.max_results = 500;
                let token = self.platform.search_start(&root, &query, &options);
                tools.search = Some(SearchJob::new(token));
                tools.result_root = Some(root);
                tools.searched = true;
                tools.results.clear();
                tools.selected = None;
            }
            if tools.replacing_one_file {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Aplicando substituição...");
                });
                ui.ctx().request_repaint();
            }
            if tools.search.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    if ui.button("Stop").clicked() {
                        if let Some(job) = &tools.search {
                            self.platform.search_cancel(job.token);
                        }
                    }
                });
                ui.ctx().request_repaint();
            } else if tools.searched {
                ui.label(RichText::new(format!("{} resultado(s)", tools.results.len())).small().color(crate::theme::muted()));
            } else {
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.label(RichText::new("Busque nos nomes e no conteúdo dos arquivos da pasta atual.").small().color(crate::theme::muted()));
                });
            }
            if !tools.results.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    if dialog_button(ui, "Clear", busy.then_some("Aguarde a operação atual.")).clicked() {
                        tools.results.clear();
                        tools.selected = None;
                        tools.searched = false;
                    }
                    ui.toggle_value(&mut tools.collapsed, "Collapse");
                    let reason = if busy { Some("Aguarde a operação atual.") }
                        else if tools.query.trim().is_empty() { Some("Informe o texto da busca.") }
                        else { None };
                    if dialog_button(ui, "Review Replace in Files…", reason).clicked() {
                        preview = true;
                    }
                    if ui.button("Export…").clicked() {
                        let mut text = String::new();
                        for result in &tools.results {
                            use std::fmt::Write;
                            let _ = writeln!(text, "{}", result.path.display());
                            for (line, snippet) in result.lines.iter().take(DRAWN_LINES) {
                                let _ = writeln!(text, "  {}: {snippet}", line + 1);
                            }
                        }
                        export_results = Some(text);
                    }
                });
            }
            // A busca pode devolver dezenas de milhares de ficheiros: desenhar todos num quadro
            // bloqueia o laço (foi o que travou a captura do painel em /home/noel). O limite é
            // declarado ao utilizador; a virtualização de verdade é a `List` (B6).
            const DRAWN_FILES: usize = 400;
            const DRAWN_LINES: usize = 100;
            if tools.results.len() > DRAWN_FILES {
                ui.label(RichText::new(format!("   {DRAWN_FILES} de {} ficheiros (refine a busca)", tools.results.len())).color(crate::theme::muted()));
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                for result in tools.results.iter().take(DRAWN_FILES) {
                    let path = &result.path;
                    let relative = tools.result_root.as_ref().and_then(|root| path.strip_prefix(root).ok()).unwrap_or(path);
                    let row = ui.add(egui::Button::selectable(tools.selected.as_ref() == Some(path), relative.display().to_string()).truncate())
                        .on_hover_text(path.display().to_string());
                    if row.clicked() || row.secondary_clicked() {
                        tools.selected = Some(path.clone());
                    }
                    if row.double_clicked() {
                        self.actions.push(Action::OpenFile(path.clone()));
                    }
                    row.context_menu(|ui| {
                        if ui.button("Abrir arquivo").clicked() {
                            self.actions.push(Action::OpenFile(path.clone()));
                            ui.close();
                        }
                        if let Some(parent) = path.parent() {
                            if ui.button("Abrir pasta do arquivo").clicked() {
                                self.actions.push(Action::ChangeDir(parent.to_path_buf()));
                                ui.close();
                            }
                        }
                        if ui.button("Copiar caminho").clicked() {
                            self.platform.copy_text(ui.ctx(), &path.display().to_string());
                            ui.close();
                        }
                    });
                    if !tools.collapsed {
                        ui.indent(path, |ui| {
                            for (line, snippet) in result.lines.iter().take(DRAWN_LINES) {
                                let label = format!("{}: {snippet}", line + 1);
                                let row = ui.add(egui::Button::new(&label).truncate()).on_hover_text(&label);
                                if row.clicked() {
                                    self.actions.push(Action::OpenAtLine(path.clone(), *line));
                                }
                                row.context_menu(|ui| {
                                    if ui.button("Abrir nesta linha").clicked() {
                                        self.actions.push(Action::OpenAtLine(path.clone(), *line));
                                        ui.close();
                                    }
                                    copy_menu_item(ui, "Copiar ocorrência", snippet);
                                });
                            }
                        });
                    }
                }
            });
        });
        if browse_folder {
            let start = self.tool_panels.root.clone().unwrap_or_else(|| self.cwd.clone());
            self.file_dialog(DialogRequest::folder().directory(start), |app, path| app.tool_panels.root = Some(path));
        }
        if let Some(settings) = save_settings {
            match serde_json::to_string_pretty(&settings) {
                Ok(text) => {
                    let request = DialogRequest::save().directory(self.cwd.clone()).file_name("search.json");
                    self.file_dialog(request, move |app, path| app.write_text_async(path, text, |_| {}));
                }
                Err(error) => export_error = Some(error.to_string()),
            }
        }
        if load_search {
            let request = DialogRequest::open().directory(self.cwd.clone()).filter("JSON", &["json"]);
            self.file_dialog(request, |app, path| app.load_saved_search(path));
        }
        if let Some(text) = export_results {
            let request = DialogRequest::save().directory(self.cwd.clone()).file_name("search-results.txt");
            self.file_dialog(request, move |app, path| app.write_text_async(path, text, |_| {}));
        }
        self.tool_panels.find_open = open;
        if let Some(error) = export_error {
            self.toast(format!("Falha ao ler ou salvar o arquivo de busca: {error}"));
        }
        if let Some(all) = replace {
            self.replace_in_search_result(all);
        }
        if preview {
            self.prepare_replace_preview();
        }
    }

    /// Lê um preset de busca salvo e aplica os campos.
    fn load_saved_search(&mut self, path: PathBuf) {
        self.read_text_async(path, |app, text| match serde_json::from_str::<SavedSearch>(&text) {
            Ok(settings) => {
                let tools = &mut app.tool_panels;
                tools.query = settings.query;
                tools.root = settings.root;
                tools.names_only = settings.names_only;
                tools.exclude_filenames = settings.exclude_filenames;
                tools.case_sensitive = settings.case_sensitive;
                tools.whole_word = settings.whole_word;
                tools.no_subfolders = settings.no_subfolders;
                tools.extensions = settings.extensions;
            }
            Err(error) => app.toast(format!("Preset de busca ilegível: {error}")),
        });
    }

    fn prepare_replace_preview(&mut self) {
        let tools = &mut self.tool_panels;
        let Ok(pattern) = search_pattern(&tools.query, tools.case_sensitive, tools.whole_word) else { return };
        tools.replace_preview = Some(Vec::new());
        tools.preview_scan = Some(PreviewScan {
            paths: tools.results.iter().map(|result| result.path.clone()).collect(),
            pattern,
            replacement: tools.replacement.clone(),
            bytes: 0,
            reading: false,
        });
        tools.preview_error = None;
        tools.preview_skipped = 0;
        tools.preview_close_requested = false;
    }

    fn poll_replace_preview(&mut self) {
        // Limita o trabalho por quadro no desktop e mantém uma leitura por vez na web.
        for _ in 0..8 {
            let Some(scan) = &mut self.tool_panels.preview_scan else { break };
            if scan.reading { break; }
            let Some(path) = scan.paths.pop_front() else {
                self.tool_panels.preview_scan = None;
                break;
            };
            scan.reading = true;
            self.read_replacement_text(path.clone(), true, move |app, result| {
                let tools = &mut app.tool_panels;
                let scan = tools.preview_scan.as_mut().expect("prévia em andamento");
                scan.reading = false;
                let Ok(original) = result else {
                    tools.preview_skipped += 1;
                    return;
                };
                scan.bytes += original.len();
                if scan.bytes > 16 * 1024 * 1024 {
                    tools.preview_error = Some("A prévia excede 16 MB. Restrinja a busca.");
                    scan.paths.clear();
                    return;
                }
                let matches: Vec<_> = scan.pattern.find_iter(&original).take(10_001)
                    .map(|matched| (matched.range(), true)).collect();
                if matches.len() > 10_000 {
                    tools.preview_error = Some("Há mais de 10.000 ocorrências em um arquivo. Restrinja a busca.");
                    scan.paths.clear();
                } else if !matches.is_empty() {
                    if let Some(files) = &mut tools.replace_preview {
                        files.push(ReplacementFile { path, original, matches, replacement: scan.replacement.clone() });
                    }
                }
            });
        }
    }

    pub(super) fn replacement_window(&mut self, ctx: &egui::Context) {
        self.poll_replace_preview();
        let Some(mut files) = self.tool_panels.replace_preview.take() else { return };
        let tools = &mut self.tool_panels;
        let pending = tools.preview_scan.is_some() || tools.apply_pending > 0;
        if !pending && tools.preview_close_requested { return; }
        let mut open = true;
        let mut apply = false;
        let mut close = false;
        let window = dialog_window("Review Replace in Files", 550.0);
        let window = if pending { window } else { window.open(&mut open) };
        window.show(ctx, |ui| {
            let escape = dialog_escape(ui);
            if pending {
                tools.preview_close_requested |= escape;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if tools.apply_pending > 0 { "Aplicando substituições..." } else { "Preparando a prévia..." });
                });
                return;
            }
            if let Some(error) = tools.preview_error {
                ui.label(error);
            } else if files.is_empty() {
                ui.label("Nenhuma ocorrência de texto nos arquivos da busca.");
            } else {
                ui.label("As alterações serão abertas no editor. Revise e salve os arquivos para gravá-las.");
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    for file in &mut files {
                        let group = ui.collapsing(format!("{} · {}", file.path.display(), file.matches.len()), |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Selecionar todas").clicked() {
                                    for (_, selected) in &mut file.matches { *selected = true; }
                                }
                                if ui.button("Desmarcar todas").clicked() {
                                    for (_, selected) in &mut file.matches { *selected = false; }
                                }
                            });
                            for (range, selected) in &mut file.matches {
                                let matched = &file.original[range.clone()];
                                let sample: String = matched.chars().take(80).collect();
                                ui.checkbox(selected, format!("{} → {}", sample, file.replacement)).context_menu(|ui| {
                                    copy_menu_item(ui, "Copiar ocorrência original", matched);
                                    copy_menu_item(ui, "Copiar substituição", &file.replacement);
                                });
                            }
                        });
                        group.header_response.context_menu(|ui| {
                            copy_menu_item(ui, "Copiar caminho", &file.path.to_string_lossy());
                        });
                    }
                });
            }
            if tools.preview_skipped > 0 {
                ui.label(format!("{} arquivo(s) ignorado(s) por tamanho ou falha de leitura.", tools.preview_skipped));
            }
            let total = files.iter().flat_map(|file| &file.matches).filter(|(_, selected)| *selected).count();
            let reason = tools.preview_error.or((total == 0).then_some("Selecione pelo menos uma ocorrência."));
            (apply, close) = ui.horizontal(|ui| {
                let apply = dialog_button(ui, format!("Aplicar {total} ocorrência(s) no editor"), reason).clicked();
                let cancel = if total == 0 {
                    dialog_close_button(ui)
                } else {
                    let cancel = ui.button("Cancelar");
                    initial_focus(&cancel);
                    cancel.clicked()
                };
                (apply, cancel)
            }).inner;
            close |= escape;
        });
        if apply {
            self.apply_replace_preview(files);
        } else if open && !close {
            self.tool_panels.replace_preview = Some(files);
            if pending {
                ctx.request_repaint();
            }
        }
    }

    fn apply_replace_preview(&mut self, mut files: Vec<ReplacementFile>) {
        files.retain(|file| file.matches.iter().any(|(_, selected)| *selected));
        self.tool_panels.replace_preview = Some(Vec::new());
        self.tool_panels.apply_pending = files.len();
        self.tool_panels.apply_changed = 0;
        self.tool_panels.apply_skipped = 0;
        for file in files {
            self.read_replacement_text(file.path.clone(), true, move |app, result| {
                if result.as_ref().is_ok_and(|text| *text == file.original) {
                    let mut text = file.original.clone();
                    for (range, selected) in file.matches.into_iter().rev() {
                        if selected { text.replace_range(range, &file.replacement); }
                    }
                    if text != file.original {
                        if app.update_replacement_editor(file.path, file.original, text) {
                            app.tool_panels.apply_changed += 1;
                        } else {
                            app.tool_panels.apply_skipped += 1;
                        }
                    }
                } else {
                    app.tool_panels.apply_skipped += 1;
                }
                let tools = &mut app.tool_panels;
                tools.apply_pending -= 1;
                if tools.apply_pending == 0 {
                    tools.replace_preview = None;
                    let changed = tools.apply_changed;
                    let skipped = tools.apply_skipped;
                    app.toast(format!("{changed} arquivo(s) alterado(s) no editor, {skipped} ignorado(s)."));
                }
            });
        }
    }

    fn read_tool_file(&mut self, path: PathBuf, completion: impl FnOnce(&mut Self, Result<String, String>) + 'static) {
        use crate::platform::{PlatformResult, Reply};
        match self.platform.read_text(&path) {
            Reply::Ready(result) => completion(self, result),
            Reply::Pending(id) => {
                self.platform_actions.insert(id, Box::new(move |app, result| {
                    completion(app, match result {
                        PlatformResult::Read { content, .. } => Ok(content),
                        PlatformResult::Error { message, .. } => Err(message),
                        _ => Err("Resposta inesperada ao ler arquivo.".into()),
                    });
                }));
            }
        }
    }

    fn read_replacement_text(
        &mut self, path: PathBuf, preview_limit: bool,
        completion: impl FnOnce(&mut Self, Result<String, String>) + 'static,
    ) {
        use crate::platform::{PlatformResult, Reply};
        let limit = if cfg!(target_arch = "wasm32") {
            // O servidor pode devolver o primeiro MiB de um arquivo maior.
            1024 * 1024
        } else if preview_limit {
            2 * 1024 * 1024
        } else {
            u64::MAX
        };
        let size_error = || Err("O arquivo excede o limite de leitura.".into());
        let stat = self.platform.stat(&path);
        let read = move |app: &mut Self, info: Result<crate::platform::Entry, String>| {
            if let Some(script) = app.scripts.iter().find(|script| script.path.as_ref() == Some(&path)) {
                if info.as_ref().is_ok_and(|meta| cfg!(target_arch = "wasm32") && meta.size > limit)
                    || script.text.len() as u64 > limit
                {
                    completion(app, size_error());
                } else {
                    completion(app, Ok(script.text.clone()));
                }
                return;
            }
            let info = match info {
                Ok(info) if !info.is_dir && info.size <= limit => info,
                Ok(_) => return completion(app, size_error()),
                Err(error) => return completion(app, Err(error)),
            };
            let file = path.clone();
            app.read_tool_file(path, move |app, result| {
                // O editor pode ter aberto o arquivo enquanto a leitura estava pendente.
                let result = if let Some(script) = app.scripts.iter().find(|script| script.path.as_ref() == Some(&file)) {
                    Ok(script.text.clone())
                } else {
                    result.and_then(|text| {
                        if cfg!(target_arch = "wasm32") && text.len() as u64 != info.size {
                            Err("O tamanho do arquivo mudou durante a leitura.".into())
                        } else {
                            Ok(text.replace("\r\n", "\n"))
                        }
                    })
                };
                completion(app, result);
            });
        };
        match stat {
            Reply::Ready(result) => read(self, result),
            Reply::Pending(id) => {
                self.platform_actions.insert(id, Box::new(move |app, result| {
                    read(app, match result {
                        PlatformResult::Stat { entry, .. } => Ok(entry),
                        PlatformResult::Error { message, .. } => Err(message),
                        _ => Err("Resposta inesperada ao consultar o arquivo.".into()),
                    });
                }));
            }
        }
    }

    fn update_replacement_editor(&mut self, path: PathBuf, original: String, text: String) -> bool {
        if self.scripts.iter().any(|script| script.path.as_ref() == Some(&path)) {
            self.open_file(path.clone());
        } else {
            self.apply_opened_text(path.clone(), original);
        }
        let Some(i) = self.cur_script().filter(|&i| self.scripts[i].path.as_ref() == Some(&path)) else { return false };
        self.scripts[i].text = text;
        self.scripts[i].dirty = true;
        true
    }

    fn replace_in_search_result(&mut self, all: bool) {
        let tools = &mut self.tool_panels;
        let Some(path) = tools.selected.clone() else { return };
        let Ok(pattern) = search_pattern(&tools.query, tools.case_sensitive, tools.whole_word) else { return };
        let replacement = tools.replacement.clone();
        tools.replacing_one_file = true;
        self.read_replacement_text(path.clone(), false, move |app, result| {
            app.tool_panels.replacing_one_file = false;
            let original = match result {
                Ok(text) => text,
                Err(error) => {
                    app.toast(format!("Não foi possível ler {}: {error}", path.display()));
                    return;
                }
            };
            let text = pattern.replacen(&original, if all { 0 } else { 1 }, regex::NoExpand(&replacement));
            if text == original {
                app.toast("O texto buscado não aparece no documento.".into());
            } else {
                let text = text.into_owned();
                if app.update_replacement_editor(path, original, text) {
                    app.toast("Substituição feita no editor. Salve o arquivo para gravar.".into());
                } else {
                    app.toast("Não foi possível aplicar a substituição no editor.".into());
                }
            }
        });
    }

    fn addons_window(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui, inline: bool) {
        let mut open = true;
        let ready = self.active.as_ref().is_some_and(|k| self.status(k) == KStatus::Idle && !self.busy(k));
        let kernel = self.active.clone();
        let lang = self.active_lang();
        let tools = &mut self.tool_panels;
        let supported = lang == Lang::Julia;
        let unavailable = if !supported { Some("O gerenciamento de pacotes requer Julia.") }
            else if !ready { Some("Aguarde o kernel Julia ficar disponível.") } else { None };
        let mut refresh = false;
        let mut request = None;
        tool_panel(ui, inline, "add_ons", "Add-Ons", &mut open, &mut tools.placement, false, |ui| {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 90.0).max(80.0);
                let filter = dialog_field(ui, &mut tools.package_filter, |value| egui::TextEdit::singleline(value)
                    .desired_width(width).background_color(crate::theme::panel_head()).hint_text("Search add-ons"));
                initial_focus(&filter);
                refresh = dialog_button(ui, "Refresh", unavailable).clicked();
            });
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 82.0).max(80.0);
                let field = dialog_field(ui, &mut tools.package_name, |value| egui::TextEdit::singleline(value).desired_width(width).hint_text("Nome do pacote"));
                let name = tools.package_name.trim();
                let reason = unavailable.or(lang.package_command(name, true).is_none().then_some("Informe um nome de pacote válido."));
                let enter = field_entered(&field);
                if enter && reason.is_some() { field.request_focus(); }
                if dialog_button(ui, "Install…", reason).clicked() || (reason.is_none() && enter) {
                    request = Some((name.to_owned(), true));
                }
            });
            ui.separator();
            ui.label(RichText::new(format!("Installed · {}", lang.name())).strong());
            let query = tools.package_filter.to_lowercase();
            match (&tools.packages, supported && tools.package_kernel == kernel) {
                (Some(Ok(packages)), true) => {
                    egui::ScrollArea::vertical().max_height(450.0).show(ui, |ui| {
                        for package in packages.iter().filter(|p| p.to_lowercase().contains(&query)) {
                            ui.horizontal(|ui| {
                                let width = (ui.available_width() - 76.0).max(70.0);
                                ui.add_sized([width, 20.0], egui::Label::new(package).truncate().sense(Sense::click())).context_menu(|ui| {
                                    copy_menu_item(ui, "Copiar pacote", package);
                                });
                                if let Some(name) = package.split_whitespace().next() {
                                    if dialog_button(ui, "Remove…", unavailable.or(lang.package_command(name, false).is_none().then_some("Nome de pacote inválido."))).clicked() {
                                        request = Some((name.to_owned(), false));
                                    }
                                }
                            });
                        }
                    });
                }
                (Some(Err(error)), true) => { ui.label(error); }
                (None, true) if kernel.is_some() => { ui.spinner(); }
                _ if !supported || !ready => { ui.label("Inicie um kernel Julia."); }
                _ => {}
            }
            ui.collapsing("Recommended for You", |ui| {
                let suggestions: &[&str] = match lang {
                    Lang::Julia => &["DataFrames", "CSV", "Plots", "StatsBase"],
                    _ => &[],
                };
                for name in suggestions.iter().filter(|name| name.to_lowercase().contains(&query)) {
                    if dialog_button(ui, *name, unavailable).on_hover_text("Selecionar pacote para instalação").clicked() {
                        tools.package_name = (*name).to_owned();
                    }
                }
            });
        });
        tools.addons_open = open;
        if let (Some(kernel), Some((name, install))) = (&kernel, request) {
            tools.package_pending = Some((kernel.clone(), name, install));
        }
        if let Some(kernel) = kernel.filter(|_| ready && supported && open) {
            if refresh || tools.package_kernel.as_deref() != Some(kernel.as_str()) {
                tools.package_kernel = Some(kernel.clone());
                tools.packages = None;
                self.bridge.packages(&kernel);
            }
        }
    }

    pub(super) fn package_confirmation(&mut self, ctx: &egui::Context) {
        let Some((kernel, name, install)) = self.tool_panels.package_pending.take() else { return };
        let mut keep = true;
        let response = egui::Modal::new(egui::Id::new("package_change")).show(ctx, |ui| {
            ui.heading(if install { "Instalar pacote?" } else { "Remover pacote?" });
            ui.label(format!("{name} · {}", self.display_name(&kernel)));
            ui.label("A operação altera o ambiente associado ao kernel. A saída aparece no console.");
            ui.horizontal(|ui| {
                let cancel = ui.button("Cancelar");
                initial_focus(&cancel);
                if cancel.clicked() { keep = false; }
                let usable = self.active.as_deref() == Some(&kernel) && self.lang_of(&kernel) == Lang::Julia
                    && self.status(&kernel) == KStatus::Idle && !self.busy(&kernel);
                if dialog_button(ui, if install { "Instalar" } else { "Remover" },
                    (!usable).then_some("O kernel Julia precisa estar ativo e disponível.")).clicked() {
                    self.actions.push(Action::ManagePackage { kernel: kernel.clone(), name: name.clone(), install });
                    keep = false;
                }
            });
        });
        if keep && !response.should_close() { self.tool_panels.package_pending = Some((kernel, name, install)); }
    }

    pub(super) fn receive_packages(&mut self, kernel: String, result: Result<Vec<String>, String>) {
        if self.tool_panels.package_kernel.as_deref() == Some(&kernel) {
            self.tool_panels.packages = Some(result);
        }
    }
}

fn tool_panel(
    ui: &mut egui::Ui, inline: bool, id: &'static str, title: &str, open: &mut bool,
    placement: &mut ToolPlacement, busy: bool, mut body: impl FnMut(&mut egui::Ui),
) {
    let ctx = ui.ctx().clone();
    let current = *placement;
    let mut contents = |ui: &mut egui::Ui, open: &mut bool| {
        let (rect, header) = widgets::panel_header_with_icon(
            ui, if id == "find_files" { Icon::Search } else { Icon::Database }, title, 24.0, false, false,
        );
        let close = egui::Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), PANEL_CLOSE_SIZE);
        let close_button = ui.add_enabled_ui(!busy, |ui| ui.put(close, egui::Button::new("×"))).inner;
        if busy {
            close_button.on_disabled_hover_text("Aguarde a operação atual.");
        } else if close_button.clicked() {
            if current.floating {
                placement.floating = false;
            } else {
                *open = false;
            }
        }
        header.context_menu(|ui| {
            let label = if current.floating { format!("Dock {title}") } else { format!("Undock {title}") };
            let reason = busy.then_some("Aguarde a operação atual.");
            if dialog_button(ui, label, reason).clicked() {
                placement.floating = !current.floating;
                ui.close();
            }
            if busy {
                dialog_button(ui, format!("Move {title}"), reason);
            } else {
                ui.menu_button(format!("Move {title}"), |ui| {
                    for (label, right) in [("Left", false), ("Right", true)] {
                        if ui.selectable_label(!current.floating && current.right == right, label).clicked() {
                            placement.right = right;
                            placement.floating = false;
                            ui.close();
                        }
                    }
                });
            }
            if !current.floating {
                if ui.button(if current.wide { "Restore Width" } else { "Widen Sidebar" }).clicked() {
                    placement.wide = !current.wide;
                    ui.close();
                }
                if dialog_button(ui, "Minimize Sidebar", busy.then_some("Aguarde a operação atual.")).clicked() {
                    *open = false;
                    ui.close();
                }
            }
            if dialog_button(ui, "Close", busy.then_some("Aguarde a operação atual.")).clicked() {
                *open = false;
                ui.close();
            }
        });
        body(ui);
    };
    if inline {
        contents(ui, open);
    } else if current.floating {
        let viewport = egui::ViewportBuilder::default().with_title(title).with_inner_size([400.0, 580.0]);
        let close_requested = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(id), viewport, |ui, class| {
            let ctx = ui.ctx().clone();
            if class == egui::ViewportClass::EmbeddedWindow {
                let mut window = true;
                let dialog = dialog_window(title.to_owned(), 400.0);
                let dialog = if busy { dialog } else { dialog.open(&mut window) };
                let mut escape = false;
                dialog.show(&ctx, |ui| {
                    escape = dialog_escape(ui);
                    contents(ui, open);
                });
                !window || escape
            } else {
                let mut escape = false;
                egui::CentralPanel::default().show(ui, |ui| {
                    escape = dialog_escape(ui);
                    contents(ui, open);
                });
                let requested = ctx.input(|input| input.viewport().close_requested());
                if busy && requested {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                requested || escape
            }
        });
        placement.close_when_idle |= close_requested;
        if placement.close_when_idle && !busy {
            placement.close_when_idle = false;
            placement.floating = false;
        }
    } else {
        let panel = if current.right { egui::Panel::right(egui::Id::new((id, true, current.wide))) } else { egui::Panel::left(egui::Id::new((id, false, current.wide))) };
        panel.resizable(true).default_size(if current.wide { 560.0 } else { 300.0 })
            .size_range(240.0..=640.0)
            .frame(egui::Frame::new().fill(crate::theme::panel()).stroke(Stroke::new(HAIRLINE, crate::theme::border())).inner_margin(PANEL_MARGIN))
            .show(ui, |ui| contents(ui, open));
    }
}

// Dimensões do desenho do painel: o que é do componente fica aqui, em pt do tema.

/// Largura de cada linha de ícone da barra lateral (desenho do componente).
const SIDEBAR_ROW_W: f32 = 30.0;
/// Altura de cada linha de ícone da barra lateral (desenho do componente).
const SIDEBAR_ROW_H: f32 = 27.0;
/// Raio dos realces das linhas da barra lateral (desenho do componente).
const SIDEBAR_RADIUS: f32 = 2.0;
/// Margem interna da barra de ícones laterais (desenho do componente).
const SIDEBAR_FRAME_MARGIN: egui::Margin = egui::Margin::symmetric(2, 4);
/// Deslocamento da faixa do grupo selecionado na barra lateral (desenho do componente).
const SIDEBAR_STRIPE_OFFSET: egui::Vec2 = vec2(1.0, 2.0);
/// Recuo do realce de hover nas linhas da barra lateral (desenho do componente).
const SIDEBAR_HOVER_INSET: f32 = 3.0;
/// Área de queda de um arrasto na barra lateral (desenho do componente).
const SIDEBAR_DROP_INSET: egui::Vec2 = vec2(1.0, 6.0);
/// Espessura do contorno do destino de um arrasto na barra lateral (desenho do componente).
const SIDEBAR_DROP_STROKE: f32 = 2.0;
/// Espessura da linha de inserção de um arrasto na barra lateral (desenho do componente).
const SIDEBAR_DROP_LINE: f32 = 3.0;
/// Lado do quadrado de um ícone de 20 pt (desenho do componente).
const ICON_SIZE: egui::Vec2 = vec2(20.0, 20.0);
/// Lado do quadrado do ícone da lupa do campo de busca (desenho do componente).
const SEARCH_ICON_SIZE: egui::Vec2 = vec2(15.0, 15.0);
/// Área do botão que recolhe a linha de substituição (desenho do componente).
const REPLACE_TOGGLE_SIZE: egui::Vec2 = vec2(12.0, 20.0);
/// Glifo da seta que recolhe a substituição, em offsets do centro (desenho do componente).
const ARROW_COLLAPSED: [egui::Vec2; 3] = [vec2(-2.0, -3.0), vec2(3.0, 0.0), vec2(-2.0, 3.0)];
/// Glifo da seta que abre a substituição, em offsets do centro (desenho do componente).
const ARROW_OPEN: [egui::Vec2; 3] = [vec2(-3.0, -2.0), vec2(3.0, -2.0), vec2(0.0, 3.0)];
/// Raio do realce do botão de filtros (desenho do componente).
const FILTER_RADIUS: f32 = 3.0;
/// Glifo do funil de filtros, em offsets do centro (desenho do componente).
const FUNNEL: [egui::Vec2; 6] = [
    vec2(-6.0, -5.0), vec2(6.0, -5.0), vec2(2.0, 0.0),
    vec2(2.0, 5.0), vec2(-2.0, 3.0), vec2(-2.0, 0.0),
];
/// Separação das colunas da grelha de filtros (desenho do componente).
const FILTER_GRID_GAP: egui::Vec2 = vec2(12.0, 7.0);
/// Margem interna do popup de filtros (desenho do componente).
const FILTER_POPUP_MARGIN: i8 = 10;
/// Espessura do traço fino dos contornos do painel (desenho do componente).
const HAIRLINE: f32 = 1.0;
/// Recuo da linha de substituição em relação à linha de busca (desenho do componente).
const REPLACE_INDENT: f32 = 16.0;
/// Separação entre a linha de busca e a lista de resultados (desenho do componente).
const RESULTS_GAP: f32 = 4.0;
/// Área do botão de fechar do cabeçalho do painel (desenho do componente).
const PANEL_CLOSE_SIZE: egui::Vec2 = vec2(20.0, 22.0);
/// Margem interna do painel flutuante e encaixado (desenho do componente).
const PANEL_MARGIN: i8 = 6;
/// Recuo esquerdo do texto nos campos do painel (desenho do componente).
const FIELD_MARGIN_LEFT: i8 = 4;
/// Recuo vertical do texto nos campos do painel (desenho do componente).
const FIELD_MARGIN_Y: i8 = 2;

const FIND_FILES_OUTLINE: Color32 = Color32::from_gray(125);

fn find_files_field(
    ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32, right_margin: i8,
) -> egui::Response {
    let margin = egui::Margin { left: FIELD_MARGIN_LEFT, right: right_margin, top: FIELD_MARGIN_Y, bottom: FIELD_MARGIN_Y };
    let response = dialog_field(ui, value, |value| egui::TextEdit::singleline(value)
        .desired_width((width - margin.sum().x).max(0.0))
        .background_color(crate::theme::sunken()).margin(margin).hint_text(hint));
    let outline = if response.has_focus() { BLUE } else { FIND_FILES_OUTLINE };
    ui.painter().rect_stroke(response.rect, 0.0, Stroke::new(HAIRLINE, outline), egui::StrokeKind::Inside);
    response
}

fn find_files_button(ui: &mut egui::Ui, label: &str, reason: Option<&str>) -> egui::Response {
    let button = egui::Button::new(label);
    let button = if reason.is_none() {
        button.fill(crate::theme::panel()).stroke(Stroke::new(HAIRLINE, FIND_FILES_OUTLINE))
    } else {
        button.stroke(Stroke::new(HAIRLINE, crate::theme::border()))
    };
    let response = ui.add_enabled(reason.is_none(), button);
    if let Some(reason) = reason {
        response.on_disabled_hover_text(reason)
    } else {
        response
    }
}

fn search_pattern(query: &str, case_sensitive: bool, whole_word: bool) -> Result<regex::Regex, regex::Error> {
    let literal = regex::escape(query);
    let pattern = if whole_word { format!(r"\b{literal}\b") } else { literal };
    regex::RegexBuilder::new(&pattern).case_insensitive(!case_sensitive).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_can_split_move_and_merge_individual_icons() {
        let mut layout = SidebarLayout::default();
        let files = SidebarItem::Panel(Panel::Files);
        let workspace = SidebarItem::Panel(Panel::Workspace);
        let history = SidebarItem::Panel(Panel::History);
        let find = SidebarItem::FindFiles;

        assert!(layout.move_item(workspace, SidebarDrop::Before(1)));
        assert_eq!(layout.groups, [vec![files], vec![workspace], vec![history], vec![SidebarItem::AddOns], vec![find]]);
        assert!(layout.move_item(find, SidebarDrop::Into(files)));
        assert_eq!(layout.groups[0], [files, find]);
        assert!(layout.move_item(workspace, SidebarDrop::Before(0)));
        assert_eq!(layout.groups[0], [workspace]);
        assert!(layout.move_item(workspace, SidebarDrop::Into(find)));
        assert_eq!(layout.groups[0], [files, find, workspace]);
        assert!(!layout.move_item(files, SidebarDrop::Into(files)));
        assert_eq!(layout.groups.iter().flatten().count(), 5);
    }
}
