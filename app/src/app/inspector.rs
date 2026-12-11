// SPDX-License-Identifier: AGPL-3.0-or-later

use super::plot_browser::BrowserItem;
use crate::figure::{
    self, Annot, Colormap, Dash, Fig, FigKind, FigureRenderer, Marker, Pick, TextAlign,
};
use egui::{DragValue, Ui};
use serde::de::DeserializeOwned;

const BACKEND: &str = "O renderizador atual não aplica esta propriedade.";
const CARTESIAN: &str = "Disponível para gráficos com eixos cartesianos.";
const Z_ONLY: &str = "Disponível para gráficos tridimensionais.";
const COLOR_SCALE: &str = "Este tipo de gráfico não usa uma escala de cores.";

const NO_MODEL: &str = "Esta propriedade não está disponível no modelo de figuras.";
const SEARCH: &str = "figure_inspector_search";

pub(super) fn show(
    ui: &mut Ui,
    fig: &mut Fig,
    selected: Option<BrowserItem>,
    interactive: Option<FigureRenderer>,
    kernel_available: bool,
) -> Option<bool> {
    ui.heading("Property Inspector");
    let selected = selected.unwrap_or(BrowserItem::Figure);
    let target = match selected {
        BrowserItem::Figure => "",
        BrowserItem::Axes => " > Axes",
        BrowserItem::Series(_) => " > Axes > Line",
        BrowserItem::Text => " > Axes > Text",
        BrowserItem::Legend => " > Axes > Legend",
        BrowserItem::Colorbar => " > Axes > Colorbar",
    };
    ui.label(format!("Figure {}{target}", fig.number));
    let search_id = egui::Id::unique(SEARCH);
    let mut search = ui
        .data(|data| data.get_temp::<String>(search_id))
        .unwrap_or_default();
    ui.add(
        egui::TextEdit::singleline(&mut search)
            .hint_text("Search")
            .desired_width(ui.available_width()),
    );
    ui.data_mut(|data| data.insert_temp(search_id, search));
    ui.separator();

    let read_only = fig.external || !fig.editable();
    if read_only {
        ui.label("Figura gerada pelo código. Edite o script para alterar o gráfico.");
    }
    let renderer = interactive.unwrap_or(fig.renderer);
    let mut switch = None;
    ui.push_id(fig.number, |ui| {
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_enabled_ui(!read_only, |ui| match selected {
                    BrowserItem::Figure => {
                        catalog(ui, FIGURE, |ui, section| match section {
                            "WINDOW APPEARANCE" => field(ui, "Theme", None, |ui| {
                                combo(ui, &mut fig.dark, [(false, "Light"), (true, "Dark")]);
                            }),
                            "PLOTTING" => colormap(ui, fig),
                            "IDENTIFIERS" => field(ui, "Number", None, |ui| {
                                ui.label(fig.number.to_string())
                                    .on_hover_text("Somente leitura.");
                            }),
                            _ => {}
                        });
                        if query(ui).is_empty() {
                            egui::CollapsingHeader::new("Legend").show(ui, |ui| {
                                legend(ui, fig, renderer);
                            });
                            egui::CollapsingHeader::new("Colorbar").show(ui, |ui| {
                                colorbar(ui, fig, renderer);
                            });
                        }
                        if interactive.is_none() {
                            field(ui, "Renderizador", None, |ui| {
                                ui.label(renderer.label());
                                if renderer != FigureRenderer::Rust {
                                    if ui.button("Usar Rust").clicked() {
                                        switch = Some(false);
                                    }
                                } else if ui
                                    .add_enabled(
                                        kernel_available,
                                        egui::Button::new("Usar renderizador do kernel"),
                                    )
                                    .on_disabled_hover_text(
                                        "Nenhum kernel disponível com renderizador compatível.",
                                    )
                                    .clicked()
                                {
                                    switch = Some(true);
                                }
                            });
                        }
                    }
                    BrowserItem::Axes => {
                        ui.push_id("axes_sections", |ui| axes(ui, fig, renderer));
                    }
                    BrowserItem::Series(_) => series(ui, fig, renderer, selected.pick(fig)),
                    BrowserItem::Text => {
                        labels(ui, fig, renderer);
                        font(ui, fig, renderer);
                        title_font(ui, fig, renderer);
                    }
                    BrowserItem::Legend => {
                        egui::CollapsingHeader::new("Legend")
                            .default_open(true)
                            .show(ui, |ui| {
                                legend(ui, fig, renderer);
                            });
                    }
                    BrowserItem::Colorbar => {
                        egui::CollapsingHeader::new("Colorbar")
                            .default_open(true)
                            .show(ui, |ui| {
                                colorbar(ui, fig, renderer);
                            });
                    }
                });
            });
    });
    switch
}

