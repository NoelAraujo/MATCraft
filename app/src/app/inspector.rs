// SPDX-License-Identifier: AGPL-3.0-or-later

use super::plot_browser::BrowserItem;
use crate::figure::{
    self, Annot, Colormap, Dash, Fig, FigKind, FigureRenderer, Marker, Pick, TextAlign, ORDER,
};
use egui::{Align, Color32, DragValue, Layout, Ui};
use serde::de::DeserializeOwned;

const BACKEND: &str = "O renderizador atual não aplica esta propriedade.";
const CARTESIAN: &str = "Disponível para gráficos com eixos cartesianos.";
const Z_ONLY: &str = "Disponível para gráficos tridimensionais.";
const COLOR_SCALE: &str = "Este tipo de gráfico não usa uma escala de cores.";

const NO_MODEL: &str = "O modelo de figuras do MATCraft não guarda esta propriedade.";
const FIXED: &str = "O renderizador não permite alterar; o valor mostrado é o que ele desenha.";
const READ_ONLY: &str = "Somente leitura.";
const CALLBACK: &str =
    "As figuras do MATCraft não têm callbacks: o runtime Julia/Octave não os recebe.";
const WINDOW: &str = "A janela é gerida pelo MATCraft, não pela figura.";
const PRINTING: &str = "O modelo não guarda a página; a exportação é feita pelo Export Setup.";
const SEARCH: &str = "figure_inspector_search";

pub(super) fn show(
    ui: &mut Ui,
    fig: &mut Fig,
    selected: Option<BrowserItem>,
    interactive: Option<FigureRenderer>,
    kernel_available: bool,
) -> Option<bool> {
    egui::Frame::new()
        .fill(crate::theme::header_blue())
        .inner_margin(ui.spacing().window_margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.colored_label(Color32::WHITE, "Property Inspector");
        });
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
                        catalog(ui, FIGURE, |ui, name| figure_field(ui, name, fig));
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
                        let view = AxesView::new(ui, fig, renderer);
                        for name in TEXT.split_whitespace() {
                            axes_field(ui, name, fig, renderer, &view);
                        }
                        title_italic(ui, fig, renderer);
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

/// Propriedades do eixo 0 = X, 1 = Y, 2 = Z (o tipo não é reexportado por figure).
macro_rules! axis_props {
    ($fig:expr, $axis:expr) => {
        match $axis {
            0 => &mut $fig.inspector.x_axis,
            1 => &mut $fig.inspector.y_axis,
            _ => &mut $fig.inspector.z_axis,
        }
    };
}

/// O que o desenho mostra nos eixos neste quadro: limites, escala e marcas de X, Y e Z.
struct AxesView {
    limits: [Option<[f64; 2]>; 3],
    log: [bool; 3],
    ticks: [Option<Vec<f64>>; 3],
    /// O eixo só tem valores ≤ 0: em escala log os limites são negativos.
    negative: [bool; 3],
}

impl AxesView {
    fn new(ui: &Ui, fig: &Fig, renderer: FigureRenderer) -> Self {
        let cartesian = cartesian(fig);
        let mut limits = [None; 3];
        let mut log = [false; 3];
        let mut extent = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
        let mut add = |axis: usize, value: f64| {
            if value.is_finite() {
                extent[axis] = [extent[axis][0].min(value), extent[axis][1].max(value)];
            }
        };
        if fig.kind.is_xyz() {
            for row in &fig.data.grid {
                for (axis, value) in row.iter().take(3).enumerate() {
                    value.iter().for_each(|v| add(axis, *v));
                }
            }
        } else {
            add(0, 1.0);
            add(0, fig.data.ncols() as f64);
            add(1, 1.0);
            add(1, fig.data.nrows() as f64);
            let value_axis = if fig.kind.is_3d() { 2 } else { 1 };
            fig.data
                .values()
                .into_iter()
                .for_each(|v| add(value_axis, v));
        }
        let negative = std::array::from_fn(|i| extent[i][1] <= 0.0 && extent[i][0] < 0.0);

        if fig.kind.is_3d() {
            let props = [
                &fig.inspector.x_axis,
                &fig.inspector.y_axis,
                &fig.inspector.z_axis,
            ];
            for i in 0..3 {
                log[i] = props[i].scale == model_value("log");
                limits[i] = props[i]
                    .limits
                    .or((extent[i][0] < extent[i][1]).then_some(extent[i]));
            }
        } else if cartesian {
            // O mesmo cálculo do desenho; o tamanho do retângulo não muda os limites.
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
            let map = if renderer == FigureRenderer::Rust {
                figure::interaction_layout(fig, ui.painter(), rect).map
            } else {
                None
            };
            let ([x0, x1, y0, y1], lx, ly) = map.unwrap_or_else(|| fig.limits());
            limits = [Some([x0, x1]), Some([y0, y1]), None];
            log = [lx, ly, false];
        }
        let ticks = std::array::from_fn(|i| {
            let manual = [
                &fig.inspector.x_axis,
                &fig.inspector.y_axis,
                &fig.inspector.z_axis,
            ][i]
                .ticks
                .clone();
            // Em 3D, eixos lineares automáticos não desenham marcas.
            let drawn = cartesian && (!fig.kind.is_3d() || log[i]);
            match limits[i] {
                Some(range) if drawn => Some(fig.shown_ticks(i, range, log[i])),
                _ => manual,
            }
        });
        Self {
            limits,
            log,
            ticks,
            negative,
        }
    }

