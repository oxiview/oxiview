//! Managed window host. One [`ManagedWindow`] owns a retained tree, logical
//! viewport, monotonic backend clock, text-input publication, and frame demand.

use oxiview_base::Size;
use oxiview_core::{
    EditorInputError, UiCommands, UiDispatchResult, UiError, UiPointerEvent, UiTree, View,
};
use oxiview_platform::{
    EditMenuState, PhysicalSize, PlatformCommand, SystemPreferences, TextInputSnapshot,
    WindowEvent, WindowWaker,
};
use oxiview_window::{Application, FrameSubmission, FrameTiming, PaintedScene, Scheduler};
use std::time::Duration;

/// Maps a retained UI failure into the window error used by application runners.
pub fn ui_error(error: UiError) -> oxiview_window::Error {
    oxiview_window::Error::Ui(Box::new(error))
}

/// Per-event context supplied to [`WindowHost::event`] after retained UI dispatch.
pub struct HostTurn<'a> {
    /// Current logical window viewport (`physical_size / scale_factor`).
    pub viewport: Size,
    /// Monotonic backend timestamp observed up to this turn.
    pub now: Duration,
    /// Outcome of `UiTree::dispatch` for this event.
    pub dispatch: &'a UiDispatchResult,
    /// Window frame scheduler for custom deadlines or invalidation.
    pub scheduler: &'a mut Scheduler,
    /// Cross-thread waker for this window.
    pub waker: &'a WindowWaker,
}

