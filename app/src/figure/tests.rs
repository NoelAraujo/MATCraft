// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{analysis::fit, axes::{nice_ticks, tick_label}, model::KernelFigure};
use wire::{Kind, Variable};
use super::*;
use egui::{pos2, vec2, Color32, Rect};

fn one_pixel_png() -> Vec<u8> {
    let pixel = image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]));
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(pixel).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn linspace(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..n).map(|i| a + (b - a) * i as f64 / (n - 1) as f64).collect()
}

#[test]
fn interaction_layout_computes_plot_geometry_without_painting() {
    let ctx = egui::Context::default();
    let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let fig = Fig::new(1, "values", FigKind::Plot, FigData::from_vec(&[1.0, 2.0, 3.0]));
    let output = crate::test_run_frame(&ctx, egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ui|{
        let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("interaction_layout")));
        let layout = interaction_layout(&fig, &painter, rect);
        assert!(layout.axes.is_positive());
        assert!(layout.map.is_some());
        assert_eq!(layout.lines.len(), 1);
    });
    assert!(output.shapes.is_empty());
}

#[test]
fn ticks_match_the_captures() {
    let (a, b, t) = nice_ticks(1.0, 40.0);
    assert_eq!((a, b), (0.0, 40.0));
    assert_eq!(t.len(), 9);
    let (a, b, t) = nice_ticks(5.0, 10.0);
    assert_eq!((a, b), (5.0, 10.0));
    assert_eq!(t.len(), 11);
    assert_eq!(tick_label(t[1]), "5.5");
}

#[test]
fn linear_fit_of_linspace_is_the_captured_equation() {
    let y = linspace(5.0, 10.0, 40);
    let x: Vec<f64> = (1..=40).map(|v| v as f64).collect();
    let f = fit(FitKind::Poly(1), &x, &y, false).unwrap();
    assert_eq!(f.equation(4), "y = 0.1282*x + 4.872");
    assert!((f.r2 - 1.0).abs() < 1e-12);
    assert!(f.norm_resid < 1e-10);
}

#[test]
fn quadratic_and_interpolants_recover_the_points() {
    let x: Vec<f64> = (1..=10).map(|v| v as f64).collect();
    let y: Vec<f64> = x.iter().map(|v| 2.0 * v * v - 3.0 * v + 1.0).collect();
    let q = fit(FitKind::Poly(2), &x, &y, false).unwrap();
    assert!((q.coef[0] - 2.0).abs() < 1e-9 && (q.coef[1] + 3.0).abs() < 1e-9 && (q.coef[2] - 1.0).abs() < 1e-9);
    assert_eq!(q.equation(4), "y = 2*x^2 - 3*x + 1");
    let c = fit(FitKind::Poly(2), &x, &y, true).unwrap();
    assert!((c.eval(3.5) - q.eval(3.5)).abs() < 1e-9);
    for k in [FitKind::Spline, FitKind::Pchip] {
        let s = fit(k, &x, &y, false).unwrap();
        for (a, b) in x.iter().zip(&y) {
            assert!((s.eval(*a) - b).abs() < 1e-9);
        }
    }
    assert!(fit(FitKind::Poly(5), &x[..3], &y[..3], false).is_none());
}

#[test]
fn statistics() {
    let s = stats(&[1.0, 2.0, 2.0, 3.0, 7.0]);
    assert_eq!(s[0], 1.0);
    assert_eq!(s[1], 7.0);
    assert_eq!(s[2], 3.0);
    assert_eq!(s[3], 2.0);
    assert_eq!(s[4], 2.0);
    assert!((s[5] - 2.345207879911715).abs() < 1e-12);
    assert_eq!(s[6], 6.0);
}

#[test]
fn gallery_depends_on_shape() {
    let v = FigKind::available(1, 40);
    assert!(v.contains(&FigKind::Pie) && !v.contains(&FigKind::Surf));
    let m = FigKind::available(10, 10);
    assert!(m.contains(&FigKind::Surf) && !m.contains(&FigKind::Pie));
}

#[test]
fn kernel_plot_code_covers_the_gallery_in_supported_languages() {
    for kind in FigKind::ALL {
        let fig = Fig::new(1, "values", kind, FigData::default());
        assert!(code(&fig, crate::lang::Lang::Python, false).contains("matplotlib.pyplot"), "{kind:?} lacks Python code");
        assert!(code(&fig, crate::lang::Lang::Julia, false).contains("using Plots"), "{kind:?} lacks Julia code");
        assert!(!code(&fig, crate::lang::Lang::R, false).is_empty(), "{kind:?} lacks R code");
    }
}

