//! Browser entry point for the same retained Luminous Precision application.

use crate::app::{Host, Mode, SIZE, failure};
use oxiview::desktop::{PhysicalSize, WindowId};
use oxiview::{ManagedWindow, UiTree, text::TextSystem, ui_error, web};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

/// One WebGPU canvas and the local window task that drives it.
#[wasm_bindgen]
pub struct Studio {
    session: web::Session,
}

/// Loads the bundled typography before mounting the application's first view.
///
/// # Errors
/// Rejects unavailable devices, retired startup requests and layout errors.
#[wasm_bindgen]
pub async fn start(
    canvas: String,
    id: u32,
    current: js_sys::Function,
    options: JsValue,
    set_language: js_sys::Function,
) -> Result<Studio, JsValue> {
    let session = web::mount(canvas, WindowId::new(u64::from(id)), move || {
        if current
            .call0(&JsValue::UNDEFINED)
            .ok()
            .and_then(|v| v.as_bool())
            != Some(true)
        {
            return Err(failure("startup cancelled"));
        }
        let option = |name: &str| {
            js_sys::Reflect::get(&options, &JsValue::from_str(name)).unwrap_or_default()
        };
        let files = option("fonts")
            .dyn_into::<js_sys::Array>()
            .map_err(|_| failure("Missing interface fonts"))?;
        if files.length() != 3 {
            return Err(failure("Expected the three Luminous fonts"));
        }
        let mut fonts = TextSystem::without_system_fonts();
        for file in files.iter() {
            let bytes = file
                .dyn_into::<js_sys::Uint8Array>()
                .map_err(|_| failure("Invalid interface font"))?;
            fonts.register_font(bytes.to_vec()).map_err(failure)?;
        }
        let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts))).map_err(ui_error)?;
        let width = option("width").as_f64().unwrap_or_default();
        let height = option("height").as_f64().unwrap_or_default();
        let size = if width.is_finite() && height.is_finite() && width > 0. && height > 0. {
            oxiview::Size::new(width, height)
        } else {
            SIZE
        };
        let id = option("case").as_string().unwrap_or_default();
        let lang = option("lang").as_string().unwrap_or_default();
        let theme = option("theme").as_string().unwrap_or_default();
        let host = if id.is_empty() && lang.is_empty() && theme.is_empty() {
            Host::mount(&mut tree, Mode::Interactive)?
        } else {
            Host::mount_case(&mut tree, Mode::Interactive, size, &id, &lang, &theme)?
        };
        let loader = option("loadArtwork")
            .dyn_into::<js_sys::Function>()
            .map_err(|_| failure("Missing artwork loader"))?;
        host.state
            .artwork
            .loader
            .set(loader)
            .map_err(|_| failure("Artwork loader already set"))?;
        host.observe_language(move |lang| {
            let locale = JsValue::from_str(lang.text("en", "zh-CN"));
            set_language
                .call1(&JsValue::UNDEFINED, &locale)
                .map_err(|_| {
                    oxiview::ReactiveError::User("Could not set document language".into())
                })?;
            Ok(())
        })
        .map_err(failure)?;
        Ok(Box::new(ManagedWindow::new(tree, size, host)))
    })
    .await
    .map_err(js_error)?;
    Ok(Studio { session })
}

#[wasm_bindgen]
impl Studio {
    /// Delivers a serialized event from the browser adapter.
    ///
    /// # Errors
    /// Returns malformed input and window errors.
    pub fn input(&mut self, message: &str) -> Result<String, JsValue> {
        self.session.input(message).map_err(js_error)
    }

    /// Drains the window task after a wake or timeout.
    ///
    /// # Errors
    /// Returns a retired task or failed turn.
    pub fn poll(&mut self) -> Result<String, JsValue> {
        self.session.poll().map_err(js_error)
    }

    /// Delivers one frame, including any pending physical size change.
    ///
    /// # Errors
    /// Returns resize, rendering and submission failures.
    pub fn frame(
        &mut self,
        width: u32,
        height: u32,
        scale: f64,
        now: f64,
        interval: f64,
    ) -> Result<String, JsValue> {
        let resize = (scale > 0.).then_some((PhysicalSize { width, height }, scale));
        self.session.frame(resize, now, interval).map_err(js_error)
    }

    /// Returns adapter and generation diagnostics.
    pub fn device(&self) -> String {
        self.session.device_info()
    }

    /// Recreates the device after a loss, retaining the live view and input state.
    pub fn recover(&self) -> js_sys::Promise {
        let replacement = self.session.recover(false);
        wasm_bindgen_futures::future_to_promise(async move {
            replacement.await.map_err(js_error)?;
            Ok(JsValue::UNDEFINED)
        })
    }

    /// Retires the task before releasing the JS handle.
    pub fn dispose(&mut self) {
        self.session.dispose();
    }
}