fn legend(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    let native = renderer == FigureRenderer::Rust;
    let legend = !renderer.is_makie() || figure::cairo_supports_annotation(fig.kind, Annot::Legend);
    field(ui, "Visible", supported(legend, BACKEND), |ui| {
        ui.checkbox(&mut fig.legend, "Mostrar legenda");
    });
    field(ui, "Location", supported(native && legend, BACKEND), |ui| {
        model_choice(
            ui,
            &mut fig.inspector.legend.location,
            [
                "northeast",
                "north",
                "northwest",
                "east",
                "west",
                "southeast",
                "south",
                "southwest",
                "northeast_outside",
                "north_outside",
                "northwest_outside",
                "east_outside",
                "west_outside",
                "southeast_outside",
                "south_outside",
                "southwest_outside",
                "best",
                "best_outside",
            ],
        );
    });
    field(
        ui,
        "Orientation",
        supported(native && legend, BACKEND),
        |ui| {
            model_choice(
                ui,
                &mut fig.inspector.legend.orientation,
                ["vertical", "horizontal"],
            );
        },
    );
    for i in 0..fig.lines.len() {
        label(
            ui,
            &mut fig.inspector.legend.labels,
            i,
            native && !fig.kind.is_pie(),
        );
    }
}

fn colorbar(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    let native = renderer == FigureRenderer::Rust;
    let colorbar = if renderer.is_makie() {
        figure::cairo_supports_annotation(fig.kind, Annot::Colorbar)
    } else {
        fig.kind.plotly_colorscale()
    };
    field(ui, "Visible", supported(colorbar, COLOR_SCALE), |ui| {
        ui.checkbox(&mut fig.colorbar, "Mostrar barra de cores");
    });
    let reason = if !colorbar {
        Some(COLOR_SCALE)
    } else {
        supported(native, BACKEND)
    };
    field(ui, "Location", reason, |ui| {
        model_choice(
            ui,
            &mut fig.inspector.colorbar.location,
            [
                "north",
                "south",
                "east",
                "west",
                "north_outside",
                "south_outside",
                "east_outside",
                "west_outside",
            ],
        );
    });
    field(ui, "Ticks", reason, |ui| {
        ticks(ui, &mut fig.inspector.colorbar.ticks, None)
    });
}

fn colormap(ui: &mut Ui, fig: &mut Fig) {
    let mapped_colors = fig.kind.plotly_colorscale() || fig.kind.is_pie();
    field(
        ui,
        "Colormap",
        supported(mapped_colors, COLOR_SCALE),
        |ui| {
            combo(ui, &mut fig.colormap, Colormap::ALL.map(|c| (c, c.label())));
        },
    );
}

fn axes(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    catalog(ui, AXES, |ui, section| match section {
        "FONT" => font(ui, fig, renderer),
        "TICKS" => axis_ranges(ui, fig, renderer, true),
        "RULERS" => {
            axis_ranges(ui, fig, renderer, false);
            let reason = if fig.dark {
                Some("O tema escuro usa uma cor fixa.")
            } else {
                supported(!renderer.is_makie(), BACKEND)
            };
            for name in ["XColor", "YColor", "ZColor"] {
                field(ui, name, reason, |ui| {
                    ui.color_edit_button_srgba(&mut fig.edge_color)
                        .on_hover_text("Cor compartilhada pelos eixos.");
                });
            }
        }
        "GRIDS" => grids(ui, fig, renderer),
        "LABELS" => {
            labels(ui, fig, renderer);
            field(
                ui,
                "Legend",
                supported(
                    !renderer.is_makie()
                        || figure::cairo_supports_annotation(fig.kind, Annot::Legend),
                    BACKEND,
                ),
                |ui| {
                    ui.checkbox(&mut fig.legend, "Mostrar legenda");
                },
            );
        }
        "COLOR AND TRANSPARENCY MAPS" => colormap(ui, fig),
        "BOX STYLING" => box_style(ui, fig, renderer),
        "VIEWING ANGLE" => view(ui, fig),
        _ => {}
    });
}

