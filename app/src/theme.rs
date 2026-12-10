// SPDX-License-Identifier: AGPL-3.0-or-later
//! As cores do app lidas do tema.
//!
//! O resto do app pede significado (`theme::text()`), nunca um RGB. A paleta é resolvida do
//! `Tokens` que o runtime do Craft deriva do `RootEnv`, uma vez por quadro, e guardada em
//! `CURRENT`. `Palette::default()` tem exatamente os valores do tema `matcraft` (o teste
//! abaixo guarda essa igualdade): é o que vale antes do primeiro quadro e o que o `setup_style`
//! usa no arranque.

use std::cell::Cell;

use craft::ui::style::StyleCx;
use egui::Color32;

/// As cores que o desenho do app usa, já em `Color32`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Palette {
    /// `surface.background`.
    pub bg: Color32,
    /// `surface.chrome` (cabeçalho de painel, barras).
    pub panel_head: Color32,
    /// `line.border`.
    pub border: Color32,
    /// `text.normal`.
    pub text: Color32,
    /// `text.muted`.
    pub muted: Color32,
    /// `text.disabled`.
    pub disabled: Color32,
    /// `state.selected`.
    pub select: Color32,
    /// `state.hover`.
    pub hover: Color32,
    /// `accent.strong` (o azul-escuro do cabeçalho ativo).
    pub header_blue: Color32,
    /// `accent.solid`.
    pub context_blue: Color32,
}

impl Palette {
    /// Os valores do tema `matcraft` (o teste guarda a igualdade com os tokens resolvidos).
    pub(crate) const DEFAULT: Self = Self {
        bg: Color32::from_rgb(0xe6, 0xe6, 0xe6),
        panel_head: Color32::from_rgb(0xf5, 0xf5, 0xf5),
        border: Color32::from_rgb(0xbf, 0xbf, 0xbf),
        text: Color32::from_rgb(0x21, 0x21, 0x21),
        muted: Color32::from_rgb(0x61, 0x61, 0x61),
        disabled: Color32::from_rgb(0xa7, 0xa7, 0xa7),
        select: Color32::from_rgb(0xb4, 0xde, 0xff),
        hover: Color32::from_rgb(0xf5, 0xf5, 0xf5),
        header_blue: Color32::from_rgb(0x00, 0x40, 0x73),
        context_blue: Color32::from_rgb(0x11, 0x71, 0xbe),
    };
}

impl Default for Palette {
    fn default() -> Self {
        Self::DEFAULT
    }
}

thread_local! {
    static CURRENT: Cell<Palette> = const { Cell::new(Palette::DEFAULT) };
}

/// Resolve a paleta do tema instalado. Chamada no começo de cada quadro, antes de desenhar.
pub(crate) fn refresh(ctx: &egui::Context) {
    let palette = StyleCx::with_root(ctx, |cx| {
        let colors = &cx.tokens.color;
        Palette {
            bg: cx.color(colors.surface.background).egui(),
            panel_head: cx.color(colors.surface.chrome).egui(),
            border: cx.color(colors.line.border).egui(),
            text: cx.color(colors.text.normal).egui(),
            muted: cx.color(colors.text.muted).egui(),
            disabled: cx.color(colors.text.disabled).egui(),
            select: cx.color(colors.state.selected).egui(),
            hover: cx.color(colors.state.hover).egui(),
            header_blue: cx.color(colors.accent.strong).egui(),
            context_blue: cx.color(colors.accent.solid).egui(),
        }
    });
    CURRENT.with(|slot| slot.set(palette));
}

/// A paleta do quadro atual.
pub(crate) fn palette() -> Palette {
    CURRENT.with(Cell::get)
}

macro_rules! accessor {
    ($name:ident, $field:ident) => {
        /// Cor do papel homônimo, no tema em vigor.
        pub(crate) fn $name() -> Color32 {
            palette().$field
        }
    };
}

accessor!(bg, bg);
accessor!(panel_head, panel_head);
accessor!(border, border);
accessor!(text, text);
accessor!(muted, muted);
accessor!(disabled, disabled);
accessor!(select, select);
accessor!(hover, hover);
accessor!(header_blue, header_blue);
accessor!(context_blue, context_blue);

#[cfg(test)]
mod tests {
    use super::*;

    /// O default da paleta é o que o `setup_style` usa antes do primeiro quadro. Se ele divergir
    /// do tema, o app abre com uma cor e passa a desenhar com outra.
    #[test]
    fn the_fallback_palette_matches_the_theme_pins() {
        let file = craft::theme::format::parse(include_bytes!("../themes/matcraft.json")).expect("tema válido");
        let app = craft::theme::AppId::parse("matcraft").expect("id do app");
        let appearance = craft::theme::Appearance {
            mode: craft::theme::Mode::Light,
            contrast: craft::theme::Contrast::Standard,
            size: craft::theme::Size::Compact,
            text_size: craft::theme::TextSize::Small,
            reduced_motion: false,
        };
        let tokens = craft::theme::resolve(&file.theme, appearance, Some(&app)).tokens;
        let c = &tokens.color;
        let rgba = |rgba: craft::theme::Rgba| Color32::from_rgba_unmultiplied(rgba.0[0], rgba.0[1], rgba.0[2], rgba.0[3]);
        let expected = Palette {
            bg: rgba(c.surface.background),
            panel_head: rgba(c.surface.chrome),
            border: rgba(c.line.border),
            text: rgba(c.text.normal),
            muted: rgba(c.text.muted),
            disabled: rgba(c.text.disabled),
            select: rgba(c.state.selected),
            hover: rgba(c.state.hover),
            header_blue: rgba(c.accent.strong),
            context_blue: rgba(c.accent.solid),
        };
        assert_eq!(Palette::default(), expected);
    }
}