    fn valid(&self, i: usize, log: bool, [lo, hi]: [f64; 2]) -> bool {
        lo.is_finite()
            && hi.is_finite()
            && lo < hi
            && (!log || if self.negative[i] { hi < 0.0 } else { lo > 0.0 })
    }
}

fn cartesian(fig: &Fig) -> bool {
    !fig.kind.is_polar() && !fig.kind.is_pie()
}

fn axes(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
    let view = AxesView::new(ui, fig, renderer);
    catalog(ui, AXES, |ui, name| {
        axes_field(ui, name, fig, renderer, &view)
    });
}

fn axes_field(ui: &mut Ui, name: &str, fig: &mut Fig, renderer: FigureRenderer, view: &AxesView) {
    let native = renderer == FigureRenderer::Rust;
    let cartesian = cartesian(fig);
    let is_3d = fig.kind.is_3d();
    let flat = cartesian && !is_3d;
    let text_backend = supported(!renderer.is_makie(), BACKEND);
    // Valor que o desenho tem de fato; fora dos eixos cartesianos 2D não há o que mostrar.
    // Um eixo 2D não tem Z: os campos Z* ficam sem valor.
    let z_field = name.starts_with('Z');
    let drawn = |value: &'static str| {
        if flat && native && !z_field {
            value
        } else {
            "—"
        }
    };
    let axis = match name.chars().next() {
        Some('X') => 0,
        Some('Y') => 1,
        _ => 2,
    };
    let axis_reason = if axis == 2 && !is_3d {
        Some(Z_ONLY)
    } else if !cartesian {
        Some(CARTESIAN)
    } else {
        supported(native, BACKEND)
    };

    match name {
        // FONT
        "FontName" => field(ui, name, text_backend, |ui| {
            if native {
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
        }),
        "FontSize" => field(ui, name, None, |ui| {
            egui::ComboBox::from_id_salt("value")
                .selected_text(number(f64::from(fig.font_size)))
                .show_ui(ui, |ui| {
                    for size in [6u8, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28] {
                        ui.selectable_value(&mut fig.font_size, f32::from(size), size.to_string());
                    }
                });
        }),
        "FontWeight" => field(ui, name, Some(FIXED), |ui| {
            let _ = ui.selectable_label(false, egui::RichText::new("B").strong());
        }),
        "FontSizeMode" => off_choice(ui, name, NO_MODEL, "—"),
        "FontAngle" => off_choice(ui, name, FIXED, "normal"),
        "LabelFontSizeMultiplier" | "TitleFontSizeMultiplier" => {
            off_text(ui, name, FIXED, if native { "1.1" } else { "—" })
        }
        "TitleFontWeight" => field(ui, name, text_backend, |ui| {
            combo(ui, &mut fig.title_bold, [(false, "normal"), (true, "bold")]);
        }),
        "TitleHorizontalAlignment" => field(ui, name, text_backend, |ui| alignment(ui, fig)),
        "SubtitleFontWeight" => off_choice(ui, name, FIXED, "normal"),
        "FontUnits" => off_choice(ui, name, FIXED, "points"),

        // TICKS
        "XTick" | "YTick" | "ZTick" => tick_field(ui, name, axis, axis_reason, fig, view),
        "XTickLabel" | "YTickLabel" | "ZTickLabel" => {
            let value = view.ticks[axis]
                .as_ref()
                .map_or_else(|| "—".to_owned(), |t| format!("{}×1 cell", t.len()));
            off_text(
                ui,
                name,
                axis_reason.unwrap_or(NO_MODEL),
                &value,
            );
        }
        "XTickMode" | "YTickMode" | "ZTickMode" => field(ui, name, axis_reason, |ui| {
            let current = view.ticks[axis].clone().unwrap_or_default();
            manual_mode(ui, &mut axis_props!(fig, axis).ticks, || current);
        }),
        "XTickLabelMode" | "YTickLabelMode" | "ZTickLabelMode" | "XTickLabelRotationMode"
        | "YTickLabelRotationMode" | "ZTickLabelRotationMode" | "TickDirMode" => {
            off_choice(ui, name, FIXED, "auto")
        }
        "TickLabelInterpreter" => off_choice(ui, name, FIXED, "none"),
        "XTickLabelRotation" | "YTickLabelRotation" | "ZTickLabelRotation" => {
            off_text(ui, name, FIXED, "0")
        }
        "XMinorTick" | "YMinorTick" | "ZMinorTick" => off_check(ui, name, FIXED, Some(false)),
        "TickDir" => off_choice(ui, name, FIXED, drawn("in")),
        "TickLength" => off_text(ui, name, FIXED, drawn("0.01,0.025")),

        // RULERS
        "XLim" | "YLim" | "ZLim" => {
            let mut next = None;
            field(ui, name, axis_reason, |ui| {
                let shown = view.limits[axis].map_or_else(|| "—".to_owned(), |v| list(&v));
                if let Some(text) = committed_text(ui, &shown) {
                    next = parse::<2>(&text);
                }
            });
            let log = view.log[axis];
            if let Some(limits) = next.filter(|v| view.valid(axis, log, *v)) {
                axis_props!(fig, axis).limits = Some(limits);
                if axis < 2 {
                    fig.view = None;
                }
            }
        }
        "XLimMode" | "YLimMode" | "ZLimMode" => field(ui, name, axis_reason, |ui| {
            let zoomed = axis < 2 && fig.view.is_some();
            let was = zoomed || axis_props!(fig, axis).limits.is_some();
            let mut manual = was;
            combo(ui, &mut manual, [(false, "auto"), (true, "manual")]);
            if manual != was {
                axis_props!(fig, axis).limits = view.limits[axis].filter(|_| manual);
                if axis < 2 {
                    fig.view = None;
                }
            }
        }),
        "XLimitMethod" | "YLimitMethod" | "ZLimitMethod" => {
            off_choice(ui, name, FIXED, drawn("tickaligned"))
        }
        "XAxis" | "YAxis" => off_text(
            ui,
            name,
            READ_ONLY,
            if cartesian { "NumericRuler" } else { "—" },
        ),
        "ZAxis" => off_text(ui, name, READ_ONLY, if is_3d { "NumericRuler" } else { "—" }),
        "XAxisLocation" => off_choice(ui, name, FIXED, drawn("bottom")),
        "YAxisLocation" => off_choice(ui, name, FIXED, drawn("left")),
        "XColor" | "YColor" | "ZColor" => {
            let reason = if axis == 2 && !is_3d {
                Some(Z_ONLY)
            } else if fig.dark {
                Some("O tema escuro usa uma cor fixa.")
            } else {
                text_backend
            };
            field(ui, name, reason, |ui| {
                color(ui, &mut fig.edge_color);
            });
        }
        "XColorMode" | "YColorMode" | "ZColorMode" => {
            off_choice(ui, name, NO_MODEL, "—")
        }
        "XDir" | "YDir" | "ZDir" => off_choice(ui, name, FIXED, drawn("normal")),
        "XScale" | "YScale" | "ZScale" => {
            let was = view.log[axis];
            let mut log = was;
            field(ui, name, axis_reason, |ui| {
                combo(ui, &mut log, [(false, "linear"), (true, "log")]);
            });
            if log != was {
                let keep = axis_props!(fig, axis)
                    .limits
                    .filter(|v| view.valid(axis, log, *v));
                let props = axis_props!(fig, axis);
                props.scale = model_value(if log { "log" } else { "linear" });
                props.limits = keep;
                if axis < 2 {
                    fig.view = None;
                }
            }
        }

        // GRIDS
        "XGrid" | "YGrid" | "ZGrid" => {
            let reason = supported(axis != 2 || is_3d, Z_ONLY)
                .or(supported(cartesian, CARTESIAN))
                .or(supported(!native || !is_3d, BACKEND));
            let value = match axis {
                0 => &mut fig.xgrid,
                1 => &mut fig.ygrid,
                _ => &mut fig.zgrid,
            };
            field(ui, name, reason, |ui| {
                ui.checkbox(value, "");
            });
        }
        "XMinorGrid" | "YMinorGrid" => {
            let reason = supported(cartesian, CARTESIAN).or(supported(!is_3d, BACKEND));
            field(ui, name, reason, |ui| {
                ui.checkbox(&mut fig.minor_grid, "")
                    .on_hover_text("Grade secundária compartilhada por X e Y.");
            });
        }
        "ZMinorGrid" => off_check(ui, name, NO_MODEL, None),
        "Layer" => off_choice(ui, name, FIXED, drawn("bottom")),
        "GridLineStyle" | "MinorGridLineStyle" => off_choice(ui, name, FIXED, drawn("-")),
        "GridLineWidth" => off_text(ui, name, FIXED, drawn("0.8")),
        "MinorGridLineWidth" => off_text(ui, name, FIXED, drawn("0.5")),
        "GridColor" | "MinorGridColor" => off_text(ui, name, NO_MODEL, "—"),
        "GridAlpha" | "MinorGridAlpha" => off_text(ui, name, NO_MODEL, "—"),
        "GridLineWidthMode" | "GridColorMode" | "GridAlphaMode" | "MinorGridLineWidthMode"
        | "MinorGridColorMode" | "MinorGridAlphaMode" => off_choice(ui, name, NO_MODEL, "—"),

        // LABELS
        "Title" | "Subtitle" | "XLabel" | "YLabel" | "ZLabel" => {
            let axis_labels = supported(cartesian && (!is_3d || !native), BACKEND);
            let (value, reason) = match name {
                "Title" => (&mut fig.title, None),
                "Subtitle" => (&mut fig.subtitle, None),
                "XLabel" => (&mut fig.xlabel, axis_labels),
                "YLabel" => (&mut fig.ylabel, axis_labels),
                _ => (&mut fig.zlabel, supported(is_3d, Z_ONLY).or(axis_labels)),
            };
            field(ui, name, reason, |ui| {
                ui.add(egui::TextEdit::singleline(value).desired_width(ui.available_width()));
            });
        }
        "Legend" => {
            let reason = supported(
                !renderer.is_makie() || figure::cairo_supports_annotation(fig.kind, Annot::Legend),
                BACKEND,
            );
            field(ui, name, reason, |ui| {
                let text = if fig.legend { "Legend" } else { "Empty" };
                ui.checkbox(&mut fig.legend, text);
            });
        }

        // MULTIPLE PLOTS
        "ColorOrder" => field(ui, name, Some(NO_MODEL), |ui| {
            ui.horizontal_wrapped(|ui| {
                for color in ORDER {
                    let size = egui::Vec2::splat(ui.spacing().icon_width);
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.painter().rect_filled(rect, 0.0, color);
                }
            });
        }),
        "LineStyleOrder" => off_text(ui, name, FIXED, "-"),
        "LineStyleCyclingMethod" => off_choice(ui, name, NO_MODEL, "—"),
        "NextSeriesIndex" => off_text(ui, name, READ_ONLY, &(fig.lines.len() + 1).to_string()),
        "ColorOrderIndex" => off_text(ui, name, FIXED, &(fig.lines.len() + 1).to_string()),
        "LineStyleOrderIndex" => off_text(ui, name, FIXED, "1"),
        "NextPlot" => off_choice(ui, name, NO_MODEL, "—"),
        "SortMethod" => off_choice(ui, name, FIXED, "childorder"),

        // COLOR AND TRANSPARENCY MAPS
        "Colormap" => colormap(ui, fig),
        "ColorScale" => off_choice(ui, name, FIXED, "linear"),
        "CLim" => {
            let values = fig.data.values();
            let range = values
                .iter()
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
                    [lo.min(*v), hi.max(*v)]
                });
            let shown = if fig.kind.plotly_colorscale() && range[0] <= range[1] {
                list(&range)
            } else {
                "—".to_owned()
            };
            off_text(ui, name, FIXED, &shown);
        }
        "CLimMode" => off_choice(ui, name, FIXED, "auto"),
        "Alphamap" | "ALim" => off_text(ui, name, NO_MODEL, "—"),
        "AlphaScale" | "ALimMode" => off_choice(ui, name, NO_MODEL, "—"),

        // BOX STYLING
        "Color" => {
            let reason = supported(cartesian && (!native || !is_3d), BACKEND);
            field(ui, name, reason, |ui| color(ui, &mut fig.axes_color));
        }
        "LineWidth" => field(ui, name, supported(native && flat, BACKEND), |ui| {
            ui.add(
                DragValue::new(&mut fig.axes_width)
                    .range(0.1..=5.0)
                    .speed(0.05),
            );
        }),
        "Box" => field(ui, name, supported(flat, BACKEND), |ui| {
            ui.checkbox(&mut fig.box_on, "");
        }),
        "BoxStyle" => off_choice(ui, name, NO_MODEL, "—"),
        "Clipping" => off_check(ui, name, FIXED, (flat && native).then_some(true)),
        "ClippingStyle" => off_choice(ui, name, FIXED, drawn("rectangle")),
        "AmbientLightColor" => off_text(ui, name, NO_MODEL, "—"),

        // POSITION
        "OuterPosition" => off_text(ui, name, FIXED, drawn("0,0,1,1")),
        "InnerPosition" | "Position" => {
            // Subtítulo, legenda ou barra de cores fora encolhem a área padrão.
            let nominal = fig.subtitle.is_empty() && !fig.legend && !fig.colorbar;
            let value = if nominal {
                drawn("0.13,0.11,0.775,0.815")
            } else {
                "—"
            };
            off_text(ui, name, FIXED, value);
        }
        "TightInset" => off_text(ui, name, READ_ONLY, "—"),
        "PositionConstraint" => off_choice(ui, name, NO_MODEL, "—"),
        "Units" => off_choice(ui, name, FIXED, drawn("normalized")),
        "DataAspectRatio" | "PlotBoxAspectRatio" => off_text(ui, name, NO_MODEL, "—"),
        "DataAspectRatioMode" | "PlotBoxAspectRatioMode" => off_choice(ui, name, FIXED, "auto"),

        // VIEWING ANGLE
        "View" => {
            if is_3d {
                let mut next = None;
                field(ui, name, None, |ui| {
                    let shown = list(&[f64::from(fig.az), f64::from(fig.el)]);
                    if let Some(text) = committed_text(ui, &shown) {
                        next = parse::<2>(&text);
                    }
                });
                if let Some([az, el]) = next {
                    fig.az = az as f32;
                    fig.el = el.clamp(-89.0, 89.0) as f32;
                }
            } else {
                off_text(ui, name, Z_ONLY, if cartesian { "0,90" } else { "—" });
            }
        }
        "Projection" => off_choice(
            ui,
            name,
            FIXED,
            if native && cartesian { "orthographic" } else { "—" },
        ),
        "CameraPosition" | "CameraTarget" | "CameraUpVector" | "CameraViewAngle" => {
            off_text(ui, name, NO_MODEL, "—")
        }
        "CameraPositionMode" | "CameraTargetMode" | "CameraUpVectorMode"
        | "CameraViewAngleMode" => off_choice(ui, name, FIXED, "auto"),

        // INTERACTIVITY, CALLBACKS, PARENT/CHILD, IDENTIFIERS
        "Parent" => off_link(ui, name, "Figure"),
        "Children" => {
            let children = vec!["Line"; fig.lines.len()].join(", ");
            off_link(ui, name, &children);
        }
        "Type" => off_text(ui, name, READ_ONLY, "'axes'"),
        "Visible" => off_check(ui, name, FIXED, Some(true)),
        _ => common_field(ui, name),
    }
}