fn axis_ranges(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer, tick_section: bool) {
    let native = renderer == FigureRenderer::Rust;
    let cartesian = !fig.kind.is_polar() && !fig.kind.is_pie();
    let is_3d = fig.kind.is_3d();
    let ([x0, x1, y0, y1], log_x, log_y) = fig.auto_limits();
    // Para superfícies, X/Y são índices de coluna/linha e Z é o valor da célula.
    let mut extent = [[x0, x1], [y0, y1], [f64::INFINITY, f64::NEG_INFINITY]];
    let mut negative_y = [f64::INFINITY, f64::NEG_INFINITY];
    if fig.kind.xy() {
        for value in fig
            .data
            .grid
            .iter()
            .flatten()
            .flatten()
            .filter(|v| v.is_finite())
        {
            negative_y[0] = negative_y[0].min(*value);
            negative_y[1] = negative_y[1].max(*value);
        }
    }
    if is_3d {
        if fig.kind.is_xyz() {
            extent = std::array::from_fn(|_| [f64::INFINITY, f64::NEG_INFINITY]);
            for row in &fig.data.grid {
                for (bounds, value) in extent.iter_mut().zip(row) {
                    if let Some(v) = value.filter(|v| v.is_finite()) {
                        bounds[0] = bounds[0].min(v);
                        bounds[1] = bounds[1].max(v);
                    }
                }
            }
        } else {
            extent[0] = [1.0, fig.data.ncols() as f64];
            extent[1] = [1.0, fig.data.nrows() as f64];
            for v in fig
                .data
                .grid
                .iter()
                .flatten()
                .flatten()
                .filter(|v| v.is_finite())
            {
                extent[2][0] = extent[2][0].min(*v);
                extent[2][1] = extent[2][1].max(*v);
            }
        }
    }
    let mut reset_view = false;
    for (i, (name, axis, inherited_log)) in [
        ("X", &mut fig.inspector.x_axis, log_x),
        ("Y", &mut fig.inspector.y_axis, log_y),
        ("Z", &mut fig.inspector.z_axis, false),
    ]
    .into_iter()
    .enumerate()
    {
        ui.push_id(name, |ui| {
            let reason = if i == 2 && !is_3d {
                Some(Z_ONLY)
            } else if !cartesian {
                Some(CARTESIAN)
            } else {
                supported(native, BACKEND)
            };
            let linear = model_value("linear");
            let log = model_value("log");
            let old_scale = axis.scale;
            let old_limits = axis.limits;
            if !tick_section {
                field(ui, &format!("{name}Scale"), reason, |ui| {
                    combo(
                        ui,
                        &mut axis.scale,
                        [(None, "Do gráfico"), (linear, "Linear"), (log, "Log")],
                    );
                });
            }
            let logarithmic = axis
                .scale
                .as_ref()
                .map_or(inherited_log, |scale| Some(scale) == log.as_ref());
            let [mut lo, mut hi] = extent[i];
            if i == 1 && logarithmic && negative_y[1] <= 0.0 && negative_y[0] < 0.0 {
                [lo, hi] = negative_y;
            }
            let negative_log = logarithmic && hi <= 0.0 && lo < 0.0;
            let valid = |[min, max]: [f64; 2]| {
                min.is_finite()
                    && max.is_finite()
                    && min < max
                    && (!logarithmic || if negative_log { max < 0.0 } else { min > 0.0 })
            };
            if axis.scale != old_scale && axis.limits.is_some_and(|limits| !valid(limits)) {
                axis.limits = None;
            }
            if tick_section {
                let sign = logarithmic.then_some(if negative_log { -1.0 } else { 1.0 });
                field(ui, &format!("{name}Tick"), reason, |ui| {
                    ticks(ui, &mut axis.ticks, sign);
                });
                field(ui, &format!("{name}TickMode"), reason, |ui| {
                    manual_mode(ui, &mut axis.ticks, Vec::new);
                });
            } else {
                let fallback = if valid([lo, hi]) {
                    [lo, hi]
                } else if negative_log {
                    [lo * 2.0, lo * 0.5]
                } else if logarithmic {
                    [1.0, 10.0]
                } else {
                    [0.0, 1.0]
                };
                field(ui, &format!("{name}LimMode"), reason, |ui| {
                    manual_mode(ui, &mut axis.limits, || fallback);
                });
                field(ui, &format!("{name}Lim"), reason, |ui| {
                    if let Some(old) = axis.limits {
                        let [mut lo, mut hi] = old;
                        ui.horizontal(|ui| {
                            ui.add(DragValue::new(&mut lo).speed(0.1).prefix("Mín. "));
                            ui.add(DragValue::new(&mut hi).speed(0.1).prefix("Máx. "));
                        });
                        if valid([lo, hi]) {
                            axis.limits = Some([lo, hi]);
                        }
                    }
                });
            }
            reset_view |= i < 2 && (axis.scale != old_scale || axis.limits != old_limits);
        });
    }
    if reset_view {
        fig.view = None;
    }
}