#[test]
fn python_plot_code_maps_each_chart_kind_to_its_matplotlib_artist() {
    let cases = [
        (FigKind::Plot, "ax.plot(x, y"),
        (FigKind::Area, "ax.fill_between(x, y)"),
        (FigKind::Bar, "ax.bar(x, y)"),
        (FigKind::Scatter, "ax.scatter(x, y)"),
        (FigKind::Pie, "ax.pie("),
        (FigKind::Histogram, "ax.hist("),
        (FigKind::Stairs, "ax.step("),
        (FigKind::Stem, "ax.stem(x, y)"),
        (FigKind::Semilogx, "ax.semilogx("),
        (FigKind::Semilogy, "ax.semilogy("),
        (FigKind::Loglog, "ax.loglog("),
        (FigKind::Heatmap, "ax.imshow("),
        (FigKind::Contour, "ax.contour("),
        (FigKind::Surf, "ax.plot_surface("),
    ];
    let data = FigData::from_vec(&[1.0, 2.0, 3.0]);
    for (kind, expected) in cases {
        let fig = Fig::new(1, "values", kind, data.clone());
        assert!(code(&fig, crate::lang::Lang::Python, false).contains(expected), "missing Matplotlib mapping for {kind:?}");
        let render = python_render_code(&fig);
        assert!(render.contains(expected), "missing kernel artist for {kind:?}");
        assert!(render.contains("fig.savefig(png, format='png')"));
        assert!(!render.contains("plt.show()"));
    }
}

#[test]
fn python_plot_code_normalizes_row_vectors_and_supports_matrix_area_bar_and_stem() {
    let row_vector = Fig::new(
        1,
        "values",
        FigKind::Scatter,
        FigData { grid: vec![vec![Some(1.0), Some(2.0), Some(3.0)]] },
    );
    let generated = code(&row_vector, crate::lang::Lang::Python, false);
    assert!(generated.contains("if y.ndim == 2 and 1 in y.shape: y = y.ravel()"));
    assert!(generated.contains("x = np.arange(1, y.shape[0] + 1)"));

    let matrix = FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] };
    let cases = [
        (FigKind::Area, "ax.stackplot(x, *y.T"),
        (FigKind::Bar, "ax.bar(x + _sd_offsets[i], y[:, i]"),
        (FigKind::Stem, "ax.stem(x, y[:, i]"),
    ];
    for (kind, expected) in cases {
        let fig = Fig::new(1, "values", kind, matrix.clone());
        assert!(code(&fig, crate::lang::Lang::Python, false).contains(expected), "missing matrix Matplotlib mapping for {kind:?}");
    }
}

#[test]
fn julia_render_code_uses_model_limits_and_histogram_bins() {
    let fig = Fig::new(1, "values", FigKind::Plot, FigData::from_vec(&[1.0, 2.0, 3.0]));
    let code = julia_render_code(&fig);
    assert!(code.contains("xlims="));
    assert!(code.contains("ylims="));

    let histogram = Fig::new(2, "values", FigKind::Histogram, FigData::from_vec(&[1.0, 2.0, 3.0]));
    let code = julia_render_code(&histogram);
    assert!(code.contains("bins=["));
    assert!(code.contains("xlims="));
    assert!(code.contains("ylims="));
}

