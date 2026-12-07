// SPDX-License-Identifier: AGPL-3.0-or-later

use resvg::{tiny_skia, usvg};
use std::sync::OnceLock;

#[derive(Debug)]
pub(crate) struct SvgImage {
    pub(crate) bytes: Vec<u8>,
    tree: usvg::Tree,
}

impl SvgImage {
    pub(super) fn parse(bytes: Vec<u8>) -> Result<Self, String> {
        static FONTS: OnceLock<std::sync::Arc<usvg::fontdb::Database>> = OnceLock::new();
        let fonts = FONTS.get_or_init(|| {
            let mut fonts = usvg::fontdb::Database::new();
            fonts.load_system_fonts();
            fonts.into()
        });
        let mut options = usvg::Options { fontdb: fonts.clone(), ..Default::default() };
        // SVG from a kernel can contain embedded data, but cannot load local image files.
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_data(&bytes, &options).map_err(|error| format!("SVG inválido: {error}"))?;
        Ok(Self { bytes, tree })
    }

    pub(crate) fn fit_size(&self, bounds: [f32; 2]) -> [usize; 2] {
        let size = self.tree.size();
        let scale = (bounds[0] / size.width()).min(bounds[1] / size.height());
        [size.width(), size.height()].map(|dimension| (dimension * scale).round().max(1.0) as usize)
    }

    pub(crate) fn render(&self, [width, height]: [usize; 2]) -> Option<tiny_skia::Pixmap> {
        let mut pixmap = tiny_skia::Pixmap::new(width as u32, height as u32)?;
        let size = self.tree.size();
        let transform = tiny_skia::Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
        resvg::render(&self.tree, transform, &mut pixmap.as_mut());
        Some(pixmap)
    }
}

#[cfg(test)]
mod tests {
    use crate::figure::{Fig, FigKind, FigureRenderer};
    use crate::lang::Lang;

    #[test]
    fn svg_output_preserves_original_and_scales_to_viewport() {
        let source = br#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40"><rect width="80" height="40" fill="red"/></svg>"#;
        let fig = Fig::from_image_output(1, "script", source.to_vec(), true).unwrap();
        assert!(!fig.editable());
        let render = fig.current_render().unwrap();
        let svg = render.svg.as_ref().unwrap();
        assert_eq!(svg.bytes, source);
        assert_eq!(svg.fit_size([360.0, 360.0]), [360, 180]);
        assert_eq!(svg.render([360, 180]).unwrap().pixel(50, 50).unwrap().red(), 255);
        assert!(image::load_from_memory(&render.png).is_ok());
    }

    #[test]
    fn julia_selects_svg_for_2d_and_webgl_for_3d() {
        assert_eq!(FigureRenderer::for_kind(Lang::Julia, FigKind::Plot), FigureRenderer::CairoMakie);
        assert_eq!(FigureRenderer::for_kind(Lang::Julia, FigKind::Surf), FigureRenderer::WGLMakie);
    }
}
