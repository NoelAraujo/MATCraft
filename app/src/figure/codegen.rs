// SPDX-License-Identifier: AGPL-3.0-or-later

use super::analysis::{fmt_g, histogram, stats, FitKind, STAT_NAMES};
use super::export::hex;
use egui::Color32;
use super::model::{AxisScale, ColorbarLocation, Colormap, Dash, Fig, FigData, FigKind, LegendLocation, LegendOrientation, Marker, TextAlign, ORDER};
use std::fmt::Write as _;

/// JavaScript que aplica ao gráfico do Plotly já aberto as propriedades editáveis da figura
/// (título, rótulos, legenda, colorbar, grades, colormap, fonte), sem refazê-lo e sem perder a câmera.
/// Devolve `true` quando o gráfico existia e foi atualizado.
pub fn plotly_live_script(f: &Fig) -> String {
    let js = |s: &str| serde_json::to_string(s).expect("string JSON");
    // Fundo da figura branco (o cinza da janela Figures apagava as grades) e grades em cinza visível; o tema escuro inverte.
    let (paper, grid, text) = if f.dark { ("#1f1f1f", "#707070", "#e0e0e0") } else { ("#ffffff", "#999999", "#262626") };
    let axes = hex(f.axes_fill());
    let mut layout = vec![
        format!("\"paper_bgcolor\": {}", js(paper)),
        format!("\"plot_bgcolor\": {}", js(&axes)),
        format!("\"font.color\": {}", js(text)),
        format!("\"title.text\": {}", js(&plot_title(f).replace('\n', "<br>"))),
        format!("\"showlegend\": {}", f.legend),
        format!("\"font.size\": {}", f.font_size.round() as i32),
    ];
    if f.kind.is_3d() {
        layout.push(format!("\"scene.bgcolor\": {}", js(&axes)));
        for (axis, label, show) in [("x", &f.xlabel, f.xgrid), ("y", &f.ylabel, f.ygrid), ("z", &f.zlabel, f.zgrid)] {
            layout.push(format!("\"scene.{axis}axis.title.text\": {}", js(label)));
            layout.push(format!("\"scene.{axis}axis.showgrid\": {show}"));
            layout.push(format!("\"scene.{axis}axis.gridcolor\": {}", js(grid)));
            layout.push(format!("\"scene.{axis}axis.gridwidth\": 2"));
            layout.push(format!("\"scene.{axis}axis.zerolinecolor\": {}", js(grid)));
            layout.push(format!("\"scene.{axis}axis.backgroundcolor\": {}", js(&axes)));
            // o Plotly não tem grade secundária em 3D: o Minor Grid vira mais divisões (0 = automático)
            layout.push(format!("\"scene.{axis}axis.nticks\": {}", if f.minor_grid { 18 } else { 0 }));
        }
    } else if !(f.kind.is_pie() || f.kind.is_polar()) {
        for (axis, label, show) in [("x", &f.xlabel, f.xgrid), ("y", &f.ylabel, f.ygrid)] {
            layout.push(format!("\"{axis}axis.title.text\": {}", js(label)));
            layout.push(format!("\"{axis}axis.showgrid\": {show}"));
            layout.push(format!("\"{axis}axis.gridcolor\": {}", js(grid)));
            layout.push(format!("\"{axis}axis.zerolinecolor\": {}", js(grid)));
            layout.push(format!("\"{axis}axis.automargin\": true"));
            layout.push(format!("\"{axis}axis.minor.showgrid\": {}", f.minor_grid));
            layout.push(format!("\"{axis}axis.minor.gridcolor\": {}", js(if f.dark { "#4a4a4a" } else { "#d4d4d4" })));
        }
    }
    let mut restyle = vec![];
    if f.kind.plotly_colorscale() {
        restyle.push(format!("\"showscale\": {}", f.colorbar));
        let scale = match f.colormap {
            Colormap::Parula | Colormap::Viridis => "\"Viridis\"",
            Colormap::Jet => "\"Jet\"",
            Colormap::Hot => "\"Hot\"",
            Colormap::Gray => "\"Greys\"",
            Colormap::Cool => "[[0, \"rgb(0,255,255)\"], [1, \"rgb(255,0,255)\"]]",
        };
        restyle.push(format!("\"colorscale\": [{scale}]"));
    }
    let restyle = if restyle.is_empty() { String::new() } else { format!("P.restyle(d,{{{}}});", restyle.join(", ")) };
    format!(
        "(function(){{var d=document.querySelector('.js-plotly-plot');if(!d||!window.require){{return false}}require(['plotly'],function(P){{P.relayout(d,{{{}}});{restyle}}});return true}})()",
        layout.join(", ")
    )
}

pub fn julia_render_code(f: &Fig) -> String {
    let data = julia_data_literal(&f.data);
    julia_render_code_with_data_expr(f, &data)
}

pub fn julia_render_code_from_variable(f: &Fig, variable_name: &str) -> String {
    let data = format!("getfield(Main, Symbol({}))", julia_string(variable_name));
    julia_render_code_with_data_expr(f, &data)
}

/// Código Julia que gera a figura em HTML interativo (Plotly) e a envia como `text/html`.
/// O backend do Plots.jl é trocado só durante a chamada e restaurado no fim (o PNG continua vindo do GR).
pub fn julia_plotly_code(f: &Fig) -> String {
    let data = julia_data_literal(&f.data);
    julia_render_code_inner(f, &data, true)
}

fn julia_render_code_with_data_expr(f: &Fig, data_source_expr: &str) -> String {
    julia_render_code_inner(f, data_source_expr, false)
}