#[test]
fn julia_render_code_includes_fit_and_statistic_overlays() {
    let mut fig = Fig::new(1, "values", FigKind::Plot, FigData::from_vec(&[1.0, 2.0, 3.0, 4.0]));
    fig.fits = vec![FitKind::Poly(1)];
    fig.show_eq = true;
    fig.show_r2 = true;
    fig.show_norm = true;
    fig.stat_lines = vec![2];

    let code = julia_render_code(&fig);

    assert!(code.contains("plot!(p, ["));
    assert!(code.contains(r#"label="linear""#));
    assert!(code.contains("annotate!(p,"));
    assert!(code.contains("Linear:  y ="));
    assert!(code.contains("R² ="));
    assert!(code.contains("Norm of residuals ="));
    assert!(code.contains("hline!(p, [2.5]"));
    assert!(code.contains(r#"y mean"#));

    fig.show_eq = false;
    fig.show_r2 = false;
    fig.show_norm = false;
    let code = julia_render_code(&fig);
    assert!(!code.contains("R² ="));
    assert!(!code.contains("Norm of residuals ="));
    assert!(code.contains("hline!(p, [2.5]"));
}

#[test]
fn julia_render_code_serializes_data_without_interpolating_variable_names() {
    let fig = Fig::new(
        1,
        "x); error(\"should not run\")",
        FigKind::Heatmap,
        FigData { grid: vec![vec![Some(1.0), Some(f64::INFINITY)], vec![Some(3.0), None]] },
    );
    let code = julia_render_code(&fig);
    assert!(code.contains("using Plots"));
    assert!(code.contains("_sd_data = [1.0 Inf; 3.0 NaN]"));
    assert!(code.contains("heatmap(_sd_data;"));
    assert!(code.contains("Plots.plotarea(p.subplots[1])"));
    assert!(code.contains("__MATCRAFT_PLOT_AREA_V1__="));
    assert!(!code.contains(&fig.var));
}

#[test]
fn julia_render_code_can_reuse_a_kernel_variable_without_interpolating_its_name() {
    let fig = Fig::new(1, "values", FigKind::Plot, FigData::from_vec(&[1.0, 2.0]));
    let variable_name = "x); error(\"injected\")";
    let code = julia_render_code_from_variable(&fig, variable_name);

    assert!(code.contains(r#"getfield(Main, Symbol("x); error(\"injected\")"))"#));
    assert!(code.contains("p = plot(_sd_data;"));
    assert!(!code.contains("_sd_data = [1.0, 2.0]"));
}

#[test]
fn julia_render_code_maps_every_gallery_kind() {
    let cases = [
        (FigKind::Plot, "plot(_sd_data;"),
        (FigKind::Area, "fillrange=0"),
        (FigKind::Bar, "bar(_sd_data;"),
        (FigKind::Scatter, "scatter(_sd_data;"),
        (FigKind::Pie, "pie(abs.(vec(_sd_data));"),
        (FigKind::Histogram, "histogram(vec(_sd_data);"),
        (FigKind::Stairs, "seriestype=:steppost"),
        (FigKind::Stem, "seriestype=:sticks"),
        (FigKind::Semilogx, "xscale=:log10"),
        (FigKind::Semilogy, "yscale=:log10"),
        (FigKind::Loglog, "xscale=:log10, yscale=:log10"),
        (FigKind::Heatmap, "heatmap(_sd_data;"),
        (FigKind::Contour, "contour(_sd_data;"),
        (FigKind::Surf, "surface(_sd_data;"),
    ];
    let data = FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] };
    for (kind, expected) in cases {
        let fig = Fig::new(1, "values", kind, data.clone());
        assert!(julia_render_code(&fig).contains(expected), "missing Plots.jl mapping for {kind:?}");
    }
}

#[test]
fn julia_render_code_maps_visual_properties_and_escapes_text() {
    let data = FigData {
        grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]],
    };
    let mut fig = Fig::new(1, "values", FigKind::Plot, data);
    fig.title = "Sales \"today\"".to_string();
    fig.subtitle = "Q1\nresults".to_string();
    fig.xlabel = "time".to_string();
    fig.ylabel = "amount".to_string();
    fig.title_align = TextAlign::Right;
    fig.title_bold = true;
    fig.title_italic = true;
    fig.legend = true;
    fig.xgrid = true;
    fig.minor_grid = true;
    fig.view = Some([0.0, 5.0, -1.0, 6.0]);
    fig.lines[0].color = Color32::from_rgb(0x12, 0x34, 0x56);
    fig.lines[0].width = 2.5;
    fig.lines[0].dash = Dash::Dashed;
    fig.lines[0].marker = Marker::Square;
    let code = julia_render_code(&fig);

    assert!(code.contains(r#"title="Sales \"today\"\nQ1\nresults""#));
    assert!(code.contains(r#"xlabel="time", ylabel="amount""#));
    assert!(code.contains("titlelocation=:right"));
    assert!(code.contains(r#"titlefontfamily="Helvetica Bold Oblique""#));
    assert!(code.contains(r##"linecolor=["#123456", "#d95319"]"##));
    assert!(code.contains("linewidth=[2.5, 0.5]"));
    assert!(code.contains("linestyle=[:dash, :solid]"));
    assert!(code.contains("markershape=[:rect, :none]"));
    assert!(code.contains("legend=true"));
    assert!(code.contains("xgrid=true, ygrid=false, minorgrid=true"));
    assert!(code.contains("xlims=(0.0, 5.0), ylims=(-1.0, 6.0)"));
}

#[test]
fn julia_render_code_maps_colormaps_and_surface_camera() {
    let data = FigData {
        grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]],
    };
    let mut fig = Fig::new(1, "values", FigKind::Surf, data);
    fig.colormap = Colormap::Cool;
    fig.az = -20.0;
    fig.el = 45.0;
    fig.colorbar = false;
    let julia_code = julia_render_code(&fig);

    assert!(julia_code.contains("color=cgrad(:cool)"));
    assert!(julia_code.contains("colorbar=false"));
    assert!(julia_code.contains("camera=(-20.0, 45.0)"));
    assert!(code(&fig, crate::lang::Lang::Python, true).contains("ax.view_init(elev=45.0, azim=-20.0)"));
    let generated_julia = code(&fig, crate::lang::Lang::Julia, true);
    assert!(generated_julia.contains("using Plots\nfunction create_figure(values)"));
    assert!(generated_julia.contains("surface(values; camera=(-20.0, 45.0))"));
    assert!(!generated_julia.contains("    using Plots"));
    assert!(generated_julia.ends_with("    p\nend\n"));
    assert!(code(&fig, crate::lang::Lang::R, true).contains("theta = -20.0, phi = 45.0"));
}

#[test]
fn julia_render_code_uses_figure_colormap_for_pie_slices() {
    let mut fig = Fig::new(1, "values", FigKind::Pie, FigData::from_vec(&[1.0, 2.0, 3.0]));
    fig.colormap = Colormap::Jet;
    let code = julia_render_code(&fig);

    assert!(code.contains(r##"seriescolor=["#000080""##));
    assert!(code.contains(r##""#800000"]"##));
}

#[test]
fn render_state_keeps_last_image_and_rejects_stale_results() {
    let mut fig = Fig::new(1, "values", FigKind::Plot, FigData::default());
    assert_eq!(fig.renderer, FigureRenderer::Rust);
    assert_eq!(fig.render_state, FigureRenderState::Idle);
    assert_eq!(FigureRenderer::from_lang(crate::lang::Lang::Python), FigureRenderer::Matplotlib);
    assert_eq!(FigureRenderer::from_lang(crate::lang::Lang::Julia), FigureRenderer::CairoMakie);
    assert_eq!(FigureRenderer::from_lang(crate::lang::Lang::R), FigureRenderer::RGraphics);
    assert_eq!(FigureRenderer::from_lang(crate::lang::Lang::Other), FigureRenderer::Kernel);
    assert_eq!(FigureRenderer::Matplotlib.code_lang(), Some(crate::lang::Lang::Python));
    assert_eq!(FigureRenderer::PlotsJl.code_lang(), Some(crate::lang::Lang::Julia));
    assert_eq!(FigureRenderer::RGraphics.code_lang(), Some(crate::lang::Lang::R));
    assert_eq!(FigureRenderer::Kernel.code_lang(), Some(crate::lang::Lang::Python));
    assert_eq!(FigureRenderer::Rust.code_lang(), None);
    assert_eq!(FigureRenderer::Matplotlib.install_package(), Some(("matplotlib", crate::lang::Lang::Python)));
    assert_eq!(FigureRenderer::PlotsJl.install_package(), Some(("Plots", crate::lang::Lang::Julia)));
    assert_eq!(FigureRenderer::Rust.install_package(), None);

    let first = fig.begin_render(FigureRenderer::PlotsJl);
    assert_eq!(fig.render_state, FigureRenderState::Rendering { revision: first });
    let first_png = one_pixel_png();
    assert_eq!(fig.complete_render_with_plot_area(first, first_png.clone(), Some([0.1, 0.2, 0.7, 0.6])), Ok(true));
    assert_eq!(fig.render_state, FigureRenderState::Ready { revision: first });
    assert!(fig.current_render().is_some());

    let previous_image = fig.last_render.as_ref().unwrap();
    assert_eq!(previous_image.renderer, FigureRenderer::PlotsJl);
    assert_eq!(previous_image.png.as_slice(), first_png);
    assert_eq!(previous_image.plot_area, Some([0.1, 0.2, 0.7, 0.6]));
    assert_eq!(previous_image.rgba.as_slice(), &[1, 2, 3, 255]);
    assert_eq!(previous_image.size, [1, 1]);

    let second = fig.begin_render(FigureRenderer::Matplotlib);
    assert!(fig.current_render().is_none());
    assert_eq!(fig.complete_render(first, vec![4]), Ok(false));
    assert!(fig.complete_render(second, vec![4]).is_err());
    assert!(fig.fail_render(second, "render failed".into()));
    assert_eq!(
        fig.render_state,
        FigureRenderState::Failed { revision: second, message: "render failed".into(), install_package: None }
    );
    assert_eq!(fig.renderer, FigureRenderer::Matplotlib);
    assert!(fig.current_render().is_none());
    assert_eq!(fig.last_render.as_ref().unwrap().png.as_slice(), first_png);

    let fourth = fig.begin_render(FigureRenderer::Matplotlib);
    assert!(fig.fail_render_missing_package(fourth, "matplotlib ausente".into(), "matplotlib".into()));
    assert_eq!(
        fig.render_state,
        FigureRenderState::Failed { revision: fourth, message: "matplotlib ausente".into(), install_package: Some("matplotlib".into()) }
    );
    assert_eq!(fig.renderer, FigureRenderer::Matplotlib);

    let third = fig.begin_render(FigureRenderer::PlotsJl);
    fig.invalidate_render();
    assert_eq!(fig.complete_render(third, one_pixel_png()), Ok(false));
    assert_eq!(fig.render_state, FigureRenderState::Idle);
    assert_eq!(fig.last_render.as_ref().unwrap().png.as_slice(), first_png);
}

#[test]
fn aligning_axes_keeps_hit_testing_and_data_mapping_in_sync() {
    let mut layout = FigLayout {
        axes: Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0)),
        lines: vec![vec![pos2(50.0, 50.0)]],
        map: Some(([0.0, 10.0, 0.0, 20.0], false, false)),
        ..FigLayout::default()
    };
    let axes = Rect::from_min_max(pos2(200.0, 300.0), pos2(400.0, 500.0));
    layout.align_axes(axes);

    assert_eq!(layout.lines[0][0], pos2(300.0, 400.0));
    assert_eq!(layout.line_at(pos2(300.0, 400.0)), Some(0));
    assert_eq!(layout.to_data(pos2(300.0, 400.0)), Some((5.0, 10.0)));
}

#[test]
fn plottable_only_numeric_arrays() {
    let var = |kind: Kind, t: &str, shape: Option<Vec<u64>>| Variable { name: "a".into(), type_name: t.into(), size_bytes: 8, summary: String::new(), shape, kind };
    assert!(plottable(&var(Kind::Vector, "numpy.ndarray", Some(vec![40]))));
    assert!(plottable(&var(Kind::Matrix, "Matrix{Float64}", Some(vec![3, 3]))));
    assert!(!plottable(&var(Kind::Scalar, "float", None)));
    assert!(!plottable(&var(Kind::Scalar, "str", Some(vec![5]))));
    assert!(!plottable(&var(Kind::Other, "dict", Some(vec![2]))));
    assert!(!plottable(&var(Kind::Vector, "list", Some(vec![1]))));
}

#[test]
fn fig_file_round_trip() {
    let mut f = Fig::new(1, "x", FigKind::Plot, FigData::from_vec(&linspace(5.0, 10.0, 40)));
    f.title = "Posso colocar titulo aqui".into();
    f.axes_color = Color32::from_rgb(0x2e, 0xbf, 0xf0);
    f.fits = vec![FitKind::Poly(1), FitKind::Spline];
    f.view = Some([1.0, 20.0, -2.0, 3.0]);
    f.az = 75.0;
    f.el = 50.0;
    f.fit_center = true;
    f.stat_lines = vec![1, 3];
    f.lines[0].dash = Dash::Dashed;
    let g = from_json(&to_json(&f), 2).unwrap();
    assert_eq!(g.title, f.title);
    assert_eq!(g.axes_color, f.axes_color);
    assert_eq!(g.fits, f.fits);
    assert_eq!(g.view, f.view);
    assert_eq!((g.az, g.el), (f.az, f.el));
    assert_eq!(g.fit_center, f.fit_center);
    assert_eq!(g.stat_lines, f.stat_lines);
    assert_eq!(g.lines[0].dash, Dash::Dashed);
    assert_eq!(g.data.values().len(), 40);
}

#[test]
fn pdf_is_well_formed() {
    let pdf = pdf_from_rgb(&vec![255u8; 4 * 3 * 3], 4, 3);
    let s = String::from_utf8_lossy(&pdf);
    assert!(s.starts_with("%PDF-1.4") && s.trim_end().ends_with("%%EOF"));
    let xref: usize = s.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
    assert_eq!(&pdf[xref..xref + 4], b"xref");
}

#[test]
fn fmt_g_like_c() {
    assert_eq!(fmt_g(0.128205128, 4), "0.1282");
    assert_eq!(fmt_g(4.871794, 4), "4.872");
    assert_eq!(fmt_g(7.324e-15, 4), "7.324e-15");
    assert_eq!(fmt_g(123456.0, 4), "1.235e+05");
    assert_eq!(fmt_g(10.0, 4), "10");
}
#[test]
fn every_kind_belongs_to_one_category_and_the_gallery_covers_them_all() {
    let mut total = 0;
    for category in Category::ALL {
        let kinds = FigKind::in_category(category);
        assert!(!kinds.is_empty(), "{category:?} está vazia");
        total += kinds.len();
    }
    assert_eq!(total, FigKind::ALL.len());
    let labels: std::collections::HashSet<_> = FigKind::ALL.iter().map(|k| k.label()).collect();
    assert_eq!(labels.len(), FigKind::ALL.len(), "rótulos repetidos");
    for kind in FigKind::ALL {
        assert_eq!(FigKind::from_label(kind.label()), Some(kind));
    }
}

#[test]
fn availability_matches_the_shape_of_the_variable() {
    let vector = FigKind::available(1, 40);
    let matrix = FigKind::available(20, 20);
    for kind in [FigKind::Pareto, FigKind::Bubblechart, FigKind::Donut, FigKind::Polarplot, FigKind::Polarscatter, FigKind::Polarhistogram] {
        assert!(vector.contains(&kind) && !matrix.contains(&kind), "{kind:?}");
    }
    let xyz = FigKind::available(40, 3);
    for kind in [FigKind::Plot3, FigKind::Scatter3, FigKind::Stem3] {
        assert!(xyz.contains(&kind) && !vector.contains(&kind) && !matrix.contains(&kind), "{kind:?}");
        assert_eq!(kind.data_shape(), DataShape::Xyz);
    }
    for kind in [FigKind::Bar3, FigKind::Surfc, FigKind::Contour3, FigKind::Waterfall, FigKind::Ribbon] {
        assert!(matrix.contains(&kind) && !vector.contains(&kind), "{kind:?}");
        assert_eq!(kind.data_shape(), DataShape::Matrix);
    }
    for kind in [FigKind::BarStacked, FigKind::BarhStacked, FigKind::Spy, FigKind::Contourf, FigKind::Image, FigKind::Imagesc, FigKind::Pcolor, FigKind::Mesh] {
        assert!(!vector.contains(&kind) && matrix.contains(&kind), "{kind:?}");
    }
}

#[test]
fn every_kind_paints_without_panicking_and_leaves_ink() {
    let vector: Vec<f64> = (0..30).map(|i| (i as f64 / 4.0).sin() * 3.0 + 4.0).collect();
    let grid: Vec<Vec<Option<f64>>> = (0..12).map(|r| (0..14).map(|c| Some(((r * c) as f64 / 20.0).sin())).collect()).collect();
    for kind in FigKind::ALL {
        let data = match kind.data_shape() {
            DataShape::Matrix => FigData { grid: grid.clone() },
            DataShape::Xyz => FigData { grid: (0..30).map(|i| { let t = i as f64 / 4.0; vec![Some(t.cos()), Some(t.sin()), Some(t / 3.0)] }).collect() },
            DataShape::Vector => FigData::from_vec(&vector),
        };
        let fig = Fig::new(1, "v", kind, data);
        let ctx = egui::Context::default();
        let mut shapes = 0;
        let _ = crate::test_run_frame(&ctx, egui::RawInput::default(), |ui|{
            egui::CentralPanel::default().show(ui, |ui| {
                let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 420.0));
                let _ = paint(&fig, ui.painter(), rect, None);
                paint_thumb(ui.painter(), Rect::from_min_size(pos2(0.0, 0.0), vec2(46.0, 36.0)), kind, true);
                shapes = ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).all_entries().count());
            });
        });
        assert!(shapes > 5, "{kind:?} não desenhou nada");
    }
}

#[test]
fn new_python_kinds_use_the_expected_matplotlib_calls() {
    let vector = FigData::from_vec(&[1.0, 2.0, 3.0, 4.0]);
    let matrix = FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)], vec![Some(5.0), Some(6.0)]] };
    let xyz = FigData { grid: vec![vec![Some(1.0), Some(2.0), Some(3.0)], vec![Some(2.0), Some(3.0), Some(5.0)], vec![Some(3.0), Some(5.0), Some(8.0)]] };
    let cases = [
        (FigKind::Barh, &vector, "ax.barh("),
        (FigKind::BarStacked, &matrix, "bottom=_sd_base"),
        (FigKind::BarhStacked, &matrix, "left=_sd_base"),
        (FigKind::Pareto, &vector, "np.cumsum"),
        (FigKind::Bubblechart, &vector, "s=_sd_size"),
        (FigKind::Spy, &matrix, "ax.spy("),
        (FigKind::Donut, &vector, "width=0.45"),
        (FigKind::Polarplot, &vector, "projection': 'polar'"),
        (FigKind::Polarscatter, &vector, "ax.scatter(np.linspace"),
        (FigKind::Polarhistogram, &vector, "ax.hist(np.mod"),
        (FigKind::Contourf, &matrix, "ax.contourf("),
        (FigKind::Image, &matrix, "ax.imshow("),
        (FigKind::Imagesc, &matrix, "ax.imshow("),
        (FigKind::Pcolor, &matrix, "ax.pcolormesh("),
        (FigKind::Mesh, &matrix, "ax.plot_wireframe("),
        (FigKind::Plot3, &xyz, "ax.plot(y[:, 0], y[:, 1], y[:, 2])"),
        (FigKind::Scatter3, &xyz, "ax.scatter(y[:, 0], y[:, 1], y[:, 2])"),
        (FigKind::Stem3, &xyz, "ax.stem(y[:, 0], y[:, 1], y[:, 2])"),
        (FigKind::Bar3, &matrix, "ax.bar3d("),
        (FigKind::Surfc, &matrix, "offset=y.min()"),
        (FigKind::Contour3, &matrix, "im = ax.contour(X, Y, y"),
        (FigKind::Waterfall, &matrix, "rstride=1, cstride=0"),
        (FigKind::Ribbon, &matrix, "ax.plot_surface(np.array("),
    ];
    for (kind, data, expected) in cases {
        let fig = Fig::new(1, "v", kind, data.clone());
        assert!(python_render_code(&fig).contains(expected), "{kind:?} sem {expected}");
    }
}

#[test]
fn julia_plotly_code_switches_the_backend_only_for_the_call_and_returns_html() {
    for kind in FigKind::ALL {
        let data = match kind.data_shape() {
            DataShape::Matrix => FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] },
            DataShape::Xyz => FigData { grid: vec![vec![Some(1.0), Some(2.0), Some(3.0)], vec![Some(2.0), Some(3.0), Some(5.0)]] },
            DataShape::Vector => FigData::from_vec(&[1.0, 2.0, 3.0]),
        };
        let code = julia_plotly_code(&Fig::new(1, "v", kind, data));
        assert!(code.contains("Plots.plotly()"), "{kind:?}");
        assert!(code.contains("finally\n        Plots.backend(_sd_backend)"), "{kind:?} não restaura o backend");
        assert!(code.contains("NullLogger"), "{kind:?} deixa o aviso do PlotlyBase aparecer");
        assert!(code.contains("MIME(\"text/html\")") && code.contains("display(\"text/html\""), "{kind:?}");
        assert!(!code.contains("prepare_output"), "{kind:?} usa a área do GR");
        assert!(!code.contains("contour3d"), "{kind:?}: o Plotly não tem contour3d");
    }
    // o caminho em PNG continua no GR
    let png = julia_render_code(&Fig::new(1, "v", FigKind::Plot, FigData::from_vec(&[1.0, 2.0])));
    assert!(!png.contains("Plots.plotly()") && png.contains("prepare_output"));
}