fn manual_mode<T>(ui: &mut Ui, value: &mut Option<T>, fallback: impl FnOnce() -> T) {
    let mut manual = value.is_some();
    combo(ui, &mut manual, [(false, "Auto"), (true, "Manual")]);
    if manual != value.is_some() {
        *value = manual.then(fallback);
    }
}

fn grids(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    let is_3d = fig.kind.is_3d();
    let cartesian = !fig.kind.is_polar() && !fig.kind.is_pie();
    let reason = supported(cartesian, CARTESIAN).or(supported(
        renderer != FigureRenderer::Rust || !is_3d,
        BACKEND,
    ));
    for (name, value) in [
        ("XGrid", &mut fig.xgrid),
        ("YGrid", &mut fig.ygrid),
        ("ZGrid", &mut fig.zgrid),
        ("XMinorGrid / YMinorGrid", &mut fig.minor_grid),
    ] {
        let reason = match name {
            "ZGrid" => supported(is_3d, Z_ONLY).or(reason),
            "XMinorGrid / YMinorGrid" => supported(!is_3d, BACKEND).or(reason),
            _ => reason,
        };
        field(ui, name, reason, |ui| {
            ui.checkbox(value, "On")
                .on_hover_text(if name == "XMinorGrid / YMinorGrid" {
                    "Grade secundária compartilhada por X e Y."
                } else {
                    "Mostrar grade"
                });
        });
    }
}

fn box_style(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    let native = renderer == FigureRenderer::Rust;
    let cartesian = !fig.kind.is_polar() && !fig.kind.is_pie();
    let is_3d = fig.kind.is_3d();
    field(
        ui,
        "Color",
        supported(cartesian && (!native || !is_3d), BACKEND),
        |ui| {
            ui.color_edit_button_srgba(&mut fig.axes_color);
        },
    );
    field(
        ui,
        "LineWidth",
        supported(native && cartesian && !is_3d, BACKEND),
        |ui| {
            ui.add(
                DragValue::new(&mut fig.axes_width)
                    .range(0.1..=5.0)
                    .speed(0.05),
            );
        },
    );
    field(ui, "Box", supported(cartesian && !is_3d, BACKEND), |ui| {
        ui.checkbox(&mut fig.box_on, "Moldura");
    });
}