/// Propriedades de objeto gráfico que o MATCraft não guarda, iguais em Figure e Axes.
fn common_field(ui: &mut Ui, name: &str) {
    match name {
        "ButtonDownFcn" | "CreateFcn" | "DeleteFcn" => off_text(ui, name, CALLBACK, ""),
        "BeingDeleted" => off_text(ui, name, READ_ONLY, "off"),
        "Selected" | "SelectionHighlight" | "Interruptible" | "HitTest" => {
            off_check(ui, name, NO_MODEL, None)
        }
        "ToolbarLocation" | "ToolbarLocationMode" | "BusyAction" | "PickableParts"
        | "HandleVisibility" => off_choice(ui, name, NO_MODEL, "—"),
        "CurrentPoint" => off_text(ui, name, NO_MODEL, "—"),
        "ContextMenu" => off_text(ui, name, NO_MODEL, "Empty"),
        "Tag" | "UserData" => off_text(ui, name, NO_MODEL, ""),
        _ => off_text(ui, name, NO_MODEL, "—"),
    }
}

fn figure_field(ui: &mut Ui, name: &str, fig: &mut Fig) {
    match name {
        "Theme" => field(ui, name, None, |ui| {
            combo(ui, &mut fig.dark, [(false, "light"), (true, "dark")]);
        }),
        "Color" => {
            let mut bg = fig.bg();
            field(ui, name, Some("A cor de fundo vem do tema (Theme)."), |ui| {
                color(ui, &mut bg);
            });
        }
        "Colormap" => colormap(ui, fig),
        "Position" | "InnerPosition" | "OuterPosition" => off_text(ui, name, WINDOW, "—"),
        "Units" | "WindowStyle" | "WindowState" | "MenuBar" | "ToolBar" => {
            off_choice(ui, name, WINDOW, "—")
        }
        "DockControls" | "Resize" => off_check(ui, name, WINDOW, None),
        "ThemeMode" | "NextPlot" | "Pointer" => off_choice(ui, name, NO_MODEL, "—"),
        "Clipping" => off_check(ui, name, NO_MODEL, None),
        "PaperPosition" | "PaperSize" => off_text(ui, name, PRINTING, "—"),
        "PaperPositionMode" | "PaperUnits" | "PaperOrientation" | "PaperType" => {
            off_choice(ui, name, PRINTING, "—")
        }
        "ThemeChangedFcn" | "KeyPressFcn" | "KeyReleaseFcn" | "CloseRequestFcn"
        | "SizeChangedFcn" | "WindowButtonDownFcn" | "WindowButtonMotionFcn"
        | "WindowButtonUpFcn" | "WindowKeyPressFcn" | "WindowKeyReleaseFcn"
        | "WindowScrollWheelFcn" | "ResizeFcn" => off_text(ui, name, CALLBACK, ""),
        "SelectionType" => off_choice(ui, name, NO_MODEL, "—"),
        "CurrentAxes" => off_link(ui, name, "Axes"),
        "Visible" => off_check(ui, name, WINDOW, Some(true)),
        "Parent" => off_link(ui, name, "Root"),
        "Children" => off_link(ui, name, "Axes"),
        "Number" => off_text(ui, name, READ_ONLY, &fig.number.to_string()),
        "NumberTitle" | "IntegerHandle" => off_check(ui, name, FIXED, Some(true)),
        "Name" => off_text(ui, name, NO_MODEL, ""),
        "Type" => off_text(ui, name, READ_ONLY, "'figure'"),
        _ => common_field(ui, name),
    }
}