/// Application callbacks for a [`ManagedWindow`].
///
/// Every method has a default, so a stateless or signal-driven host implements none.
pub trait WindowHost {
    /// The tree has already stored `preferences`.
    fn preferences_changed(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        _preferences: SystemPreferences,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Observes one pointer delivery while retained handlers are running.
    fn pointer_event(
        &mut self,
        _event: &UiPointerEvent,
        _tree: &UiTree,
        _commands: &mut UiCommands,
    ) {
    }
    /// Runs after retained dispatch, with the logical viewport and monotonic clock.
    fn event(
        &mut self,
        _event: &WindowEvent,
        _tree: &mut UiTree,
        _turn: &mut HostTurn<'_>,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Earliest host deadline. Coalesced with caret blinks through [`Scheduler::request_at`].
    fn next_deadline(&self) -> Option<Duration> {
        None
    }
    /// Runs immediately before retained painting.
    ///
    /// `resized` is true when the logical viewport differs from the previous paint.
    fn before_paint(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        _resized: bool,
        _timing: FrameTiming,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Appends platform commands after retained UI, before text-input publication.
    fn flush_platform(
        &mut self,
        _tree: &mut UiTree,
        _viewport: Size,
        _commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), oxiview_window::Error> {
        Ok(())
    }
    /// Whether user close intent should close the window. Defaults to yes.
    fn should_close(&mut self, _tree: &mut UiTree) -> bool {
        true
    }
    /// A frame was submitted. This does not confirm display scanout.
    fn frame_submitted(&mut self, _tree: &UiTree, _frame: FrameSubmission) {}
    /// The window received [`WindowEvent::Destroyed`].
    fn destroyed(&mut self, _tree: &mut UiTree) {}
}

impl WindowHost for () {}

/// Retained window state plus an optional [`WindowHost`].
///
/// The default host is [`()`], a ready-made declarative view.
pub struct ManagedWindow<H = ()> {
    tree: UiTree,
    host: H,
    viewport: Size,
    /// Logical viewport last supplied to [`WindowHost::before_paint`].
    /// Event handling publishes the new viewport before paint, so the resized
    /// flag compares against this baseline rather than the value at paint entry.
    reported_viewport: Size,
    physical_size: PhysicalSize,
    scale_factor: f64,
    now: Duration,
    published_input: Option<TextInputSnapshot>,
    published_edit_menu: EditMenuState,
    caret_deadline: Option<Duration>,
}

impl<H> ManagedWindow<H> {
    /// Owns `tree` and `host` at a sanitized logical viewport and scale `1.0`.
    pub fn new(tree: UiTree, initial_viewport: Size, host: H) -> Self {
        let viewport = Size::new(
            finite_extent(initial_viewport.width()),
            finite_extent(initial_viewport.height()),
        );
        Self {
            tree,
            host,
            viewport,
            reported_viewport: viewport,
            physical_size: PhysicalSize {
                width: physical_pixels(viewport.width()),
                height: physical_pixels(viewport.height()),
            },
            scale_factor: 1.0,
            now: Duration::ZERO,
            published_input: None,
            published_edit_menu: EditMenuState::default(),
            caret_deadline: None,
        }
    }
    /// Returns the retained tree.
    pub fn tree(&self) -> &UiTree {
        &self.tree
    }
    /// Returns the retained tree for mutation on the window thread.
    pub fn tree_mut(&mut self) -> &mut UiTree {
        &mut self.tree
    }
    /// Returns the host.
    pub fn host(&self) -> &H {
        &self.host
    }
    /// Returns the host for mutation on the window thread.
    pub fn host_mut(&mut self) -> &mut H {
        &mut self.host
    }
    /// Returns the logical viewport.
    pub fn viewport(&self) -> Size {
        self.viewport
    }
    /// Returns the physical pixels per logical unit last observed.
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }
    /// Returns the physical window size last observed.
    pub fn physical_size(&self) -> PhysicalSize {
        self.physical_size
    }
    /// Returns the monotonic backend time last observed.
    pub fn now(&self) -> Duration {
        self.now
    }
    fn publish_surface(&mut self, physical_size: PhysicalSize, scale_factor: f64) {
        self.physical_size = physical_size;
        self.scale_factor = scale_factor;
        if scale_factor > 0.0 && scale_factor.is_finite() {
            self.viewport = Size::new(
                f64::from(physical_size.width) / scale_factor,
                f64::from(physical_size.height) / scale_factor,
            );
        }
    }
    fn advance_now(&mut self, timestamp: Duration) {
        self.now = self.now.max(timestamp);
    }
    fn observe(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::Resized {
                physical_size,
                scale_factor,
                predicted_presentation_timestamp,
                ..
            } => {
                self.publish_surface(*physical_size, *scale_factor);
                self.advance_now(*predicted_presentation_timestamp);
            }
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                ..
            } => self.advance_now(*predicted_presentation_timestamp),
            WindowEvent::ScaleFactorChanged { scale_factor } => {
                self.publish_surface(self.physical_size, *scale_factor);
            }
            WindowEvent::PointerMoved { timestamp, .. }
            | WindowEvent::PointerButton { timestamp, .. }
            | WindowEvent::PointerLeft { timestamp }
            | WindowEvent::PointerInterrupted { timestamp }
            | WindowEvent::Wheel { timestamp, .. }
            | WindowEvent::Scroll { timestamp, .. }
            | WindowEvent::ActivationChanged { timestamp, .. }
            | WindowEvent::VisibilityChanged { timestamp, .. }
            | WindowEvent::Key { timestamp, .. }
            | WindowEvent::EditAction { timestamp, .. } => self.advance_now(*timestamp),
            WindowEvent::TextInput(input) => self.advance_now(input.timestamp),
            _ => {}
        }
    }
}

impl ManagedWindow {
    /// Creates a declarative window and mounts `build`'s view on the persistent root.
    pub fn from_view(
        initial_viewport: Size,
        build: impl FnOnce(&mut UiTree) -> Result<View, oxiview_window::Error>,
    ) -> Result<Self, oxiview_window::Error> {
        mount_view(initial_viewport, build)
    }
}

