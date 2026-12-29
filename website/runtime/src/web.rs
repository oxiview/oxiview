//! Browser window lifecycle. The renderer and scene live in the Rust session.

use crate::draw::{Model, Site};
use oxiview::desktop::{PhysicalSize, WindowId};
use oxiview::{PixelSize, RgbaImage, text::TextSystem, web};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

/// A single website surface with a disposable browser endpoint.
#[wasm_bindgen]
pub struct Website {
    session: web::Session,
    state: Rc<RefCell<Model>>,
}

/// Mounts the requested route on an isolated surface.
///
/// # Errors
/// Rejects invalid fonts, a retired request or an unsupported device.
#[wasm_bindgen]
pub async fn start(
    canvas: String,
    id: u32,
    current: js_sys::Function,
    faces: js_sys::Array,
    content: String,
) -> Result<Website, JsValue> {
    let state = Rc::new(RefCell::new(Model {
        data: serde_json::from_str(&content).map_err(js_error)?,
        ..Model::default()
    }));
    let mounted = Rc::clone(&state);
    let session = web::mount(canvas, WindowId::new(u64::from(id)), move || {
        if current
            .call0(&JsValue::UNDEFINED)
            .ok()
            .and_then(|v| v.as_bool())
            != Some(true)
        {
            return Err(oxiview::window::Error::Application(
                "Startup cancelled".into(),
            ));
        }
        let mut fonts = TextSystem::without_system_fonts();
        for face in faces.iter() {
            fonts
                .register_font(js_sys::Uint8Array::new(&face).to_vec())
                .map_err(|e| oxiview::window::Error::Application(e.to_string()))?;
        }
        Ok(Box::new(Site {
            fonts,
            cache: Default::default(),
            state: mounted,
        }))
    })
    .await
    .map_err(js_error)?;
    Ok(Website { session, state })
}

#[wasm_bindgen]
impl Website {
    /// Replaces committed semantic content and platform state.
    /// # Errors
    /// Reports malformed page data.
    pub fn update(&self, content: &str) -> Result<(), JsValue> {
        self.state.try_borrow_mut().map_err(js_error)?.data =
            serde_json::from_str(content).map_err(js_error)?;
        Ok(())
    }

    /// Patches high-frequency state without parsing a full catalog on every scroll.
    /// # Errors
    /// Rejects reentrant updates.
    pub fn motion(
        &self,
        y: f64,
        hot: String,
        hover: f64,
        x: f64,
        pointer_y: f64,
    ) -> Result<(), JsValue> {
        let mut model = self.state.try_borrow_mut().map_err(js_error)?;
        model.data["scroll"] = y.into();
        model.data["hot"] = hot.into();
        model.data["hover"] = hover.into();
        model.data["pointer"] = if x >= 0. && pointer_y >= 0. {
            serde_json::json!([x, pointer_y])
        } else {
            serde_json::Value::Null
        };
        Ok(())
    }

    /// Adds an on-demand input font on the next paint.
    /// # Errors
    /// Rejects a reentrant update.
    pub fn font(&self, bytes: Vec<u8>) -> Result<(), JsValue> {
        self.state.try_borrow_mut().map_err(js_error)?.font = Some(bytes);
        Ok(())
    }

    /// Returns hit regions and image demand for the last submitted page.
    /// # Errors
    /// Returns concurrent access or serialization failure.
    pub fn snapshot(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.state.try_borrow().map_err(js_error)?.output).map_err(js_error)
    }

    /// Delivers straight RGBA8 pixels. An empty buffer releases the visible handle.
    /// # Errors
    /// Rejects inconsistent dimensions or reentrant updates.
    pub fn image(
        &self,
        key: String,
        width: u32,
        height: u32,
        mut bytes: Vec<u8>,
    ) -> Result<(), JsValue> {
        let mut model = self.state.try_borrow_mut().map_err(js_error)?;
        if bytes.is_empty() {
            model.images.remove(&key);
        } else {
            crate::draw::home::linearize_layer(&key, &mut bytes);
            let pixels = RgbaImage::new(PixelSize { width, height }, bytes).map_err(js_error)?;
            model.images.insert(key, pixels);
        }
        Ok(())
    }

    /// Resolves one logical pointer coordinate against the most recent frame.
    #[must_use]
    pub fn hit(&self, x: f64, y: f64) -> String {
        self.state
            .try_borrow()
            .map(|s| s.output.hit(x, y).to_owned())
            .unwrap_or_default()
    }

    /// Returns whether selectable glyphs occupy the given logical point.
    #[must_use]
    pub fn text_at(&self, x: f64, y: f64) -> bool {
        self.state
            .try_borrow()
            .is_ok_and(|m| m.selection.contains(x, y))
    }

    /// Starts or extends a selection in the currently presented text.
    #[must_use]
    pub fn select_text(&self, x: f64, y: f64, clicks: u32, extend: bool) -> bool {
        self.state
            .try_borrow_mut()
            .is_ok_and(|mut m| m.selection.select(x, y, clicks, extend))
    }

    /// Clears the highlight, returning whether a redraw is needed.
    pub fn clear_selection(&self) -> bool {
        self.state
            .try_borrow_mut()
            .is_ok_and(|mut m| m.selection.clear())
    }

    /// Returns the current selection as unstyled Unicode text.
    #[must_use]
    pub fn selected_text(&self) -> String {
        self.state
            .try_borrow()
            .map(|m| m.selection.text())
            .unwrap_or_default()
    }

    /// Maps a visible input run to browser selection offsets in UTF-16 units.
    #[must_use]
    pub fn editor_span(&self, value: &str, x: f64, y: f64, clicks: u32) -> Vec<u32> {
        self.state
            .try_borrow()
            .map(|m| m.selection.editor(value, x, y, clicks).to_vec())
            .unwrap_or_default()
    }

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

    /// Destroys this surface's device for the isolated recovery replay.
    pub fn lose(&self) {
        self.session.destroy_device();
    }

    /// Recreates the device after a loss, retaining the live view and input state.
    pub fn recover(&self, fail: bool) -> js_sys::Promise {
        let replacement = self.session.recover(fail);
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