fn off_text(ui: &mut Ui, name: &str, reason: &str, value: &str) {
    field(ui, name, Some(reason), |ui| {
        let mut value = value;
        ui.add(egui::TextEdit::singleline(&mut value).desired_width(ui.available_width()));
    });
}

fn off_choice(ui: &mut Ui, name: &str, reason: &str, value: &str) {
    field(ui, name, Some(reason), |ui| {
        egui::ComboBox::from_id_salt("value")
            .selected_text(value)
            .show_ui(ui, |_| {});
    });
}

/// `None` desenha a caixa indeterminada: o valor não existe no modelo.
fn off_check(ui: &mut Ui, name: &str, reason: &str, value: Option<bool>) {
    field(ui, name, Some(reason), |ui| {
        let mut on = value.unwrap_or(false);
        ui.add(egui::Checkbox::without_text(&mut on).indeterminate(value.is_none()));
    });
}

fn off_link(ui: &mut Ui, name: &str, value: &str) {
    field(ui, name, Some(READ_ONLY), |ui| {
        ui.add(egui::Link::new(value));
    });
}

/// `1×N double`, como no MATLAB; o clique abre a lista para editar.
fn tick_field(
    ui: &mut Ui,
    name: &str,
    axis: usize,
    reason: Option<&str>,
    fig: &mut Fig,
    view: &AxesView,
) {
    let log = view.log[axis];
    let sign = log.then_some(if view.negative[axis] { -1.0 } else { 1.0 });
    let shown = view.ticks[axis].clone();
    let mut next = None;
    field(ui, name, reason, |ui| {
        let id = ui.scope_id().with("open");
        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        let summary = shown
            .as_ref()
            .map_or_else(|| "—".to_owned(), |t| format!("1×{} double", t.len()));
        if ui.selectable_label(open, summary).clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        if open {
            let mut values = shown.clone().unwrap_or_default();
            if tick_list(ui, &mut values, sign) {
                next = Some(values);
            }
        }
    });
    if let Some(values) = next {
        axis_props!(fig, axis).ticks = Some(values);
    }
}

