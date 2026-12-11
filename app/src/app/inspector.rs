// SPDX-License-Identifier: AGPL-3.0-or-later

use super::plot_browser::BrowserItem;
use crate::figure::{
    self, Annot, Colormap, Dash, Fig, FigKind, FigureRenderer, Marker, Pick, TextAlign, ORDER,
};
use egui::{Align, Color32, CornerRadius, DragValue, FontId, Layout, Margin, Rect, Sense, Stroke, StrokeKind, Ui};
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
const SORT_AZ: &str = "figure_inspector_sort_az";

const SECTION_BG: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
const SECTION_HOVER: Color32 = Color32::from_rgb(0xdc, 0xdc, 0xdc);
const BODY_BG: Color32 = Color32::from_rgb(0xf5, 0xf5, 0xf5);
const BORDER_LIGHT: Color32 = Color32::from_rgb(0xc8, 0xc8, 0xc8);
const INPUT_BORDER: Color32 = Color32::from_rgb(0xa0, 0xa0, 0xa0);
const INPUT_DISABLED_BG: Color32 = Color32::from_rgb(0xeb, 0xeb, 0xeb);
const INPUT_DISABLED_BORDER: Color32 = Color32::from_rgb(0xcc, 0xcc, 0xcc);
const BUTTON_BG: Color32 = Color32::from_rgb(0xf2, 0xf2, 0xf2);
const BUTTON_ACTIVE_BG: Color32 = Color32::from_rgb(0xd6, 0xd6, 0xd6);
const LINK_BLUE: Color32 = Color32::from_rgb(0x00, 0x72, 0xbd);

// Dimensões do desenho do Inspector: bandas, campos, ícones e espaçamentos. Descrevem só o
// desenho deste componente, por isso ficam aqui como const documentada em vez de virarem
// token de papel (docs/craft-framework.md §5.4).

/// Altura das barras fixas do Inspector (título e cabeçalho de seção).
const BAR_H: f32 = 24.0;
/// Altura da barra de breadcrumb.
const CRUMB_H: f32 = 26.0;
/// Altura de um controle do Inspector (campo, lista de marcas e prévia de peso).
const CONTROL_H: f32 = 22.0;
/// Espessura de 1 px das bordas e divisórias desenhadas.
const HAIRLINE: f32 = 1.0;
/// Tamanho do texto das barras (título, breadcrumb e prévia de peso).
const BAR_FONT_PT: f32 = 12.0;
/// Tamanho das letras miúdas do botão de ordenação A-Z.
const TINY_FONT_PT: f32 = 8.5;
/// Tamanho do texto dos campos e dos cabeçalhos de seção.
const FIELD_FONT_PT: f32 = 11.5;
/// Raio das caixas de campo e das listas de marcas.
const FIELD_RADIUS: u8 = 1;
/// Raio dos botões de alternância desenhados.
const BUTTON_RADIUS: u8 = 3;
/// Raio da pílula "Mais" do rodapé de seção.
const PILL_RADIUS: u8 = 5;
/// Raio dos controles cujo estilo `apply_control_style` instala.
const CONTROL_RADIUS: u8 = 2;
/// Espessura do anel da lupa do campo de busca.
const MAGNIFIER_RING: f32 = 1.3;
/// Espessura do cabo da lupa do campo de busca.
const MAGNIFIER_HANDLE: f32 = 1.5;
/// Espessura das linhas dos ícones desenhados (barras do ícone de agrupar e setas da pílula).
const ICON_LINE: f32 = 1.2;
/// Espessura das três linhas da seta do botão de ordenação A-Z.
const AZ_ARROW: f32 = 1.1;
/// Altura da faixa de amostras do ColorOrder.
const SWATCH_H: f32 = 18.0;
/// Altura da pílula "Mais" do rodapé de seção.
const MORE_PILL_H: f32 = 14.0;
/// Canto de trás de cima do triângulo do caret, em relação ao centro.
const CARET_BACK_TOP: egui::Vec2 = egui::vec2(-2.0, -3.5);
/// Canto de trás de baixo do triângulo do caret, em relação ao centro.
const CARET_BACK_BOTTOM: egui::Vec2 = egui::vec2(-2.0, 3.5);
/// Ponta do triângulo do caret, em relação ao centro.
const CARET_TIP: egui::Vec2 = egui::vec2(2.5, 0.0);
/// Início do cabo da lupa, em relação ao centro do anel.
const MAGNIFIER_FROM: egui::Vec2 = egui::vec2(2.7, 2.7);
/// Fim do cabo da lupa, em relação ao centro do anel.
const MAGNIFIER_TO: egui::Vec2 = egui::vec2(6.0, 6.0);
/// Marca quadrada do ícone "agrupar por categoria".
const GROUP_DOT: egui::Vec2 = egui::vec2(2.5, 2.0);
/// Recuo do valor dentro das caixas de campo.
const FIELD_TEXT_INSET: egui::Vec2 = egui::vec2(5.0, 2.0);
/// Espaçamento entre a caixa de busca e os botões de alternância.
const TOOLBAR_ITEM_SPACING: egui::Vec2 = egui::vec2(5.0, 0.0);
/// Margem interna da barra de busca.
const TOOLBAR_MARGIN: Margin = Margin::symmetric(8, 6);
/// Margem interna do aviso de figura gerada pelo código.
const NOTICE_MARGIN: Margin = Margin::symmetric(10, 4);
/// Margem interna do corpo de uma seção.
const SECTION_MARGIN: Margin = Margin::symmetric(10, 6);
/// Espaçamento entre os controles de uma seção.
const CONTROL_ITEM_SPACING: egui::Vec2 = egui::vec2(6.0, 4.0);
/// Padding dos botões de uma seção.
const CONTROL_BUTTON_PADDING: egui::Vec2 = egui::vec2(6.0, 2.0);
/// Tamanho nominal do retângulo que só calcula os limites do desenho; não é desenhado.
const NOMINAL_DRAW_SIZE: egui::Vec2 = egui::vec2(640.0, 480.0);

