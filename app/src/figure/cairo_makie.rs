// SPDX-License-Identifier: AGPL-3.0-or-later

use super::analysis::{fmt_g, stats, STAT_NAMES};
use super::codegen::{julia_colormap, julia_data_literal, julia_string};
use super::export::hex;
use super::{Fig, FigKind, ORDER};

pub(crate) fn supports_annotation(kind: FigKind, annotation: super::Annot) -> bool {
    use super::Annot::*;
    use FigKind::*;
    match annotation {
        Legend => matches!(kind, Plot | Scatter | Semilogx | Semilogy | Loglog),
        Colorbar => matches!(kind, Heatmap | Image | Imagesc | Pcolor | Contour | Contourf | Surf | Contour3 | Surfc),
        ZLabel | ZGrid => kind.is_3d(),
        XLabel | YLabel | XGrid | YGrid => !kind.is_polar() && !kind.is_pie(),
        MinorGrid | Box => !kind.is_3d() && !kind.is_polar() && !kind.is_pie(),
        _ => true,
    }
}

pub(crate) fn cairo_makie_code(fig: &Fig, variable: Option<&str>) -> String {
    let data = variable.map_or_else(
        || julia_data_literal(&fig.data),
        |name| format!("getfield(Main, Symbol({}))", quote(name)),
    );
    render(fig, &data, true)
}

pub(super) fn source(fig: &Fig, function: bool) -> String {
    if function {
        let body = render(fig, "input_data", false);
        format!("function draw_figure(input_data)\n{body}end\n")
    } else {
        render(fig, &julia_data_literal(&fig.data), false)
    }
}

fn quote(value: &str) -> String {
    julia_string(value).replace('$', "\\$")
}

