// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashSet;

use crate::figure::{self, Annot, Fig, FigData, FigLayout, FigureRenderer, Pick};
use egui::{Button, RichText, Sense, Ui};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum BrowserItem {
    Figure,
    Axes,
    Series(u64),
    Text,
    Legend,
    Colorbar,
}

impl BrowserItem {
    pub(super) fn pick(self, fig: &Fig) -> Option<Pick> {
        match self {
            Self::Axes => Some(Pick::Axes),
            Self::Text => Some(Pick::Title),
            Self::Series(id) => fig
                .lines
                .iter()
                .position(|line| line.id == id)
                .map(Pick::Line),
            _ => None,
        }
    }

    fn group(self) -> &'static str {
        match self {
            Self::Figure => "Figure",
            Self::Axes => "Axes",
            Self::Series(_) => "Série (Line)",
            Self::Text => "Text",
            Self::Legend => "Legend",
            Self::Colorbar => "Colorbar",
        }
    }
}

// The headers add a vertical scope inside the enabled scope of the inspector scroll area.
fn inspector_scope(ui: &Ui, fig: &Fig) -> egui::Id {
    let child = egui::IdSalt::new("child");
    ui.scope_id()
        .with(egui::IdSalt::new(fig.number))
        .with(child) // scroll area
        .with(child) // content frame
        .with(child) // enabled scope
        .with(child) // collapsing header
}

pub(super) fn focus_inspector(ui: &Ui, fig: &Fig, key: BrowserItem) {
    let scope = inspector_scope(ui, fig);
    let header = scope.with(egui::IdSalt::new(key.group()));
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), header, true);
    state.set_open(true);
    state.store(ui.ctx());
    if matches!(key, BrowserItem::Series(_)) {
        let body = scope
            .with(egui::IdSalt::new("child"))
            .with(egui::IdSalt::new(header));
        ui.data_mut(|data| data.remove::<(Option<Pick>, usize)>(body.with("series")));
    }
}

#[derive(Clone, Default)]
pub(super) struct Objects {
    order: Vec<u64>,
    hidden: HashSet<u64>,
    deleted: HashSet<u64>,
    text_hidden: bool,
}

fn independent(fig: &Fig) -> bool {
    fig.kind.xy() || fig.kind.is_bar_like()
}

fn series_count(fig: &Fig) -> usize {
    if independent(fig) && !fig.data.is_vector() {
        fig.data.ncols()
    } else {
        1
    }
}

fn series_label(fig: &Fig, index: usize) -> String {
    fig.inspector
        .legend
        .labels
        .get(index)
        .cloned()
        .flatten()
        .unwrap_or_else(|| format!("data{}", index + 1))
}

impl Objects {
    fn columns(&self, fig: &Fig) -> Vec<usize> {
        let lines = &fig.lines[..series_count(fig).min(fig.lines.len())];
        let mut columns: Vec<_> = (0..lines.len()).collect();
        if independent(fig) && !fig.kind.is_bar_like() && !self.order.is_empty() {
            let ranks: std::collections::HashMap<_, _> = self
                .order
                .iter()
                .enumerate()
                .map(|(rank, id)| (*id, rank))
                .collect();
            columns.sort_by_key(|&i| ranks.get(&lines[i].id).copied().unwrap_or(usize::MAX));
        }
        columns.retain(|&i| !self.deleted.contains(&lines[i].id));
        columns
    }

    fn reorder(&mut self, fig: &Fig, source: u64, target: u64, after: bool) -> bool {
        if !independent(fig) || fig.kind.is_bar_like() || source == target {
            return false;
        }
        let mut order: Vec<_> = self.columns(fig).iter().map(|&i| fig.lines[i].id).collect();
        let Some(from) = order.iter().position(|&id| id == source) else {
            return false;
        };
        let Some(to) = order.iter().position(|&id| id == target) else {
            return false;
        };
        let destination = to + usize::from(after) - usize::from(from < to);
        if from == destination {
            return false;
        }
        order.remove(from);
        order.insert(destination, source);
        self.order = order;
        true
    }