#[test]
fn plotly_live_script_maps_the_editable_properties_to_plotly_layout() {
    let grid = FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] };
    let mut surf = Fig::new(1, "M", FigKind::Surf, grid);
    surf.title = "Meu título".into();
    surf.subtitle = "sub".into();
    surf.xlabel = "X \"q\"".into();
    surf.ylabel = "Y".into();
    surf.zlabel = "Altura".into();
    surf.zgrid = true;
    surf.colorbar = false;
    surf.colormap = Colormap::Jet;
    let js = plotly_live_script(&surf);
    assert!(js.contains("\"title.text\": \"Meu título<br>sub\""), "{js}");
    assert!(js.contains("\"scene.xaxis.title.text\": \"X \\\"q\\\"\""), "{js}");
    assert!(js.contains("\"scene.yaxis.showgrid\""));
    assert!(js.contains("\"scene.zaxis.title.text\": \"Altura\"") && js.contains("\"scene.zaxis.showgrid\": true"), "{js}");
    // fundo branco e grade cinza (no tema escuro, o inverso)
    assert!(js.contains("\"paper_bgcolor\": \"#ffffff\"") && js.contains("\"scene.xaxis.gridcolor\": \"#999999\""), "{js}");
    surf.dark = true;
    assert!(plotly_live_script(&surf).contains("\"paper_bgcolor\": \"#1f1f1f\""));
    surf.dark = false;
    // mesh e bar3 também têm escala de cores no Plotly, mesmo sem colorbar por padrão
    let mesh = Fig::new(1, "M", FigKind::Mesh, FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] });
    assert!(plotly_live_script(&mesh).contains("\"showscale\": false"));
    assert!(js.contains("\"showscale\": false") && js.contains("[\"Jet\"]"));
    let line = Fig::new(1, "x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0, 3.0]));
    let js = plotly_live_script(&line);
    assert!(js.contains("\"xaxis.title.text\"") && !js.contains("scene.") && !js.contains("showscale"));
    assert!(js.contains("\"xaxis.minor.showgrid\": false"), "{js}");
    let mut minor = line.clone();
    minor.minor_grid = true;
    assert!(plotly_live_script(&minor).contains("\"yaxis.minor.showgrid\": true"));
    let mut minor3 = surf.clone();
    minor3.minor_grid = true;
    assert!(plotly_live_script(&minor3).contains("\"scene.zaxis.nticks\": 18"));
    let pie = Fig::new(1, "x", FigKind::Pie, FigData::from_vec(&[1.0, 2.0]));
    assert!(!plotly_live_script(&pie).contains("axis"));
}

