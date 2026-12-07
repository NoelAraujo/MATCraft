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
        "axes_color": hex(f.axes_color), "edge_color": hex(f.edge_color), "axes_width": f.axes_width,
        "font_size": f.font_size, "font_name": f.font_name, "title_bold": f.title_bold, "title_italic": f.title_italic,
        "dark": f.dark, "colormap": f.colormap.label(),
        "lines": f.lines.iter().map(|l| serde_json::json!({"color": hex(l.color), "width": l.width, "dash": l.dash.spec(), "marker": l.marker.spec()})).collect::<Vec<_>>(),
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
                lp.color = l["color"].as_str().and_then(unhex).unwrap_or(lp.color);
                lp.width = l["width"].as_f64().unwrap_or(0.5) as f32;
                lp.dash = Dash::ALL.into_iter().find(|d| d.spec() == l["dash"]).unwrap_or(Dash::Solid);
                lp.marker = Marker::ALL.into_iter().find(|m| m.spec() == l["marker"]).unwrap_or(Marker::None);
            }
        }
    }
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