    pub(super) fn project(&self, fig: &mut Fig) -> Option<Vec<usize>> {
        if fig.renderer != FigureRenderer::Rust || !fig.editable() || fig.external {
            return None;
        }
        if self.text_hidden {
            clear_text(fig);
        }
        if self.hidden.is_empty() && self.deleted.is_empty() && self.order.is_empty() {
            return None;
        }
        let mut columns = self.columns(fig);
        columns.retain(|&i| !self.hidden.contains(&fig.lines[i].id));
        if columns.iter().copied().eq(0..series_count(fig)) {
            return None;
        }
        if columns.is_empty() {
            fig.data = FigData::default();
            fig.legend = false;
        } else if independent(fig) && !fig.data.is_vector() {
            fig.data.grid = (0..fig.data.nrows())
                .map(|row| columns.iter().map(|&col| fig.data.at(row, col)).collect())
                .collect();
        }
        fig.inspector.legend.labels = columns
            .iter()
            .map(|&i| Some(series_label(fig, i)))
            .collect();
        if !columns.is_empty() {
            fig.lines = columns.iter().map(|&i| fig.lines[i].clone()).collect();
        }
        if let Some(index) = columns.iter().position(|&i| i == fig.fit_series) {
            fig.fit_series = index;
        } else {
            fig.fits.clear();
            fig.stat_lines.clear();
        }
        Some(columns)
    }
}

fn source_pick(pick: Option<Pick>, columns: Option<&[usize]>) -> Option<Pick> {
    match (pick, columns) {
        (Some(Pick::Line(index)), Some(columns)) => columns.get(index).copied().map(Pick::Line),
        _ => pick,
    }
}

pub(super) fn hit_series(
    layout: &mut FigLayout,
    pos: egui::Pos2,
    columns: Option<&[usize]>,
) -> Option<Pick> {
    if let Some(columns) = columns {
        // The painter draws the last series on top. Check it first when paths coincide.
        layout.lines.reverse();
        let hit = layout
            .line_at(pos)
            .map(|i| Pick::Line(layout.lines.len() - 1 - i));
        layout.lines.reverse();
        source_pick(hit, Some(columns))
    } else {
        layout.line_at(pos).map(Pick::Line)
    }
}

pub(super) fn drawn_pick(pick: Option<Pick>, columns: Option<&[usize]>) -> Option<Pick> {
    match (pick, columns) {
        (Some(Pick::Line(index)), Some(columns)) => {
            columns.iter().position(|&i| i == index).map(Pick::Line)
        }
        _ => pick,
    }
}

pub(super) fn source_layout(mut layout: FigLayout, columns: &[usize], count: usize) -> FigLayout {
    let drawn = std::mem::replace(&mut layout.lines, vec![Vec::new(); count]);
    for (&index, points) in columns.iter().zip(drawn) {
        layout.lines[index] = points;
    }
    layout
}

fn clear_text(fig: &mut Fig) {
    fig.title.clear();
    fig.subtitle.clear();
    fig.xlabel.clear();
    fig.ylabel.clear();
    fig.zlabel.clear();
}

pub(super) enum Action {
    Select(BrowserItem),
    Toggle(BrowserItem, bool),
    Rename(u64, String),
    Delete(BrowserItem),
    Reorder(u64, u64, bool),
}

const NO_MODEL: &str = "Figura gerada pelo código. Edite o script para alterar os objetos.";
const BACKEND: &str = "O renderizador atual não aplica esta alteração.";
const CONTAINER: &str = "Este renderizador não controla a visibilidade do contêiner separadamente.";
const PIE_LABEL: &str = "A legenda deste gráfico usa os nomes das fatias.";
const COMPOSITE_ORDER: &str = "Este gráfico é desenhado como um único objeto.";
const BAR_ORDER: &str = "A ordem das barras define sua posição no grupo ou pilha.";
const NO_DELETE: &str = "Este item faz parte da estrutura da figura.";

struct Row {
    key: BrowserItem,
    label: String,
    depth: usize,
    visible: bool,
    toggle_reason: Option<&'static str>,
    rename_reason: Option<&'static str>,
    delete_reason: Option<&'static str>,
    drag_reason: Option<&'static str>,
}

