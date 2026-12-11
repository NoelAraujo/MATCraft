// SPDX-License-Identifier: AGPL-3.0-or-later

use super::analysis::{FitKind, STAT_NAMES};
use super::model::{Colormap, Dash, Fig, FigData, FigKind, Marker};
use egui::Color32;

// ───────────────────────────── exportar ─────────────────────────────

/// PDF de uma página com a imagem (RGB, comprimida), do tamanho da figura (1 px = 0,75 pt).
pub fn pdf_from_rgb(rgb: &[u8], w: usize, h: usize) -> Vec<u8> {
    let data = miniz_oxide::deflate::compress_to_vec_zlib(rgb, 6);
    let (pw, ph) = (w as f32 * 0.75, h as f32 * 0.75);
    let mut out: Vec<u8> = Vec::new();
    let mut offs: Vec<usize> = vec![];
    out.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    let mut obj = |out: &mut Vec<u8>, body: Vec<u8>| {
        offs.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offs.len()).as_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(b"\nendobj\n");
    };
    obj(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    obj(&mut out, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
    obj(&mut out, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.2} {ph:.2}] /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>").into_bytes());
    let mut img = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n", data.len()).into_bytes();
    img.extend_from_slice(&data);
    img.extend_from_slice(b"\nendstream");
    obj(&mut out, img);
    let content = format!("q {pw:.2} 0 0 {ph:.2} 0 0 cm /Im0 Do Q");
    obj(&mut out, format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()).into_bytes());
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offs.len() + 1).as_bytes());
    for o in &offs {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offs.len() + 1).as_bytes());
    out
}

impl Fig {
    pub(crate) fn paint_for_export(&self, painter: &egui::Painter, rect: egui::Rect, background: Color32) -> super::FigLayout {
        let clip = painter.clip_rect().intersect(rect);
        let layer = painter.layer_id();
        // The figure painter emits the canvas background first.
        let first = painter.ctx().graphics_mut(|layers| layers.entry(layer).next_idx());
        let layout = super::paint(self, painter, rect, None);
        painter.ctx().graphics_mut(|layers| {
            layers.entry(layer).set(first, clip, egui::Shape::rect_filled(rect, 0.0, background));
        });
        layout
    }

    pub(crate) fn export_raster(&self, size: [usize; 2]) -> Result<image::RgbaImage, String> {
        let render = self.current_render().ok_or("A figura ainda não foi renderizada.")?;
        if let Some(svg) = &render.svg {
            let pixmap = svg.render(size).ok_or("Não foi possível rasterizar o SVG.")?;
            let bytes = pixmap.pixels().iter().flat_map(|p| {
                let rgba = p.demultiply();
                [rgba.red(), rgba.green(), rgba.blue(), rgba.alpha()]
            }).collect();
            return image::RgbaImage::from_raw(size[0] as u32, size[1] as u32, bytes)
                .ok_or_else(|| "Dimensões inválidas para a imagem.".into());
        }
        image::load_from_memory(&render.png).map(|image| image.into_rgba8()).map_err(|error| error.to_string())
    }

    pub(crate) fn export_svg(&self, [width, height]: [usize; 2], dpi: u16, background: Option<Color32>) -> Result<Vec<u8>, String> {
        use resvg::usvg;
        use std::sync::OnceLock;

        static FONTS: OnceLock<std::sync::Arc<usvg::fontdb::Database>> = OnceLock::new();
        let svg = self.current_render().and_then(|render| render.svg.as_ref())
            .ok_or("O render atual não fornece SVG vetorial.")?;
        let fonts = FONTS.get_or_init(|| {
            let mut fonts = usvg::fontdb::Database::new();
            fonts.load_system_fonts();
            fonts.into()
        });
        let mut options = usvg::Options { fontdb: fonts.clone(), ..Default::default() };
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_data(&svg.bytes, &options).map_err(|error| error.to_string())?;
        let source = tree.to_string(&usvg::WriteOptions::default());
        let size = tree.size();
        let (w, h) = (size.width(), size.height());
        let physical_width = width as f64 / f64::from(dpi);
        let physical_height = height as f64 / f64::from(dpi);
        let background = background.map_or_else(String::new, |color| {
            format!(r#"<rect width="{w}" height="{h}" fill="{}"/>"#, hex(color))
        });
        Ok(format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{physical_width}in" height="{physical_height}in" viewBox="0 0 {w} {h}" preserveAspectRatio="none">{background}{source}</svg>"#
        ).into_bytes())
    }