/// Lista editável de marcas; devolve se mudou.
fn tick_list(ui: &mut Ui, values: &mut Vec<f64>, log_sign: Option<f64>) -> bool {
    let mut changed = false;
    let mut remove = None;
    for (i, value) in values.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                let mut next = *value;
                ui.add(DragValue::new(&mut next).speed(0.1));
                if next != *value
                    && next.is_finite()
                    && log_sign.is_none_or(|sign| next * sign > 0.0)
                {
                    *value = next;
                    changed = true;
                }
                if ui.small_button("Remover").clicked() {
                    remove = Some(i);
                }
            });
        });
    }
    if let Some(i) = remove {
        values.remove(i);
        changed = true;
    }
    if ui.small_button("Adicionar marca").clicked() {
        let next = values
            .last()
            .map_or(log_sign.unwrap_or(0.0), |v| *v + log_sign.unwrap_or(1.0));
        if next.is_finite() {
            values.push(next);
            changed = true;
        }
    }
    changed
}

/// Caixa de texto que só entrega o valor ao confirmar (Enter ou saída do campo): um passo de
/// undo por edição, não um por tecla. Esc descarta.
fn committed_text(ui: &mut Ui, current: &str) -> Option<String> {
    let id = ui.scope_id().with("text");
    let buffer_id = id.with("buffer");
    let mut buffer = ui
        .data(|d| d.get_temp::<String>(buffer_id))
        .unwrap_or_else(|| current.to_owned());
    let response = ui.add(
        egui::TextEdit::singleline(&mut buffer)
            .id(id)
            .desired_width(ui.available_width()),
    );
    if response.has_focus() {
        ui.data_mut(|d| d.insert_temp(buffer_id, buffer));
        return None;
    }
    ui.data_mut(|d| d.remove::<String>(buffer_id));
    let cancelled = ui.input(|i| i.key_pressed(egui::Key::Escape));
    (response.lost_focus() && !cancelled && buffer != current).then_some(buffer)
}

