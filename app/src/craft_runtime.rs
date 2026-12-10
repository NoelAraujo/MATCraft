// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runtime do Craft Framework: um `Host` instalado uma vez e os hooks `embed`.
//!
//! O `Host` leva os serviços (jobs, settings, arquivos, comandos) que as features do
//! framework leem com `Host::of(ui)`. Os hooks `embed` são o que o runtime precisa de um app
//! que tem o seu próprio `eframe::App`: `before_input` a cada quadro, `logic` a cada quadro e
//! `before_ui` a cada passo (nativo). Ver `craft-framework.md` §2.2.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use craft::host::{self, AppInfo, Host};
use craft::i18n::{CatalogSource, I18n, Lang};

use crate::app::Action;
use craft::ui::runtime::env::RootEnv;

/// O tema do app. JSON validado no primeiro teste deste módulo: `parse` roda `ThemeDef::validate`.
const THEME_JSON: &[u8] = include_bytes!("../themes/matcraft.json");
/// Os overrides de tamanho do app (`AppSizes::parse`).
const SIZES_JSON: &[u8] = include_bytes!("../themes/sizes.json");

/// O que fica vivo enquanto o app roda.
pub(crate) struct Runtime {
    host: Arc<Host>,
    /// O `Env` raiz: tema, tamanhos e as escolhas de aparência. Vai no `FrameInput` a cada quadro;
    /// é dele que o `StyleCx` tira os `Tokens`.
    root: RootEnv,
    /// Comandos que o runtime disparou desde o último quadro (os chords do keymap do framework).
    fired: Mutex<Vec<Action>>,
}

/// O catálogo do app, no formato do `craft-i18n`: contexto vazio, inglês como fonte.
const CATALOG_PT_BR: &str = include_str!("../i18n/pt-br.tsv");

thread_local! {
    /// O tradutor do app, para código que não tem um `Ui` à mão (é o mesmo `I18n` que vai no
    /// `Host`; nenhum segundo catálogo).
    static TRANSLATOR: RefCell<Option<(Arc<I18n>, Lang)>> = const { RefCell::new(None) };
}

/// Monta o `I18n` com o catálogo pt-BR do app e o idioma padrão.
fn build_i18n() -> Option<(Arc<I18n>, Lang)> {
    let source: CatalogSource = Box::new(|| Ok(CATALOG_PT_BR.to_string()));
    let (i18n, problems) = I18n::from_sources(
        [("pt-br".to_string(), Some("Português (Brasil)".to_string()), source)],
        &["pt-br"],
    );
    for problem in problems {
        eprintln!("MATCraft: catálogo de tradução: {problem}");
    }
    let lang = i18n.from_code("pt-br")?;
    Some((Arc::new(i18n), lang))
}

/// A palavra da interface, traduzida para o idioma em vigor.
///
/// A fonte é o **inglês**: é a coluna de origem do catálogo do framework, e é o que o app
/// escreve no código (`tr("Close")`). Sem tradutor instalado (testes que não montam o runtime)
/// devolve a própria fonte.
pub(crate) fn tr(source: &str) -> String {
    TRANSLATOR.with(|slot| match &*slot.borrow() {
        Some((i18n, lang)) => i18n.t(*lang, source).to_string(),
        None => source.to_string(),
    })
}

/// O `Env` raiz com o tema `matcraft` e os tamanhos do app.
fn root_env() -> RootEnv {
    let mut root = RootEnv::default();
    match craft::theme::format::parse(THEME_JSON) {
        Ok(file) => root = root.library_theme(Arc::new(file.theme)),
        // Um tema que não valida não derruba o app: ele abre com o tema do suite.
        Err(errors) => eprintln!("MATCraft: tema matcraft inválido, usando o do suite: {errors:?}"),
    }
    root.sizes = Arc::new(craft::theme::AppSizes::parse_or_default(SIZES_JSON));
    root
}

impl Runtime {
    /// Instala o `Host` e (no nativo) o runtime do framework sobre o contexto do egui.
    pub(crate) fn install(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let i18n = build_i18n();
        if let Some((i18n, lang)) = &i18n {
            TRANSLATOR.with(|slot| *slot.borrow_mut() = Some((Arc::clone(i18n), *lang)));
        }
        let mut builder = Host::builder(AppInfo {
            id: "matcraft",
            name: "MATCraft",
            version: env!("CARGO_PKG_VERSION"),
        })
        .jobs(host::default_jobs());
        if let Some((i18n, lang)) = &i18n {
            builder = builder.i18n(Arc::clone(i18n)).lang(*lang);
        }
        let host = Arc::new(builder.build());
        // `install` consome um `Host`; o clone copia os `Arc`s e a geração, então o host que
        // fica instalado e o que vai no `FrameInput` são o mesmo em tudo o que importa.
        (*host).clone().install(ctx);

        #[cfg(not(target_arch = "wasm32"))]
        {
            use craft::ui::fonts::{FontRef, I18nScripts, UiFonts};
            use craft::ui::{shell::embed, InstallSpec};

            let spec = InstallSpec::new(
                craft::host::target::ShellInfo::current(),
                Arc::new(craft::window::system::NoWindows),
            );
            let scripts = I18nScripts;
            let fonts = UiFonts::new(&scripts).app_face(
                "Liberation Sans",
                egui::FontData::from_static(include_bytes!("../assets/fonts/LiberationSans-Regular.ttf")),
                &[FontRef::proportional()],
            );
            if let Err(error) = embed::install(ctx, spec, &fonts) {
                eprintln!("MATCraft: runtime do Craft não instalou: {error:?}");
            }
        }

        Self { host, root: root_env(), fired: Mutex::new(Vec::new()) }
    }