fn view(ui: &mut Ui, fig: &mut Fig) {
    let is_3d = fig.kind.is_3d();
    field(ui, "View", supported(is_3d, Z_ONLY), |ui| {
        ui.horizontal(|ui| {
            ui.add(
                DragValue::new(&mut fig.az)
                    .speed(1.0)
                    .suffix("°")
                    .prefix("Az. "),
            );
            ui.add(
                DragValue::new(&mut fig.el)
                    .range(-89.0..=89.0)
                    .speed(1.0)
                    .suffix("°")
                    .prefix("El. "),
            );
        });
    });
}

fn series(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer, pick: Option<Pick>) {
    let mut index = match pick {
        Some(Pick::Line(i)) => i,
        _ => 0,
    }
    .min(fig.lines.len().saturating_sub(1));
    let id = ui.scope_id().with("series");
    if let Some(state) = ui.data(|d| d.get_temp::<(Option<Pick>, usize)>(id)) {
        if state.0 == pick && state.1 < fig.lines.len() {
            index = state.1;
        }
    }
    egui::ComboBox::from_id_salt("series_index")
        .selected_text(format!("data{}", index + 1))
        .show_ui(ui, |ui| {
            for i in 0..fig.lines.len() {
                ui.selectable_value(&mut index, i, format!("data{}", i + 1));
            }
        });
    ui.data_mut(|d| d.insert_temp(id, (pick, index)));
    let Some(line) = fig.lines.get_mut(index) else {
        return;
    };
    let makie = renderer.is_makie();
    let native = renderer == FigureRenderer::Rust;
    let line_plot = fig.kind.xy() || (native && fig.kind.is_xyz());
    let stroke = line_plot
        && fig.kind != FigKind::Scatter
        && fig.kind != FigKind::Scatter3
        && (!makie
            || matches!(
                fig.kind,
                FigKind::Plot | FigKind::Semilogx | FigKind::Semilogy | FigKind::Loglog
            ));
    field(
        ui,
        "Color",
        supported(
            line_plot || (!fig.kind.cell_grid() && !fig.kind.is_pie() && index == 0),
            BACKEND,
        ),
        |ui| {
            ui.color_edit_button_srgba(&mut line.color);
        },
    );
    field(ui, "LineWidth", supported(stroke, BACKEND), |ui| {
        ui.add(
            DragValue::new(&mut line.width)
                .range(0.1..=10.0)
                .speed(0.05),
        );
    });
    field(
        ui,
        "LineStyle",
        supported(stroke && !fig.kind.is_3d(), BACKEND),
        |ui| {
            combo(ui, &mut line.dash, Dash::ALL.map(|v| (v, v.label())));
        },
    );
    field(
        ui,
        "Marker",
        supported(line_plot && !makie && !fig.kind.is_3d(), BACKEND),
        |ui| {
            combo(ui, &mut line.marker, Marker::ALL.map(|v| (v, v.label())));
        },
    );
    label(
        ui,
        &mut fig.inspector.legend.labels,
        index,
        native && fig.kind.xy(),
    );
}

fn label(ui: &mut Ui, labels: &mut Vec<Option<String>>, i: usize, enabled: bool) {
    field(
        ui,
        &format!("DisplayName · data{}", i + 1),
        supported(enabled, BACKEND),
        |ui| {
            let mut value = labels.get(i).and_then(|v| v.clone()).unwrap_or_default();
            if ui
                .add(egui::TextEdit::singleline(&mut value).hint_text("Automático"))
                .changed()
            {
                if i >= labels.len() {
                    labels.resize(i + 1, None);
                }
                labels[i] = (!value.is_empty()).then_some(value);
            }
        },
    );
}

fn labels(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    let cartesian = !fig.kind.is_polar() && !fig.kind.is_pie();
    let labels = supported(
        cartesian && (!fig.kind.is_3d() || renderer != FigureRenderer::Rust),
        BACKEND,
    );
    for (name, value, reason) in [
        ("Title", &mut fig.title, None),
        ("Subtitle", &mut fig.subtitle, None),
        ("XLabel", &mut fig.xlabel, labels),
        ("YLabel", &mut fig.ylabel, labels),
        (
            "ZLabel",
            &mut fig.zlabel,
            supported(fig.kind.is_3d(), Z_ONLY).or(labels),
        ),
    ] {
        field(ui, name, reason, |ui| {
            ui.text_edit_singleline(value);
        });
    }
}