#[test]
fn live_properties_do_not_force_a_new_plotly_figure_but_data_and_kind_do() {
    let mut fig = Fig::new(1, "x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0, 3.0]));
    let before = fig.render_inputs();
    fig.title = "novo".into();
    fig.xlabel = "t".into();
    fig.legend = !fig.legend;
    fig.colorbar = !fig.colorbar;
    fig.colormap = Colormap::Hot;
    fig.az = 80.0;
    let live = fig.render_inputs();
    assert_ne!(before, live);
    assert_eq!(before.without_live(), live.without_live(), "só propriedades ao vivo mudaram");
    fig.set_data("x", FigKind::Bar, FigData::from_vec(&[1.0, 2.0, 3.0]));
    assert_ne!(before.without_live(), fig.render_inputs().without_live(), "mudar o tipo exige gerar de novo");
}

#[test]
fn z_label_and_grid_exist_for_3d_and_reach_the_generated_code() {
    let m = FigData { grid: vec![vec![Some(1.0), Some(2.0)], vec![Some(3.0), Some(4.0)]] };
    let mut surf = Fig::new(1, "M", FigKind::Surf, m.clone());
    surf.zlabel = "Altura".into();
    surf.zgrid = true;
    assert!(julia_render_code(&surf).contains("zlabel=\"Altura\"") && julia_render_code(&surf).contains("zgrid=true"));
    assert!(julia_plotly_code(&surf).contains("zgrid=true"));
    assert!(code(&surf, crate::lang::Lang::Python, false).contains("ax.set_zlabel(\"Altura\")"));
    // vai e volta no arquivo .fig
    let back = from_json(&to_json(&surf), 2).expect("figura");
    assert_eq!((back.zlabel.as_str(), back.zgrid), ("Altura", true));
    // a galeria de anotações ganha Z-Label só nos gráficos 3D
    assert!(Annot::main_for(true).contains(&Annot::ZLabel) && !Annot::main_for(false).contains(&Annot::ZLabel));
    assert!(Annot::more_for(true).contains(&Annot::ZGrid) && Annot::main_for(true).len() == 8);
    // as grades em 3D agora são enviadas (antes o Plotly mostrava todas por padrão)
    let plain = Fig::new(1, "M", FigKind::Surf, m);
    assert!(julia_plotly_code(&plain).contains("xgrid=false") && julia_plotly_code(&plain).contains("zgrid=false"));
    assert!(!julia_plotly_code(&plain).contains("xlims"));
}

#[test]
fn an_image_from_the_users_code_becomes_a_view_only_figure() {
    let fig = Fig::from_image(3, "imagem do kernel", one_pixel_png()).expect("figura");
    assert!(fig.external && fig.number == 3);
    assert_eq!(fig.renderer, FigureRenderer::Kernel);
    assert!(fig.current_render().is_some_and(|render| render.size == [1, 1]));
    assert!(Fig::from_image(1, "x", vec![1, 2, 3]).is_err(), "PNG inválido não vira figura");
}

fn matplotlib_snapshot() -> serde_json::Value {
    serde_json::json!({
        "number": 7, "axes": 1, "is_3d": false, "title": "Original\nsub", "xlabel": "t", "ylabel": "y", "zlabel": "",
        "legend": false, "colorbar": false, "has_scale": false, "xgrid": false, "ygrid": true, "zgrid": false,
        "minor_grid": false, "box": true, "axes_color": "#ffffff", "figure_color": "#ffffff", "colormap": "",
        "font_size": 10.0,
        "lines": [
            {"color": "#1f77b4", "width": 1.5, "dash": "-", "marker": ""},
            {"color": "#ff7f0e", "width": 2.0, "dash": "--", "marker": "o"}
        ]
    })
}

#[test]
fn a_matplotlib_figure_snapshot_fills_the_model_and_marks_it_as_sent() {
    let fig = Fig::from_kernel_figure(4, one_pixel_png(), "python3", &matplotlib_snapshot()).expect("figura");
    assert!(fig.external && fig.editable());
    assert_eq!(fig.kernel_ref, Some(KernelFigure { kernel: "python3".into(), id: 7 }));
    assert_eq!((fig.title.as_str(), fig.subtitle.as_str(), fig.xlabel.as_str()), ("Original", "sub", "t"));
    assert!(fig.ygrid && !fig.xgrid && fig.box_on);
    assert_eq!(fig.lines.len(), 2);
    assert_eq!((fig.lines[1].dash, fig.lines[1].marker), (Dash::Dashed, Marker::Circle));
    assert!(fig.kernel_diff().is_empty(), "recém-lida, nada a enviar: {:?}", fig.kernel_diff());
    // uma imagem sem marca continua sem controle
    assert!(!Fig::from_image(1, "x", one_pixel_png()).unwrap().editable());
}

#[test]
fn only_what_changed_is_sent_to_the_kernel_figure() {
    let mut fig = Fig::from_kernel_figure(4, one_pixel_png(), "python3", &matplotlib_snapshot()).unwrap();
    fig.xlabel = "tempo".into();
    fig.legend = true;
    fig.lines[1].width = 4.0;
    let diff = fig.kernel_diff();
    let keys: std::collections::BTreeSet<&str> = diff.keys().map(String::as_str).collect();
    assert_eq!(keys, ["legend", "lines", "xlabel"].into_iter().collect());
    assert_eq!(diff["lines"].as_object().unwrap().keys().collect::<Vec<_>>(), vec!["1"], "só a linha que mudou");
    // título e subtítulo vão sempre juntos
    fig.subtitle = "novo".into();
    let diff = fig.kernel_diff();
    assert!(diff.contains_key("title") && diff.contains_key("subtitle"));
    let code = fig.python_apply_code().expect("código");
    assert!(code.contains("matcraft_fig.apply(7, json.loads(") && code.contains("tempo"), "{code}");
    // depois de enviado, não há mais o que enviar
    fig.kernel_sent = fig.kernel_props();
    assert!(fig.kernel_diff().is_empty());
    // figuras sem kernel não geram código de edição
    assert!(Fig::new(1, "x", FigKind::Plot, FigData::from_vec(&[1.0, 2.0])).python_apply_code().is_none());
}

#[test]
fn three_d_matplotlib_figures_expose_the_z_axis() {
    let mut snap = matplotlib_snapshot();
    snap["is_3d"] = serde_json::json!(true);
    snap["zlabel"] = serde_json::json!("altura");
    let mut fig = Fig::from_kernel_figure(1, one_pixel_png(), "python3", &snap).unwrap();
    assert!(fig.kind.is_3d() && fig.zlabel == "altura");
    fig.zlabel = "Z novo".into();
    assert_eq!(fig.kernel_diff()["zlabel"], serde_json::json!("Z novo"));
}

#[test]
fn wgl_html_completion_rejects_stale_revisions() {
    let mut fig = Fig::new(1, "z", FigKind::Surf, FigData::default());
    let first = fig.begin_render(FigureRenderer::WGLMakie);
    let second = fig.begin_render(FigureRenderer::WGLMakie);
    assert!(!fig.complete_interactive_render(first));
    assert!(fig.complete_interactive_render(second));
    assert_eq!(fig.render_state, FigureRenderState::Ready { revision: second });
}

#[test]
fn wgl_code_exports_a_client_side_3d_camera() {
    let fig = Fig::new(1, "z", FigKind::Surf, FigData::default());
    let code = cairo_makie_code(&fig, None);
    assert!(code.contains("Base.require(Main, :WGLMakie)"));
    assert!(code.contains("cm.LScene"));
    assert!(code.contains("bonito.NoConnection()"));
    assert!(code.contains("bonito.NoServer()"));
    assert!(code.contains("display(\"text/html\""));
}