/// Número como o MATLAB mostra nas caixas: até quatro casas, sem zeros sobrando.
fn number(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if value != 0.0 && (value.abs() < 5e-5 || value.abs() >= 1e7) {
        format!("{value:e}")
    } else {
        text.to_owned()
    }
}

fn list(values: &[f64]) -> String {
    values
        .iter()
        .map(|v| number(*v))
        .collect::<Vec<_>>()
        .join(",")
}

/// `1,3`, `[1 3]` ou `1; 3`.
fn parse<const N: usize>(text: &str) -> Option<[f64; N]> {
    text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '[' | ']'))
        .filter(|part| !part.is_empty())
        .map(|part| part.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()
}

/// Caixa com o RGB de 0 a 1 e, ao lado, o seletor de cor.
fn color(ui: &mut Ui, value: &mut Color32) {
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    // Da direita para a esquerda: o seletor fica na ponta e a caixa ocupa o resto.
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        let channels = [value.r(), value.g(), value.b()].map(|c| f64::from(c) / 255.0);
        let shown = channels.map(|c| format!("{c:.2}")).join(",");
        ui.color_edit_button_srgba(value);
        if let Some([r, g, b]) = committed_text(ui, &shown).and_then(|t| parse::<3>(&t)) {
            let [r, g, b] = [r, g, b].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8);
            *value = Color32::from_rgb(r, g, b);
        }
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

fn title_italic(ui: &mut Ui, fig: &mut Fig, renderer: FigureRenderer) {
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
            (TextAlign::Left, "left"),
            (TextAlign::Center, "center"),
            (TextAlign::Right, "right"),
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
        tick_list(ui, values, log_sign);
    }
}

/// Nome, aberta por padrão, campos visíveis e campos atrás de "Mais".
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