impl Row {
    fn new(
        key: BrowserItem,
        label: impl Into<String>,
        depth: usize,
        visible: bool,
        toggle_reason: Option<&'static str>,
    ) -> Self {
        Self {
            key,
            label: label.into(),
            depth,
            visible,
            toggle_reason,
            rename_reason: Some("Somente séries com rótulo na legenda podem ser renomeadas."),
            delete_reason: Some(NO_DELETE),
            drag_reason: Some(COMPOSITE_ORDER),
        }
    }
}

pub(super) fn show(
    ui: &mut Ui,
    fig: &Fig,
    objects: &Objects,
    interactive: Option<FigureRenderer>,
    selected: BrowserItem,
) -> Option<Action> {
    let read_only = fig.external || !fig.editable();
    let native = fig.renderer == FigureRenderer::Rust && interactive.is_none();
    let renderer = interactive.unwrap_or(fig.renderer);
    let live_annotations = interactive.is_none() || interactive == Some(FigureRenderer::PlotsJl);
    let mut rows = vec![Row::new(
        BrowserItem::Figure,
        fig.name(),
        0,
        true,
        Some(if read_only { NO_MODEL } else { CONTAINER }),
    )];
    if !read_only {
        rows.push(Row::new(BrowserItem::Axes, "Axes", 1, true, Some(CONTAINER)));
        let columns = if native {
            objects.columns(fig)
        } else {
            Objects::default().columns(fig)
        };
        for i in columns.iter().copied() {
            let id = fig.lines[i].id;
            let reason = (!native).then_some(BACKEND);
            let label = if independent(fig)
                || !fig.kind.is_pie()
                    && fig
                        .inspector
                        .legend
                        .labels
                        .get(i)
                        .is_some_and(Option::is_some)
            {
                series_label(fig, i)
            } else {
                fig.kind.label().to_owned()
            };
            let mut row = Row::new(
                BrowserItem::Series(id),
                label,
                2,
                reason.is_some() || !objects.hidden.contains(&id),
                reason,
            );
            row.rename_reason = reason.or_else(|| fig.kind.is_pie().then_some(PIE_LABEL));
            row.delete_reason = reason;
            row.drag_reason = reason.or_else(|| {
                if fig.kind.is_bar_like() {
                    Some(BAR_ORDER)
                } else if columns.len() <= 1 {
                    Some(COMPOSITE_ORDER)
                } else {
                    None
                }
            });
            rows.push(row);
        }
        let mut text = Row::new(
            BrowserItem::Text,
            "Text",
            2,
            !native || !objects.text_hidden,
            (!native).then_some(BACKEND),
        );
        text.delete_reason = text.toggle_reason;
        rows.push(text);
        let legend = live_annotations
            && (!renderer.is_makie() || figure::cairo_supports_annotation(fig.kind, Annot::Legend));
        rows.push(Row::new(
            BrowserItem::Legend,
            "Legend",
            2,
            fig.legend,
            (!legend).then_some(BACKEND),
        ));
        let colorbar = if renderer.is_makie() {
            figure::cairo_supports_annotation(fig.kind, Annot::Colorbar)
        } else {
            fig.kind.plotly_colorscale()
        };
        let colorbar_reason = if !live_annotations {
            Some(BACKEND)
        } else if !colorbar {
            Some("Este gráfico não oferece barra de cores no renderizador atual.")
        } else {
            None
        };
        rows.push(Row::new(
            BrowserItem::Colorbar,
            "Colorbar",
            2,
            fig.colorbar,
            colorbar_reason,
        ));
    }

    let mut action = None;
    egui::CollapsingHeader::new("Object Browser")
        .default_open(true)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("object_browser_rows")
                .max_height((ui.available_height() * 0.42).clamp(48.0, 230.0))
                .show(ui, |ui| {
                    for row in rows {
                        if let Some(event) = ui
                            .push_id((fig.number, row.key), |ui| {
                                show_row(ui, fig.number, &row, selected)
                            })
                            .inner
                        {
                            action = Some(event);
                        }
                    }
                });
        });
    action
}