impl<H: WindowHost> Application for ManagedWindow<H> {
    fn initialize_preferences(
        &mut self,
        preferences: SystemPreferences,
    ) -> Result<(), oxiview_window::Error> {
        self.tree
            .set_system_preferences(preferences)
            .map_err(ui_error)?;
        self.host
            .preferences_changed(&mut self.tree, self.viewport, preferences)
    }
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        waker: &WindowWaker,
    ) -> Result<(), oxiview_window::Error> {
        self.observe(event);
        if let WindowEvent::TextInput(input) = event {
            match self
                .tree
                .apply_text_input_event(input.clone(), self.viewport)
            {
                Ok(_) | Err(EditorInputError::Edit(_)) => {}
                Err(EditorInputError::Ui(error)) => return Err(ui_error(error)),
            }
        }
        let dispatch = {
            let host = &mut self.host;
            self.tree
                .dispatch(event, self.viewport, |pointer, tree, commands| {
                    host.pointer_event(pointer, tree, commands);
                })
                .map_err(ui_error)?
        };
        if matches!(event, WindowEvent::Destroyed) {
            self.host.destroyed(&mut self.tree);
            scheduler.cancel_timed_request();
            self.caret_deadline = None;
            return Ok(());
        }
        if let WindowEvent::PreferencesChanged { preferences } = event {
            self.host
                .preferences_changed(&mut self.tree, self.viewport, *preferences)?;
        }
        // Drop the previous caret deadline before the host arms its own.
        if self.caret_deadline.take().is_some() {
            scheduler.cancel_timed_request();
        }
        let forward_to_host =
            !(matches!(event, WindowEvent::Clipboard { .. }) && dispatch.clipboard_handled);
        if forward_to_host {
            let mut turn = HostTurn {
                viewport: self.viewport,
                now: self.now,
                dispatch: &dispatch,
                scheduler,
                waker,
            };
            self.host.event(event, &mut self.tree, &mut turn)?;
        }
        let (_, caret_at) = self.tree.advance_editor_caret(self.now).map_err(ui_error)?;
        self.caret_deadline = caret_at;
        if let Some(at) = caret_at {
            scheduler.request_at(at);
        }
        if let Some(at) = self.host.next_deadline() {
            scheduler.request_at(at);
        }
        self.tree.poll_external_textures(waker);
        scheduler.set_ui_frame_demand(self.tree.frame_demand());
        Ok(())
    }
    fn paint(
        &mut self,
        timing: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, oxiview_window::Error> {
        self.publish_surface(size, scale);
        let resized = self.viewport != self.reported_viewport;
        self.host
            .before_paint(&mut self.tree, self.viewport, resized, timing)?;
        let scene = self.tree.paint(self.viewport, scale).map_err(ui_error)?;
        self.reported_viewport = self.viewport;
        Ok(scene)
    }
    fn flush_platform(
        &mut self,
        commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), oxiview_window::Error> {
        self.host
            .flush_platform(&mut self.tree, self.viewport, commands)?;
        self.tree.drain_text_clipboard_commands(commands);
        let input = self
            .tree
            .focused_text_input_snapshot(self.viewport)
            .map_err(ui_error)?;
        if input != self.published_input {
            commands.push(PlatformCommand::TextInput(input.clone()));
            self.published_input = input;
        }
        let edit_menu = self.tree.edit_menu_state();
        if edit_menu != self.published_edit_menu {
            commands.push(PlatformCommand::EditMenuState(edit_menu));
            self.published_edit_menu = edit_menu;
        }
        Ok(())
    }
    fn should_close(&mut self) -> bool {
        self.host.should_close(&mut self.tree)
    }
    fn frame_submitted(&mut self, frame: FrameSubmission) {
        self.host.frame_submitted(&self.tree, frame);
    }
}

pub(crate) fn mount_host<H: WindowHost>(
    logical_size: Size,
    build: impl FnOnce(&mut UiTree) -> Result<H, oxiview_window::Error>,
) -> Result<ManagedWindow<H>, oxiview_window::Error> {
    let mut tree = UiTree::new().map_err(ui_error)?;
    let host = build(&mut tree)?;
    Ok(ManagedWindow::new(tree, logical_size, host))
}

pub(crate) fn mount_view(
    logical_size: Size,
    build: impl FnOnce(&mut UiTree) -> Result<View, oxiview_window::Error>,
) -> Result<ManagedWindow, oxiview_window::Error> {
    mount_host(logical_size, |tree| {
        let view = build(tree)?;
        let root = tree.root();
        tree.mount(root, view).map_err(ui_error)?;
        Ok(())
    })
}

fn finite_extent(value: f64) -> f64 {
    if value.is_finite() && value >= 0.0 {
        value
    } else {
        0.0
    }
}

fn physical_pixels(value: f64) -> u32 {
    let rounded = if value.is_finite() {
        value.round()
    } else {
        0.0
    };
    if rounded > 0.0 && rounded <= f64::from(u32::MAX) {
        rounded as u32
    } else if rounded > f64::from(u32::MAX) {
        u32::MAX
    } else {
        0
    }
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