fn font(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    field(
        ui,
        "FontName",
        supported(!renderer.is_makie(), BACKEND),
        |ui| {
            if renderer == FigureRenderer::Rust {
                combo(
                    ui,
                    &mut fig.font_name,
                    [
                        ("Helvetica".to_owned(), "Helvetica"),
                        ("Courier".to_owned(), "Courier"),
                    ],
                );
            } else {
                ui.text_edit_singleline(&mut fig.font_name);
            }
        },
    );
    field(ui, "FontSize", None, |ui| {
        ui.add(
            DragValue::new(&mut fig.font_size)
                .range(6.0..=28.0)
                .speed(0.2),
        );
    });
    field(
        ui,
        "TitleFontWeight",
        supported(!renderer.is_makie(), BACKEND),
        |ui| {
            ui.checkbox(&mut fig.title_bold, "Negrito");
        },
    );
    field(
        ui,
        "TitleHorizontalAlignment",
        supported(!renderer.is_makie(), BACKEND),
        |ui| {
            alignment(ui, fig);
        },
    );
}

fn title_font(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    field(
        ui,
        "FontAngle",
        supported(!renderer.is_makie(), BACKEND),
        |ui| {
            ui.checkbox(&mut fig.title_italic, "Itálico");
        },
    );
}

fn alignment(ui: &mut Ui, fig: &mut Fig) {
    combo(
        ui,
        &mut fig.title_align,
        [
            (TextAlign::Left, "Esquerda"),
            (TextAlign::Center, "Centro"),
            (TextAlign::Right, "Direita"),
        ],
    );
}

fn ticks(ui: &mut Ui, ticks: &mut Option<Vec<f64>>, log_sign: Option<f64>) {
    let mut manual = ticks.is_some();
    if ui
        .checkbox(&mut manual, "Manual")
        .on_hover_text("Uma lista vazia oculta as marcas.")
        .changed()
    {
        *ticks = manual.then(Vec::new);
    }
    if let Some(values) = ticks {
        let mut remove = None;
        for (i, value) in values.iter_mut().enumerate() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    let mut next = *value;
                    ui.add(DragValue::new(&mut next).speed(0.1));
                    if next.is_finite() && log_sign.is_none_or(|sign| next * sign > 0.0) {
                        *value = next;
                    }
                    if ui.small_button("Remover").clicked() {
                        remove = Some(i);
                    }
                });
            });
        }
        if let Some(i) = remove {
            values.remove(i);
        }
        if ui.small_button("Adicionar marca").clicked() {
            let next = values
                .last()
                .map_or(log_sign.unwrap_or(0.0), |v| *v + log_sign.unwrap_or(1.0));
            if next.is_finite() {
                values.push(next);
            }
        }
    }
}