fn catalog(ui: &mut Ui, sections: &[Section], mut control: impl FnMut(&mut Ui, &str)) {
    let query = query(ui);
    let any = |names: &str| {
        names
            .split_whitespace()
            .any(|name| matches_query(name, &query))
    };
    let mut found = false;
    for &(section, open, main, more) in sections {
        let all = matches_query(section, &query);
        if !all && !any(main) && !any(more) {
            continue;
        }
        found = true;
        // Cabecalho de secao como no MATLAB: faixa cinza, seta e nome, com uma linha a
        // separar da secao seguinte. O corpo so aparece com a secao aberta.
        let id = ui.make_persistent_id(("inspector_section_open", section, !query.is_empty()));
        let mut aberta = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(open || !query.is_empty());
        let (hrect, hresp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::click());
        hresp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
        {
            let p = ui.painter();
            p.rect_filled(hrect, 0.0, egui::Color32::from_rgb(0xf2, 0xf2, 0xf2));
            p.line_segment([hrect.left_bottom(), hrect.right_bottom()], egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xd0, 0xd0, 0xd0)));
            p.line_segment([hrect.left_top(), hrect.right_top()], egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(0xe4, 0xe4, 0xe4)));
            // Triangulo desenhado (a fonte do app nao tem os glifos ▸/▾) - aberto aponta para
            // baixo, fechado para a direita.
            let c = egui::pos2(hrect.left() + 9.0, hrect.center().y);
            if aberta {
                crate::widgets::caret(p, c, crate::theme::text());
            } else {
                p.add(egui::Shape::convex_polygon(vec![c + egui::vec2(-2.0, -3.5), c + egui::vec2(-2.0, 3.5), c + egui::vec2(2.5, 0.0)], crate::theme::text(), egui::Stroke::NONE));
            }
            p.text(egui::pos2(hrect.left() + 18.0, hrect.center().y), egui::Align2::LEFT_CENTER, section, egui::FontId::proportional(11.5), crate::theme::text());
        }
        if hresp.clicked() {
            aberta = !aberta;
            ui.data_mut(|d| d.insert_temp(id, aberta));
        }
        if aberta {
            let _ = egui::ScrollArea::vertical().id_salt(("inspector_section_body", section)).max_height(360.0).show(ui, |ui| {
                // A matching section name shows all its controls. A property match
                // leaves the other rows hidden.
                ui.data_mut(|data| {
                    data.insert_temp(egui::Id::unique("inspector_section_match"), all)
                });
                for name in main.split_whitespace() {
                    control(ui, name);
                }
                if !more.is_empty() && (all || any(more)) {
                    egui::CollapsingHeader::new("Mais")
                        .id_salt((section, "more", !query.is_empty()))
                        .default_open(!query.is_empty())
                        .show(ui, |ui| {
                            for name in more.split_whitespace() {
                                control(ui, name);
                            }
                        });
                }
                ui.data_mut(|data| {
                    data.remove::<bool>(egui::Id::unique("inspector_section_match"))
                });
            });
        }
    }
    if !found {
        ui.label("Nenhuma propriedade encontrada.");
    }
}

fn supported(condition: bool, reason: &'static str) -> Option<&'static str> {
    (!condition).then_some(reason)
}

/// Uma linha: rótulo à esquerda, controle à direita. Com `reason`, a linha fica desabilitada.
fn field(ui: &mut Ui, name: &str, reason: Option<&str>, control: impl FnOnce(&mut Ui)) {
    let section_matches = ui
        .data(|data| data.get_temp::<bool>(egui::Id::unique("inspector_section_match")))
        .unwrap_or(false);
    if !section_matches && !matches_query(name, &query(ui)) {
        return;
    }
    ui.push_id(name, |ui| {
        let row = ui.add_enabled_ui(reason.is_none(), |ui| {
            ui.horizontal(|ui| {
                let size = egui::vec2(ui.available_width() * 0.5, ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_min_width(size.x);
                    ui.add(egui::Label::new(name).truncate());
                });
                ui.vertical(control);
            });
        });
        if let Some(reason) = reason {
            row.response.on_disabled_hover_text(reason);
        }
    });
}