fn julia_render_code_inner(f: &Fig, data_source_expr: &str, html: bool) -> String {
    let (plot, plot_data_expr, mut special_attrs) = match f.kind {
        FigKind::Plot => ("plot", "_sd_data", vec![]),
        FigKind::Area => ("plot", "_sd_data", vec!["fillrange=0".to_string()]),
        FigKind::Bar => ("bar", "_sd_data", vec![]),
        FigKind::Scatter => ("scatter", "_sd_data", vec![]),
        FigKind::Pie => ("pie", "abs.(vec(_sd_data))", vec![]),
        FigKind::Histogram => {
            let (edges, _) = histogram(&f.data.values());
            let bins = edges.into_iter().map(julia_float).collect::<Vec<_>>().join(", ");
            ("histogram", "vec(_sd_data)", vec![format!("bins=[{bins}]")])
        }
        FigKind::Stairs => ("plot", "_sd_data", vec!["seriestype=:steppost".to_string()]),
        FigKind::Stem => ("plot", "_sd_data", vec!["seriestype=:sticks".to_string()]),
        FigKind::Semilogx => ("plot", "_sd_data", vec!["xscale=:log10".to_string()]),
        FigKind::Semilogy => ("plot", "_sd_data", vec!["yscale=:log10".to_string()]),
        FigKind::Loglog => ("plot", "_sd_data", vec!["xscale=:log10".to_string(), "yscale=:log10".to_string()]),
        FigKind::Heatmap => ("heatmap", "_sd_data", vec![]),
        FigKind::Contour => ("contour", "_sd_data", vec![]),
        FigKind::Surf => (
            "surface",
            "_sd_data",
            vec![format!("camera=({}, {})", julia_float(f.az as f64), julia_float(f.el as f64))],
        ),
        // o `wireframe` do Plots.jl no backend plotly sai como curvas soltas: no modo interativo mesh e waterfall viram superfície translúcida
        FigKind::Mesh | FigKind::Waterfall if html => (
            "surface",
            "_sd_data",
            vec![format!("camera=({}, {})", julia_float(f.az as f64), julia_float(f.el as f64)), "fillalpha=0.7".to_string()],
        ),
        FigKind::Mesh => (
            "wireframe",
            "_sd_data",
            vec![format!("camera=({}, {})", julia_float(f.az as f64), julia_float(f.el as f64))],
        ),
        FigKind::Barh => ("bar", "_sd_data", vec!["orientation=:h".to_string()]),
        FigKind::BarStacked => ("bar", "_sd_data", vec!["bar_position=:stack".to_string()]),
        FigKind::BarhStacked => ("bar", "_sd_data", vec!["bar_position=:stack".to_string(), "orientation=:h".to_string()]),
        FigKind::Pareto => ("bar", "sort(abs.(vec(_sd_data)); rev=true)", vec![]),
        FigKind::Bubblechart => (
            "scatter",
            "vec(_sd_data)",
            vec![
                "markersize=(6 .+ 14 .* (vec(_sd_data) .- minimum(_sd_data)) ./ max(eps(), maximum(_sd_data) - minimum(_sd_data)))".to_string(),
                "markeralpha=0.55".to_string(),
            ],
        ),
        FigKind::Spy => ("heatmap", "Float64.(_sd_data .!= 0)", vec!["color=cgrad([:white, :black])".to_string(), "colorbar=false".to_string(), "yflip=true".to_string()]),
        FigKind::Donut => ("pie", "abs.(vec(_sd_data))", vec![]),
        FigKind::Polarplot => ("plot", "range(0, 2pi; length=size(_sd_data, 1)), _sd_data", vec!["proj=:polar".to_string()]),
        FigKind::Polarscatter => ("scatter", "range(0, 2pi; length=size(_sd_data, 1)), _sd_data", vec!["proj=:polar".to_string()]),
        FigKind::Polarhistogram => (
            "histogram",
            "mod.(vec(_sd_data), 2pi)",
            vec!["proj=:polar".to_string(), "bins=range(0, 2pi; length=21)".to_string()],
        ),
        FigKind::Contourf => ("contourf", "_sd_data", vec![]),
        FigKind::Image | FigKind::Imagesc | FigKind::Pcolor => ("heatmap", "_sd_data", vec!["yflip=true".to_string()]),
        FigKind::Plot3 => ("plot", "_sd_data[:, 1], _sd_data[:, 2], _sd_data[:, 3]", vec![]),
        FigKind::Scatter3 | FigKind::Stem3 => ("scatter", "_sd_data[:, 1], _sd_data[:, 2], _sd_data[:, 3]", vec![]),
        FigKind::Bar3 | FigKind::Surfc | FigKind::Ribbon => (
            "surface",
            "_sd_data",
            vec![format!("camera=({}, {})", julia_float(f.az as f64), julia_float(f.el as f64))],
        ),
        // o Plotly não tem `contour3d`: no modo interativo o contour3 vira uma superfície
        FigKind::Contour3 => (if html { "surface" } else { "contour3d" }, "_sd_data", vec![format!("camera=({}, {})", julia_float(f.az as f64), julia_float(f.el as f64))]),
        FigKind::Waterfall => ("wireframe", "_sd_data", vec![format!("camera=({}, {})", julia_float(f.az as f64), julia_float(f.el as f64))]),
    };
    let colors = f.lines.iter().map(|line| julia_string(&hex(line.color))).collect::<Vec<_>>();
    let widths = f.lines.iter().map(|line| julia_float(line.width as f64)).collect::<Vec<_>>();
    let dashes = f.lines.iter().map(|line| julia_dash(line.dash)).collect::<Vec<_>>();
    let markers = f.lines.iter().map(|line| julia_marker(line.marker)).collect::<Vec<_>>();
    let edge = julia_string(&hex(f.ink()));
    let mut attrs = vec![
        format!("title={}", julia_string(&plot_title(f))),
        format!("xlabel={}", julia_string(&f.xlabel)),
        format!("ylabel={}", julia_string(&f.ylabel)),
        format!("zlabel={}", julia_string(&f.zlabel)),
        format!("titlelocation={}", julia_align(f.title_align)),
        format!("titlefontfamily={}", julia_string(&julia_title_font_family(f))),
        format!("titlefontsize={}", f.font_size.round() as i32),
        format!("guidefontfamily={}", julia_string(&f.font_name)),
        format!("guidefontsize={}", f.font_size.round() as i32),
        format!("tickfontfamily={}", julia_string(&f.font_name)),
        format!("tickfontsize={}", f.font_size.round() as i32),
        format!("legend_font_family={}", julia_string(&f.font_name)),
        format!("legend_font_pointsize={}", f.font_size.round() as i32),
        format!("legend={}", f.legend),
        format!("background_color={}", julia_string(&hex(f.bg()))),
        format!("background_color_subplot={}", julia_string(&hex(f.axes_fill()))),
        format!("foreground_color={edge}"),
        format!("foreground_color_text={edge}"),
        format!("foreground_color_axis={edge}"),
        format!("foreground_color_border={edge}"),
        format!("foreground_color_guide={edge}"),
        format!("framestyle={}", if f.box_on { ":box" } else { ":axes" }),
        format!("color_palette=[{}]", colors.join(", ")),
    ];

    if matches!(f.kind, FigKind::Plot | FigKind::Area | FigKind::Scatter | FigKind::Stairs | FigKind::Stem | FigKind::Semilogx | FigKind::Semilogy | FigKind::Loglog) {
        let labels = (1..=f.lines.len()).map(|i| julia_string(&format!("data{i}"))).collect::<Vec<_>>();
        attrs.extend([
            format!("label=[{}]", labels.join(", ")),
            format!("linecolor=[{}]", colors.join(", ")),
            format!("linewidth=[{}]", widths.join(", ")),
            format!("linestyle=[{}]", dashes.join(", ")),
            format!("markershape=[{}]", markers.join(", ")),
            format!("markercolor=[{}]", colors.join(", ")),
            format!("markerstrokecolor={edge}"),
        ]);
    } else if f.kind.is_bar_like() || matches!(f.kind, FigKind::Histogram | FigKind::Polarhistogram) {
        attrs.extend([format!("seriescolor=[{}]", colors.join(", ")), format!("linecolor={edge}")]);
    } else if f.kind.is_pie() {
        let n = f.data.values().len();
        let colors = (0..n)
            .map(|i| {
                let t = i as f64 / n.max(2).saturating_sub(1) as f64;
                julia_string(&hex(f.colormap.at(t)))
            })
            .collect::<Vec<_>>();
        attrs.extend([format!("seriescolor=[{}]", colors.join(", ")), format!("linecolor={edge}")]);
    }

    if matches!(f.kind, FigKind::Heatmap | FigKind::Contour | FigKind::Surf | FigKind::Contourf | FigKind::Imagesc | FigKind::Pcolor | FigKind::Image | FigKind::Surfc | FigKind::Contour3) {
        attrs.push(format!("color=cgrad(:{})", julia_colormap(f.colormap)));
    }
    if f.kind.plotly_colorscale() {
        attrs.push(format!("colorbar={}", f.colorbar));
    }
    if !(f.kind.is_pie() || f.kind.is_polar()) {
        attrs.extend([
            format!("xgrid={}", f.xgrid),
            format!("ygrid={}", f.ygrid),
            format!("minorgrid={}", f.minor_grid),
        ]);
        if f.kind.is_3d() {
            attrs.push(format!("zgrid={}", f.zgrid));
        } else {
            let ([x0, x1, y0, y1], _, _) = f.limits();
            attrs.push(format!("xlims=({}, {})", julia_float(x0), julia_float(x1)));
            attrs.push(format!("ylims=({}, {})", julia_float(y0), julia_float(y1)));
        }
    }
    attrs.append(&mut special_attrs);
    let code = format!("{plot}({plot_data_expr}; {})", attrs.join(", "));
    if html {
        let mut inner = format!("let _sd_data = {data_source_expr}\n    p = {code}\n");
        inner.push_str(&julia_overlay_code(f));
        inner.push_str("    _sd_io = IOBuffer()\n    show(_sd_io, MIME(\"text/html\"), p)\n    display(\"text/html\", String(take!(_sd_io)))\nend\n");
        // o log fica mudo: ao iniciar o backend, o Plots.jl avisa que PlotlyBase/PlotlyKaleido não estão instalados,
        // o que é inofensivo aqui (o HTML sai do próprio Plots)
        let inner = inner.lines().map(|l| format!("    {l}\n")).collect::<String>();
        return format!("using Plots\n_sd_backend = Plots.backend_name()\nBase.CoreLogging.with_logger(Base.CoreLogging.NullLogger()) do\n    Plots.plotly()\n    try\n{inner}    finally\n        Plots.backend(_sd_backend)\n    end\nend\n");
    }
    let mut output = format!("using Plots\nlet _sd_data = {data_source_expr}\n    p = {code}\n");
    output.push_str(&julia_overlay_code(f));
    output.push_str(
        "    Plots.prepare_output(p)\n    _sd_area = Plots.plotarea(p.subplots[1])\n    _sd_canvas = Plots.bbox(p.layout)\n    println(\"__MATCRAFT_PLOT_AREA_V1__=\", join((Plots.left(_sd_area) / Plots.width(_sd_canvas), Plots.top(_sd_area) / Plots.height(_sd_canvas), Plots.width(_sd_area) / Plots.width(_sd_canvas), Plots.height(_sd_area) / Plots.height(_sd_canvas)), \",\"))\n    display(p)\nend\n",
    );
    output
}

