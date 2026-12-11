// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use regex::{Regex, RegexBuilder};
use std::ops::Range;

/// Caixa de um botão de opção da busca (desenho do componente).
const OPTION_BUTTON: egui::Vec2 = egui::vec2(28.0, 22.0);
/// Recuo da linha de substituição, alinhado ao botão que a abre.
const REPLACE_INDENT: egui::Vec2 = egui::vec2(24.0, 22.0);
/// Raio do realce do botão de opção ligado.
const OPTION_RADIUS: f32 = 3.0;
/// Espessura de um traço de 1 px: contorno do realce e traços do ícone.
const HAIRLINE: f32 = 1.0;
/// Corpo do rótulo desenhado dentro do botão de opção (Aa, Ab, .*?).
const OPTION_LABEL_PT: f32 = 14.0;
/// Corpo do aviso de resultado da busca (quantos foram substituídos).
const FEEDBACK_PT: f32 = 11.0;
/// Margem interna do popup da busca.
const POPUP_MARGIN: i8 = 8;
/// Espaço entre os itens do popup da busca, mais compacto que o padrão.
const POPUP_ITEM_SPACING: egui::Vec2 = egui::vec2(4.0, 4.0);
/// Distância do popup ao topo da área do editor.
const POPUP_TOP_OFFSET: f32 = 5.0;
/// Seta do botão de expandir com a linha de substituição aberta: aponta para baixo.
const TRIANGLE_OPEN: [egui::Vec2; 3] = [egui::vec2(-4.0, -2.0), egui::vec2(4.0, -2.0), egui::vec2(0.0, 3.0)];
/// Idem com a linha fechada: aponta para a direita.
const TRIANGLE_CLOSED: [egui::Vec2; 3] = [egui::vec2(-2.0, -4.0), egui::vec2(-2.0, 4.0), egui::vec2(3.0, 0.0)];

#[derive(Default)]
pub(super) struct EditorFind {
    open: bool,
    expanded: bool,
    focus_query: bool,
    uid: Option<u64>,
    query: String,
    replacement: String,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    selection: Option<Range<usize>>,
    in_selection: bool,
    feedback: String,
}

#[derive(Clone, Copy)]
enum FindCommand {
    Search,
    Next,
    Previous,
    Replace,
    ReplaceAll,
}

enum FindOption {
    Case,
    WholeWord,
    Regex,
    Selection,
}

impl FindOption {
    fn toggle(self, ui: &mut egui::Ui, selected: &mut bool, enabled: bool) -> bool {
        let sense = if enabled { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(OPTION_BUTTON, sense);
        let changed = response.clicked();
        if changed {
            *selected = !*selected;
        }
        let painter = ui.painter();
        if enabled && (*selected || response.hovered()) {
            let fill = if *selected { crate::theme::select() } else { crate::theme::hover() };
            painter.rect(rect, OPTION_RADIUS, fill, Stroke::new(HAIRLINE, crate::theme::border()), egui::StrokeKind::Inside);
        }
        let color = if enabled { crate::theme::muted() } else { crate::theme::disabled() };
        let stroke = Stroke::new(HAIRLINE, color);
        let center = rect.center();
        let point = |x, y| center + vec2(x, y);
        let label = match self {
            Self::Case => Some(("Aa", center, "Match case")),
            Self::WholeWord => {
                painter.line(vec![point(-10.0, 0.0), point(-10.0, 5.0),
                    point(10.0, 5.0), point(10.0, 0.0)], stroke);
                Some(("Ab", point(0.0, -1.5), "Whole word"))
            }
            Self::Regex => Some((".*?", center, "Regular expression")),
            Self::Selection => {
                for (y, left, right) in [(-5.0, -5.0, 1.0), (-2.0, -5.0, 5.0),
                    (1.0, -5.0, 5.0), (4.0, -1.0, 5.0)] {
                    painter.line_segment([point(left, y), point(right, y)], stroke);
                }
                painter.line(vec![point(-2.0, -7.0), point(-8.0, -7.0), point(-8.0, -1.0)], stroke);
                painter.line(vec![point(8.0, 0.0), point(8.0, 7.0), point(2.0, 7.0)], stroke);
                None
            }
        };
        if let Some((text, anchor, tooltip)) = label {
            painter.text(anchor, Align2::CENTER_CENTER, text, FontId::proportional(OPTION_LABEL_PT), color);
            response.on_hover_text(tooltip);
        } else {
            response.on_hover_text("Search within the original selection");
        }
        changed
    }
}

impl EditorFind {
    fn query_id(&self) -> egui::Id {
        egui::Id::new(("editor_find_query", self.uid))
    }