fn show_row(ui: &mut Ui, number: usize, row: &Row, selected: BrowserItem) -> Option<Action> {
    let mut action = None;
    ui.horizontal(|ui| {
        ui.add_space(10.0 * row.depth as f32);
        let mut visible = row.visible;
        let toggle = ui.add_enabled(
            row.toggle_reason.is_none(),
            egui::Checkbox::without_text(&mut visible),
        );
        if let Some(reason) = row.toggle_reason {
            toggle.on_disabled_hover_text(reason);
        } else if toggle.changed() {
            action = Some(Action::Toggle(row.key, visible));
        }

        let rename = ui.scope_id().with("rename");
        if let Some((mut name, focus)) = ui.data(|data| data.get_temp::<(String, bool)>(rename)) {
            if row.rename_reason.is_none() {
                let input = ui.text_edit_singleline(&mut name);
                if focus {
                    input.request_focus();
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    ui.data_mut(|data| data.remove::<(String, bool)>(rename));
                } else if input.lost_focus()
                    || input.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    if let BrowserItem::Series(id) = row.key {
                        action = Some(Action::Rename(id, name));
                    }
                    ui.data_mut(|data| data.remove::<(String, bool)>(rename));
                } else {
                    ui.data_mut(|data| data.insert_temp(rename, (name, false)));
                }
                return;
            }
            ui.data_mut(|data| data.remove::<(String, bool)>(rename));
        }

        let mut label = RichText::new(&row.label);
        if !row.visible {
            label = label.weak();
        }
        let sense = if row.drag_reason.is_none() {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let response = ui.add_sized(
            [ui.available_width(), 19.0],
            Button::selectable(selected == row.key, (label, egui::Atom::grow()))
                .sense(sense)
                .truncate(),
        );
        if response.clicked() {
            action = Some(Action::Select(row.key));
        }
        if let BrowserItem::Series(target) = row.key {
            if row.drag_reason.is_none() {
                response.dnd_set_drag_payload((number, target));
                let after = ui
                    .input(|i| i.pointer.interact_pos())
                    .is_some_and(|p| p.y >= response.rect.center().y);
                if response
                    .dnd_hover_payload::<(usize, u64)>()
                    .is_some_and(|p| p.0 == number && p.1 != target)
                {
                    let y = if after {
                        response.rect.bottom()
                    } else {
                        response.rect.top()
                    };
                    ui.painter()
                        .hline(response.rect.x_range(), y, ui.visuals().selection.stroke);
                }
                if let Some(source) = response
                    .dnd_release_payload::<(usize, u64)>()
                    .filter(|p| p.0 == number)
                {
                    action = Some(Action::Reorder(source.1, target, after));
                }
            } else if let Some(reason) = row.drag_reason {
                response.clone().on_hover_text(reason);
            }
        }
        response.context_menu(|ui| {
            if menu_item(ui, if visible { "Hide" } else { "Show" }, row.toggle_reason) {
                action = Some(Action::Toggle(row.key, !visible));
            }
            if menu_item(ui, "Rename", row.rename_reason) {
                ui.data_mut(|data| data.insert_temp(rename, (row.label.clone(), true)));
            }
            if menu_item(ui, "Delete", row.delete_reason) {
                action = Some(Action::Delete(row.key));
            }
            if menu_item(ui, "Property Inspector", None) {
                action = Some(Action::Select(row.key));
            }
        });
    });
    action
}

fn menu_item(ui: &mut Ui, label: &str, reason: Option<&str>) -> bool {
    let response = ui.add_enabled(reason.is_none(), Button::new(label));
    if let Some(reason) = reason {
        response.on_disabled_hover_text(reason);
    } else if response.clicked() {
        ui.close();
        return true;
    }
    false
}

pub(super) fn edit(action: Action, fig: &mut Fig, objects: &mut Objects) -> bool {
    match action {
        Action::Toggle(BrowserItem::Series(id), true) => objects.hidden.remove(&id),
        Action::Toggle(BrowserItem::Series(id), false) => objects.hidden.insert(id),
        Action::Toggle(BrowserItem::Text, on) => replace(&mut objects.text_hidden, !on),
        Action::Toggle(BrowserItem::Legend, on) => replace(&mut fig.legend, on),
        Action::Toggle(BrowserItem::Colorbar, on) => replace(&mut fig.colorbar, on),
        Action::Delete(BrowserItem::Series(id)) => objects.deleted.insert(id),
        Action::Delete(BrowserItem::Text) => {
            clear_text(fig);
            objects.text_hidden = false;
            true
        }
        Action::Rename(id, name) => {
            let Some(index) = fig.lines.iter().position(|line| line.id == id) else {
                return false;
            };
            let labels = &mut fig.inspector.legend.labels;
            labels.resize_with(labels.len().max(index + 1), || None);
            let name = name.trim();
            let name = (!name.is_empty()).then(|| name.to_owned());
            replace(&mut labels[index], name)
        }
        Action::Reorder(source, target, after) => objects.reorder(fig, source, target, after),
        _ => false,
    }
}

