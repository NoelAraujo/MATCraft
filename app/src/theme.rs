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
    /// `surface.canvas` (em volta do documento).
    pub canvas: Color32,
    /// `surface.panel`.
    pub panel: Color32,
    /// `surface.sunken` (campos e poços).
    pub sunken: Color32,
    /// `surface.raised` (popups, menus, diálogos).
    pub raised: Color32,
    /// `surface.control`.
    pub control: Color32,
    /// `text.on_accent` (texto sobre `accent.solid`).
    pub on_accent: Color32,
    /// `text.on_selected` (texto sobre `state.selected`).
    pub on_selected: Color32,
    /// `line.divider` (separadores decorativos).
    pub divider: Color32,
    /// `accent.hover` (preenchimento sólido sob o ponteiro).
    pub accent_hover: Color32,
    /// `accent.pressed` (preenchimento sólido enquanto pressionado).
    pub accent_pressed: Color32,
    /// `accent.soft` (fundo tingido).
    pub accent_soft: Color32,
    /// `status.good.fg`.
    pub status_good: Color32,
    /// `status.warn.fg`.
    pub status_warn: Color32,
    /// `status.bad.fg`.
    pub status_bad: Color32,
    /// `status.info.fg`.
    pub status_info: Color32,
    /// `data.series.0` a `data.series.7` (as oito séries categóricas).
    pub data_series: [Color32; 8],
}

impl Palette {
    /// Os valores do tema `matcraft` (o teste guarda a igualdade com os tokens resolvidos).
    pub(crate) const DEFAULT: Self = Self {
        bg: Color32::from_rgb(0xe6, 0xe6, 0xe6),
        panel_head: Color32::from_rgb(0xf5, 0xf5, 0xf5),
        border: Color32::from_rgb(0xbf, 0xbf, 0xbf),
        text: Color32::from_rgb(0x21, 0x21, 0x21),
        muted: Color32::from_rgb(0x61, 0x61, 0x61),
        disabled: Color32::from_rgb(0x75, 0x75, 0x75),
        select: Color32::from_rgb(0xb4, 0xde, 0xff),
        hover: Color32::from_rgb(0xe6, 0xe6, 0xe6),
        header_blue: Color32::from_rgb(0x00, 0x40, 0x73),
        context_blue: Color32::from_rgb(0x11, 0x71, 0xbe),
        canvas: Color32::from_rgb(0xff, 0xff, 0xff),
        panel: Color32::from_rgb(0xff, 0xff, 0xff),
        sunken: Color32::from_rgb(0xff, 0xff, 0xff),
        raised: Color32::from_rgb(0xf5, 0xf5, 0xf5),
        control: Color32::from_rgb(0xf5, 0xf5, 0xf5),
        on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
        on_selected: Color32::from_rgb(0x21, 0x21, 0x21),
        divider: Color32::from_rgb(0xbf, 0xbf, 0xbf),
        accent_hover: Color32::from_rgb(0x11, 0x6e, 0xb9),
        accent_pressed: Color32::from_rgb(0x14, 0x67, 0xac),
        accent_soft: Color32::from_rgb(0xe2, 0xf0, 0xff),
        status_good: Color32::from_rgb(0x44, 0x6b, 0x00),
        status_warn: Color32::from_rgb(0x79, 0x57, 0x00),
        status_bad: Color32::from_rgb(0x92, 0x22, 0x31),
        status_info: Color32::from_rgb(0x0d, 0x61, 0x9f),
        // O `apps.matcraft` do tema sobrepõe as oito séries.
        data_series: [
            Color32::from_rgb(0x00, 0x72, 0xbd),
            Color32::from_rgb(0xd9, 0x53, 0x19),
            Color32::from_rgb(0xed, 0xb1, 0x20),
            Color32::from_rgb(0x7e, 0x2f, 0x8e),
            Color32::from_rgb(0x77, 0xac, 0x30),
            Color32::from_rgb(0x4d, 0xbe, 0xee),
            Color32::from_rgb(0xa2, 0x14, 0x2f),
            Color32::from_rgb(0x00, 0x72, 0xbd),
        ],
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
            canvas: cx.color(colors.surface.canvas).egui(),
            panel: cx.color(colors.surface.panel).egui(),
            sunken: cx.color(colors.surface.sunken).egui(),
            raised: cx.color(colors.surface.raised).egui(),
            control: cx.color(colors.surface.control).egui(),
            on_accent: cx.color(colors.text.on_accent).egui(),
            on_selected: cx.color(colors.text.on_selected).egui(),
            divider: cx.color(colors.line.divider).egui(),
            accent_hover: cx.color(colors.accent.hover).egui(),
            accent_pressed: cx.color(colors.accent.pressed).egui(),
            accent_soft: cx.color(colors.accent.soft).egui(),
            status_good: cx.color(colors.status.good.fg).egui(),
            status_warn: cx.color(colors.status.warn.fg).egui(),
            status_bad: cx.color(colors.status.bad.fg).egui(),
            status_info: cx.color(colors.status.info.fg).egui(),
            data_series: colors.data.series.map(|series| cx.color(series).egui()),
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
accessor!(canvas, canvas);
accessor!(panel, panel);
accessor!(sunken, sunken);
accessor!(raised, raised);
accessor!(control, control);
accessor!(on_accent, on_accent);
accessor!(on_selected, on_selected);
accessor!(divider, divider);
accessor!(accent_hover, accent_hover);
accessor!(accent_pressed, accent_pressed);
accessor!(accent_soft, accent_soft);
accessor!(status_good, status_good);
accessor!(status_warn, status_warn);
accessor!(status_bad, status_bad);
accessor!(status_info, status_info);

/// Cor da série `i` (0 a 7), no tema em vigor.
///
/// # Panics
/// Se `i` não for menor que 8.
pub(crate) fn data_series(i: usize) -> Color32 {
    palette().data_series[i]
}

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
            canvas: rgba(c.surface.canvas),
            panel: rgba(c.surface.panel),
            sunken: rgba(c.surface.sunken),
            raised: rgba(c.surface.raised),
            control: rgba(c.surface.control),
            on_accent: rgba(c.text.on_accent),
            on_selected: rgba(c.text.on_selected),
            divider: rgba(c.line.divider),
            accent_hover: rgba(c.accent.hover),
            accent_pressed: rgba(c.accent.pressed),
            accent_soft: rgba(c.accent.soft),
            status_good: rgba(c.status.good.fg),
            status_warn: rgba(c.status.warn.fg),
            status_bad: rgba(c.status.bad.fg),
            status_info: rgba(c.status.info.fg),
            data_series: c.data.series.map(rgba),
        };
        assert_eq!(Palette::default(), expected);
    }
}