fn julia_overlay_code(fig: &Fig) -> String {
    let mut output = String::new();
    let (limits, log_x, log_y) = fig.limits();
    let [x0, x1, y0, y1] = limits;
    let fits = fig.computed_fits();
    let mut annotation_row = 0;

    for (index, fit) in fits.iter().enumerate() {
        let x_values = (0..=240)
            .map(|step| x0 + (x1 - x0) * step as f64 / 240.0)
            .collect::<Vec<_>>();
        let y_values = x_values.iter().map(|x| fit.eval(*x)).collect::<Vec<_>>();
        let xs = x_values.iter().copied().map(julia_float).collect::<Vec<_>>().join(", ");
        let ys = y_values.iter().copied().map(julia_float).collect::<Vec<_>>().join(", ");
        let color = julia_string(&hex(ORDER[(index + 2) % ORDER.len()]));
        let label = julia_string(&fit.kind.legend());
        output.push_str(&format!("    plot!(p, [{xs}], [{ys}]; label={label}, color={color}, linewidth=0.9)\n"));

        let mut lines = Vec::new();
        if fig.show_eq {
            lines.push(format!("{}:  {}", fit.kind.label(), fit.equation(fig.fit_digits)));
        }
        if fig.show_r2 {
            lines.push(format!("R² = {}", fmt_g(fit.r2, fig.fit_digits)));
        }
        if fig.show_norm {
            lines.push(format!("Norm of residuals = {}", fmt_g(fit.norm_resid, fig.fit_digits)));
        }
        let x = axis_fraction_value(x0, x1, log_x, 0.03);
        for line in lines {
            let y = axis_fraction_value(y0, y1, log_y, 0.96 - annotation_row as f64 * 0.045);
            output.push_str(&format!(
                "    annotate!(p, {}, {}, text({}, {}, :left, :center, {}))\n",
                julia_float(x),
                julia_float(y),
                julia_string(&line),
                fig.font_size.round() as i32,
                julia_string(&hex(fig.ink())),
            ));
            annotation_row += 1;
        }
    }

    if fig.kind.xy() && !fig.stat_lines.is_empty() {
        let (_, values) = fig.xy(fig.fit_series);
        let stats = stats(&values);
        for (index, statistic) in fig.stat_lines.iter().copied().enumerate().filter(|(_, i)| *i < 6) {
            let color = julia_string(&hex(ORDER[(index + 3) % ORDER.len()]));
            let value = stats[statistic];
            output.push_str(&format!("    hline!(p, [{}]; color={color}, linewidth=1.0, linestyle=:dash, label=\"\")\n", julia_float(value)));
            output.push_str(&format!(
                "    annotate!(p, {}, {}, text({}, {}, :right, :center, {color}))\n",
                julia_float(x1),
                julia_float(value),
                julia_string(&format!("y {}", STAT_NAMES[statistic])),
                fig.font_size.round() as i32,
            ));
        }
    }
    output
}

fn axis_fraction_value(low: f64, high: f64, logarithmic: bool, fraction: f64) -> f64 {
    if logarithmic {
        10f64.powf(low.log10() + (high.log10() - low.log10()) * fraction)
    } else {
        low + (high - low) * fraction
    }
}

fn plot_title(f: &Fig) -> String {
    match (f.title.is_empty(), f.subtitle.is_empty()) {
        (true, true) => String::new(),
        (false, true) => f.title.clone(),
        (true, false) => f.subtitle.clone(),
        (false, false) => format!("{}\n{}", f.title, f.subtitle),
    }
}

pub(super) fn julia_string(value: &str) -> String {
    let mut escaped = String::new();
    for ch in value.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            ch if ch.is_control() && (ch as u32) <= 0xffff => escaped.push_str(&format!("\\u{:04x}", ch as u32)),
            ch if ch.is_control() => escaped.push_str(&format!("\\U{:08x}", ch as u32)),
            ch => escaped.push(ch),
        }
    }
    format!("\"{escaped}\"")
}

pub(super) fn julia_float(value: f64) -> String {
    match value {
        value if value.is_nan() => "NaN".to_string(),
        f64::INFINITY => "Inf".to_string(),
        f64::NEG_INFINITY => "-Inf".to_string(),
        value => format!("{value:?}"),
    }
}

fn julia_dash(dash: Dash) -> &'static str {
    match dash {
        Dash::Solid => ":solid",
        Dash::Dashed => ":dash",
        Dash::Dotted => ":dot",
        Dash::DashDot => ":dashdot",
    }
}

fn julia_marker(marker: Marker) -> &'static str {
    match marker {
        Marker::None => ":none",
        Marker::Circle => ":circle",
        Marker::Plus => ":+",
        Marker::Star => ":star5",
        Marker::Cross => ":x",
        Marker::Square => ":rect",
    }
}

fn julia_align(align: TextAlign) -> &'static str {
    match align {
        TextAlign::Left => ":left",
        TextAlign::Center => ":center",
        TextAlign::Right => ":right",
    }
}

pub(super) fn julia_colormap(colormap: Colormap) -> &'static str {
    match colormap {
        Colormap::Parula | Colormap::Viridis => "viridis",
        Colormap::Jet => "jet",
        Colormap::Hot => "hot",
        Colormap::Gray => "grays",
        Colormap::Cool => "cool",
    }
}

fn julia_title_font_family(f: &Fig) -> String {
    let family = f.font_name.to_ascii_lowercase();
    let variant = match family.as_str() {
        "helvetica" | "sans-serif" => Some(("Helvetica", "Helvetica Oblique", "Helvetica Bold", "Helvetica Bold Oblique")),
        "times" | "times roman" => Some(("Times Roman", "Times Italic", "Times Bold", "Times Bold Italic")),
        "courier" => Some(("Courier", "Courier Oblique", "Courier Bold", "Courier Bold Oblique")),
        _ => None,
    };
    match variant {
        Some((regular, italic, bold, bold_italic)) => match (f.title_bold, f.title_italic) {
            (false, false) => regular.to_string(),
            (false, true) => italic.to_string(),
            (true, false) => bold.to_string(),
            (true, true) => bold_italic.to_string(),
        },
        None => f.font_name.clone(),
    }
}