    pub(crate) fn encode_export_png(image: &image::RgbaImage, dpi: u16) -> Result<Vec<u8>, String> {
        use image::ImageEncoder;

        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(image.as_raw(), image.width(), image.height(), image::ExtendedColorType::Rgba8)
            .map_err(|error| error.to_string())?;

        // pHYs follows IHDR and stores pixels per metre.
        let density = (f64::from(dpi) / 0.0254).round() as u32;
        let mut chunk = Vec::with_capacity(21);
        chunk.extend(9_u32.to_be_bytes());
        chunk.extend(b"pHYs");
        chunk.extend(density.to_be_bytes());
        chunk.extend(density.to_be_bytes());
        chunk.push(1);
        let mut crc = u32::MAX;
        for &byte in &chunk[4..] {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let polynomial = if crc & 1 == 1 { 0xedb8_8320 } else { 0 };
                crc = (crc >> 1) ^ polynomial;
            }
        }
        chunk.extend((!crc).to_be_bytes());
        bytes.splice(33..33, chunk);
        Ok(bytes)
    }
}

pub fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub(super) fn unhex(s: &str) -> Option<Color32> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// "Save As FIG": a figura inteira (dados e formatação) em JSON, para abrir de novo depois.
pub fn to_json(f: &Fig) -> serde_json::Value {
    serde_json::json!({
        "format": "matcraft-figure",
        "version": 1,
        "var": f.var,
        "kind": f.kind.label(),
        "data": f.data.grid,
        "title": f.title, "subtitle": f.subtitle, "xlabel": f.xlabel, "ylabel": f.ylabel, "zlabel": f.zlabel, "zgrid": f.zgrid,
        "legend": f.legend, "colorbar": f.colorbar, "xgrid": f.xgrid, "ygrid": f.ygrid, "minor_grid": f.minor_grid, "box": f.box_on,
        "inspector": f.inspector,
        "axes_color": hex(f.axes_color), "edge_color": hex(f.edge_color), "axes_width": f.axes_width,
        "font_size": f.font_size, "font_name": f.font_name, "title_bold": f.title_bold, "title_italic": f.title_italic,
        "dark": f.dark, "colormap": f.colormap.label(),
        "lines": f.lines.iter().map(|l| serde_json::json!({"id": l.id, "color": hex(l.color), "width": l.width, "dash": l.dash.spec(), "marker": l.marker.spec()})).collect::<Vec<_>>(),
        "next_series_id": f.next_series_id,
        "fits": f.fits.iter().map(|k| match k { FitKind::Spline => "spline".to_string(), FitKind::Pchip => "pchip".to_string(), FitKind::Poly(n) => format!("poly{n}") }).collect::<Vec<_>>(),
        "fit_digits": f.fit_digits, "show_eq": f.show_eq, "show_r2": f.show_r2, "show_norm": f.show_norm,
        "view": f.view, "az": f.az, "el": f.el,
        "fit_series": f.fit_series, "fit_center": f.fit_center, "stat_lines": f.stat_lines,
    })
}