pub(super) fn show(
    ui: &mut Ui,
    fig: &mut Fig,
    selected: Option<BrowserItem>,
    interactive: Option<FigureRenderer>,
    kernel_available: bool,
) -> Option<bool> {
    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0); // design: allow[style-mutation](as bandas do Inspector do MATLAB não têm espaço entre si)

    // 1. Dark-blue Property Inspector title bar (edge-to-edge)
    let (title_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), BAR_H), Sense::hover());
    {
        let p = ui.painter();
        p.rect_filled(title_rect, 0.0, crate::theme::header_blue());
        p.text(
            egui::pos2(title_rect.left() + 8.0, title_rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Property Inspector",
            FontId::proportional(BAR_FONT_PT),
            crate::theme::on_accent(),
        );
    }

    // 2. Breadcrumb bar (▸ Figure N ▸ Axes ...)
    let selected = selected.unwrap_or(BrowserItem::Figure);
    let fig_label = format!("Figure {}", fig.number);
    let crumbs: Vec<&str> = match selected {
        BrowserItem::Figure => vec![&fig_label],
        BrowserItem::Axes => vec![&fig_label, "Axes"],
        BrowserItem::Series(_) => vec![&fig_label, "Axes", "Line"],
        BrowserItem::Text => vec![&fig_label, "Axes", "Text"],
        BrowserItem::Legend => vec![&fig_label, "Axes", "Legend"],
        BrowserItem::Colorbar => vec![&fig_label, "Axes", "Colorbar"],
    };
    let (crumb_rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CRUMB_H), Sense::hover());
    {
        let p = ui.painter();
        p.rect_filled(crumb_rect, 0.0, SECTION_BG);
        p.line_segment(
            [crumb_rect.left_bottom(), crumb_rect.right_bottom()],
            Stroke::new(HAIRLINE, BORDER_LIGHT),
        );
        let mut x = crumb_rect.left() + 12.0;
        let cy = crumb_rect.center().y;
        let font = FontId::proportional(BAR_FONT_PT);
        let arrow_color = Color32::from_rgb(0x66, 0x66, 0x66);
        for part in crumbs {
            // Small right-pointing triangle before each breadcrumb segment
            let c = egui::pos2(x, cy);
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + CARET_BACK_TOP,
                    c + CARET_BACK_BOTTOM,
                    c + CARET_TIP,
                ],
                arrow_color,
                Stroke::NONE,
            ));
            x += 12.0;
            let galley = p.layout_no_wrap(part.to_owned(), font.clone(), crate::theme::text());
            let w = galley.size().x;
            p.galley(egui::pos2(x, cy - galley.size().y * 0.5), galley, crate::theme::text());
            x += w + 14.0;
        }
    }

    // 3. Search & view-mode toolbar (Search box with magnifying glass + Grouped / A-Z buttons)
    let search_id = egui::Id::unique(SEARCH);
    let sort_id = egui::Id::unique(SORT_AZ);
    let mut search = ui
        .data(|data| data.get_temp::<String>(search_id))
        .unwrap_or_default();
    let mut sort_az = ui
        .data(|data| data.get_temp::<bool>(sort_id))
        .unwrap_or(false);
    egui::Frame::new()
        .fill(BODY_BG)
        .inner_margin(TOOLBAR_MARGIN)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = TOOLBAR_ITEM_SPACING; // design: allow[style-mutation](o vão de 5 px entre a busca e os botões é o do desenho do MATLAB)
            ui.horizontal(|ui| {
                let btn_w = 24.0;
                let btn_h = 22.0;
                let search_w = (ui.available_width() - 2.0 * btn_w - 10.0).max(60.0);
                // Search input with crisp 1px border & magnifying glass icon on the right
                let (srect, _) = ui.allocate_exact_size(egui::vec2(search_w, btn_h), Sense::hover());
                ui.painter().rect(
                    srect,
                    CornerRadius::same(FIELD_RADIUS),
                    crate::theme::sunken(),
                    Stroke::new(HAIRLINE, INPUT_BORDER),
                    StrokeKind::Inside,
                );
                let inner = Rect::from_min_max(
                    egui::pos2(srect.left() + 4.0, srect.top() + 1.0),
                    egui::pos2(srect.right() - 20.0, srect.bottom() - 1.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                child.add(
                    egui::TextEdit::singleline(&mut search)
                        .hint_text("Search")
                        .frame(egui::Frame::NONE)
                        .desired_width(inner.width()),
                );
                // Magnifying glass icon
                let gc = egui::pos2(srect.right() - 11.0, srect.center().y - 1.0);
                let icon_col = Color32::from_rgb(0x66, 0x66, 0x66);
                ui.painter().circle_stroke(gc, 3.8, Stroke::new(MAGNIFIER_RING, icon_col));
                ui.painter().line_segment(
                    [gc + MAGNIFIER_FROM, gc + MAGNIFIER_TO],
                    Stroke::new(MAGNIFIER_HANDLE, icon_col),
                );

                // Grouped view toggle button
                let (grect, gresp) = ui.allocate_exact_size(egui::vec2(btn_w, btn_h), Sense::click());
                if gresp.clicked() {
                    sort_az = false;
                }
                gresp.clone().on_hover_text("Agrupar por categoria");
                let gbg = if !sort_az {
                    BUTTON_ACTIVE_BG
                } else if gresp.hovered() {
                    SECTION_HOVER
                } else {
                    BUTTON_BG
                };
                ui.painter().rect(
                    grect,
                    CornerRadius::same(BUTTON_RADIUS),
                    gbg,
                    Stroke::new(HAIRLINE, INPUT_BORDER),
                    StrokeKind::Inside,
                );
                // Draw grouped-list icon (3 small horizontal bars with left dots)
                for row in 0..3 {
                    let y = grect.top() + 6.0 + row as f32 * 5.0;
                    ui.painter().rect_filled(
                        Rect::from_min_size(egui::pos2(grect.left() + 5.0, y - 1.0), GROUP_DOT),
                        0.0,
                        crate::theme::text(),
                    );
                    ui.painter().line_segment(
                        [egui::pos2(grect.left() + 10.0, y), egui::pos2(grect.right() - 5.0, y)],
                        Stroke::new(ICON_LINE, crate::theme::text()),
                    );
                }

                // Alphabetical A-Z toggle button
                let (arect, aresp) = ui.allocate_exact_size(egui::vec2(btn_w, btn_h), Sense::click());
                if aresp.clicked() {
                    sort_az = true;
                }
                aresp.clone().on_hover_text("Ordenar de A a Z");
                let abg = if sort_az {
                    BUTTON_ACTIVE_BG
                } else if aresp.hovered() {
                    SECTION_HOVER
                } else {
                    BUTTON_BG
                };
                ui.painter().rect(
                    arect,
                    CornerRadius::same(BUTTON_RADIUS),
                    abg,
                    Stroke::new(HAIRLINE, INPUT_BORDER),
                    StrokeKind::Inside,
                );
                ui.painter().text(
                    egui::pos2(arect.left() + 7.5, arect.top() + 6.5),
                    egui::Align2::CENTER_CENTER,
                    "A",
                    FontId::proportional(TINY_FONT_PT),
                    crate::theme::text(),
                );
                ui.painter().text(
                    egui::pos2(arect.left() + 7.5, arect.bottom() - 6.0),
                    egui::Align2::CENTER_CENTER,
                    "Z",
                    FontId::proportional(TINY_FONT_PT),
                    crate::theme::text(),
                );
                let ax = arect.right() - 7.0;
                ui.painter().line_segment(
                    [egui::pos2(ax, arect.top() + 5.0), egui::pos2(ax, arect.bottom() - 5.5)],
                    Stroke::new(AZ_ARROW, crate::theme::text()),
                );
                ui.painter().line_segment(
                    [egui::pos2(ax - 2.2, arect.bottom() - 7.8), egui::pos2(ax, arect.bottom() - 5.2)],
                    Stroke::new(AZ_ARROW, crate::theme::text()),
                );
                ui.painter().line_segment(
                    [egui::pos2(ax + 2.2, arect.bottom() - 7.8), egui::pos2(ax, arect.bottom() - 5.2)],
                    Stroke::new(AZ_ARROW, crate::theme::text()),
                );
            });
        });
    ui.data_mut(|data| {
        data.insert_temp(search_id, search);
        data.insert_temp(sort_id, sort_az);
    });

    let read_only = fig.external || !fig.editable();
    if read_only {
        egui::Frame::new()
            .fill(BODY_BG)
            .inner_margin(NOTICE_MARGIN)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label("Figura gerada pelo código. Edite o script para alterar o gráfico.");
            });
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
                                section_body(ui, |ui| legend(ui, fig, renderer));
                            });
                            egui::CollapsingHeader::new("Colorbar").show(ui, |ui| {
                                section_body(ui, |ui| colorbar(ui, fig, renderer));
                            });
                        }
                        if interactive.is_none() {
                            section_body(ui, |ui| {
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
                            });
                        }
                    }
                    BrowserItem::Axes => {
                        ui.push_id("axes_sections", |ui| axes(ui, fig, renderer));
                    }
                    BrowserItem::Series(_) => {
                        section_body(ui, |ui| series(ui, fig, renderer, selected.pick(fig)));
                    }
                    BrowserItem::Text => {
                        section_body(ui, |ui| {
                            let view = AxesView::new(ui, fig, renderer);
                            for name in TEXT.split_whitespace() {
                                axes_field(ui, name, fig, renderer, &view);
                            }
                            title_italic(ui, fig, renderer);
                        });
                    }
                    BrowserItem::Legend => {
                        section_body(ui, |ui| {
                            egui::CollapsingHeader::new("Legend")
                                .default_open(true)
                                .show(ui, |ui| {
                                    legend(ui, fig, renderer);
                                });
                        });
                    }
                    BrowserItem::Colorbar => {
                        section_body(ui, |ui| {
                            egui::CollapsingHeader::new("Colorbar")
                                .default_open(true)
                                .show(ui, |ui| {
                                    colorbar(ui, fig, renderer);
                                });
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
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, NOMINAL_DRAW_SIZE);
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
                .width(ui.available_width())
                .selected_text(number(f64::from(fig.font_size)))
                .show_ui(ui, |ui| {
                    for size in [6u8, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28] {
                        ui.selectable_value(&mut fig.font_size, f32::from(size), size.to_string());
                    }
                });
        }),
        "FontWeight" => field(ui, name, Some(FIXED), |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(CONTROL_H, CONTROL_H), Sense::hover());
            let p = ui.painter();
            p.rect(
                rect,
                CornerRadius::same(BUTTON_RADIUS),
                BUTTON_BG,
                Stroke::new(HAIRLINE, INPUT_BORDER),
                StrokeKind::Inside,
            );
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "B",
                FontId::proportional(BAR_FONT_PT),
                crate::theme::text(),
            );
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
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(egui::vec2(w, SWATCH_H), Sense::hover());
            let sw = rect.width() / ORDER.len().max(1) as f32;
            let p = ui.painter();
            for (i, &color) in ORDER.iter().enumerate() {
                let r = Rect::from_min_max(
                    egui::pos2(rect.left() + i as f32 * sw, rect.top()),
                    egui::pos2(rect.left() + (i + 1) as f32 * sw, rect.bottom()),
                );
                p.rect_filled(r, 0.0, color);
            }
            p.rect_stroke(rect, 0.0, Stroke::new(HAIRLINE, INPUT_BORDER), StrokeKind::Inside);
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
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CONTROL_H), Sense::hover());
        let p = ui.painter();
        p.rect(
            rect,
            CornerRadius::same(FIELD_RADIUS),
            INPUT_DISABLED_BG,
            Stroke::new(HAIRLINE, INPUT_DISABLED_BORDER),
            StrokeKind::Inside,
        );
        if !value.is_empty() {
            let clip = rect.shrink2(FIELD_TEXT_INSET);
            p.with_clip_rect(clip).text(
                egui::pos2(clip.left(), rect.center().y),
                egui::Align2::LEFT_CENTER,
                value,
                FontId::proportional(FIELD_FONT_PT),
                Color32::from_rgb(0x88, 0x88, 0x88),
            );
        }
    });
}