fn render(fig: &Fig, data: &str, include_plot_area: bool) -> String {
    let title = quote(&[fig.title.as_str(), fig.subtitle.as_str()].into_iter()
        .filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n"));
    let xlabel = quote(&fig.xlabel);
    let ylabel = quote(&fig.ylabel);
    let color = quote(&hex(fig.lines.first().map_or(ORDER[0], |line| line.color)));
    let colormap = julia_colormap(fig.colormap);
    use FigKind::*;
    let font_size = fig.font_size;
    let background = quote(&hex(fig.bg()));
    let axes_color = quote(&hex(fig.axes_fill()));
    let axis = if fig.kind.is_3d() {
        let zlabel = quote(&fig.zlabel);
        format!(r#"begin
                cm.Label(figure[0, 1], {title}; tellwidth=false)
                scene = cm.LScene(figure[1, 1]; scenekw=(clear=true, backgroundcolor={axes_color}))
                decorations = scene.scene[cm.Makie.OldAxis]
                decorations[:names][][:axisnames][] = ({xlabel}, {ylabel}, {zlabel})
                decorations[:showgrid][] = ({}, {}, {})
                scene
            end"#, fig.xgrid, fig.ygrid, fig.zgrid)
    } else if fig.kind.is_polar() {
        format!("cm.PolarAxis(figure[1, 1]; title={title})")
    } else {
        let xscale = if matches!(fig.kind, Semilogx | Loglog) { "log10" } else { "identity" };
        let yscale = if matches!(fig.kind, Semilogy | Loglog) { "log10" } else { "identity" };
        format!("cm.Axis(figure[1, 1]; title={title}, xlabel={xlabel}, ylabel={ylabel}, xscale={xscale}, yscale={yscale}, xgridvisible={}, ygridvisible={}, xminorgridvisible={}, yminorgridvisible={}, topspinevisible={}, rightspinevisible={}, backgroundcolor={axes_color})", fig.xgrid, fig.ygrid, fig.minor_grid, fig.minor_grid, fig.box_on, fig.box_on)
    };
    let draw = match fig.kind {
        Plot | Semilogx | Semilogy | Loglog => format!("cm.lines!(axis, x, y; color=series_color, linewidth=series_width, linestyle=series_dash, label=\"data \" * string(i))"),
        Scatter => format!("cm.scatter!(axis, x, y; color=series_color, label=\"data \" * string(i))"),
        Bubblechart => format!("cm.scatter!(axis, x, y; color={color}, markersize=6 .+ 14 .* abs.(y) ./ max(eps(), maximum(abs, filter(isfinite, y); init=0.0)))"),
        Area => format!("cm.band!(axis, x, zero.(y), y; color={color})"),
        Bar | Barh => format!("cm.barplot!(axis, x, y; color={color}, direction=:{} )", if fig.kind == Barh { "x" } else { "y" }),
        BarStacked | BarhStacked => format!("cm.barplot!(axis, repeat(axes(data, 1), size(data, 2)), vec(data); stack=repeat(axes(data, 2); inner=size(data, 1)), color={color}, direction=:{})", if fig.kind == BarhStacked { "x" } else { "y" }),
        Pareto => format!("cm.barplot!(axis, x, sort(abs.(y); rev=true); color={color})"),
        Histogram => format!("cm.hist!(axis, filter(isfinite, y); color={color})"),
        Stairs => format!("cm.stairs!(axis, x, y; step=:post, color={color})"),
        Stem => format!("cm.stem!(axis, x, y; color={color})"),
        Pie | Donut => format!("cm.pie!(axis, abs.(filter(isfinite, vec(data))); inner_radius={})
            cm.hidedecorations!(axis)
            cm.hidespines!(axis)
            axis.aspect = cm.DataAspect()", if fig.kind == Donut { 0.5 } else { 0.0 }),
        Polarplot | Polarscatter => format!("cm.{}(axis, range(0, 2pi; length=length(y)), y; color={color})", if fig.kind == Polarplot { "lines!" } else { "scatter!" }),
        Polarhistogram => format!("angles = mod.(filter(isfinite, vec(data)), 2pi)
            bins = range(0, 2pi; length=21)
            counts = [count(a -> lo <= a < hi, angles) for (lo, hi) in zip(bins[1:end-1], bins[2:end])]
            cm.stairs!(axis, bins, [counts; first(counts)]; step=:post, color={color})"),
        Plot3 | Scatter3 => format!("cm.{}(axis, data[:,1], data[:,2], data[:,3]; color={color})", if fig.kind == Plot3 { "lines!" } else { "scatter!" }),
        Stem3 => format!("for (x, y, z) in eachrow(data)
                cm.lines!(axis, [x,x], [y,y], [0,z]; color={color})
            end
            cm.scatter!(axis, data[:,1], data[:,2], data[:,3]; color={color})"),
        Spy => "cm.heatmap!(axis, permutedims(isfinite.(data) .& (data .!= 0)); colormap=[:white, :black])
            axis.yreversed = true".into(),
        Bar3 => format!(r#"for i in axes(data,1), j in axes(data,2)
                z = data[i,j]
                isfinite(z) || continue
                cm.mesh!(axis, cm.Rect3f(cm.Point3f(j - 0.4,i - 0.4,min(0,z)), cm.Vec3f(0.8,0.8,abs(z))); color={color})
            end"#),
        Waterfall | Ribbon => {
            let plot = if fig.kind == Waterfall {
                format!("cm.lines!(axis, x, fill(i,length(x)), y; color={color})")
            } else {
                format!("cm.surface!(axis, x, [i - 0.25,i + 0.25], hcat(y,y); colormap=:{colormap})")
            };
            format!("for i in axes(data,1)\n                y = data[i,:]\n                x = eachindex(y)\n                {plot}\n            end")
        }
        Heatmap | Image | Imagesc | Pcolor | Contour | Contourf | Surf | Mesh | Contour3 | Surfc => {
            let method = match fig.kind {
                Contour | Contour3 => "contour!",
                Contourf => "contourf!",
                Surf | Surfc => "surface!",
                Mesh => "wireframe!",
                _ => "heatmap!",
            };
            let style = if method == "wireframe!" { format!("color={color}") } else { format!("colormap=:{colormap}") };
            let colorbar = if fig.colorbar && method != "wireframe!" { "\n            cm.Colorbar(figure[1, 2], plot)" } else { "" };
            let reverse = if matches!(fig.kind, Image | Imagesc) { "\n            axis.yreversed = true" } else { "" };
            let floor_contour = if fig.kind == Surfc {
                format!("\n            cm.contour!(axis, permutedims(data); transformation=(:xy, minimum(filter(isfinite, vec(data)))), colormap=:{colormap})")
            } else { String::new() };
            let args = if fig.kind == Mesh {
                "axes(data, 2), axes(data, 1), permutedims(data)"
            } else {
                "permutedims(data)"
            };
            format!("plot = cm.{method}(axis, {args}; {style}){colorbar}{reverse}{floor_contour}")
        }
    };
    let draw = if matches!(fig.kind, Plot | Semilogx | Semilogy | Loglog | Scatter | Bubblechart | Area | Bar | Barh | Pareto | Histogram | Stairs | Stem | Polarplot | Polarscatter) {
        let colors = fig.lines.iter().map(|line| quote(&hex(line.color))).collect::<Vec<_>>().join(", ");
        let widths = fig.lines.iter().map(|line| line.width.to_string()).collect::<Vec<_>>().join(", ");
        let dashes = fig.lines.iter().map(|line| match line.dash {
            super::Dash::Solid => "nothing",
            super::Dash::Dashed => ":dash",
            super::Dash::Dotted => ":dot",
            super::Dash::DashDot => ":dashdot",
        }).collect::<Vec<_>>().join(", ");
        format!(r#"colors = [{colors}]
            widths = [{widths}]
            dashes = [{dashes}]
            for (i, y) in enumerate(eachcol(data))
                x = eachindex(y)
                series_color = isempty(colors) ? {color} : colors[mod1(i,length(colors))]
                series_width = isempty(widths) ? 1.0 : widths[mod1(i,length(widths))]
                series_dash = isempty(dashes) ? nothing : dashes[mod1(i,length(dashes))]
                {draw}
            end"#)
    } else {
        draw
    };
    let limits = fig.view.filter(|_| !fig.kind.is_3d() && !fig.kind.is_polar() && !fig.kind.is_pie()).map_or_else(String::new, |[x0, x1, y0, y1]| {
        format!("cm.limits!(axis, {x0}, {x1}, {y0}, {y1})")
    });
    let legend = if fig.legend && matches!(fig.kind, Plot | Scatter | Semilogx | Semilogy | Loglog) {
        "cm.axislegend(axis)"
    } else { "" };
    let overlays = overlays(fig);
    let data = if fig.data.is_vector() { format!("vec({data})") } else { data.to_owned() };
    let include_plot_area = if include_plot_area { "true" } else { "false" };
    let (backend, render_output) = if fig.kind.is_3d() {
        ("WGLMakie", format!(r#"cm.Makie.center!(axis.scene)
            cm.Makie.update_cam!(axis.scene, deg2rad({}), deg2rad({}))
            bonito = cm.Bonito
            style = bonito.DOM.style("html,body{{margin:0;width:100%;height:100%;overflow:hidden}}")
            app = bonito.App() do
                bonito.DOM.div(style, cm.WithConfig(figure; resize_to=:body); id="matcraft-wgl")
            end
            io = IOBuffer()
            bonito.export_static(io, app; asset_server=bonito.NoServer(), connection=bonito.NoConnection())
            display("text/html", String(take!(io)))"#, fig.az, fig.el))
    } else {
        ("CairoMakie", r#"io = IOBuffer()
            show(io, MIME"image/svg+xml"(), figure; backend=cm)"#.to_owned())
    };
    let display_svg = if fig.kind.is_3d() { "" } else { r#"display("image/svg+xml", String(take!(io)))"# };
    format!(r#"let
    makie = get(Base.loaded_modules, Base.PkgId(Base.UUID("ee78f7c6-11fb-53f2-987a-cfe4a2b5a57a"), "Makie"), nothing)
    previous = isnothing(makie) ? missing : makie.current_backend()
    previous_inline = isnothing(makie) ? nothing : makie.ALWAYS_INLINE_PLOTS[]
    cm = Base.require(Main, :{backend})
    try
        Base.invokelatest() do
            data = {data}
            figure = cm.Figure(size=(800, 560), fontsize={font_size}, backgroundcolor={background})
            axis = {axis}
            {draw}
            {limits}
            {overlays}
            {legend}
            {render_output}
            if {include_plot_area} && axis isa cm.Axis
                bounds = axis.scene.viewport[]
                canvas = figure.scene.viewport[]
                (x, y), (w, h) = bounds.origin, bounds.widths
                width, height = canvas.widths
                println("__MATCRAFT_PLOT_AREA_V1__=", join((x / width, 1 - (y + h) / height, w / width, h / height), ','))
            end
            {display_svg}
        end
    finally
        Base.invokelatest(cm.Makie.set_active_backend!, previous)
        if !isnothing(previous_inline)
            cm.Makie.ALWAYS_INLINE_PLOTS[] = previous_inline
        end
    end
    nothing
end
"#)
}


fn overlays(fig: &Fig) -> String {
    if !fig.kind.xy() {
        return String::new();
    }
    let ([x0, x1, _, _], _, _) = fig.limits();
    let mut code = String::new();
    for (i, fit) in fig.computed_fits().iter().enumerate() {
        let color = quote(&hex(ORDER[(i + 2) % ORDER.len()]));
        let y = (0..=240).map(|step| fit.eval(x0 + (x1 - x0) * f64::from(step) / 240.0))
            .map(super::codegen::julia_float).collect::<Vec<_>>().join(", ");
        let label = quote(&fit.kind.legend());
        code.push_str(&format!("cm.lines!(axis, range({x0}, {x1}; length=241), [{y}]; color={color}, label={label})\n"));
        let mut annotation = Vec::new();
        if fig.show_eq { annotation.push(fit.equation(fig.fit_digits)); }
        if fig.show_r2 { annotation.push(format!("R² = {}", fmt_g(fit.r2, fig.fit_digits))); }
        if fig.show_norm { annotation.push(format!("Norm = {}", fmt_g(fit.norm_resid, fig.fit_digits))); }
        if !annotation.is_empty() {
            let label = quote(&annotation.join("\n"));
            code.push_str(&format!("cm.text!(axis, 0.03, {}; text={label}, space=:relative, align=(:left,:top), color={color})\n", 0.96 - i as f64 * 0.16));
        }
    }
    let (_, values) = fig.xy(fig.fit_series);
    if !values.is_empty() {
        let values = stats(&values);
        for &i in fig.stat_lines.iter().filter(|&&i| i < 6) {
            let value = super::codegen::julia_float(values[i]);
            let label = quote(&format!("y {}", STAT_NAMES[i]));
            code.push_str(&format!("cm.hlines!(axis, [{value}]; linestyle=:dash)\ncm.text!(axis, {x1}, {value}; text={label}, align=(:right,:bottom))\n"));
        }
    }
    code
}
