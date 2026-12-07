// SPDX-License-Identifier: AGPL-3.0-or-later
//! Figuras interativas: um webview (WebKitGTK, via `wry`) filho de uma janela do app, que mostra o HTML do
//! Plotly gerado pelo Plots.jl. Só funciona em X11/XWayland; nos outros casos o app abre o HTML no navegador.

#[cfg(target_os = "linux")]
mod imp {
    use std::cell::RefCell;
    use std::ffi::{c_char, CStr};
    use std::rc::Rc;
    use wry::dpi::{LogicalPosition, LogicalSize};
    use wry::raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle, XlibWindowHandle};

    pub struct WebPane {
        view: wry::WebView,
        pub messages: Rc<RefCell<Vec<String>>>,
        bounds: Option<egui::Rect>,
        visible: bool,
    }

    /// Janela X11 qualquer (por exemplo a de um viewport secundário do egui) usada como pai do webview.
    pub struct XlibParent(pub u64);

    impl HasWindowHandle for XlibParent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // SAFETY: o identificador vem de `find_x11_window`; se a janela sumir, o X apenas recusa o pedido.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Xlib(XlibWindowHandle::new(self.0 as _))) })
        }
    }

    /// Procura, entre as janelas X11, a que tem exatamente este título (por exemplo "Figures").
    pub fn find_x11_window(title: &str) -> Option<u64> {
        use x11_dl::xlib::{Display, Window, Xlib};
        unsafe fn search(xlib: &Xlib, display: *mut Display, window: Window, title: &str, depth: u32) -> Option<u64> {
            if depth > 6 {
                return None;
            }
            let mut name: *mut c_char = std::ptr::null_mut();
            let mut matches = false;
            if (xlib.XFetchName)(display, window, &mut name) != 0 && !name.is_null() {
                matches = CStr::from_ptr(name).to_string_lossy() == title;
                (xlib.XFree)(name as *mut _);
            }
            if matches && crate::app_env::var_os("MATCRAFT_DEBUG_WEBVIEW").is_some() {
                let mut attrs: x11_dl::xlib::XWindowAttributes = std::mem::zeroed();
                (xlib.XGetWindowAttributes)(display, window, &mut attrs);
                eprintln!("webview: janela X11 \"{title}\" id={window} nível={depth} {}x{} em ({}, {}) mapa={}", attrs.width, attrs.height, attrs.x, attrs.y, attrs.map_state);
            }
            let (mut root, mut parent) = (0, 0);
            let mut children: *mut Window = std::ptr::null_mut();
            let mut count = 0u32;
            if (xlib.XQueryTree)(display, window, &mut root, &mut parent, &mut children, &mut count) == 0 {
                return None;
            }
            let mut result = None;
            for i in 0..count as usize {
                if let Some(found) = search(xlib, display, *children.add(i), title, depth + 1) {
                    result = Some(found);
                    break;
                }
            }
            if !children.is_null() {
                (xlib.XFree)(children as *mut _);
            }
            // o gerenciador de janelas pode copiar o título para o frame que envolve a janela: vale a mais interna
            result.or(if matches { Some(window as u64) } else { None })
        }
        unsafe {
            let xlib = Xlib::open().ok()?;
            let display = (xlib.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return None;
            }
            let found = search(&xlib, display, (xlib.XDefaultRootWindow)(display), title, 0);
            (xlib.XCloseDisplay)(display);
            found
        }
    }


    /// Captura o conteúdo de uma janela X11 (pelo título) em PNG, incluindo janelas filhas. Serve para conferir o visual.
    pub fn capture_window(title: &str, out: &str) -> Result<(), String> {
        use x11_dl::xlib::{Xlib, XWindowAttributes, ZPixmap};
        let id = find_x11_window(title).ok_or_else(|| format!("janela \"{title}\" não encontrada"))?;
        unsafe {
            let xlib = Xlib::open().map_err(|e| e.to_string())?;
            let display = (xlib.XOpenDisplay)(std::ptr::null());
            if display.is_null() {
                return Err("sem display X11".into());
            }
            let mut attrs: XWindowAttributes = std::mem::zeroed();
            (xlib.XGetWindowAttributes)(display, id as _, &mut attrs);
            let (w, h) = (attrs.width as u32, attrs.height as u32);
            let image = (xlib.XGetImage)(display, id as _, 0, 0, w, h, !0, ZPixmap);
            if image.is_null() {
                (xlib.XCloseDisplay)(display);
                return Err("XGetImage falhou".into());
            }
            let (bpl, bpp) = ((*image).bytes_per_line as usize, (*image).bits_per_pixel as usize / 8);
            let data = std::slice::from_raw_parts((*image).data as *const u8, bpl * h as usize);
            let mut rgba = Vec::with_capacity((w * h * 4) as usize);
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let p = &data[y * bpl + x * bpp..];
                    rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
                }
            }
            (xlib.XDestroyImage)(image);
            (xlib.XCloseDisplay)(display);
            image::RgbaImage::from_raw(w, h, rgba).ok_or("buffer inválido")?.save(out).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Inicia o GTK (uma vez). O webview precisa dele, e o loop do GTK é bombeado a cada quadro em `pump`.
    pub fn gtk_ready() -> bool {
        // a janela do app é X11 (XWayland); o GDK precisa usar o mesmo backend para o webview ser filho dela
        thread_local! { static OK: bool = { std::env::set_var("GDK_BACKEND", "x11"); gtk::init().is_ok() }; }
        OK.with(|ok| *ok)
    }

    pub fn pump() {
        if gtk_ready() {
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
        }
    }

    fn rect(r: egui::Rect) -> wry::Rect {
        wry::Rect {
            position: LogicalPosition::new(r.left() as f64, r.top() as f64).into(),
            size: LogicalSize::new(r.width().max(1.0) as f64, r.height().max(1.0) as f64).into(),
        }
    }

    impl WebPane {
        /// Cria o webview como filho de `parent`, que precisa ser uma janela X11.
        pub fn open<W: HasWindowHandle>(parent: &W, html: &str, bounds: egui::Rect) -> Result<Self, String> {
            match parent.window_handle().map(|h| h.as_raw()) {
                Ok(RawWindowHandle::Xlib(_)) => {}
                _ => return Err("o webview embutido só funciona em X11/XWayland".into()),
            }
            if !gtk_ready() {
                return Err("não consegui iniciar o GTK".into());
            }
            let messages = Rc::new(RefCell::new(Vec::new()));
            let sink = messages.clone();
            let view = wry::WebViewBuilder::new()
                .with_html(html)
                .with_bounds(rect(bounds))
                .with_ipc_handler(move |request| sink.borrow_mut().push(request.body().to_string()))
                .build_as_child(parent)
                .map_err(|e| e.to_string())?;
            Ok(WebPane { view, messages, bounds: Some(bounds), visible: true })
        }

        pub fn set_bounds(&mut self, bounds: egui::Rect) {
            if self.bounds != Some(bounds) {
                let _ = self.view.set_bounds(rect(bounds));
                self.bounds = Some(bounds);
            }
        }

        pub fn set_visible(&mut self, visible: bool) {
            if self.visible != visible {
                let _ = self.view.set_visible(visible);
                self.visible = visible;
            }
        }

        /// Executa JavaScript na página (por exemplo, `Plotly.relayout`).
        pub fn eval(&self, js: &str) {
            let _ = self.view.evaluate_script(js);
        }

        pub fn load_html(&self, html: &str) {
            let _ = self.view.load_html(html);
        }
    }
}

#[cfg(target_os = "linux")]
pub use imp::*;
