// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runtime do Craft Framework: um `Host` instalado uma vez e os hooks `embed`.
//!
//! O `Host` leva os serviços (jobs, settings, arquivos, comandos) que as features do
//! framework leem com `Host::of(ui)`. Os hooks `embed` são o que o runtime precisa de um app
//! que tem o seu próprio `eframe::App`: `before_input` a cada quadro, `logic` a cada quadro e
//! `before_ui` a cada passo (nativo). Ver `craft-framework.md` §2.2.

use std::sync::Arc;

use craft::host::{self, AppInfo, Host};

/// O que fica vivo enquanto o app roda.
pub(crate) struct Runtime {
    host: Arc<Host>,
}

impl Runtime {
    /// Instala o `Host` e (no nativo) o runtime do framework sobre o contexto do egui.
    pub(crate) fn install(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = &cc.egui_ctx;
        let host = Arc::new(
            Host::builder(AppInfo {
                id: "matcraft",
                name: "MATCraft",
                version: env!("CARGO_PKG_VERSION"),
            })
            .jobs(host::default_jobs())
            .build(),
        );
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

        Self { host }
    }

    /// A cada quadro, antes do input do egui: entrega ao runtime o que ele acumulou e o `Host`.
    pub(crate) fn before_input(&self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use craft::ui::runtime::env::RootEnv;
            use craft::ui::runtime::frame::FrameInput;
            use craft::ui::shell::embed;

            let host = Arc::clone(&self.host);
            embed::before_input(ctx, move |_output| {
                // Os comandos que o runtime disparou ainda não são lidos: o app tem a sua
                // própria tabela (P1.6). O `Host` já vai, porque `Host::of(ui)` o lê.
                FrameInput::new(RootEnv::default()).host(Arc::clone(&host))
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

    /// A cada passo (nativo): entrega a janela nativa ao runtime antes da UI do app.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn before_ui(&self, ctx: &egui::Context, frame: &eframe::Frame) {
        craft::ui::shell::embed::before_ui(ctx, frame);
    }
}