pub fn from_json(v: &serde_json::Value, number: usize) -> Option<Fig> {
    if v["format"] != "matcraft-figure" {
        return None;
    }
    let kind = FigKind::from_label(v["kind"].as_str()?)?;
    let grid: Vec<Vec<Option<f64>>> = serde_json::from_value(v["data"].clone()).ok()?;
    let mut f = Fig::new(number, v["var"].as_str().unwrap_or("data"), kind, FigData { grid });
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let b = |k: &str, d: bool| v[k].as_bool().unwrap_or(d);
    f.title = s("title");
    f.subtitle = s("subtitle");
    f.xlabel = s("xlabel");
    f.zlabel = s("zlabel");
    f.zgrid = b("zgrid", false);
    f.ylabel = s("ylabel");
    f.legend = b("legend", false);
    f.colorbar = b("colorbar", f.colorbar);
    if let Some(inspector) = v.get("inspector") {
        f.inspector = serde_json::from_value(inspector.clone()).ok()?;
    }
    f.xgrid = b("xgrid", false);
    f.ygrid = b("ygrid", false);
    f.minor_grid = b("minor_grid", false);
    f.box_on = b("box", true);
    f.axes_color = unhex(&s("axes_color")).unwrap_or(f.axes_color);
    f.edge_color = unhex(&s("edge_color")).unwrap_or(f.edge_color);
    f.axes_width = v["axes_width"].as_f64().unwrap_or(0.5) as f32;
    f.font_size = v["font_size"].as_f64().unwrap_or(10.0) as f32;
    f.font_name = v["font_name"].as_str().unwrap_or("Helvetica").to_string();
    f.title_bold = b("title_bold", true);
    f.title_italic = b("title_italic", false);
    f.dark = b("dark", false);
    f.colormap = Colormap::ALL.into_iter().find(|c| c.label() == v["colormap"]).unwrap_or(Colormap::Parula);
    if let Some(ls) = v["lines"].as_array() {
        for (i, l) in ls.iter().enumerate() {
            if let Some(lp) = f.lines.get_mut(i) {
                // `id` ausente (figura salva antes do id estável) fica 0 e é preenchido por
                // `ensure_series_ids` no fim da leitura, na ordem atual.
                lp.id = l["id"].as_u64().unwrap_or(0);
                lp.color = l["color"].as_str().and_then(unhex).unwrap_or(lp.color);
                lp.width = l["width"].as_f64().unwrap_or(0.5) as f32;
                lp.dash = Dash::ALL.into_iter().find(|d| d.spec() == l["dash"]).unwrap_or(Dash::Solid);
                lp.marker = Marker::ALL.into_iter().find(|m| m.spec() == l["marker"]).unwrap_or(Marker::None);
            }
        }
    }
    f.next_series_id = v["next_series_id"].as_u64().filter(|id| *id > 0).unwrap_or(crate::figure::model::first_series_id());
    f.ensure_series_ids();
    if let Some(fs) = v["fits"].as_array() {
        f.fits = fs
            .iter()
            .filter_map(|x| match x.as_str()? {
                "spline" => Some(FitKind::Spline),
                "pchip" => Some(FitKind::Pchip),
                p => p.strip_prefix("poly")?.parse().ok().map(FitKind::Poly),
            })
            .collect();
    }
    f.fit_digits = v["fit_digits"].as_u64().unwrap_or(4) as usize;
    f.show_eq = b("show_eq", true);
    f.show_r2 = b("show_r2", false);
    f.show_norm = b("show_norm", false);
    f.view = serde_json::from_value::<Option<[f64; 4]>>(v["view"].clone()).unwrap_or(None);
    f.az = v["az"].as_f64().unwrap_or(f.az as f64) as f32;
    f.el = v["el"].as_f64().unwrap_or(f.el as f64) as f32;
    f.fit_series = (v["fit_series"].as_u64().unwrap_or(0) as usize).min(f.data.series().len().saturating_sub(1));
    f.fit_center = b("fit_center", false);
    f.stat_lines = serde_json::from_value::<Vec<usize>>(v["stat_lines"].clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|index| *index < STAT_NAMES.len())
        .collect();
    Some(f)
}

#[cfg(test)]
mod export_tests {
    use super::Fig;
    use eframe::egui::Color32;