    fn replacement_id(&self) -> egui::Id {
        egui::Id::new(("editor_find_replacement", self.uid))
    }

    pub(super) fn has_focus(&self, ctx: &egui::Context) -> bool {
        self.open && ctx.memory(|memory| {
            memory.has_focus(self.query_id()) || memory.has_focus(self.replacement_id())
        })
    }

    pub(super) fn has_query(&self) -> bool {
        !self.query.is_empty()
    }

    fn use_script(&mut self, ctx: &egui::Context, script: &Script) {
        if let Some(uid) = self.uid {
            clear_match(ctx, uid);
        }
        self.uid = Some(script.uid);
        let range = selected_bytes(script);
        self.selection = (!range.is_empty()).then_some(range);
        self.in_selection = false;
        self.feedback.clear();
    }

    fn matcher(&self) -> Result<Regex, regex::Error> {
        let pattern = if self.regex { self.query.clone() } else { regex::escape(&self.query) };
        RegexBuilder::new(&pattern).case_insensitive(!self.case_sensitive).build()
    }

    fn matches(&self, text: &str, matcher: &Regex) -> Vec<Range<usize>> {
        let scope = self.selection.as_ref().filter(|_| self.in_selection);
        let word = |ch: char| ch.is_alphanumeric() || ch == '_';
        matcher.find_iter(text).map(|m| m.range()).filter(|range| {
            !range.is_empty()
                && scope.is_none_or(|limit| range.start >= limit.start && range.end <= limit.end)
                && (!self.whole_word
                    || (!text[..range.start].chars().next_back().is_some_and(word)
                        && !text[range.end..].chars().next().is_some_and(word)))
        }).collect()
    }

    fn execute(&mut self, ctx: &egui::Context, script: &mut Script, command: FindCommand) {
        if self.uid != Some(script.uid) {
            self.use_script(ctx, script);
        }
        if !self.has_query() {
            self.feedback.clear();
            clear_match(ctx, script.uid);
            return;
        }
        let matcher = match self.matcher() {
            Ok(matcher) => matcher,
            Err(_) => {
                self.feedback = "Invalid regular expression".into();
                clear_match(ctx, script.uid);
                return;
            }
        };
        let matches = self.matches(&script.text, &matcher);
        let Some(first) = matches.first() else {
            self.feedback = "No matches".into();
            clear_match(ctx, script.uid);
            return;
        };
        let selection = selected_bytes(script);
        let next = |from| matches.iter().find(|range| range.start >= from).unwrap_or(first);
        self.feedback.clear();
        match command {
            FindCommand::Search => reveal(ctx, script, next(selection.start).clone(), self.open),
            FindCommand::Next => {
                let from = if matches.contains(&selection) { selection.end } else { selection.start };
                reveal(ctx, script, next(from).clone(), self.open);
            }
            FindCommand::Previous => {
                let previous = matches.iter().rev().find(|range| range.end <= selection.start)
                    .unwrap_or_else(|| matches.last().unwrap_or(first));
                reveal(ctx, script, previous.clone(), self.open);
            }
            FindCommand::Replace | FindCommand::ReplaceAll => {
                let all = matches!(command, FindCommand::ReplaceAll);
                let ranges = if all {
                    &matches[..]
                } else if let Some(current) = matches.iter().find(|range| **range == selection) {
                    std::slice::from_ref(current)
                } else {
                    reveal(ctx, script, next(selection.start).clone(), self.open);
                    return;
                };

                // Build the result from the original matches, so a replacement can never
                // become another match in the same Replace All operation.
                let mut replaced = String::with_capacity(script.text.len());
                let mut offset = 0;
                for range in ranges {
                    replaced.push_str(&script.text[offset..range.start]);
                    if self.regex {
                        if let Some(captures) = matcher.captures_at(&script.text, range.start) {
                            captures.expand(&self.replacement, &mut replaced);
                        }
                    } else {
                        replaced.push_str(&self.replacement);
                    }
                    offset = range.end;
                }
                let cursor = replaced.len();
                replaced.push_str(&script.text[offset..]);
                if let Some(scope) = &mut self.selection {
                    if self.in_selection {
                        scope.end = scope.end.saturating_add(replaced.len()).saturating_sub(script.text.len());
                    } else {
                        self.selection = None;
                    }
                }
                replace_document(ctx, script, replaced, cursor);
                if all {
                    self.feedback = format!("{} replaced", ranges.len());
                } else {
                    let remaining = self.matches(&script.text, &matcher);
                    if let Some(next_match) = remaining.iter().find(|range| range.start >= cursor).or_else(|| remaining.first()) {
                        reveal(ctx, script, next_match.clone(), self.open);
                    }
                }
            }
        }
        ctx.request_repaint();
    }