pub(super) fn julia_data_literal(data: &FigData) -> String {
    let number = |value: Option<f64>| value.map(julia_float).unwrap_or_else(|| "NaN".to_string());
    if data.is_vector() {
        let values = data.series().into_iter().next().unwrap_or_default();
        return format!("[{}]", values.into_iter().map(number).collect::<Vec<_>>().join(", "));
    }
    let rows = (0..data.nrows())
        .map(|r| (0..data.ncols()).map(|c| number(data.at(r, c))).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("; ");
    format!("[{rows}]")
}

/// Código que refaz a figura no kernel (Show Code / Generate Function).
pub fn code(f: &Fig, lang: crate::lang::Lang, function: bool) -> String {
    if lang == crate::lang::Lang::Julia && f.renderer.is_makie() {
        return super::cairo_makie::source(f, function);
    }
    generate_code(f, lang, function, false)
}

pub fn python_render_code(f: &Fig) -> String {
    generate_code(f, crate::lang::Lang::Python, false, true)
}

fn generate_code(f: &Fig, lang: crate::lang::Lang, function: bool, kernel_image: bool) -> String {
    use crate::lang::Lang;
    let v = &f.var;
    match lang {
        Lang::Matlab => octave_code(f, function),
        Lang::Python | Lang::Other => {
            let matrix = !f.data.is_vector();
            let colors = if f.lines.is_empty() {
                format!("'{}'", hex(ORDER[0]))
            } else {
                f.lines
                    .iter()
                    .map(|line| format!("'{}'", hex(line.color)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let call = match f.kind {
                FigKind::Plot => format!("ax.plot(x, y{})", py_style(f)),
                FigKind::Area if matrix => {
                    format!("ax.stackplot(x, *y.T, colors=[{colors}], labels=[f'data{{i+1}}' for i in range(y.shape[1])])")
                }
                FigKind::Area => "ax.fill_between(x, y)".to_string(),
                FigKind::Bar if matrix => format!(
                    "_sd_width = 0.8 / y.shape[1]\n_sd_offsets = (np.arange(y.shape[1]) - (y.shape[1] - 1) / 2) * _sd_width\nfor i in range(y.shape[1]):\n    ax.bar(x + _sd_offsets[i], y[:, i], width=_sd_width, color=[{colors}][i % {color_count}], label=f'data{{i+1}}')",
                    color_count = f.lines.len().max(1)
                ),
                FigKind::Bar => "ax.bar(x, y)".to_string(),
                FigKind::Scatter => "ax.scatter(x, y)".to_string(),
                FigKind::Pie => "ax.pie(np.abs(np.ravel(y)), autopct='%1.0f%%')".to_string(),
                FigKind::Histogram => "ax.hist(np.ravel(y), bins='auto')".to_string(),
                FigKind::Stairs => "ax.step(x, y, where='post')".to_string(),
                FigKind::Stem if matrix => format!(
                    "for i in range(y.shape[1]):\n    markerline, stemlines, _ = ax.stem(x, y[:, i], label=f'data{{i+1}}')\n    markerline.set_color([{colors}][i % {color_count}])\n    stemlines.set_color([{colors}][i % {color_count}])",
                    color_count = f.lines.len().max(1)
                ),
                FigKind::Stem => "ax.stem(x, y)".to_string(),
                FigKind::Semilogx => "ax.semilogx(x, y)".to_string(),
                FigKind::Semilogy => "ax.semilogy(x, y)".to_string(),
                FigKind::Loglog => "ax.loglog(x, y)".to_string(),
                FigKind::Heatmap => format!("im = ax.imshow(y, cmap='{}', aspect='auto')", py_cmap(f.colormap)),
                FigKind::Contour => format!("im = ax.contour(y, 10, cmap='{}')", py_cmap(f.colormap)),
                FigKind::Surf => format!(
                    "ax.remove()\nax = fig.add_subplot(projection='3d')\nX, Y = np.meshgrid(range(y.shape[1]), range(y.shape[0]))\nim = ax.plot_surface(X, Y, y, cmap='{}')",
                    py_cmap(f.colormap)
                ),
                FigKind::Mesh => format!(
                    "ax.remove()\nax = fig.add_subplot(projection='3d')\nX, Y = np.meshgrid(range(y.shape[1]), range(y.shape[0]))\nax.plot_wireframe(X, Y, y, color='{}', linewidth=0.8)",
                    hex(f.lines.first().map(|l| l.color).unwrap_or(ORDER[0]))
                ),
                FigKind::Plot3 => "ax.remove()\nax = fig.add_subplot(projection='3d')\nax.plot(y[:, 0], y[:, 1], y[:, 2])".to_string(),
                FigKind::Scatter3 => "ax.remove()\nax = fig.add_subplot(projection='3d')\nax.scatter(y[:, 0], y[:, 1], y[:, 2])".to_string(),
                FigKind::Stem3 => "ax.remove()\nax = fig.add_subplot(projection='3d')\nax.stem(y[:, 0], y[:, 1], y[:, 2])".to_string(),
                FigKind::Bar3 => format!(
                    "ax.remove()\nax = fig.add_subplot(projection='3d')\n_sd_x, _sd_y = np.meshgrid(np.arange(y.shape[1]), np.arange(y.shape[0]))\n_sd_z = y.ravel()\n_sd_cmap = __import__('matplotlib').colormaps['{}']\nax.bar3d(_sd_x.ravel(), _sd_y.ravel(), np.zeros(_sd_z.size), 0.7, 0.7, _sd_z, color=_sd_cmap((_sd_z - _sd_z.min()) / ((_sd_z.max() - _sd_z.min()) or 1)))",
                    py_cmap(f.colormap)
                ),
                FigKind::Surfc => format!(
                    "ax.remove()\nax = fig.add_subplot(projection='3d')\nX, Y = np.meshgrid(range(y.shape[1]), range(y.shape[0]))\nim = ax.plot_surface(X, Y, y, cmap='{0}')\nax.contour(X, Y, y, 10, zdir='z', offset=y.min(), cmap='{0}')",
                    py_cmap(f.colormap)
                ),
                FigKind::Contour3 => format!(
                    "ax.remove()\nax = fig.add_subplot(projection='3d')\nX, Y = np.meshgrid(range(y.shape[1]), range(y.shape[0]))\nim = ax.contour(X, Y, y, 10, cmap='{}')",
                    py_cmap(f.colormap)
                ),
                FigKind::Waterfall => "ax.remove()\nax = fig.add_subplot(projection='3d')\nX, Y = np.meshgrid(range(y.shape[1]), range(y.shape[0]))\nax.plot_wireframe(X, Y, y, rstride=1, cstride=0)".to_string(),
                FigKind::Ribbon => "ax.remove()\nax = fig.add_subplot(projection='3d')\nfor i in range(y.shape[1]):\n    ax.plot_surface(np.array([[i - 0.3, i + 0.3]] * y.shape[0]), np.repeat(np.arange(y.shape[0])[:, None], 2, axis=1), np.repeat(y[:, [i]], 2, axis=1))".to_string(),
                FigKind::Barh if matrix => format!(
                    "_sd_width = 0.8 / y.shape[1]\n_sd_offsets = (np.arange(y.shape[1]) - (y.shape[1] - 1) / 2) * _sd_width\nfor i in range(y.shape[1]):\n    ax.barh(x + _sd_offsets[i], y[:, i], height=_sd_width, color=[{colors}][i % {color_count}], label=f'data{{i+1}}')",
                    color_count = f.lines.len().max(1)
                ),
                FigKind::Barh => "ax.barh(x, y)".to_string(),
                FigKind::BarStacked => "_sd_cols = y if y.ndim == 2 else y[:, None]\n_sd_base = np.zeros(y.shape[0])\nfor i in range(_sd_cols.shape[1]):\n    ax.bar(x, _sd_cols[:, i], bottom=_sd_base, label=f'data{i+1}')\n    _sd_base = _sd_base + _sd_cols[:, i]".to_string(),
                FigKind::BarhStacked => "_sd_cols = y if y.ndim == 2 else y[:, None]\n_sd_base = np.zeros(y.shape[0])\nfor i in range(_sd_cols.shape[1]):\n    ax.barh(x, _sd_cols[:, i], left=_sd_base, label=f'data{i+1}')\n    _sd_base = _sd_base + _sd_cols[:, i]".to_string(),
                FigKind::Pareto => "_sd_y = np.sort(np.abs(np.ravel(y)))[::-1]\n_sd_x = np.arange(1, len(_sd_y) + 1)\nax.bar(_sd_x, _sd_y)\n_sd_ax2 = ax.twinx()\n_sd_ax2.plot(_sd_x, np.cumsum(_sd_y) / _sd_y.sum() * 100, 'o-', color='tab:orange')\n_sd_ax2.set_ylim(0, 100)\n_sd_ax2.set_ylabel('%')".to_string(),
                FigKind::Bubblechart => "_sd_size = 30 + 400 * (y - y.min()) / ((y.max() - y.min()) or 1)\nax.scatter(x, y, s=_sd_size, alpha=0.55)".to_string(),
                FigKind::Spy => "ax.spy(y)".to_string(),
                FigKind::Donut => "ax.pie(np.abs(np.ravel(y)), autopct='%1.0f%%', wedgeprops=dict(width=0.45))".to_string(),
                FigKind::Polarplot => "ax.plot(np.linspace(0, 2 * np.pi, y.shape[0]), y)".to_string(),
                FigKind::Polarscatter => "ax.scatter(np.linspace(0, 2 * np.pi, y.shape[0]), y)".to_string(),
                FigKind::Polarhistogram => "ax.hist(np.mod(np.ravel(y), 2 * np.pi), bins=np.linspace(0, 2 * np.pi, 21))".to_string(),
                FigKind::Contourf => format!("im = ax.contourf(y, 10, cmap='{}')", py_cmap(f.colormap)),
                FigKind::Image | FigKind::Imagesc => format!("im = ax.imshow(y, cmap='{}', aspect='auto', extent=(0.5, y.shape[1] + 0.5, y.shape[0] + 0.5, 0.5))", py_cmap(f.colormap)),
                FigKind::Pcolor => format!("im = ax.pcolormesh(y, cmap='{}', edgecolors='k', linewidth=0.3)", py_cmap(f.colormap)),
            };
            let mut body = vec![
                "y = np.asarray(y, dtype=float)".to_string(),
                "if y.ndim == 2 and 1 in y.shape: y = y.ravel()".to_string(),
                "x = np.arange(1, y.shape[0] + 1)".to_string(),
                if f.kind.is_polar() { "fig, ax = plt.subplots(subplot_kw={'projection': 'polar'})" } else { "fig, ax = plt.subplots()" }.to_string(),
            ];
            body.extend(call.lines().map(str::to_string));
            if f.kind.is_3d() {
                body.push(format!("ax.view_init(elev={}, azim={})", julia_float(f.el as f64), julia_float(f.az as f64)));
            }
            if !f.title.is_empty() {
                body.push(format!("ax.set_title({:?})", f.title));
            }
            if f.kind.is_3d() && !f.zlabel.is_empty() {
                body.push(format!("ax.set_zlabel({:?})", f.zlabel));
            }
            if !f.xlabel.is_empty() {
                body.push(format!("ax.set_xlabel({:?})", f.xlabel));
            }
            if !f.ylabel.is_empty() {
                body.push(format!("ax.set_ylabel({:?})", f.ylabel));
            }
            if f.xgrid || f.ygrid {
                body.push(format!("ax.grid(True, axis='{}')", if f.xgrid && f.ygrid { "both" } else if f.xgrid { "x" } else { "y" }));
            }
            if f.axes_color != Color32::WHITE {
                body.push(format!("ax.set_facecolor('{}')", hex(f.axes_color)));
            }
            if f.kind.xy() {
                for k in &f.fits {
                    if let FitKind::Poly(n) = k {
                        body.push(format!("ax.plot(x, np.polyval(np.polyfit(x, y, {n}), x), label='{}')", k.legend()));
                    }
                }
            }
            if f.legend {
                body.push("ax.legend()".to_string());
            }
            if f.colorbar && f.kind.uses_grid() {
                body.push("fig.colorbar(im)".to_string());
            }
            if kernel_image {
                let subplots = if f.kind.is_polar() { "ax = fig.subplots(subplot_kw={'projection': 'polar'})" } else { "ax = fig.subplots()" };
                body.splice(3..4, ["fig = Figure()".to_string(), subplots.to_string()]);
                body.extend([
                    "with BytesIO() as png:".to_string(),
                    "    fig.savefig(png, format='png')".to_string(),
                    "    display(Image(data=png.getvalue(), format='png'))".to_string(),
                ]);
                let imports = [
                    "import numpy as np",
                    "from io import BytesIO",
                    "from IPython.display import Image, display",
                    "from matplotlib.figure import Figure",
                ];
                let inner = imports.into_iter().chain(body.iter().map(String::as_str))
                    .map(|line| format!("    {line}")).collect::<Vec<_>>().join("\n");
                let number = |value: Option<f64>| match value {
                    Some(value) if value.is_finite() => value.to_string(),
                    Some(value) if value.is_infinite() && value.is_sign_negative() => "float('-inf')".into(),
                    Some(value) if value.is_infinite() => "float('inf')".into(),
                    _ => "float('nan')".into(),
                };
                let rows = (0..f.data.nrows()).map(|row| {
                    let cells = (0..f.data.ncols()).map(|col| number(f.data.at(row, col)))
                        .collect::<Vec<_>>().join(", ");
                    format!("[{cells}]")
                }).collect::<Vec<_>>().join(", ");
                let program = format!("def render(y):\n{inner}\nrender([{rows}])\n");
                let program = serde_json::to_string(&program).expect("Python program string");
                return format!("exec({program}, {{}})\n");
            }
            body.push("plt.show()".to_string());
            body.push("return fig".to_string());
            let inner = body.iter().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n");
            let head = "import numpy as np\nimport matplotlib.pyplot as plt\n\n";
            if function {
                format!("{head}def create_figure(y):\n    \"\"\"Recria a {} a partir dos dados (gerado pelo MATCraft).\"\"\"\n{inner}\n\n\ncreate_figure({v})\n", f.name())
            } else {
                format!("{head}def _figura(y):\n{inner}\n\n_figura({v})\n")
            }
        }
        Lang::Julia => {
            let call = match f.kind {
                FigKind::Plot => format!("plot({v}; label=\"data1\")"),
                FigKind::Area => format!("plot({v}; fillrange=0, label=\"data1\")"),
                FigKind::Bar => format!("bar({v})"),
                FigKind::Scatter => format!("scatter({v})"),
                FigKind::Pie => format!("pie(abs.(vec({v})))"),
                FigKind::Histogram => format!("histogram(vec({v}))"),
                FigKind::Stairs => format!("plot({v}; seriestype=:steppost)"),
                FigKind::Stem => format!("plot({v}; seriestype=:sticks, markershape=:circle)"),
                FigKind::Semilogx => format!("plot({v}; xscale=:log10)"),
                FigKind::Semilogy => format!("plot({v}; yscale=:log10)"),
                FigKind::Loglog => format!("plot({v}; xscale=:log10, yscale=:log10)"),
                FigKind::Heatmap => format!("heatmap({v})"),
                FigKind::Contour => format!("contour({v})"),
                FigKind::Surf => format!("surface({v}; camera=({}, {}))", julia_float(f.az as f64), julia_float(f.el as f64)),
                FigKind::Mesh => format!("wireframe({v}; camera=({}, {}))", julia_float(f.az as f64), julia_float(f.el as f64)),
                FigKind::Barh => format!("bar({v}; orientation=:h)"),
                FigKind::BarStacked => format!("bar({v}; bar_position=:stack)"),
                FigKind::BarhStacked => format!("bar({v}; bar_position=:stack, orientation=:h)"),
                FigKind::Pareto => format!("bar(sort(abs.(vec({v})); rev=true))"),
                FigKind::Bubblechart => format!("scatter(vec({v}); markersize=6 .+ 14 .* (vec({v}) .- minimum({v})) ./ max(eps(), maximum({v}) - minimum({v})), markeralpha=0.55)"),
                FigKind::Spy => format!("heatmap(Float64.({v} .!= 0); color=cgrad([:white, :black]), colorbar=false, yflip=true)"),
                FigKind::Donut => format!("pie(abs.(vec({v})))"),
                FigKind::Polarplot => format!("plot(range(0, 2pi; length=size({v}, 1)), {v}; proj=:polar)"),
                FigKind::Polarscatter => format!("scatter(range(0, 2pi; length=size({v}, 1)), {v}; proj=:polar)"),
                FigKind::Polarhistogram => format!("histogram(mod.(vec({v}), 2pi); proj=:polar, bins=range(0, 2pi; length=21))"),
                FigKind::Contourf => format!("contourf({v})"),
                FigKind::Image | FigKind::Imagesc | FigKind::Pcolor => format!("heatmap({v}; yflip=true)"),
                FigKind::Plot3 => format!("plot({v}[:, 1], {v}[:, 2], {v}[:, 3])"),
                FigKind::Scatter3 | FigKind::Stem3 => format!("scatter({v}[:, 1], {v}[:, 2], {v}[:, 3])"),
                FigKind::Bar3 | FigKind::Surfc | FigKind::Ribbon => format!("surface({v}; camera=({}, {}))", julia_float(f.az as f64), julia_float(f.el as f64)),
                FigKind::Contour3 => format!("contour3d({v}; camera=({}, {}))", julia_float(f.az as f64), julia_float(f.el as f64)),
                FigKind::Waterfall => format!("wireframe({v}; camera=({}, {}))", julia_float(f.az as f64), julia_float(f.el as f64)),
            };
            let mut s = format!("using Plots\np = {call}\n");
            if !f.title.is_empty() {
                s.push_str(&format!("title!(p, {:?})\n", f.title));
            }
            if !f.xlabel.is_empty() {
                s.push_str(&format!("xlabel!(p, {:?})\n", f.xlabel));
            }
            if !f.ylabel.is_empty() {
                s.push_str(&format!("ylabel!(p, {:?})\n", f.ylabel));
            }
            s.push_str(&format!("plot!(p; grid={}, legend={})\ndisplay(p)\n", f.xgrid || f.ygrid, f.legend));
            if function {
                let body = s.strip_prefix("using Plots\n").unwrap_or(&s);
                format!(
                    "using Plots\nfunction create_figure({v})\n{}    p\nend\n",
                    body.lines().map(|l| format!("    {l}\n")).collect::<String>()
                )
            } else {
                s
            }
        }
        Lang::R => {
            let call = match f.kind {
                FigKind::Bar => format!("barplot({v})"),
                FigKind::Pie => format!("pie(abs({v}))"),
                FigKind::Histogram => format!("hist({v})"),
                FigKind::Heatmap => format!("image(t({v}))"),
                FigKind::Contour => format!("contour({v})"),
                FigKind::Surf => format!("persp({v}, theta = {}, phi = {}, col = 'lightblue')", julia_float(f.az as f64), julia_float(f.el as f64)),
                FigKind::Scatter => format!("plot({v})"),
                FigKind::Stairs => format!("plot({v}, type = 's')"),
                FigKind::Stem => format!("plot({v}, type = 'h')"),
                FigKind::Semilogx => format!("plot({v}, type = 'l', log = 'x')"),
                FigKind::Semilogy => format!("plot({v}, type = 'l', log = 'y')"),
                FigKind::Loglog => format!("plot({v}, type = 'l', log = 'xy')"),
                FigKind::Barh => format!("barplot(as.vector({v}), horiz = TRUE)"),
                FigKind::BarStacked => format!("barplot(t(as.matrix({v})))"),
                FigKind::BarhStacked => format!("barplot(t(as.matrix({v})), horiz = TRUE)"),
                FigKind::Pareto => format!("local({{ o <- sort(abs(as.vector({v})), decreasing = TRUE); b <- barplot(o); lines(b, cumsum(o), type = 'o', col = 'orange') }})"),
                FigKind::Bubblechart => format!("symbols(seq_along({v}), as.vector({v}), circles = abs(as.vector({v})), inches = 0.3, bg = 'lightblue')"),
                FigKind::Spy => format!("image(t(as.matrix({v}) != 0)[, nrow({v}):1], col = c('white', 'black'))"),
                FigKind::Donut => format!("{{ pie(abs(as.vector({v}))); symbols(0, 0, circles = 0.5, inches = FALSE, add = TRUE, bg = 'white') }}"),
                FigKind::Polarplot => format!("local({{ th <- seq(0, 2 * pi, length.out = length({v})); plot(abs({v}) * cos(th), abs({v}) * sin(th), type = 'l', asp = 1) }})"),
                FigKind::Polarscatter => format!("local({{ th <- seq(0, 2 * pi, length.out = length({v})); plot(abs({v}) * cos(th), abs({v}) * sin(th), asp = 1) }})"),
                FigKind::Polarhistogram => format!("hist(as.vector({v}) %% (2 * pi), breaks = seq(0, 2 * pi, length.out = 21))"),
                FigKind::Contourf => format!("filled.contour(as.matrix({v}))"),
                FigKind::Image | FigKind::Imagesc | FigKind::Pcolor => format!("image(t(as.matrix({v}))[, nrow({v}):1])"),
                FigKind::Mesh | FigKind::Waterfall => format!("persp({v}, theta = {}, phi = {}, col = NA)", julia_float(f.az as f64), julia_float(f.el as f64)),
                FigKind::Bar3 | FigKind::Surfc | FigKind::Ribbon => format!("persp({v}, theta = {}, phi = {}, col = 'lightblue')", julia_float(f.az as f64), julia_float(f.el as f64)),
                FigKind::Contour3 => format!("contour({v})"),
                FigKind::Plot3 => format!("plot({v}[, 1], {v}[, 2], type = 'l')"),
                FigKind::Scatter3 => format!("plot({v}[, 1], {v}[, 2])"),
                FigKind::Stem3 => format!("plot({v}[, 1], {v}[, 2], type = 'h')"),
                _ => format!("plot({v}, type = 'l', col = '{}')", hex(f.lines.first().map(|l| l.color).unwrap_or(ORDER[0]))),
            };
            let mut s = format!("{call}\n");
            if !f.title.is_empty() || !f.xlabel.is_empty() || !f.ylabel.is_empty() {
                s.push_str(&format!("title(main = {:?}, xlab = {:?}, ylab = {:?})\n", f.title, f.xlabel, f.ylabel));
            }
            if f.xgrid || f.ygrid {
                s.push_str("grid()\n");
            }
            if function {
                format!("create_figure <- function({v}) {{\n{}}}\n", s.lines().map(|l| format!("  {l}\n")).collect::<String>())
            } else {
                s
            }
        }
    }
}

/// Literais de caractere de .m usam apóstrofos duplicados; quebras de linha
/// precisam ficar fora do literal para que o script mantenha sua sintaxe.
fn octave_text(text: &str) -> String {
    if !text.contains(['\n', '\r']) {
        return format!("'{}'", text.replace('\'', "''"));
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let parts = text.split('\n').map(|part| format!("'{}'", part.replace('\'', "''")));
    format!("[{}]", parts.collect::<Vec<_>>().join(" char(10) "))
}

fn octave_vector(values: &[f64]) -> String {
    let values = values.iter().map(|value| {
        if value.is_nan() {
            "NaN".into()
        } else if *value == f64::INFINITY {
            "Inf".into()
        } else if *value == f64::NEG_INFINITY {
            "-Inf".into()
        } else {
            value.to_string()
        }
    }).collect::<Vec<_>>().join(" ");
    format!("[{values}]")
}

fn octave_legend_location(location: LegendLocation) -> &'static str {
    use LegendLocation::*;
    match location {
        Northeast => "northeast",
        North => "north",
        Northwest => "northwest",
        East => "east",
        West => "west",
        Southeast => "southeast",
        South => "south",
        Southwest => "southwest",
        NortheastOutside => "northeastoutside",
        NorthOutside => "northoutside",
        NorthwestOutside => "northwestoutside",
        EastOutside => "eastoutside",
        WestOutside => "westoutside",
        SoutheastOutside => "southeastoutside",
        SouthOutside => "southoutside",
        SouthwestOutside => "southwestoutside",
        Best => "best",
        BestOutside => "bestoutside",
    }
}

fn octave_code(f: &Fig, function: bool) -> String {
    use FigKind::*;
    let kind = f.kind;
    let mut body = String::from("fig = figure();\n");
    if !kind.is_3d() && !kind.cell_grid() {
        body.push_str("if isvector(y), y = y(:); end\n");
    }
    let has_series = kind.xy() || matches!(kind,
        Bar | Barh | BarStacked | BarhStacked | Bubblechart | Plot3 | Scatter3 | Stem3 | Polarplot | Polarscatter
    );
    let call = match kind {
        Plot | Semilogx | Semilogy | Loglog => "h = plot(y);",
        Area => "h = area(y);",
        Bar => "h = bar(y);",
        Scatter => "h = scatter(1:numel(y), y);",
        Pie => "pie(abs(y(:)));",
        Histogram => "hist(y(:));",
        Stairs => "h = stairs(y);",
        Stem => "h = stem(y);",
        Heatmap | Imagesc => "imagesc(y);",
        Contour => "contour(y, 10);",
        Surf => "surf(y);",
        Barh => "h = barh(y);",
        BarStacked => "h = bar(y, 'stacked');",
        BarhStacked => "h = barh(y, 'stacked');",
        Pareto => "pareto(abs(y(:)));",
        Bubblechart => "span = max(y) - min(y);\nh = scatter(1:numel(y), y, 30 + 400 * (y - min(y)) / max(eps, span), 'filled');",
        Spy => "spy(y);",
        Donut => "pie(abs(y(:)));\nhold on;\nangle = linspace(0, 2*pi, 128);\nhole = patch(0.45*cos(angle), 0.45*sin(angle), get(gca, 'Color'), 'EdgeColor', 'none');\nhold off;",
        Polarplot => "h = polar(linspace(0, 2*pi, numel(y)), abs(y));",
        Polarscatter => "h = polar(linspace(0, 2*pi, numel(y)), abs(y), 'o');",
        Polarhistogram => concat!(
            "edges = linspace(0, 2*pi, 21);\n",
            "angles = mod(y(isfinite(y)), 2*pi);\n",
            "counts = histc(angles, edges);\n",
            "h = polar(0, max([counts(:); 1]), '.');\n",
            "set(h, 'Visible', 'off');\n",
            "hold on;\n",
            "for k = 1:numel(edges)-1\n",
            "    angle = linspace(edges(k), edges(k+1), 16);\n",
            "    patch([0 counts(k)*cos(angle) 0], [0 counts(k)*sin(angle) 0], [0 0.447 0.741]);\n",
            "end\n",
            "hold off;"
        ),
        Contourf => "contourf(y, 10);",
        Image => "image(y, 'CDataMapping', 'scaled');",
        Pcolor => "pcolor(y);",
        Mesh => "mesh(y);",
        Plot3 => "h = plot3(y(:,1), y(:,2), y(:,3));",
        Scatter3 => "h = scatter3(y(:,1), y(:,2), y(:,3));",
        Stem3 => "h = stem3(y(:,1), y(:,2), y(:,3));",
        Bar3 => concat!(
            "faces = [1 2 3 4; 5 6 7 8; 1 2 6 5; 2 3 7 6; 3 4 8 7; 4 1 5 8];\n",
            "for row = 1:size(y, 1)\n",
            "    for col = 1:size(y, 2)\n",
            "        value = y(row, col);\n",
            "        if ~isfinite(value), continue; end\n",
            "        x = col + [-0.35 0.35 0.35 -0.35]';\n",
            "        r = row + [-0.35 -0.35 0.35 0.35]';\n",
            "        vertices = [x r zeros(4,1); x r repmat(value,4,1)];\n",
            "        patch('Faces', faces, 'Vertices', vertices, ...\n",
            "              'FaceVertexCData', repmat(value,8,1), 'FaceColor', 'flat');\n",
            "    end\n",
            "end"
        ),
        Surfc => "surfc(y);",
        Contour3 => "contour3(y, 10);",
        Waterfall => "waterfall(y);",
        Ribbon => "ribbon(y);",
    };
    writeln!(body, "{call}").unwrap();

    let axes_color = f.axes_fill();
    let rgb = |c: Color32| octave_vector(&[c.r() as f64 / 255.0, c.g() as f64 / 255.0, c.b() as f64 / 255.0]);
    writeln!(body, "set(gca, 'Color', {});", rgb(axes_color)).unwrap();
    if kind == Donut {
        writeln!(body, "set(hole, 'FaceColor', {});", rgb(axes_color)).unwrap();
    }
    if matches!(kind, Plot | Semilogx | Semilogy | Loglog | Stairs | Stem | Plot3 | Stem3) {
        for (i, line) in f.lines.iter().take(if kind.is_xyz() { 1 } else { usize::MAX }).enumerate() {
            writeln!(body, "if numel(h) >= {n}, set(h({n}), 'Color', {color}, 'LineWidth', {width}, 'LineStyle', '{dash}', 'Marker', '{marker}'); end",
                n = i + 1, color = rgb(line.color), width = line.width, dash = line.dash.spec(),
                marker = if line.marker == Marker::None { "none" } else { line.marker.spec() }).unwrap();
        }
    }

    if kind.is_3d() {
        writeln!(body, "view({}, {});", f.az, f.el).unwrap();
    }
    let title = if f.title.is_empty() { &f.subtitle } else { &f.title };
    if !title.is_empty() {
        let title = if !f.title.is_empty() && !f.subtitle.is_empty() {
            format!("{{{}, {}}}", octave_text(title), octave_text(&f.subtitle))
        } else {
            octave_text(title)
        };
        writeln!(body, "title({title});").unwrap();
    }

    if !kind.is_pie() && !kind.is_polar() {
        let x_limits = f.view.map(|[x0, x1, _, _]| [x0, x1]);
        let y_limits = f.view.map(|[_, _, y0, y1]| [y0, y1]);
        let axes = [
            ('x', 'X', &f.inspector.x_axis, &f.xlabel, f.xgrid, x_limits, matches!(kind, Semilogx | Loglog)),
            ('y', 'Y', &f.inspector.y_axis, &f.ylabel, f.ygrid, y_limits, matches!(kind, Semilogy | Loglog)),
            ('z', 'Z', &f.inspector.z_axis, &f.zlabel, f.zgrid, None, false),
        ];
        for (axis, property, props, label, grid, legacy_limits, log_default) in axes.into_iter().take(if kind.is_3d() { 3 } else { 2 }) {
            let scale = props.scale.unwrap_or(if log_default { AxisScale::Log } else { AxisScale::Linear });
            let scale = if scale == AxisScale::Log { "log" } else { "linear" };
            writeln!(body, "set(gca, '{property}Scale', '{scale}');").unwrap();
            if let Some(limits) = props.limits.or(legacy_limits) {
                writeln!(body, "{axis}lim({});", octave_vector(&limits)).unwrap();
            }
            if let Some(ticks) = &props.ticks {
                writeln!(body, "{axis}ticks({});", octave_vector(ticks)).unwrap();
            }
            if !label.is_empty() {
                writeln!(body, "{axis}label({});", octave_text(label)).unwrap();
            }
            let grid = if grid { "on" } else { "off" };
            let minor = if f.minor_grid { "on" } else { "off" };
            writeln!(body, "set(gca, '{property}Grid', '{grid}', '{property}MinorGrid', '{minor}');").unwrap();
        }
        writeln!(body, "box('{}');", if f.box_on { "on" } else { "off" }).unwrap();
    }
    if f.legend && has_series {
        let legend = &f.inspector.legend;
        let location = octave_legend_location(legend.location);
        let orientation = match legend.orientation {
            LegendOrientation::Vertical => "vertical",
            LegendOrientation::Horizontal => "horizontal",
        };
        // Os handles mantêm os rótulos alinhados às séries, inclusive com matrizes.
        body.push_str("labels = arrayfun(@(k) sprintf('data%d', k), 1:numel(h), 'UniformOutput', false);\n");
        for (i, label) in legend.labels.iter().enumerate() {
            if let Some(label) = label.as_ref().filter(|label| !label.is_empty()) {
                writeln!(body, "if numel(h) >= {n}, labels{{{n}}} = {label}; end", n = i + 1, label = octave_text(label)).unwrap();
            }
        }
        writeln!(body, "legend(h, labels, 'Location', '{location}', 'Orientation', '{orientation}');").unwrap();
    }
    if kind.plotly_colorscale() {
        let colors = (0..64).map(|i| {
            let color = rgb(f.colormap.at(i as f64 / 63.0));
            color[1..color.len()-1].to_string()
        }).collect::<Vec<_>>().join(";\n    ");
        writeln!(body, "colormap([{colors}]);").unwrap();
        if f.colorbar {
            use ColorbarLocation::*;
            let (location, tick_axis) = match f.inspector.colorbar.location {
                North => ("north", 'X'),
                South => ("south", 'X'),
                East => ("east", 'Y'),
                West => ("west", 'Y'),
                NorthOutside => ("northoutside", 'X'),
                SouthOutside => ("southoutside", 'X'),
                EastOutside => ("eastoutside", 'Y'),
                WestOutside => ("westoutside", 'Y'),
            };
            body.push_str("caxis('auto');\n");
            writeln!(body, "cb = colorbar('Location', '{location}');").unwrap();
            if let Some(ticks) = &f.inspector.colorbar.ticks {
                writeln!(body, "if isprop(cb, 'Ticks')\n    set(cb, 'Ticks', {ticks});\nelse\n    set(cb, '{tick_axis}Tick', {ticks});\nend", ticks = octave_vector(ticks)).unwrap();
            }
        }
    }

    if function {
        let inner = body.lines().map(|line| format!("    {line}\n")).collect::<String>();
        format!("function fig = create_figure(y)\n{inner}end\n")
    } else {
        format!("y = {};\n{body}", f.var)
    }
}

fn py_style(f: &Fig) -> String {
    let l = match f.lines.first() {
        Some(l) => l,
        None => return String::new(),
    };
    let mut s = format!(", color='{}', linewidth={}, linestyle='{}'", hex(l.color), l.width, l.dash.spec());
    if l.marker != Marker::None {
        s.push_str(&format!(", marker='{}'", l.marker.spec()));
    }
    s.push_str(", label='data1'");
    s
}

pub(super) fn py_cmap(c: Colormap) -> &'static str {
    match c {
        Colormap::Parula => "viridis",
        other => other.label(),
    }
}

#[cfg(test)]
mod tests {
    use super::{code, Fig, FigData, FigKind};
    use crate::figure::model::{AxisScale, ColorbarLocation, LegendLocation, LegendOrientation};
    use crate::lang::Lang;

    #[test]
    fn octave_code_applies_inspector_scale_limits_ticks_and_legend() {
        let mut fig = Fig::new(1, "samples", FigKind::Semilogy, FigData::from_vec(&[1.0, 10.0, 100.0]));
        fig.view = Some([1.0, 100.0, 1.0, 10.0]);
        fig.inspector.x_axis.scale = Some(AxisScale::Log);
        fig.inspector.y_axis.scale = Some(AxisScale::Linear);
        fig.inspector.y_axis.limits = Some([0.5, 100.0]);
        fig.inspector.x_axis.ticks = Some(vec![1.0, 10.0, 100.0]);
        fig.inspector.y_axis.ticks = Some(vec![]);
        fig.legend = true;
        fig.inspector.legend.location = LegendLocation::SouthwestOutside;
        fig.inspector.legend.orientation = LegendOrientation::Horizontal;
        fig.inspector.legend.labels = vec![Some("L'axe".into())];

        let lang = Lang::from_kernel_language("octave").plot_lang();
        let script = code(&fig, lang, false);
        assert!(script.starts_with("y = samples;\n"));
        let function = code(&fig, lang, true);
        assert!(function.starts_with("function fig = create_figure(y)\n"));
        for generated in [script, function] {
            for expected in [
                "plot(y);",
                "set(gca, 'XScale', 'log');",
                "set(gca, 'YScale', 'linear');",
                "xlim([1 100]);",
                "ylim([0.5 100]);",
                "xticks([1 10 100]);",
                "yticks([]);",
                "labels{1} = 'L''axe';",
                "legend(h, labels, 'Location', 'southwestoutside', 'Orientation', 'horizontal');",
            ] {
                assert!(generated.contains(expected), "missing {expected} in {generated}");
            }
        }
    }

    #[test]
    fn octave_surface_code_applies_z_axis_and_colorbar() {
        let data = FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] };
        let mut fig = Fig::new(1, "surface_data", FigKind::Surf, data);
        fig.inspector.z_axis.limits = Some([1.0, 5.0]);
        fig.inspector.z_axis.ticks = Some(vec![1.0, 3.0, 5.0]);
        fig.colorbar = true;
        fig.inspector.colorbar.location = ColorbarLocation::NorthOutside;
        fig.inspector.colorbar.ticks = Some(vec![1.0, 2.0]);

        let generated = code(&fig, Lang::Matlab, false);
        for expected in [
            "zlim([1 5]);",
            "zticks([1 3 5]);",
            "caxis('auto');",
            "colorbar('Location', 'northoutside');",
            "set(cb, 'XTick', [1 2]);",
        ] {
            assert!(generated.contains(expected), "missing {expected} in {generated}");
        }
    }
}
