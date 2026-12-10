use super::*;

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

struct QuickFile {
    query: String,
    focus: bool,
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
            .frame(egui::Frame::new().fill(crate::theme::bg()).inner_margin(egui::Margin::symmetric(2, 4)))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                let mut rows = Vec::new();
                let mut bounds = Vec::new();
                for group in &groups {
                    let (rect, _) = ui.allocate_exact_size(vec2(30.0, 27.0 * group.len() as f32), Sense::hover());
                    bounds.push(rect);
                    let is_visible = |item| current.as_ref().map_or_else(
                        || self.sidebar_item_visible(item), |members| members.contains(&item),
                    );
                    let selected = group.iter().any(|&item| is_visible(item));
                    if group.len() > 1 || selected {
                        let group_rect = rect.shrink2(vec2(1.0, 0.0));
                        if selected {
                            ui.painter().rect_filled(group_rect, 2.0, Color32::WHITE);
                        }
                        ui.painter().rect_stroke(group_rect, 2.0,
                            Stroke::new(1.0_f32, if selected { crate::theme::muted() } else { crate::theme::border() }), egui::StrokeKind::Inside);
                        if selected && group.len() > 1 {
                            let stripe = egui::Rect::from_min_max(group_rect.min + vec2(1.0, 2.0),
                                pos2(group_rect.left() + 3.0, group_rect.bottom() - 2.0));
                            ui.painter().rect_filled(stripe, 0.0, crate::theme::muted());
                        }
                    }
                    for (row_index, &item) in group.iter().enumerate() {
                        let row = egui::Rect::from_min_size(rect.min + vec2(0.0, 27.0 * row_index as f32), vec2(30.0, 27.0));
                        rows.push((item, row));
                        let (label, icon) = item.appearance();
                        let response = ui.interact(row, ui.id().with(item), Sense::click_and_drag());
                        if response.hovered() && dragging.is_none() {
                            ui.painter().rect_filled(row.shrink(3.0), 2.0, crate::theme::hover());
                        }
                        let color = if is_visible(item) { crate::theme::text() } else { crate::theme::muted() };
                        icons::paint(ui.painter(), egui::Rect::from_center_size(row.center() + vec2(1.0, 0.0),
                            vec2(20.0, 20.0)), icon, color);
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
                        if let Some(&(other, row)) = rows.iter().find(|(_, row)| row.shrink2(vec2(1.0, 6.0)).contains(pos)) {
                            if other != item {
                                ui.painter().rect_stroke(row.shrink(1.0), 2.0,
                                    Stroke::new(2.0_f32, BLUE), egui::StrokeKind::Inside);
                                if release { dropped = Some((item, SidebarDrop::Into(other))); }
                            }
                        } else if let Some(first) = bounds.first() {
                            let (index, y) = std::iter::once((0, first.top() - 1.0))
                                .chain(bounds.iter().enumerate().map(|(i, rect)| (i + 1, rect.bottom() + 2.0)))
                                .min_by(|(_, a), (_, b)| (pos.y - a).abs().total_cmp(&(pos.y - b).abs()))
                                .unwrap();
                            ui.painter().line_segment([pos2(first.left(), y), pos2(first.right(), y)], Stroke::new(3.0_f32, BLUE));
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
        let mut options = crate::platform::search_options(false, false, true, true, true, Vec::new());
        options.max_results = 20_000;
        let token = self.platform.search_start(&self.cwd, "", &options);
        self.tool_panels.quick = Some(QuickFile { query: String::new(), focus: true, job: SearchJob::new(token) });
    }

    pub(super) fn quick_file_window(&mut self, ctx: &egui::Context) {
        let Some(mut quick) = self.tool_panels.quick.take() else { return };
        let (done, error) = collect_search(&self.platform, &mut quick.job);
        if let Some(error) = error {
            self.toast(format!("Falha ao listar arquivos: {error}"));
        }
        if !done {
            ctx.request_repaint();
        }
        let mut open = true;
        let mut chosen = None;
        egui::Window::new("Go to File").open(&mut open).default_width(380.0).show(ctx, |ui| {
            let field = ui.add(egui::TextEdit::singleline(&mut quick.query).hint_text("Nome do arquivo"));
            if quick.focus {
                field.request_focus();
                quick.focus = false;
            }
            let query = quick.query.to_lowercase();
            let enter = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                for (i, result) in quick.job.files.iter().filter(|result| {
                    result.path.file_name().is_some_and(|name| name.to_string_lossy().to_lowercase().contains(&query))
                }).take(100).enumerate() {
                    let label = result.path.strip_prefix(&self.cwd).unwrap_or(&result.path).display().to_string();
                    if ui.add(egui::Button::new(label).truncate()).clicked() || (i == 0 && enter) {
                        chosen = Some(result.path.clone());
                    }
                }
            });
        });
        if let Some(path) = chosen {
            self.actions.push(Action::OpenFile(path));
        } else if open && !ctx.input(|input| input.key_pressed(egui::Key::Escape)) {
            self.tool_panels.quick = Some(quick);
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

    fn find_files_window(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui, inline: bool) {
        let mut open = true;
        let mut replace = None;
        let mut export_error = None;
        let mut preview = false;
        let mut browse_folder = false;
        let mut save_settings: Option<SavedSearch> = None;
        let mut load_search = false;
        let mut export_results: Option<String> = None;
        // Recolhe as partes que chegaram do servidor (ou do disco, no desktop) antes de desenhar.
        let mut search_error = None;
        {
            let platform = &self.platform;
            let tools = &mut self.tool_panels;
            if let Some(job) = tools.search.as_mut() {
                let (done, error) = collect_search(platform, job);
                search_error = error;
                if done {
                    let job = tools.search.take().expect("busca em andamento");
                    tools.results = job.finish();
                }
            }
        }
        if let Some(error) = search_error {
            self.toast(format!("Falha na busca: {error}"));
        }
        let tools = &mut self.tool_panels;
        tool_panel(ui, inline, "find_files", "Find Files", &mut open, &mut tools.placement, |ui| {
            let field_width = (ui.available_width() - 166.0).max(44.0);
            let mut start_search = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let (arrow, toggle) = ui.allocate_exact_size(vec2(12.0, 20.0), Sense::click());
                if toggle.on_hover_text("Mostrar ou recolher substituição").clicked() {
                    tools.hide_replace = !tools.hide_replace;
                }
                let center = arrow.center();
                let points = if tools.hide_replace {
                    [vec2(-2.0, -3.0), vec2(3.0, 0.0), vec2(-2.0, 3.0)]
                } else {
                    [vec2(-3.0, -2.0), vec2(3.0, -2.0), vec2(0.0, 3.0)]
                };
                ui.painter().add(egui::Shape::convex_polygon(
                    points.into_iter().map(|point| center + point).collect(), crate::theme::muted(), Stroke::NONE,
                ));
                let query = find_files_field(ui, &mut tools.query, "Find", field_width, 19);
                let ready = !tools.query.trim().is_empty() && tools.search.is_none()
                    && !(tools.exclude_filenames && tools.names_only);
                let glass = egui::Rect::from_center_size(pos2(query.rect.right() - 9.0, query.rect.center().y), vec2(15.0, 15.0));
                let search_icon = ui.interact(glass, query.id.with("search_icon"), if ready { Sense::click() } else { Sense::hover() });
                icons::paint(ui.painter(), glass, Icon::Search, crate::theme::muted());
                let search_button = find_files_button(ui, "Search", ready);
                start_search = search_icon.on_hover_text("Search").clicked()
                    || search_button.clicked()
                    || (ready && query.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                ui.toggle_value(&mut tools.case_sensitive, "Aa").on_hover_text("Diferenciar maiúsculas e minúsculas");
                ui.toggle_value(&mut tools.whole_word, "Ab").on_hover_text("Buscar palavras inteiras");
                let (rect, filter) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
                if filter.hovered() {
                    ui.painter().rect_filled(rect, 3.0, Color32::WHITE);
                }
                let center = rect.center();
                ui.painter().add(egui::Shape::closed_line(
                    [vec2(-6.0, -5.0), vec2(6.0, -5.0), vec2(2.0, 0.0), vec2(2.0, 5.0), vec2(-2.0, 3.0), vec2(-2.0, 0.0)]
                        .into_iter().map(|point| center + point).collect(),
                    Stroke::new(1.0_f32, crate::theme::text()),
                ));
                let filter = filter.on_hover_text("Filtros de busca");
                let popup = egui::Popup::menu(&filter)
                    .align(egui::RectAlign::BOTTOM_END)
                    .gap(4.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .frame(egui::Frame::popup(ui.style()).fill(Color32::WHITE)
                        .stroke(Stroke::new(1.0_f32, FIND_FILES_OUTLINE)).inner_margin(10));
                if popup.is_open() {
                    ui.painter().rect_stroke(rect, 3.0, Stroke::new(1.0_f32, BLUE), egui::StrokeKind::Inside);
                }
                popup.show(|ui| {
                    egui::Grid::new("find_files_filters").spacing(vec2(12.0, 7.0)).show(ui, |ui| {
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
                            Stroke::new(1.0_f32, FIND_FILES_OUTLINE), egui::StrokeKind::Inside);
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
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_space(16.0);
                    find_files_field(ui, &mut tools.replacement, "Replace", field_width, 4);
                    let enabled = tools.selected.is_some() && !tools.query.trim().is_empty();
                    if find_files_button(ui, "Replace", enabled).on_hover_text("Substituir a primeira ocorrência no arquivo selecionado").clicked() {
                        replace = Some(false);
                    }
                    if find_files_button(ui, "Replace All", enabled).on_hover_text("Substituir todas as ocorrências no arquivo selecionado").clicked() {
                        replace = Some(true);
                    }
                });
            }
            ui.add_space(4.0);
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
                    if ui.button("Clear").clicked() {
                        tools.results.clear();
                        tools.selected = None;
                        tools.searched = false;
                    }
                    ui.toggle_value(&mut tools.collapsed, "Collapse");
                    if ui.button("Review Replace in Files…").clicked() {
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
                    if row.clicked() {
                        tools.selected = Some(path.clone());
                    }
                    if row.double_clicked() {
                        self.actions.push(Action::OpenFile(path.clone()));
                    }
                    row.context_menu(|ui| {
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
                                if ui.add(egui::Button::new(&label).truncate()).on_hover_text(label).clicked() {
                                    self.actions.push(Action::OpenAtLine(path.clone(), *line));
                                }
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
        let tools = &self.tool_panels;
        if tools.query.trim().is_empty() { return }
        let Ok(pattern) = search_pattern(&tools.query, tools.case_sensitive, tools.whole_word) else { return };
        let mut preview = Vec::new();
        let mut budget = 16 * 1024 * 1024;
        for result in &tools.results {
            let path = &result.path;
            let original = if let Some(script) = self.scripts.iter().find(|script| script.path.as_ref() == Some(path)) {
                script.text.clone()
            } else {
                if !std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= 2 * 1024 * 1024) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(path) else { continue };
                text.replace("\r\n", "\n")
            };
            if original.len() > budget {
                self.toast("A prévia excede 16 MB. Restrinja a busca.".into());
                return;
            }
            budget -= original.len();
            let matches: Vec<_> = pattern.find_iter(&original).take(10_001).map(|matched| (matched.range(), true)).collect();
            if matches.len() > 10_000 {
                self.toast("Há mais de 10.000 ocorrências em um arquivo. Restrinja a busca.".into());
                return;
            }
            if !matches.is_empty() {
                preview.push(ReplacementFile { path: path.clone(), original, matches, replacement: tools.replacement.clone() });
            }
        }
        if preview.is_empty() {
            self.toast("Nenhuma ocorrência de texto nos arquivos da busca.".into());
        } else {
            self.tool_panels.replace_preview = Some(preview);
        }
    }

    pub(super) fn replacement_window(&mut self, ctx: &egui::Context) {
        let Some(mut files) = self.tool_panels.replace_preview.take() else { return };
        let mut open = true;
        let mut apply = false;
        egui::Window::new("Review Replace in Files").open(&mut open).default_width(550.0).show(ctx, |ui| {
            ui.label("As alterações serão abertas no editor. Revise e salve os arquivos para gravá-las.");
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                for file in &mut files {
                    ui.collapsing(format!("{} · {}", file.path.display(), file.matches.len()), |ui| {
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
                            ui.checkbox(selected, format!("{} → {}", sample, file.replacement));
                        }
                    });
                }
            });
            let total = files.iter().flat_map(|file| &file.matches).filter(|(_, selected)| *selected).count();
            apply = ui.add_enabled(total != 0, egui::Button::new(format!("Aplicar {total} ocorrência(s) no editor"))).clicked();
        });
        if apply {
            let mut changed = 0;
            let mut skipped = 0;
            for file in files {
                if !file.matches.iter().any(|(_, selected)| *selected) { continue }
                self.open_file(file.path.clone());
                let Some(i) = self.cur_script().filter(|&i| self.scripts[i].path.as_ref() == Some(&file.path)) else {
                    skipped += 1;
                    continue;
                };
                let script = &mut self.scripts[i];
                if script.text != file.original {
                    skipped += 1;
                    continue;
                }
                for (range, selected) in file.matches.into_iter().rev() {
                    if selected { script.text.replace_range(range, &file.replacement); }
                }
                if script.text != file.original {
                    script.dirty = true;
                    changed += 1;
                }
            }
            self.toast(format!("{changed} arquivo(s) alterado(s) no editor, {skipped} ignorado(s)."));
        } else if open {
            self.tool_panels.replace_preview = Some(files);
        }
    }

    fn replace_in_search_result(&mut self, all: bool) {
        let Some(path) = self.tool_panels.selected.clone() else { return };
        self.open_file(path.clone());
        let Some(i) = self.cur_script().filter(|i| self.scripts[*i].path.as_ref() == Some(&path)) else { return };
        let script = &mut self.scripts[i];
        let query = &self.tool_panels.query;
        let replacement = &self.tool_panels.replacement;
        let Ok(pattern) = search_pattern(query, self.tool_panels.case_sensitive, self.tool_panels.whole_word) else { return };
        let replacement = regex::NoExpand(replacement);
        let text = if all {
            pattern.replace_all(&script.text, replacement)
        } else {
            pattern.replace(&script.text, replacement)
        };
        if text != script.text {
            script.text = text.into_owned();
            script.dirty = true;
            self.toast("Substituição feita no editor. Salve o arquivo para gravar.".into());
        } else {
            self.toast("O texto buscado não aparece no documento.".into());
        }
    }

    fn addons_window(&mut self, _ctx: &egui::Context, ui: &mut egui::Ui, inline: bool) {
        let mut open = true;
        let ready = self.active.as_ref().is_some_and(|k| self.status(k) == KStatus::Idle && !self.busy(k));
        let kernel = self.active.clone();
        let lang = self.active_lang();
        let tools = &mut self.tool_panels;
        let supported = matches!(lang, Lang::Python | Lang::Julia | Lang::R);
        let mut refresh = false;
        let mut request = None;
        tool_panel(ui, inline, "add_ons", "Add-Ons", &mut open, &mut tools.placement, |ui| {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 90.0).max(80.0);
                ui.add(egui::TextEdit::singleline(&mut tools.package_filter)
                    .desired_width(width).background_color(crate::theme::panel_head()).hint_text("Search add-ons"));
                refresh = ui.add_enabled(ready && supported, egui::Button::new("Refresh")).clicked();
            });
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 82.0).max(80.0);
                ui.add(egui::TextEdit::singleline(&mut tools.package_name).desired_width(width).hint_text("Nome do pacote"));
                let name = tools.package_name.trim();
                if ui.add_enabled(ready && lang.package_command(name, true).is_some(), egui::Button::new("Install…")).clicked() {
                    request = Some((name.to_owned(), true));
                }
            });
            ui.separator();
            ui.label(RichText::new(format!("Installed · {}", lang.name())).strong());
            let query = tools.package_filter.to_lowercase();
            match (&tools.packages, tools.package_kernel == kernel) {
                (Some(Ok(packages)), true) => {
                    egui::ScrollArea::vertical().max_height(450.0).show(ui, |ui| {
                        for package in packages.iter().filter(|p| p.to_lowercase().contains(&query)) {
                            ui.horizontal(|ui| {
                                let width = (ui.available_width() - 76.0).max(70.0);
                                ui.add_sized([width, 20.0], egui::Label::new(package).truncate());
                                if let Some(name) = package.split_whitespace().next() {
                                    if ui.add_enabled(ready && lang.package_command(name, false).is_some(), egui::Button::new("Remove…")).clicked() {
                                        request = Some((name.to_owned(), false));
                                    }
                                }
                            });
                        }
                    });
                }
                (Some(Err(error)), true) => { ui.label(error); }
                (None, true) if kernel.is_some() => { ui.spinner(); }
                _ if !supported || !ready => { ui.label("Inicie um kernel Python, Julia ou R."); }
                _ => {}
            }
            ui.collapsing("Recommended for You", |ui| {
                let suggestions: &[&str] = match lang {
                    Lang::Python => &["numpy", "pandas", "matplotlib", "scipy"],
                    Lang::Julia => &["DataFrames", "CSV", "Plots", "StatsBase"],
                    Lang::R => &["dplyr", "readr", "ggplot2", "tidyr"],
                    Lang::Matlab | Lang::Other => &[],
                };
                for name in suggestions.iter().filter(|name| name.to_lowercase().contains(&query)) {
                    if ui.add_enabled(ready, egui::Button::new(*name)).on_hover_text("Selecionar pacote para instalação").clicked() {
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
        egui::Modal::new(egui::Id::new("package_change")).show(ctx, |ui| {
            ui.heading(if install { "Instalar pacote?" } else { "Remover pacote?" });
            ui.label(format!("{name} · {}", self.display_name(&kernel)));
            ui.label("A operação altera o ambiente associado ao kernel. A saída aparece no console.");
            ui.horizontal(|ui| {
                if ui.button("Cancelar").clicked() { keep = false; }
                if ui.button(if install { "Instalar" } else { "Remover" }).clicked() {
                    self.actions.push(Action::ManagePackage { kernel: kernel.clone(), name: name.clone(), install });
                    keep = false;
                }
            });
        });
        if keep { self.tool_panels.package_pending = Some((kernel, name, install)); }
    }

    pub(super) fn receive_packages(&mut self, kernel: String, result: Result<Vec<String>, String>) {
        if self.tool_panels.package_kernel.as_deref() == Some(&kernel) {
            self.tool_panels.packages = Some(result);
        }
    }
}

fn tool_panel(
    ui: &mut egui::Ui, inline: bool, id: &'static str, title: &str, open: &mut bool,
    placement: &mut ToolPlacement, mut body: impl FnMut(&mut egui::Ui),
) {
    let ctx = ui.ctx().clone();
    let current = *placement;
    let mut contents = |ui: &mut egui::Ui, open: &mut bool| {
        let (rect, header) = widgets::panel_header_with_icon(
            ui, if id == "find_files" { Icon::Search } else { Icon::Database }, title, 24.0, false, false,
        );
        let close = egui::Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), vec2(20.0, 22.0));
        if ui.put(close, egui::Button::new("×")).clicked() {
            if current.floating {
                placement.floating = false;
            } else {
                *open = false;
            }
        }
        header.context_menu(|ui| {
            let label = if current.floating { format!("Dock {title}") } else { format!("Undock {title}") };
            if ui.button(label).clicked() {
                placement.floating = !current.floating;
                ui.close();
            }
            ui.menu_button(format!("Move {title}"), |ui| {
                for (label, right) in [("Left", false), ("Right", true)] {
                    if ui.selectable_label(!current.floating && current.right == right, label).clicked() {
                        placement.right = right;
                        placement.floating = false;
                        ui.close();
                    }
                }
            });
            if !current.floating {
                if ui.button(if current.wide { "Restore Width" } else { "Widen Sidebar" }).clicked() {
                    placement.wide = !current.wide;
                    ui.close();
                }
                if ui.button("Minimize Sidebar").clicked() {
                    *open = false;
                    ui.close();
                }
            }
            if ui.button("Close").clicked() {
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
        let closed = ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(id), viewport, |ui, class| {
            let ctx = ui.ctx().clone();
            if class == egui::ViewportClass::EmbeddedWindow {
                let mut window = true;
                egui::Window::new(title).open(&mut window).show(&ctx, |ui| contents(ui, open));
                !window
            } else {
                egui::CentralPanel::default().show(ui, |ui| contents(ui, open));
                ctx.input(|input| input.viewport().close_requested())
            }
        });
        if closed {
            placement.floating = false;
        }
    } else {
        let panel = if current.right { egui::Panel::right(egui::Id::new((id, true, current.wide))) } else { egui::Panel::left(egui::Id::new((id, false, current.wide))) };
        panel.resizable(true).default_size(if current.wide { 560.0 } else { 300.0 })
            .size_range(240.0..=640.0)
            .frame(egui::Frame::new().fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, crate::theme::border())).inner_margin(6))
            .show(ui, |ui| contents(ui, open));
    }
}

const FIND_FILES_OUTLINE: Color32 = Color32::from_gray(125);

fn find_files_field(
    ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32, right_margin: i8,
) -> egui::Response {
    let margin = egui::Margin { left: 4, right: right_margin, top: 2, bottom: 2 };
    let response = ui.add(egui::TextEdit::singleline(value)
        .desired_width((width - margin.sum().x).max(0.0))
        .background_color(Color32::WHITE).margin(margin).hint_text(hint));
    let outline = if response.has_focus() { BLUE } else { FIND_FILES_OUTLINE };
    ui.painter().rect_stroke(response.rect, 0.0, Stroke::new(1.0_f32, outline), egui::StrokeKind::Inside);
    response
}

fn find_files_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let button = egui::Button::new(label);
    let button = if enabled {
        button.fill(Color32::WHITE).stroke(Stroke::new(1.0_f32, FIND_FILES_OUTLINE))
    } else {
        button.stroke(Stroke::new(1.0_f32, crate::theme::border()))
    };
    ui.add_enabled(enabled, button)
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