    fn show(&mut self, ctx: &egui::Context, bounds: egui::Rect, script: &mut Script) {
        if self.uid != Some(script.uid) {
            self.use_script(ctx, script);
        }
        let width = (bounds.width() - 12.0).clamp(1.0, 610.0);
        let field_width = (width - 330.0).max(66.0).min(width);
        let query_id = self.query_id();
        let replacement_id = self.replacement_id();
        let editor_id = egui::Id::new(("script", script.uid));
        let escape = (self.has_focus(ctx) || ctx.memory(|memory| memory.has_focus(editor_id)))
            && ctx.input(|input| input.key_pressed(Key::Escape));
        let mut command = None;
        let mut close = false;

        egui::Area::new(egui::Id::new(("editor_find", script.uid)))
            .order(egui::Order::Foreground)
            .constrain_to(bounds)
            .fixed_pos(bounds.right_top() + vec2(-width - 6.0, POPUP_TOP_OFFSET))
            .default_width(width)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .fill(Color32::from_gray(249))
                    .stroke(Stroke::new(HAIRLINE, crate::theme::border()))
                    .inner_margin(POPUP_MARGIN)
                    .show(ui, |ui| {
                        ui.set_width((width - 18.0).max(0.0));
                        ui.spacing_mut().item_spacing = POPUP_ITEM_SPACING;
                        ui.horizontal_wrapped(|ui| {
                            let expand = ui.add_sized([24.0, 22.0], egui::Button::new(""))
                                .on_hover_text("Show or hide Replace");
                            if expand.clicked() {
                                self.expanded = !self.expanded;
                            }
                            let center = expand.rect.center();
                            let triangle = if self.expanded { TRIANGLE_OPEN } else { TRIANGLE_CLOSED };
                            ui.painter().add(egui::Shape::convex_polygon(
                                triangle.map(|offset| center + offset).to_vec(), crate::theme::muted(), Stroke::NONE,
                            ));
                            ui.add_sized([55.0, 22.0], egui::Label::new("Find"));
                            let input = ui.add(egui::TextEdit::singleline(&mut self.query)
                                .id(query_id).desired_width(field_width));
                            if std::mem::take(&mut self.focus_query) {
                                input.request_focus();
                            }
                            if input.changed() {
                                command = Some(FindCommand::Search);
                            }
                            if (input.has_focus() || input.lost_focus()) && ui.input(|events| events.key_pressed(Key::Enter)) {
                                input.request_focus();
                                command = Some(if ui.input(|events| events.modifiers.shift) { FindCommand::Previous } else { FindCommand::Next });
                            }
                            let can_find = self.has_query();
                            if ui.add_enabled(can_find, egui::Button::new("‹")).on_hover_text("Previous match (Shift+F3)").clicked() {
                                command = Some(FindCommand::Previous);
                            }
                            if ui.add_enabled(can_find, egui::Button::new("›")).on_hover_text("Next match (F3)").clicked() {
                                command = Some(FindCommand::Next);
                            }
                            let case_changed = FindOption::Case.toggle(ui, &mut self.case_sensitive, true);
                            let word_changed = FindOption::WholeWord.toggle(ui, &mut self.whole_word, true);
                            let regex_changed = FindOption::Regex.toggle(ui, &mut self.regex, true);
                            let scope_changed = FindOption::Selection.toggle(ui, &mut self.in_selection, self.selection.is_some());
                            if case_changed || word_changed || regex_changed || scope_changed {
                                command = Some(FindCommand::Search);
                            }
                            close = ui.button("×").on_hover_text("Close Find (Esc)").clicked();
                        });
                        if self.expanded {
                            ui.horizontal_wrapped(|ui| {
                                ui.allocate_space(REPLACE_INDENT);
                                ui.add_sized([55.0, 22.0], egui::Label::new("Replace"));
                                let input = ui.add(egui::TextEdit::singleline(&mut self.replacement)
                                    .id(replacement_id).desired_width(field_width));
                                let enabled = self.has_query();
                                if ui.add_enabled(enabled, egui::Button::new("Replace")).clicked()
                                    || ((input.has_focus() || input.lost_focus()) && ui.input(|events| events.key_pressed(Key::Enter)))
                                {
                                    input.request_focus();
                                    command = Some(FindCommand::Replace);
                                }
                                if ui.add_enabled(enabled, egui::Button::new("Replace All")).clicked() {
                                    command = Some(FindCommand::ReplaceAll);
                                }
                            });
                        }
                        if !self.feedback.is_empty() {
                            ui.label(RichText::new(&self.feedback).size(FEEDBACK_PT).color(crate::theme::muted()));
                        }
                    });
            });

