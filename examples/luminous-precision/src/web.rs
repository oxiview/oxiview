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
    width: f64,
    height: f64,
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
        let mut fonts = TextSystem::without_system_fonts();
        for bytes in [
            include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").as_slice(),
            include_bytes!("../fonts/LuminousCJK.ttf").as_slice(),
        ] {
            fonts.register_font(bytes.to_vec()).map_err(failure)?;
        }
        let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts))).map_err(ui_error)?;
        let host = Host::mount(&mut tree, Mode::Interactive)?;
        // Dispatching preferences before the first browser frame can already
        // cause layout. Start at the CSS viewport to avoid doing the work twice.
        let size = if width.is_finite() && height.is_finite() && width > 0. && height > 0. {
            oxiview::Size::new(width, height)
        } else {
            SIZE
        };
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
