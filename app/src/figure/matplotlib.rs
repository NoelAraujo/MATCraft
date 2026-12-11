// SPDX-License-Identifier: AGPL-3.0-or-later

use super::codegen::py_cmap;
use super::export::{hex, unhex};
use super::model::{Colormap, Dash, Fig, FigData, FigKind, FigureRenderer, KernelFigure, LineProps, Marker, ORDER};
use egui::Color32;

impl Fig {
    /// Figura do matplotlib criada pelo código do usuário num kernel Python: mostra o PNG e guarda o estado de
    /// `snapshot` (título, rótulos, grades, legenda, colorbar, linhas…) para a janela Figures poder editá-la.
    pub fn from_kernel_figure(number: usize, png: Vec<u8>, kernel: &str, snapshot: &serde_json::Value) -> Result<Fig, String> {
        let mut fig = Fig::new(number, "figura do matplotlib", FigKind::Plot, FigData::default());
        fig.external = true;
        let revision = fig.begin_render(FigureRenderer::Matplotlib);
        fig.complete_render(revision, png)?;
        fig.kernel_ref = Some(KernelFigure { kernel: kernel.to_string(), id: snapshot["number"].as_u64().ok_or("figura sem número")? });
        fig.apply_kernel_snapshot(snapshot);
        Ok(fig)
    }

    /// Copia o estado que o kernel informou para o modelo da figura e o marca como já enviado.
    pub fn apply_kernel_snapshot(&mut self, snap: &serde_json::Value) {
        let text = |k: &str| snap[k].as_str().unwrap_or("").to_string();
        let flag = |k: &str| snap[k].as_bool().unwrap_or(false);
        let full = text("title");
        let (title, subtitle) = full.split_once('\n').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((full, String::new()));
        self.title = title;
        self.subtitle = subtitle;
        self.xlabel = text("xlabel");
        self.ylabel = text("ylabel");
        self.zlabel = text("zlabel");
        self.legend = flag("legend");
        self.colorbar = flag("colorbar");
        self.xgrid = flag("xgrid");
        self.ygrid = flag("ygrid");
        self.zgrid = flag("zgrid");
        self.minor_grid = flag("minor_grid");
        self.box_on = snap["box"].as_bool().unwrap_or(true);
        self.kind = if flag("is_3d") { FigKind::Surf } else { FigKind::Plot };
        self.axes_color = unhex(&text("axes_color")).unwrap_or(Color32::WHITE);
        self.font_size = snap["font_size"].as_f64().unwrap_or(10.0) as f32;
        self.colormap = match text("colormap").as_str() {
            "jet" => Colormap::Jet,
            "hot" => Colormap::Hot,
            "gray" | "Greys" | "binary" => Colormap::Gray,
            "cool" => Colormap::Cool,
            "" => Colormap::Parula,
            _ => Colormap::Viridis,
        };
        self.lines = snap["lines"]
            .as_array()
            .map(|ls| {
                ls.iter()
                    .enumerate()
                    .map(|(i, l)| LineProps {
                        id: 0,
                        color: l["color"].as_str().and_then(unhex).unwrap_or(ORDER[i % ORDER.len()]),
                        width: l["width"].as_f64().unwrap_or(1.5) as f32,
                        dash: Dash::ALL.into_iter().find(|d| d.spec() == l["dash"]).unwrap_or(Dash::Solid),
                        marker: Marker::ALL.into_iter().find(|m| m.spec() == l["marker"]).unwrap_or(Marker::None),
                    })
                    .collect()
            })
            .filter(|v: &Vec<LineProps>| !v.is_empty())
            .unwrap_or_else(|| vec![LineProps { id: 0, color: ORDER[0], width: 0.5, dash: Dash::Solid, marker: Marker::None }]);
        self.ensure_series_ids();
        self.kernel_sent = self.kernel_props();
    }

    /// Todas as propriedades que a janela controla na figura do kernel, no formato que `matcraft_fig.apply` entende.
    pub fn kernel_props(&self) -> serde_json::Map<String, serde_json::Value> {
        use serde_json::json;
        let mut m = serde_json::Map::new();
        m.insert("title".into(), json!(self.title));
        m.insert("subtitle".into(), json!(self.subtitle));
        m.insert("xlabel".into(), json!(self.xlabel));
        m.insert("ylabel".into(), json!(self.ylabel));
        if self.kind.is_3d() {
            m.insert("zlabel".into(), json!(self.zlabel));
            m.insert("zgrid".into(), json!(self.zgrid));
        }
        m.insert("legend".into(), json!(self.legend));
        m.insert("colorbar".into(), json!(self.colorbar));
        m.insert("xgrid".into(), json!(self.xgrid));
        m.insert("ygrid".into(), json!(self.ygrid));
        m.insert("minor_grid".into(), json!(self.minor_grid));
        m.insert("box".into(), json!(self.box_on));
        m.insert("axes_color".into(), json!(hex(self.axes_color)));
        m.insert("colormap".into(), json!(py_cmap(self.colormap)));
        m.insert("font_size".into(), json!(self.font_size.round()));
        let lines: serde_json::Map<String, serde_json::Value> = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| (i.to_string(), json!({"color": hex(l.color), "width": l.width, "dash": l.dash.spec(), "marker": l.marker.spec()})))
            .collect();
        m.insert("lines".into(), serde_json::Value::Object(lines));
        m
    }

    /// Só o que mudou desde o último envio (título e subtítulo vão juntos; das linhas, só as que mudaram).
    pub fn kernel_diff(&self) -> serde_json::Map<String, serde_json::Value> {
        let now = self.kernel_props();
        let mut diff = serde_json::Map::new();
        for (key, value) in &now {
            if key == "lines" {
                let (new, old) = (value.as_object(), self.kernel_sent.get("lines").and_then(|v| v.as_object()));
                let changed: serde_json::Map<String, serde_json::Value> = new
                    .into_iter()
                    .flatten()
                    .filter(|(i, spec)| old.and_then(|o| o.get(*i)) != Some(*spec))
                    .map(|(i, spec)| (i.clone(), spec.clone()))
                    .collect();
                if !changed.is_empty() {
                    diff.insert("lines".into(), serde_json::Value::Object(changed));
                }
            } else if self.kernel_sent.get(key) != Some(value) {
                diff.insert(key.clone(), value.clone());
            }
        }
        if diff.contains_key("title") || diff.contains_key("subtitle") {
            diff.insert("title".into(), now["title"].clone());
            diff.insert("subtitle".into(), now["subtitle"].clone());
        }
        diff
    }

    /// Código Python que aplica `kernel_diff` à figura viva do kernel e a reexibe (a imagem volta como PNG).
    pub fn python_apply_code(&self) -> Option<String> {
        let reference = self.kernel_ref.as_ref()?;
        let json = serde_json::to_string(&serde_json::Value::Object(self.kernel_diff())).ok()?;
        let literal = serde_json::to_string(&json).ok()?;
        Some(format!("import json, matcraft_fig\nmatcraft_fig.apply({}, json.loads({literal}))\n", reference.id))
    }

    /// A figura pode ser editada pelos botões da janela: as do Workspace e as do matplotlib vivas no kernel (não as imagens soltas).
    pub fn editable(&self) -> bool {
        !self.external || self.kernel_ref.is_some()
    }
}