    #[test]
    fn export_setup_svg_preserves_vectors_and_sets_physical_size() {
        let source = br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><path d="M0 0H40V40H0Z" fill="red"/></svg>"#;
        let fig = Fig::from_image_output(1, "script", source.to_vec(), true).unwrap();
        let output = fig.export_svg([1200, 900], 150, Some(Color32::BLUE)).unwrap();
        let svg = super::super::svg::SvgImage::parse(output.clone()).unwrap();
        let pixels = svg.render([120, 90]).unwrap();
        assert_eq!(pixels.pixel(20, 45).unwrap().red(), 255);
        assert_eq!(pixels.pixel(100, 45).unwrap().blue(), 255);
        let output = String::from_utf8(output).unwrap();
        assert!(output.contains(r#"width="8in" height="6in""#));
        assert!(output.contains("<path"));
    }
}

#[cfg(test)]
mod inspector_tests {
    use super::{from_json, to_json};
    use crate::figure::model::Fig;
    use crate::figure::model::FigData;
    use crate::figure::model::FigKind;
    use crate::figure::model::{
        AxisProps, AxisScale, ColorbarLocation, ColorbarProps, InspectorProps, LegendLocation,
        LegendOrientation, LegendProps,
    };
    use serde_json::json;

    #[test]
    fn inspector_round_trip() {
        let mut fig = Fig::new(
            1,
            "data",
            FigKind::Plot,
            FigData { grid: vec![vec![Some(2.0), Some(3.0)]] },
        );
        fig.legend = true;
        fig.colorbar = true;
        fig.view = Some([2.0, 20.0, 0.0, 5.0]);
        fig.inspector = InspectorProps {
            x_axis: AxisProps {
                scale: Some(AxisScale::Log),
                limits: Some([1.0, 100.0]),
                ticks: Some(vec![1.0, 10.0, 100.0]),
            },
            y_axis: AxisProps {
                scale: Some(AxisScale::Linear),
                limits: None,
                ticks: Some(vec![]),
            },
            z_axis: AxisProps {
                scale: None,
                limits: Some([-2.0, 2.0]),
                ticks: Some(vec![-2.0, 0.0, 2.0]),
            },
            legend: LegendProps {
                location: LegendLocation::SouthOutside,
                orientation: LegendOrientation::Horizontal,
                labels: vec![Some("Medição".into()), None],
            },
            colorbar: ColorbarProps {
                location: ColorbarLocation::West,
                ticks: Some(vec![0.0, 0.5, 1.0]),
            },
        };

        let saved = to_json(&fig);
        let bytes = serde_json::to_vec(&saved).unwrap();
        let restored = from_json(&serde_json::from_slice(&bytes).unwrap(), 2).unwrap();
        assert_eq!(restored.inspector, fig.inspector);
        assert_eq!(to_json(&restored), saved);
    }

    #[test]
    fn inspector_defaults_for_legacy_figures() {
        let legacy = json!({
            "format": "matcraft-figure",
            "version": 1,
            "kind": "semilogx",
            "data": [[2.0], [4.0]],
            "legend": true,
            "view": [1.0, 10.0, 0.0, 5.0]
        });
        let restored = from_json(&legacy, 1).unwrap();
        assert_eq!(restored.inspector, InspectorProps::default());
        assert!(restored.legend);
        assert!(!restored.colorbar);
        assert!(restored.auto_limits().1);
        assert_eq!(restored.view, Some([1.0, 10.0, 0.0, 5.0]));

        let legacy_grid = json!({
            "format": "matcraft-figure",
            "version": 1,
            "kind": "imagesc",
            "data": [[1.0, 2.0], [3.0, 4.0]]
        });
        let restored = from_json(&legacy_grid, 2).unwrap();
        assert_eq!(restored.inspector, InspectorProps::default());
        assert!(!restored.legend);
        assert!(restored.colorbar);
        assert!(restored.view.is_none());
    }
}