type Section = (&'static str, bool, &'static str, &'static str);

fn query(ui: &Ui) -> String {
    ui.data(|data| data.get_temp::<String>(egui::Id::unique(SEARCH)))
        .unwrap_or_default()
        .trim()
        .to_lowercase()
}

fn matches_query(name: &str, query: &str) -> bool {
    name.to_lowercase().contains(query)
}

fn catalog(ui: &mut Ui, sections: &[Section], mut controls: impl FnMut(&mut Ui, &str)) {
    let query = query(ui);
    let mut found = false;
    for &(section, open, mapped, missing) in sections {
        let all = matches_query(section, &query);
        if !all
            && !mapped
                .split_whitespace()
                .chain(missing.split_whitespace())
                .any(|name| matches_query(name, &query))
        {
            continue;
        }
        found = true;
        egui::CollapsingHeader::new(section)
            .id_salt((section, !query.is_empty()))
            .default_open(open || !query.is_empty())
            .show(ui, |ui| {
                // A matching section name shows all its controls. A property match
                // leaves the other rows hidden.
                ui.data_mut(|data| {
                    data.insert_temp(egui::Id::unique("inspector_section_match"), all)
                });
                controls(ui, section);
                let (primary, more) = match section {
                    "FONT" => (
                        "FontWeight",
                        missing.strip_prefix("FontWeight ").unwrap_or(missing),
                    ),
                    "TICKS" => (
                        "XTickLabel YTickLabel",
                        missing
                            .strip_prefix("XTickLabel YTickLabel ")
                            .unwrap_or(missing),
                    ),
                    "WINDOW APPEARANCE" => (
                        "MenuBar ToolBar",
                        missing.strip_prefix("MenuBar ToolBar ").unwrap_or(missing),
                    ),
                    "POSITION" if open => (
                        "Position Units",
                        missing.strip_prefix("Position Units ").unwrap_or(missing),
                    ),
                    _ => (missing, ""),
                };
                unavailable_fields(ui, primary);
                if !more.is_empty()
                    && (all
                        || more
                            .split_whitespace()
                            .any(|name| matches_query(name, &query)))
                {
                    egui::CollapsingHeader::new("Mais")
                        .default_open(!query.is_empty())
                        .show(ui, |ui| unavailable_fields(ui, more));
                }
                ui.data_mut(|data| {
                    data.remove::<bool>(egui::Id::unique("inspector_section_match"))
                });
            });
    }
    if !found {
        ui.label("Nenhuma propriedade encontrada.");
    }
}

fn unavailable_fields(ui: &mut Ui, names: &str) {
    for name in names.split_whitespace() {
        field(ui, name, Some(NO_MODEL), |_| {});
    }
}

fn supported(condition: bool, reason: &'static str) -> Option<&'static str> {
    (!condition).then_some(reason)
}

fn field(ui: &mut Ui, name: &str, reason: Option<&str>, control: impl FnOnce(&mut Ui)) {
    let section_matches = ui
        .data(|data| data.get_temp::<bool>(egui::Id::unique("inspector_section_match")))
        .unwrap_or(false);
    if !section_matches && !matches_query(name, &query(ui)) {
        return;
    }
    ui.push_id(name, |ui| {
        if let Some(reason) = reason {
            ui.add_enabled(false, egui::Label::new(name))
                .on_disabled_hover_text(reason);
        } else {
            ui.horizontal(|ui| {
                ui.label(name);
                ui.vertical(control);
            });
        }
    });
}

// Os tipos do Inspector não são reexportados por figure. As opções usam os nomes
// do próprio formato .fig e são desserializadas no tipo do campo.
fn model_value<T: DeserializeOwned>(name: &str) -> Option<T> {
    let name = serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name);
    T::deserialize(name).ok()
}

fn model_choice<T: DeserializeOwned + PartialEq, const N: usize>(
    ui: &mut Ui,
    value: &mut T,
    choices: [&str; N],
) {
    combo(
        ui,
        value,
        choices.map(|name| (model_value(name).expect("opção do modelo"), name)),
    );
}

fn combo<'a, T: PartialEq, const N: usize>(ui: &mut Ui, value: &mut T, items: [(T, &'a str); N]) {
    let selected = items
        .iter()
        .find(|(v, _)| v == value)
        .map_or("—", |(_, s)| *s);
    egui::ComboBox::from_id_salt("value")
        .selected_text(selected)
        .show_ui(ui, |ui| {
            for (v, label) in items {
                ui.selectable_value(value, v, label);
            }
        });
}