fn off_choice(ui: &mut Ui, name: &str, reason: &str, value: &str) {
    field(ui, name, Some(reason), |ui| {
        egui::ComboBox::from_id_salt("value")
            .width(ui.available_width())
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
        ui.label(egui::RichText::new(value).color(LINK_BLUE));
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
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), CONTROL_H), Sense::click());
        let bg = if open {
            crate::theme::select()
        } else if resp.hovered() {
            Color32::from_rgb(0xfa, 0xfa, 0xfa)
        } else {
            crate::theme::sunken()
        };
        let stroke_col = if open || resp.hovered() {
            crate::theme::context_blue()
        } else {
            INPUT_BORDER
        };
        let p = ui.painter();
        p.rect(
            rect,
            CornerRadius::same(FIELD_RADIUS),
            bg,
            Stroke::new(HAIRLINE, stroke_col),
            StrokeKind::Inside,
        );
        let clip = rect.shrink2(FIELD_TEXT_INSET);
        p.with_clip_rect(clip).text(
            egui::pos2(clip.left(), rect.center().y),
            egui::Align2::LEFT_CENTER,
            &summary,
            FontId::proportional(FIELD_FONT_PT),
            crate::theme::text(),
        );
        if resp.clicked() {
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

fn apply_control_style(ui: &mut Ui) {
    let style = ui.style_mut(); // design: allow[style-mutation](o estilo dos controles do Inspector é o desenho do MATLAB; migrar para tokens é a onda A2)
    style.spacing.item_spacing = CONTROL_ITEM_SPACING;
    style.spacing.interact_size.y = CONTROL_H;
    style.spacing.button_padding = CONTROL_BUTTON_PADDING;
    style.spacing.combo_width = 120.0;
    let v = &mut style.visuals;
    v.extreme_bg_color = crate::theme::sunken();
    v.widgets.inactive.bg_fill = crate::theme::sunken();
    v.widgets.inactive.weak_bg_fill = crate::theme::sunken();
    v.widgets.inactive.bg_stroke = Stroke::new(HAIRLINE, INPUT_BORDER);
    v.widgets.inactive.corner_radius = CornerRadius::same(CONTROL_RADIUS);
    v.widgets.hovered.bg_fill = Color32::from_rgb(0xfa, 0xfa, 0xfa);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xfa, 0xfa, 0xfa);
    v.widgets.hovered.bg_stroke = Stroke::new(HAIRLINE, crate::theme::context_blue());
    v.widgets.hovered.corner_radius = CornerRadius::same(CONTROL_RADIUS);
    v.widgets.active.bg_fill = crate::theme::sunken();
    v.widgets.active.weak_bg_fill = crate::theme::sunken();
    v.widgets.active.bg_stroke = Stroke::new(HAIRLINE, crate::theme::context_blue());
    v.widgets.active.corner_radius = CornerRadius::same(CONTROL_RADIUS);
    v.widgets.open.bg_fill = crate::theme::sunken();
    v.widgets.open.weak_bg_fill = crate::theme::sunken();
    v.widgets.open.bg_stroke = Stroke::new(HAIRLINE, crate::theme::context_blue());
    v.widgets.open.corner_radius = CornerRadius::same(CONTROL_RADIUS);
    v.widgets.noninteractive.bg_fill = INPUT_DISABLED_BG;
    v.widgets.noninteractive.weak_bg_fill = INPUT_DISABLED_BG;
    v.widgets.noninteractive.bg_stroke = Stroke::new(HAIRLINE, INPUT_DISABLED_BORDER);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(CONTROL_RADIUS);
}

