// SPDX-License-Identifier: AGPL-3.0-or-later
//! Figuras editáveis da janela "Figures": os dados de uma variável, as propriedades que os
//! menus FIGURE/FORMAT/TOOLS mudam (título, rótulos, grade, legenda, cores, linhas), os ajustes
//! de curva (Basic Fitting), as estatísticas (Data Statistics) e o desenho com o pintor do egui.
//!
//! Regras e números: ver MECHANICS.md, seção "Janela Figures". O que não veio do programa
//! original está marcado como estimado lá.

mod analysis;
mod axes;
mod codegen;
mod cairo_makie;
pub(crate) use cairo_makie::{cairo_makie_code, supports_annotation as cairo_supports_annotation};
mod export;
mod gallery;
mod matplotlib;
mod model;
mod svg;
mod paint;
mod paint_3d;

pub use analysis::{fmt_g, stats, FitKind, STAT_NAMES};
pub use codegen::{code, julia_plotly_code, julia_render_code, julia_render_code_from_variable, plotly_live_script, python_render_code};
pub use export::{from_json, pdf_from_rgb, to_json};
pub use gallery::{paint_annot, paint_thumb, Annot};
pub use model::{plottable, var_shape, Category, Colormap, Dash, DataShape, Fig, FigData, FigKind, FigureRenderer, FigureRenderState, Marker, TextAlign, ORDER};
pub(crate) use model::FigureRenderInputs;
pub use paint::{interaction_layout, paint, FigLayout, Pick};

#[cfg(test)]
mod tests;