fn manual_mode<T>(ui: &mut Ui, value: &mut Option<T>, fallback: impl FnOnce() -> T) {
    let mut manual = value.is_some();
    combo(ui, &mut manual, [(false, "auto"), (true, "manual")]);
    if manual != value.is_some() {
        *value = manual.then(fallback);
    }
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

/// Seleção de texto (título): os campos de texto e fonte que ele tem.
const TEXT: &str = "Title Subtitle XLabel YLabel ZLabel FontName FontSize TitleFontWeight TitleHorizontalAlignment";

const AXES: &[Section] = &[
    ("FONT", true, "FontName FontSize FontWeight", "FontSizeMode FontAngle LabelFontSizeMultiplier TitleFontSizeMultiplier TitleFontWeight TitleHorizontalAlignment SubtitleFontWeight FontUnits"),
    ("TICKS", true, "XTick XTickLabel YTick YTickLabel", "ZTick ZTickLabel XTickMode YTickMode ZTickMode XTickLabelMode YTickLabelMode ZTickLabelMode TickLabelInterpreter XTickLabelRotation YTickLabelRotation ZTickLabelRotation XTickLabelRotationMode YTickLabelRotationMode ZTickLabelRotationMode XMinorTick YMinorTick ZMinorTick TickDir TickDirMode TickLength"),
    ("RULERS", false, "XLim YLim ZLim XLimMode YLimMode ZLimMode XLimitMethod YLimitMethod ZLimitMethod XAxis YAxis ZAxis XAxisLocation YAxisLocation XColor YColor ZColor XColorMode YColorMode ZColorMode XDir YDir ZDir XScale YScale ZScale", ""),
    ("GRIDS", false, "XGrid YGrid ZGrid Layer GridLineStyle GridLineWidth GridLineWidthMode GridColor GridColorMode GridAlpha GridAlphaMode XMinorGrid YMinorGrid ZMinorGrid MinorGridLineStyle MinorGridLineWidth MinorGridLineWidthMode MinorGridColor MinorGridColorMode MinorGridAlpha MinorGridAlphaMode", ""),
    ("LABELS", false, "Title Subtitle XLabel YLabel ZLabel Legend", ""),
    ("MULTIPLE PLOTS", false, "ColorOrder LineStyleOrder LineStyleCyclingMethod NextSeriesIndex NextPlot SortMethod ColorOrderIndex LineStyleOrderIndex", ""),
    ("COLOR AND TRANSPARENCY MAPS", false, "Colormap ColorScale CLim CLimMode Alphamap AlphaScale ALim ALimMode", ""),
    ("BOX STYLING", false, "Color LineWidth Box BoxStyle Clipping ClippingStyle AmbientLightColor", ""),
    ("POSITION", false, "OuterPosition InnerPosition Position TightInset PositionConstraint Units DataAspectRatio DataAspectRatioMode PlotBoxAspectRatio PlotBoxAspectRatioMode", ""),
    ("VIEWING ANGLE", false, "View Projection CameraPosition CameraPositionMode CameraTarget CameraTargetMode CameraUpVector CameraUpVectorMode CameraViewAngle CameraViewAngleMode", ""),
    ("INTERACTIVITY", false, "Toolbar ToolbarLocation ToolbarLocationMode Visible CurrentPoint ContextMenu Selected SelectionHighlight", ""),
    ("CALLBACKS", false, "ButtonDownFcn CreateFcn DeleteFcn", ""),
    ("CALLBACK EXECUTION CONTROL", false, "Interruptible BusyAction PickableParts HitTest BeingDeleted", ""),
    ("PARENT/CHILD", false, "Parent Children HandleVisibility", ""),
    ("IDENTIFIERS", false, "Type Tag UserData", ""),
];

const FIGURE: &[Section] = &[
    ("WINDOW APPEARANCE", true, "Theme MenuBar ToolBar", "DockControls Color WindowStyle WindowState ThemeMode"),
    ("POSITION", true, "Position Units", "InnerPosition OuterPosition Clipping Resize"),
    ("PLOTTING", false, "Colormap Alphamap NextPlot", ""),
    ("PRINTING AND EXPORTING", false, "PaperPosition PaperPositionMode PaperSize PaperUnits PaperOrientation PaperType", ""),
    ("MOUSE POINTER", false, "Pointer PointerShapeCData PointerShapeHotSpot", ""),
    ("INTERACTIVITY", false, "CurrentAxes CurrentObject CurrentPoint CurrentCharacter Selected SelectionHighlight SelectionType ContextMenu Visible", ""),
    ("COMMON CALLBACKS", false, "ButtonDownFcn CreateFcn DeleteFcn ThemeChangedFcn", ""),
    ("KEYBOARD CALLBACKS", false, "KeyPressFcn KeyReleaseFcn", ""),
    ("WINDOW CALLBACKS", false, "CloseRequestFcn SizeChangedFcn WindowButtonDownFcn WindowButtonMotionFcn WindowButtonUpFcn WindowKeyPressFcn WindowKeyReleaseFcn WindowScrollWheelFcn ResizeFcn", ""),
    ("CALLBACK EXECUTION CONTROL", false, "Interruptible BusyAction HitTest BeingDeleted", ""),
    ("PARENT/CHILD", false, "Parent Children HandleVisibility", ""),
    ("IDENTIFIERS", false, "Name Icon Number NumberTitle IntegerHandle FileName Type Tag UserData", ""),
];

#[cfg(test)]
mod tests {
    use super::{list, number, parse, Section, AXES, FIGURE};
    use crate::figure::{Fig, FigData, FigKind, FigureRenderer};
    use super::{axes_field, figure_field, AxesView};

    fn every_name(sections: &[Section]) -> Vec<&'static str> {
        sections
            .iter()
            .flat_map(|s| s.2.split_whitespace().chain(s.3.split_whitespace()))
            .collect()
    }

    #[test]
    fn catalog_has_every_matlab_field_once() {
        for (sections, total) in [(AXES, 154), (FIGURE, 66)] {
            let names = every_name(sections);
            assert_eq!(names.len(), total);
            let unique: std::collections::HashSet<_> = names.iter().collect();
            assert_eq!(unique.len(), total);
        }
    }

    #[test]
    fn matlab_text_values_round_trip() {
        assert_eq!(list(&[1.0, 3.0]), "1,3");
        assert_eq!(number(0.13), "0.13");
        assert_eq!(number(-0.00001), "-1e-5");
        assert_eq!(parse::<2>("[1 3]"), Some([1.0, 3.0]));
        assert_eq!(parse::<2>("-1; 1"), Some([-1.0, 1.0]));
        assert_eq!(parse::<2>("1"), None);
        assert_eq!(parse::<2>("1,x"), None);
    }

    #[test]
    fn drawing_every_section_changes_nothing() {
        for kind in FigKind::ALL {
            let mut fig = Fig::new(
                1,
                "m",
                kind,
                FigData {
                    grid: (0..4)
                        .map(|r| (0..3).map(|c| Some(f64::from(r + c + 1))).collect())
                        .collect(),
                },
            );
            let before = (fig.render_inputs(), fig.inspector.clone());
            egui::__run_test_ui(|ui| {
                let view = AxesView::new(ui, &fig, FigureRenderer::Rust);
                for name in every_name(AXES) {
                    axes_field(ui, name, &mut fig, FigureRenderer::Rust, &view);
                }
                for name in every_name(FIGURE) {
                    figure_field(ui, name, &mut fig);
                }
            });
            assert!((fig.render_inputs(), fig.inspector.clone()) == before, "{kind:?}");
        }
    }
}