const AXES: &[Section] = &[
    ("FONT", true, "FontName FontSize TitleFontWeight TitleHorizontalAlignment", "FontWeight FontSizeMode FontAngle LabelFontSizeMultiplier TitleFontSizeMultiplier SubtitleFontWeight FontUnits"),
    ("TICKS", true, "XTick XTickMode YTick YTickMode ZTick ZTickMode", "XTickLabel YTickLabel ZTickLabel XTickLabelMode YTickLabelMode ZTickLabelMode TickLabelInterpreter XTickLabelRotation YTickLabelRotation ZTickLabelRotation XTickLabelRotationMode YTickLabelRotationMode ZTickLabelRotationMode XMinorTick YMinorTick ZMinorTick TickDir TickDirMode TickLength"),
    ("RULERS", false, "XScale XLim XLimMode YScale YLim YLimMode ZScale ZLim ZLimMode XColor YColor ZColor", "XLimitMethod YLimitMethod ZLimitMethod XAxis YAxis ZAxis XAxisLocation YAxisLocation XColorMode YColorMode ZColorMode XDir YDir ZDir"),
    ("GRIDS", false, "XGrid YGrid ZGrid XMinorGrid YMinorGrid", "Layer GridLineStyle GridLineWidth GridLineWidthMode GridColor GridColorMode GridAlpha GridAlphaMode ZMinorGrid MinorGridLineStyle MinorGridLineWidth MinorGridLineWidthMode MinorGridColor MinorGridColorMode MinorGridAlpha MinorGridAlphaMode"),
    ("LABELS", false, "Title Subtitle XLabel YLabel ZLabel Legend", ""),
    ("MULTIPLE PLOTS", false, "", "ColorOrder LineStyleOrder LineStyleCyclingMethod NextSeriesIndex NextPlot SortMethod ColorOrderIndex LineStyleOrderIndex"),
    ("COLOR AND TRANSPARENCY MAPS", false, "Colormap", "ColorScale CLim CLimMode Alphamap AlphaScale ALim ALimMode"),
    ("BOX STYLING", false, "Color LineWidth Box", "BoxStyle Clipping ClippingStyle AmbientLightColor"),
    ("POSITION", false, "", "OuterPosition InnerPosition Position TightInset PositionConstraint Units DataAspectRatio DataAspectRatioMode PlotBoxAspectRatio PlotBoxAspectRatioMode"),
    ("VIEWING ANGLE", false, "View", "Projection CameraPosition CameraPositionMode CameraTarget CameraTargetMode CameraUpVector CameraUpVectorMode CameraViewAngle CameraViewAngleMode"),
    ("INTERACTIVITY", false, "", "Toolbar ToolbarLocation ToolbarLocationMode Visible CurrentPoint ContextMenu Selected SelectionHighlight"),
    ("CALLBACKS", false, "", "ButtonDownFcn CreateFcn DeleteFcn"),
    ("CALLBACK EXECUTION CONTROL", false, "", "Interruptible BusyAction PickableParts HitTest BeingDeleted"),
    ("PARENT/CHILD", false, "", "Parent Children HandleVisibility"),
    ("IDENTIFIERS", false, "", "Type Tag UserData"),
];

const FIGURE: &[Section] = &[
    ("WINDOW APPEARANCE", true, "Theme", "MenuBar ToolBar DockControls Color WindowStyle WindowState ThemeMode"),
    ("POSITION", true, "", "Position Units InnerPosition OuterPosition Clipping Resize"),
    ("PLOTTING", false, "Colormap", "Alphamap NextPlot"),
    ("PRINTING AND EXPORTING", false, "", "PaperPosition PaperPositionMode PaperSize PaperUnits PaperOrientation PaperType"),
    ("MOUSE POINTER", false, "", "Pointer PointerShapeCData PointerShapeHotSpot"),
    ("INTERACTIVITY", false, "", "CurrentAxes CurrentObject CurrentPoint CurrentCharacter Selected SelectionHighlight SelectionType ContextMenu Visible"),
    ("COMMON CALLBACKS", false, "", "ButtonDownFcn CreateFcn DeleteFcn ThemeChangedFcn"),
    ("KEYBOARD CALLBACKS", false, "", "KeyPressFcn KeyReleaseFcn"),
    ("WINDOW CALLBACKS", false, "", "CloseRequestFcn SizeChangedFcn WindowButtonDownFcn WindowButtonMotionFcn WindowButtonUpFcn WindowKeyPressFcn WindowKeyReleaseFcn WindowScrollWheelFcn ResizeFcn"),
    ("CALLBACK EXECUTION CONTROL", false, "", "Interruptible BusyAction HitTest BeingDeleted"),
    ("PARENT/CHILD", false, "", "Parent Children HandleVisibility"),
    ("IDENTIFIERS", false, "Number", "Name Icon NumberTitle IntegerHandle FileName Type Tag UserData"),
];