fn section_body(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(BODY_BG)
        .inner_margin(SECTION_MARGIN)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            apply_control_style(ui);
            content(ui);
        });
}

/// Barra compacta "Mais" no rodapé da seção (como o botão horizontal ⊻ do MATLAB).
fn more_pill(ui: &mut Ui, expanded: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), MORE_PILL_H), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if resp.hovered() {
        SECTION_HOVER
    } else {
        Color32::from_rgb(0xef, 0xef, 0xef)
    };
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(PILL_RADIUS),
        fill,
        Stroke::new(HAIRLINE, BORDER_LIGHT),
        StrokeKind::Inside,
    );
    let cx = rect.center().x;
    let cy = rect.center().y;
    let col = Color32::from_rgb(0x55, 0x55, 0x55);
    if expanded {
        // Seta para cima + barra superior
        p.line_segment([egui::pos2(cx - 4.0, cy - 3.0), egui::pos2(cx + 4.0, cy - 3.0)], Stroke::new(ICON_LINE, col));
        p.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(cx, cy - 1.5),
                egui::pos2(cx - 3.5, cy + 3.0),
                egui::pos2(cx + 3.5, cy + 3.0),
            ],
            col,
            Stroke::NONE,
        ));
    } else {
        // Seta para baixo + barra inferior
        p.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(cx - 3.5, cy - 3.0),
                egui::pos2(cx + 3.5, cy - 3.0),
                egui::pos2(cx, cy + 1.5),
            ],
            col,
            Stroke::NONE,
        ));
        p.line_segment([egui::pos2(cx - 4.0, cy + 3.0), egui::pos2(cx + 4.0, cy + 3.0)], Stroke::new(ICON_LINE, col));
    }
    resp
}

