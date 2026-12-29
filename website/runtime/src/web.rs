//! Browser window lifecycle. The renderer and scene live in the Rust session.

use oxiview::desktop::{PhysicalSize, WindowId};
use oxiview::text::{TextStyle, TextSystem};
use oxiview::{ManagedWindow, Size, UiTree, WindowHost, text, ui_error, web};
use std::{cell::RefCell, rc::Rc};
use wasm_bindgen::prelude::*;

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

struct Site;
impl WindowHost for Site {}

/// A single website surface with a disposable browser endpoint.
#[wasm_bindgen]
pub struct Website {
    session: web::Session,
}

/// Mounts the development route on an isolated surface.
///
/// # Errors
/// Rejects invalid fonts, a retired request or an unsupported device.
#[wasm_bindgen]
pub async fn start(
    canvas: String,
    id: u32,
    current: js_sys::Function,
    latin: Vec<u8>,
    title: String,
) -> Result<Website, JsValue> {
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
        fonts
            .register_font(latin)
            .map_err(|e| oxiview::window::Error::Application(e.to_string()))?;
        let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts))).map_err(ui_error)?;
        let style = TextStyle {
            font_size: 36.,
            family: Some("Inter".into()),
            color: oxiview::Color::from_rgba8(210, 205, 255, 255),
            ..Default::default()
        };
        let panel = oxiview::node()
            .style(oxiview::style::Style {
                layout: oxiview::style::LayoutStyle {
                    padding: oxiview::style::Edges::all(oxiview::style::Length::Points(108.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(text(title, style));
        tree.mount(tree.root(), panel).map_err(ui_error)?;
        Ok(Box::new(ManagedWindow::new(
            tree,
            Size::new(1280., 720.),
            Site,
        )))
    })
    .await
    .map_err(js_error)?;
    Ok(Website { session })
}

#[wasm_bindgen]
impl Website {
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