        if close || escape {
            self.open = false;
            clear_match(ctx, script.uid);
            ctx.memory_mut(|memory| memory.request_focus(editor_id));
            ctx.request_repaint();
        } else if let Some(command) = command {
            self.execute(ctx, script, command);
        }
    }
}

impl MATCraft {
    pub(super) fn open_editor_find(&mut self, ctx: &egui::Context, replace: bool, selection: bool) {
        let Some(index) = self.cur_script() else { return };
        let script = &self.scripts[index];
        let selected = selected_bytes(script);
        if selection && selected.is_empty() {
            return;
        }
        let search = &mut self.editor_find;
        if !search.open || search.uid != Some(script.uid) {
            search.use_script(ctx, script);
        }
        if !selected.is_empty() && (selection || search.query.is_empty()) {
            search.query = script.text[selected].to_owned();
            if selection {
                search.regex = false;
                search.in_selection = false;
            }
        }
        search.open = true;
        search.expanded = replace;
        search.focus_query = true;
        search.feedback.clear();
        search.execute(ctx, &mut self.scripts[index], FindCommand::Search);
        ctx.request_repaint();
    }

    pub(super) fn step_editor_find(&mut self, ctx: &egui::Context, forward: bool) {
        if let Some(index) = self.cur_script() {
            let command = if forward { FindCommand::Next } else { FindCommand::Previous };
            self.editor_find.execute(ctx, &mut self.scripts[index], command);
        }
    }

    pub(super) fn show_editor_find(&mut self, ctx: &egui::Context, bounds: egui::Rect, index: usize) {
        if self.editor_find.open && self.doc == Doc::Script(index) && bounds.width() >= 80.0 && bounds.height() >= 28.0 {
            self.editor_find.show(ctx, bounds, &mut self.scripts[index]);
        }
    }
}

fn selected_bytes(script: &Script) -> Range<usize> {
    let (a, b) = script.sel;
    editor::char_to_byte(&script.text, a.min(b))..editor::char_to_byte(&script.text, a.max(b))
}

fn clear_match(ctx: &egui::Context, uid: u64) {
    let id = egui::Id::new(("script", uid));
    ctx.data_mut(|data| data.remove::<(usize, usize)>(id.with("find_match")));
}