fn catalog(ui: &mut Ui, sections: &[Section], mut control: impl FnMut(&mut Ui, &str)) {
    let query = query(ui);
    let sort_az = ui
        .data(|data| data.get_temp::<bool>(egui::Id::unique(SORT_AZ)))
        .unwrap_or(false);
    if sort_az {
        let mut names: Vec<&str> = sections
            .iter()
            .flat_map(|s| s.2.split_whitespace().chain(s.3.split_whitespace()))
            .filter(|name| matches_query(name, &query))
            .collect();
        names.sort_by_key(|name| name.to_lowercase());
        if names.is_empty() {
            section_body(ui, |ui| {
                ui.label("Nenhuma propriedade encontrada.");
            });
        } else {
            section_body(ui, |ui| {
                ui.data_mut(|data| {
                    data.insert_temp(egui::Id::unique("inspector_section_match"), true)
                });
                for name in names {
                    control(ui, name);
                }
                ui.data_mut(|data| {
                    data.remove::<bool>(egui::Id::unique("inspector_section_match"))
                });
            });
        }
        return;
    }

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
        // Cabeçalho de seção idêntico ao MATLAB: faixa cinza contínua (#E6E6E6), sem espaços
        // em branco entre seções; barra azul à esquerda (2px) quando aberta.
        let id = ui.make_persistent_id(("inspector_section_open", section, !query.is_empty()));
        let mut aberta = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(open || !query.is_empty());
        let (hrect, hresp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), BAR_H), Sense::click());
        hresp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
        {
            let p = ui.painter();
            let bg = if hresp.hovered() { SECTION_HOVER } else { SECTION_BG };
            p.rect_filled(hrect, 0.0, bg);
            if aberta {
                let accent = Rect::from_min_max(
                    egui::pos2(hrect.left() + 2.0, hrect.top() + 1.0),
                    egui::pos2(hrect.left() + 4.0, hrect.bottom() - 1.0),
                );
                p.rect_filled(accent, 0.0, crate::theme::context_blue());
            }
            // Triângulo desenhado (a fonte do app não tem os glifos ▸/▾) — aberto aponta para
            // baixo, fechado para a direita.
            let c = egui::pos2(hrect.left() + 11.0, hrect.center().y);
            if aberta {
                crate::widgets::caret(p, c, crate::theme::text());
            } else {
                p.add(egui::Shape::convex_polygon(
                    vec![
                        c + CARET_BACK_TOP,
                        c + CARET_BACK_BOTTOM,
                        c + CARET_TIP,
                    ],
                    crate::theme::text(),
                    Stroke::NONE,
                ));
            }
            p.text(
                egui::pos2(hrect.left() + 21.0, hrect.center().y),
                egui::Align2::LEFT_CENTER,
                section,
                FontId::proportional(FIELD_FONT_PT),
                crate::theme::text(),
            );
        }
        if hresp.clicked() {
            aberta = !aberta;
            ui.data_mut(|d| d.insert_temp(id, aberta));
        }
        if aberta {
            section_body(ui, |ui| {
                // A matching section name shows all its controls. A property match
                // leaves the other rows hidden.
                ui.data_mut(|data| {
                    data.insert_temp(egui::Id::unique("inspector_section_match"), all)
                });
                for name in main.split_whitespace() {
                    control(ui, name);
                }
                if !more.is_empty() && (all || any(more)) {
                    let more_id = ui.make_persistent_id((section, "more", !query.is_empty()));
                    let mut show_more = ui
                        .data(|d| d.get_temp::<bool>(more_id))
                        .unwrap_or(!query.is_empty());
                    if show_more {
                        for name in more.split_whitespace() {
                            control(ui, name);
                        }
                    }
                    if more_pill(ui, show_more).clicked() {
                        show_more = !show_more;
                        ui.data_mut(|d| d.insert_temp(more_id, show_more));
                    }
                }
                ui.data_mut(|data| {
                    data.remove::<bool>(egui::Id::unique("inspector_section_match"))
                });
            });
        }
    }
    if !found {
        section_body(ui, |ui| {
            ui.label("Nenhuma propriedade encontrada.");
        });
    }
}

