// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gravar uma captura de tela como PNG.
//!
//! Um escritor só: o `--screenshot` do app e o `ui.screenshot` do canal de controle (P0.5)
//! passam por aqui. Vive fora do `shot` (que é nativo) porque o `--screenshot` também roda
//! no navegador.

/// Grava uma `ColorImage` como PNG em `path`, criando as pastas que faltam.
///
/// É o mesmo caminho que o `--screenshot` usa e que o canal de controle usa em
/// `ui.screenshot` (P0.5): um escritor só.
pub(crate) fn write_png(path: &std::path::Path, image: &egui::ColorImage) -> Result<(), String> {
    let [width, height] = image.size;
    let mut raw = Vec::with_capacity(width * height * 4);
    for pixel in &image.pixels {
        raw.extend_from_slice(&[pixel.r(), pixel.g(), pixel.b(), 255]);
    }
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    }
    image::save_buffer(path, &raw, width as u32, height as u32, image::ExtendedColorType::Rgba8)
        .map_err(|error| format!("{}: {error}", path.display()))
}
