//! Browser entry points for the Gallery probes.

mod counter;
use wasm_bindgen::prelude::*;

/// Executes a browser rendering probe and reports a failure to the loader.
#[cfg(feature = "web-probes")]
#[wasm_bindgen]
pub async fn boot_probe(canvas: String, fail: bool) -> Result<String, JsValue> {
    oxiview::web::boot_probe(&canvas, fail)
        .await
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Executes a browser rendering probe and reports a failure to the loader.
#[cfg(feature = "web-probes")]
#[wasm_bindgen]
pub async fn scene_probe(canvas: String) -> Result<String, JsValue> {
    let font = include_bytes!("../../../crates/oxiview-text/tests/fonts/OxiviewColorFixture.ttf");
    oxiview::web::scene_probe(&canvas, font)
        .await
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

use super::{AppResult, COUNT, Gallery, app_error};
use oxiview::desktop::{PhysicalSize, SystemPreferences, WindowEvent, WindowId};
use oxiview::window::{FrameSubmission, FrameTiming};
use oxiview::{HostTurn, ManagedWindow, Size, UiTree, WindowHost, text::TextSystem, ui_error};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

fn failure(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

#[derive(Default)]
struct Metrics {
    state: RefCell<String>,
    latency: Cell<Option<f64>>,
    paints: Cell<u32>,
}

struct Observed {
    gallery: Gallery,
    metrics: Rc<Metrics>,
}

impl Observed {
    fn snapshot(&self, tree: &UiTree) -> AppResult {
        let gallery = &self.gallery;
        let controls = &gallery.controls;
        let ids = [
            ("light", controls.appearance.node(0)),
            ("dark", controls.appearance.node(1)),
            ("name", controls.name.node()),
            ("numbers", controls.numbers.node()),
            ("apply", controls.apply.node()),
            ("finish", controls.finish.node()),
            ("reset", controls.reset.node()),
            ("thumb", controls.scrollbar.thumb_node()),
            ("records", Some(gallery.nodes.viewport)),
        ];
        let mut boxes = serde_json::Map::new();
        let mut focus = None;
        for (name, node) in ids {
            if let Some(node) = node {
                if tree.focused_node() == Some(node) {
                    focus = Some(name);
                }
                boxes.insert(name.to_owned(), json!(tree.bounds(node)?.edges()));
            }
        }
        let list = tree.bounds(gallery.nodes.viewport)?;
        let form = tree.bounds(gallery.nodes.form)?;
        let row = gallery
            .records
            .row_node(gallery.range.start as u64 + 1)
            .and_then(|id| tree.bounds(id).ok());
        let s = gallery.signals;
        let value = json!({
            "focus":focus,"boxes":boxes,
            "first":gallery.range.start,"last":gallery.range.end,"total":gallery.records.len(),
            "mounted":gallery.records.mounted_rows().count(),"row":row.map(|rect|rect.edges()),
            "stacked":list.origin().y()>=form.edges()[3],"reduced":tree.reduced_motion(),
            "appearance":s.appearance.get().map_err(app_error)?,
            "invalid":gallery.is_invalid(),"numbered":gallery.numbered(),"busy":s.loading.get().map_err(app_error)?,
            "pending":gallery.pending_name(),"name":s.name.get().map_err(app_error)?,
            "status":s.status.get().map_err(app_error)?
        });
        self.metrics.state.replace(value.to_string());
        Ok(())
    }
}

impl WindowHost for Observed {
    fn preferences_changed(
        &mut self,
        tree: &mut UiTree,
        size: Size,
        p: SystemPreferences,
    ) -> AppResult {
        self.gallery.preferences_changed(tree, size, p)
    }
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> AppResult {
        self.gallery.event(event, tree, turn)?;
        if !matches!(event, WindowEvent::Destroyed) {
            self.snapshot(tree)?;
        }
        Ok(())
    }
    fn before_paint(
        &mut self,
        tree: &mut UiTree,
        size: Size,
        resized: bool,
        timing: FrameTiming,
    ) -> AppResult {
        self.metrics.paints.set(self.metrics.paints.get() + 1);
        self.gallery.before_paint(tree, size, resized, timing)?;
        self.snapshot(tree)
    }
    fn frame_submitted(&mut self, _tree: &UiTree, frame: FrameSubmission) {
        self.metrics.latency.set(
            frame
                .latency
                .and_then(|r| r.submit_latency())
                .map(|v| v.as_secs_f64() * 1000.),
        );
    }
}

/// Browser-owned handle. Release with dispose and free after unregistering DOM callbacks.
#[wasm_bindgen]
pub struct GallerySession {
    session: oxiview::web::Session,
    metrics: Rc<Metrics>,
}

/// Mounts a Gallery with injected fonts and a configurable virtual record count.
/// # Errors
/// Rejects unavailable WebGPU devices, bad font data and window initialization errors.
#[wasm_bindgen]
pub async fn start(
    canvas: String,
    id: u32,
    latin: Vec<u8>,
    cjk: Vec<u8>,
    mode: String,
    current: js_sys::Function,
) -> Result<GallerySession, JsValue> {
    let metrics = Rc::<Metrics>::default();
    let observer = metrics.clone();
    let session = oxiview::web::mount(canvas, WindowId::new(u64::from(id)), move || {
        // The asynchronous device request can finish after the owner has
        // cancelled startup. Never construct a reactive tree for a retired canvas.
        if current
            .call0(&JsValue::UNDEFINED)
            .ok()
            .and_then(|v| v.as_bool())
            != Some(true)
        {
            return Err(app_error("startup cancelled"));
        }
        let mut tree = UiTree::new().map_err(ui_error)?;
        let mut fonts = TextSystem::without_system_fonts();
        for (name, data) in [("NotoSans.ttf", latin), ("EditingFixture.otf", cjk)] {
            fonts
                .register_font(data)
                .map_err(|e| app_error(format!("{name}: {e}")))?;
        }
        let style = oxiview::text::TextStyle {
            family: Some("Noto Sans, Oxiview Editing Fixture".into()),
            ..Default::default()
        };
        let sample = fonts
            .layout("Design Studio · 中文输入", &style, None)
            .map_err(app_error)?;
        if sample.missing_glyph_count() != 0 {
            return Err(app_error("missing Gallery fixture glyphs"));
        }
        tree.set_text_system(Rc::new(RefCell::new(fonts)));
        tree.set_state_transitions_enabled(true)?;
        // Only the loopback verification binary needs scripted inputs and
        // frame-by-frame observations. A site build mounts the live view.
        if !cfg!(feature = "web-probes") || mode == "gallery" {
            let gallery = Gallery::mount_records(&mut tree, true, COUNT)?;
            return Ok(Box::new(ManagedWindow::new(
                tree,
                super::view::SIZE,
                gallery,
            )));
        }
        if mode == "counter" {
            return counter::mount(tree, observer);
        }
        let gallery = Gallery::mount_records(
            &mut tree,
            true,
            if mode == "performance" {
                100_000
            } else {
                COUNT
            },
        )?;
        let host = Observed {
            gallery,
            metrics: observer,
        };
        Ok(Box::new(ManagedWindow::new(tree, super::view::SIZE, host)))
    })
    .await
    .map_err(failure)?;
    Ok(GallerySession { session, metrics })
}

#[wasm_bindgen]
impl GallerySession {
    /// Enqueues one serialized platform event and returns the next schedule.
    /// # Errors
    /// Throws if the event or task is invalid.
    pub fn input(&mut self, message: &str) -> Result<String, JsValue> {
        self.session.input(message).map_err(failure)
    }
    /// Drains work after a wake or timer.
    /// # Errors
    /// Throws on a failed turn.
    pub fn poll(&mut self) -> Result<String, JsValue> {
        self.session.poll().map_err(failure)
    }
    /// Submits a drawable callback at a monotonic time in milliseconds. A scale of zero denotes no resize.
    /// # Errors
    /// Throws if a resize or rendering operation fails.
    pub fn frame(
        &mut self,
        width: u32,
        height: u32,
        scale: f64,
        now: f64,
        interval: f64,
    ) -> Result<String, JsValue> {
        let resize = (scale > 0.).then_some((PhysicalSize { width, height }, scale));
        self.session.frame(resize, now, interval).map_err(failure)
    }
    /// Returns application state for interactive verification.
    pub fn snapshot(&self) -> String {
        self.metrics.state.borrow().clone()
    }
    /// Returns paint count for the idle probe.
    pub fn paints(&self) -> u32 {
        self.metrics.paints.get()
    }
    /// Returns the last matched input latency in milliseconds.
    pub fn latency(&self) -> Option<f64> {
        self.metrics.latency.get()
    }
    /// Returns generation and validation counters.
    pub fn device(&self) -> String {
        self.session.device_info()
    }
    /// Simulates a skipped submission.
    pub fn retry(&self) {
        self.session.skip_next_submission();
    }
    /// Triggers real WebGPU device loss for a recovery probe.
    pub fn lose(&self) {
        self.session.destroy_device();
    }
    /// Creates a new device generation and preserves the mounted tree.
    /// # Errors
    /// Rejects stale sessions or an unavailable replacement.
    pub fn recover(&self, fail: bool) -> js_sys::Promise {
        let replacement = self.session.recover(fail);
        wasm_bindgen_futures::future_to_promise(async move {
            replacement.await.map_err(failure)?;
            Ok(JsValue::UNDEFINED)
        })
    }
    /// Stops callbacks and drops the window task.
    pub fn dispose(&mut self) {
        self.session.dispose();
    }
}

/// Validates one explicit browser replay checkpoint against the desktop assertions.
///
/// # Errors
/// Reports a malformed observation or a mismatched state without logging editor text.
#[cfg(feature = "web-probes")]
#[wasm_bindgen]
pub fn check_gallery(step: &str, observation: &str) -> Result<(), JsValue> {
    let invalid = || failure("Malformed Gallery observation");
    let state: serde_json::Value = serde_json::from_str(observation).map_err(|_| invalid())?;
    let index = |key: &str| {
        state[key]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(invalid)
    };
    let edges = |v: &serde_json::Value| {
        serde_json::from_value::<[f64; 4]>(v.clone()).map_err(|_| invalid())
    };
    match step {
        "first" => super::assertions::first_row(
            index("total")?,
            index("first")?,
            edges(&state["boxes"]["records"])?,
            edges(&state["row"])?,
        ),
        "last" => super::assertions::last_row(index("first")?, index("last")?),
        _ => super::assertions::form(
            step,
            state["name"].as_str().ok_or_else(invalid)?,
            state["invalid"].as_bool().ok_or_else(invalid)?,
            state["busy"].as_bool().ok_or_else(invalid)?,
            match state.get("pending") {
                Some(serde_json::Value::Null) => None,
                Some(serde_json::Value::String(value)) => Some(value.as_str()),
                _ => return Err(invalid()),
            },
        ),
    }
    .map_err(failure)
}