fn supported(condition: bool, reason: &'static str) -> Option<&'static str> {
    (!condition).then_some(reason)
}

/// Uma linha: rótulo à esquerda (sempre legível), controle à direita (desabilitado se `reason`).
fn field(ui: &mut Ui, name: &str, reason: Option<&str>, control: impl FnOnce(&mut Ui)) {
    let section_matches = ui
        .data(|data| data.get_temp::<bool>(egui::Id::unique("inspector_section_match")))
        .unwrap_or(false);
    if !section_matches && !matches_query(name, &query(ui)) {
        return;
    }
    ui.push_id(name, |ui| {
        ui.horizontal(|ui| {
            let label_w = (ui.available_width() * 0.46).max(80.0);
            let label_size = egui::vec2(label_w, CONTROL_H);
            let lbl = ui.allocate_ui_with_layout(
                label_size,
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(label_size.x);
                    ui.add(egui::Label::new(egui::RichText::new(name).color(crate::theme::text())).truncate())
                },
            );
            if let Some(reason) = reason {
                lbl.inner.on_hover_text(reason);
            }
            let ctrl = ui.add_enabled_ui(reason.is_none(), |ui| {
                ui.vertical(control);
            });
            if let Some(reason) = reason {
                ctrl.response.on_disabled_hover_text(reason);
            }
        });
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
        .width(ui.available_width())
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