fn replace<T: PartialEq>(slot: &mut T, value: T) -> bool {
    if *slot == value {
        return false;
    }
    *slot = value;
    true
}

#[cfg(test)]
mod tests {
    use super::{
        drawn_pick, edit, focus_inspector, inspector_scope, series_label, source_pick, Action,
        BrowserItem, Objects, Pick,
    };
    use crate::figure;
    use crate::figure::{Fig, FigData, FigKind};
    use eframe::egui::Ui;

    fn matrix() -> FigData {
        FigData {
            grid: vec![
                vec![Some(1.0), Some(2.0), Some(3.0)],
                vec![Some(4.0), Some(5.0), Some(6.0)],
            ],
        }
    }

    #[test]
    fn visibility_order_and_names_follow_stable_ids() {
        let mut fig = Fig::new(1, "matrix", FigKind::Plot, matrix());
        let [first, second, third] = std::array::from_fn(|i| fig.lines[i].id);
        let mut objects = Objects::default();
        assert!(edit(
            Action::Rename(third, "medição".into()),
            &mut fig,
            &mut objects
        ));
        assert!(edit(
            Action::Toggle(BrowserItem::Series(second), false),
            &mut fig,
            &mut objects
        ));
        assert!(edit(
            Action::Reorder(third, first, false),
            &mut fig,
            &mut objects
        ));

        let mut drawn = fig.clone();
        let columns = objects.project(&mut drawn).unwrap();
        assert_eq!(columns, [2, 0]);
        assert_eq!(
            drawn.lines.iter().map(|line| line.id).collect::<Vec<_>>(),
            [third, first]
        );
        assert_eq!(drawn.data.grid[0], [Some(3.0), Some(1.0)]);
        assert_eq!(series_label(&drawn, 0), "medição");
        assert_eq!(series_label(&drawn, 1), "data1");
        assert_eq!(
            source_pick(Some(Pick::Line(0)), Some(&columns)),
            Some(Pick::Line(2))
        );
        assert_eq!(drawn_pick(Some(Pick::Line(1)), Some(&columns)), None);
        assert_eq!(fig.data.grid, matrix().grid);

        assert!(edit(
            Action::Delete(BrowserItem::Series(third)),
            &mut fig,
            &mut objects
        ));
        fig.set_data("matrix", FigKind::Plot, matrix());
        assert_eq!(objects.columns(&fig), [0, 1]);
        assert_eq!(objects.project(&mut fig), Some(vec![0]));
        assert_eq!(fig.lines[0].id, first);
    }

    #[test]
    fn legend_selection_opens_the_existing_inspector_group() {
        let mut fig = Fig::new(1, "matrix", FigKind::Plot, matrix());
        egui::__run_test_ui(|ui| {
            let header = inspector_scope(ui, &fig).with(egui::IdSalt::new("Legend"));
            focus_inspector(ui, &fig, BrowserItem::Legend);
            super::super::inspector::show(ui, &mut fig, None, None, false);
            assert!(ui.ctx().read_response(header).is_some());
            assert!(
                egui::collapsing_header::CollapsingState::load(ui.ctx(), header)
                    .unwrap()
                    .is_open()
            );
        });
    }

    #[test]
    fn native_painter_accepts_all_objects_hidden() {
        for kind in FigKind::ALL {
            let mut fig = Fig::new(1, "matrix", kind, matrix());
            let mut objects = Objects::default();
            objects.hidden.extend(fig.lines.iter().map(|line| line.id));
            assert_eq!(
                objects.project(&mut fig),
                Some(Vec::new()),
                "{}",
                kind.label()
            );
            egui::__run_test_ui(|ui| {
                figure::paint(&fig, ui.painter(), ui.max_rect(), None);
            });
        }
    }
}