    /// A cada quadro, antes do input do egui: entrega ao runtime o que ele acumulou e o `Host`.
    pub(crate) fn before_input(&self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use craft::ui::runtime::frame::FrameInput;
            use craft::ui::shell::embed;

            let host = Arc::clone(&self.host);
            let root = self.root.clone();
            let fired = &self.fired;
            embed::before_input(ctx, move |output| {
                // Os comandos que o keymap do framework resolveu viram `Action` para o app
                // executar no quadro (P1.6). O resto do `FrameOutput` ainda não é lido.
                if !output.fired.is_empty() {
                    if let Ok(mut queue) = fired.lock() {
                        for event in &output.fired {
                            if let Some(action) = crate::commands::Cmd::action_of(&event.command) {
                                queue.push(action);
                            }
                        }
                    }
                }
                FrameInput::new(root.clone()).host(Arc::clone(&host))
            });
        }
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }

    /// A cada quadro: o caminho de fecho da janela raiz.
    pub(crate) fn logic(&self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        craft::ui::shell::embed::logic(ctx, || craft::ui::shell::embed::CloseDecision::Close);
        #[cfg(target_arch = "wasm32")]
        let _ = ctx;
    }

    /// Põe um comando na fila como se o keymap o tivesse disparado (só em teste).
    #[cfg(test)]
    pub(crate) fn queue_action(&self, action: Action) {
        if let Ok(mut queue) = self.fired.lock() {
            queue.push(action);
        }
    }

    /// Os comandos que o runtime disparou desde a última chamada.
    pub(crate) fn take_actions(&self) -> Vec<Action> {
        self.fired.lock().map(|mut queue| std::mem::take(&mut *queue)).unwrap_or_default()
    }

    /// A cada passo (nativo): entrega a janela nativa ao runtime antes da UI do app.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn before_ui(&self, ctx: &egui::Context, frame: &eframe::Frame) {
        craft::ui::shell::embed::before_ui(ctx, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_file_is_valid_and_pins_the_matlab_surface() {
        let file = craft::theme::format::parse(THEME_JSON).expect("o tema do app precisa validar");
        assert_eq!(file.theme.id.as_str(), "matcraft");

        let app = craft::theme::AppId::parse("matcraft").expect("id do app válido");
        let appearance = craft::theme::Appearance {
            mode: craft::theme::Mode::Light,
            contrast: craft::theme::Contrast::Standard,
            size: craft::theme::Size::Compact,
            text_size: craft::theme::TextSize::Small,
            reduced_motion: false,
        };
        let resolved = craft::theme::resolve(&file.theme, appearance, Some(&app));
        assert_eq!(
            resolved.tokens.color.surface.panel,
            craft::theme::Rgba([0xe6, 0xe6, 0xe6, 0xff]),
            "surface.panel é o crate::theme::bg() do MATLAB"
        );
        assert_eq!(
            resolved.tokens.color.text.normal,
            craft::theme::Rgba([0x21, 0x21, 0x21, 0xff]),
            "text.normal é o crate::theme::text() do MATLAB"
        );
        assert!(
            resolved.warnings.is_empty(),
            "o tema não pode ter par de contraste abaixo do mínimo: {:?}",
            resolved.warnings
        );
    }

    #[test]
    fn the_size_overrides_parse() {
        assert!(craft::theme::AppSizes::parse(SIZES_JSON).is_ok(), "sizes.json precisa passar no parser");
    }
}

#[cfg(test)]
mod i18n_tests {
    use super::*;

    #[test]
    fn the_catalog_translates_an_english_source_and_keeps_the_rest() {
        let (i18n, lang) = build_i18n().expect("catálogo pt-BR monta");
        assert_eq!(i18n.t(lang, "Close"), "Fechar");
        // Uma fonte sem linha no catálogo volta como veio (o inglês do framework).
        assert_eq!(i18n.t(lang, "A word this app never wrote"), "A word this app never wrote");
    }

    #[test]
    fn without_a_translator_the_source_is_returned() {
        assert_eq!(tr("Close"), "Close");
    }
}