pub(super) fn highlight_match(job: &mut egui::text::LayoutJob, range: Range<usize>) {
    let old_sections = std::mem::take(&mut job.sections);
    for section in old_sections {
        let start = range.start.max(section.byte_range.start.0);
        let end = range.end.min(section.byte_range.end.0);
        if start >= end {
            job.sections.push(section);
            continue;
        }
        if section.byte_range.start.0 < start {
            let mut prefix = section.clone();
            prefix.byte_range.end = egui::text::ByteIndex(start);
            job.sections.push(prefix);
        }
        let mut highlight = section.clone();
        highlight.byte_range = egui::text::ByteIndex(start)..egui::text::ByteIndex(end);
        if start != section.byte_range.start.0 {
            highlight.leading_space = 0.0;
        }
        highlight.format.background = Color32::from_rgb(0xff, 0xe5, 0x99);
        job.sections.push(highlight);
        if end < section.byte_range.end.0 {
            let mut suffix = section;
            suffix.byte_range.start = egui::text::ByteIndex(end);
            suffix.leading_space = 0.0;
            job.sections.push(suffix);
        }
    }
}

fn reveal(ctx: &egui::Context, script: &mut Script, range: Range<usize>, mark: bool) {
    let start = script.text[..range.start].chars().count();
    let end = start + script.text[range].chars().count();
    script.sel = (start, end);
    set_cursor(ctx, script.uid, start, end);
    let id = egui::Id::new(("script", script.uid));
    ctx.data_mut(|data| {
        data.insert_temp(id.with("find_reveal"), ());
        if mark {
            data.insert_temp(id.with("find_match"), script.sel);
        }
    });
}

fn replace_document(ctx: &egui::Context, script: &mut Script, text: String, cursor_byte: usize) {
    let id = egui::Id::new(("script", script.uid));
    if script.text != text {
        let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
        let mut undo = state.undoer();
        let (start, end) = script.sel;
        undo.add_undo(&(CCursorRange::two(CCursor::new(start), CCursor::new(end)), script.text.clone()));
        let cursor = text[..cursor_byte].chars().count();
        undo.add_undo(&(CCursorRange::one(CCursor::new(cursor)), text.clone()));
        state.set_undoer(undo);
        state.store(ctx, id);
        script.text = text;
        script.sel = (cursor, cursor);
        script.dirty = true;
        set_cursor(ctx, script.uid, cursor, cursor);
    }
    clear_match(ctx, script.uid);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(text: &str) -> Script {
        Script {
            uid: 1, path: None, name: "example.m".into(), text: text.into(),
            lang: Lang::Matlab, dirty: false, sel: (0, 0),
        }
    }

    #[test]
    fn editor_find_wraps_and_keeps_unicode_cursor_offsets() {
        let ctx = egui::Context::default();
        let mut script = script("π: Café café CAFÉ cafétéria");
        let mut find = EditorFind { query: "café".into(), whole_word: true, ..Default::default() };
        find.execute(&ctx, &mut script, FindCommand::Search);
        assert_eq!(script.sel, (3, 7));
        find.execute(&ctx, &mut script, FindCommand::Previous);
        assert_eq!(script.sel, (13, 17));
        find.execute(&ctx, &mut script, FindCommand::Next);
        assert_eq!(script.sel, (3, 7));
        assert!(!script.dirty);
    }

    #[test]
    fn editor_find_replaces_regex_captures_only_within_the_selection() {
        let ctx = egui::Context::default();
        let mut script = script("α1 x2 x3 x4");
        script.sel = (3, 8);
        let mut find = EditorFind { query: "x([0-9])".into(), replacement: "value${1}".into(), regex: true, ..Default::default() };
        find.use_script(&ctx, &script);
        find.in_selection = true;
        find.execute(&ctx, &mut script, FindCommand::ReplaceAll);
        assert_eq!(script.text, "α1 value2 value3 x4");
        assert!(script.dirty);
        let id = egui::Id::new(("script", script.uid));
        let mut undo = egui::TextEdit::load_state(&ctx, id).unwrap().undoer();
        let cursor = CCursorRange::one(CCursor::new(script.sel.1));
        assert_eq!(undo.undo(&(cursor, script.text.clone())).unwrap().1, "α1 x2 x3 x4");
    }
}
