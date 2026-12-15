//! WindowHost wrapper and AppWindow factories for DevTools Lab.

use crate::{model::BoardState, view::build_board_view};
use oxiview::{
    AppWindow, HostTurn, ManagedWindow, Size, UiTree, WindowAttributes, WindowHost,
    desktop::{SystemAppearance, SystemPreferences, WindowEvent},
    devtools::recording::EventRecording,
    input::{InspectOptions, InspectSnapshot},
    style::AppearanceMode,
    ui_error,
    window::{Error as WindowError, FrameTiming},
};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

/// Default logical dimensions for the DevTools Lab window in logical points.
pub(crate) const WINDOW_SIZE: Size = Size::new(820.0, 560.0);

/// Shared snapshot of key board state exported to headless journey verification.
#[derive(Clone, Debug, Default)]
pub(crate) struct HeadlessProbeState {
    /// Latest read-only UI inspection snapshot from the target window.
    pub(crate) ui: Option<InspectSnapshot>,
    /// Number of completed tasks.
    pub(crate) completed: usize,
    /// Total number of tasks.
    pub(crate) total: usize,
    /// Total interactive clicks recorded by the board.
    pub(crate) clicks: u64,
}

/// Window host synchronizing appearance preferences and optional headless probes.
pub(crate) struct LabHost {
    state: BoardState,
    last_appearance: AppearanceMode,
    probe: Option<Arc<Mutex<HeadlessProbeState>>>,
}

impl LabHost {
    /// Creates a host bound to `state` with an optional probe for headless verification.
    pub(crate) fn new(state: BoardState, probe: Option<Arc<Mutex<HeadlessProbeState>>>) -> Self {
        let last_appearance = state.appearance_mode();
        Self {
            state,
            last_appearance,
            probe,
        }
    }

    fn sync_appearance(&mut self, tree: &mut UiTree) -> Result<(), WindowError> {
        let desired = self.state.appearance_mode();
        if desired != self.last_appearance {
            self.last_appearance = desired;
            tree.set_appearance_mode(desired).map_err(ui_error)?;
        }
        Ok(())
    }

    fn update_probe(&self, tree: &mut UiTree, viewport: Size) {
        let Some(probe) = &self.probe else {
            return;
        };
        let _ = tree.layout(viewport);
        let ui = tree.inspect(InspectOptions::default());
        let total = self.state.tasks.get().map_or(0, |list| list.len());
        let completed = self.state.completed_count.get().unwrap_or(0);
        let clicks = self.state.interaction_count.get().unwrap_or(0);
        if let Ok(mut guard) = probe.lock() {
            guard.ui = Some(ui);
            guard.total = total;
            guard.completed = completed;
            guard.clicks = clicks;
        }
    }
}

impl WindowHost for LabHost {
    fn preferences_changed(
        &mut self,
        tree: &mut UiTree,
        _viewport: Size,
        preferences: SystemPreferences,
    ) -> Result<(), WindowError> {
        if let Some(system) = preferences.appearance {
            let index = usize::from(system == SystemAppearance::Dark);
            let _ = self.state.appearance_index.set_if_changed(index);
            self.sync_appearance(tree)?;
        }
        Ok(())
    }

    fn event(
        &mut self,
        _event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), WindowError> {
        self.sync_appearance(tree)?;
        self.update_probe(tree, turn.viewport);
        Ok(())
    }

    fn before_paint(
        &mut self,
        tree: &mut UiTree,
        viewport: Size,
        _resized: bool,
        _timing: FrameTiming,
    ) -> Result<(), WindowError> {
        self.sync_appearance(tree)?;
        self.update_probe(tree, viewport);
        Ok(())
    }
}

/// Returns standard window attributes for the DevTools Lab task board.
pub(crate) fn window_attributes() -> WindowAttributes {
    WindowAttributes {
        title: "DevTools Lab — Task Board".into(),
        logical_size: WINDOW_SIZE,
        resize_timeout: Duration::from_millis(250),
    }
}

/// Builds a standalone `ManagedWindow<LabHost>` suitable for event recording and replay.
pub(crate) fn build_managed_window(
    recording_sink: Option<Arc<Mutex<Option<EventRecording>>>>,
) -> Result<ManagedWindow<LabHost>, WindowError> {
    let mut tree = UiTree::new().map_err(ui_error)?;
    let state = BoardState::new().map_err(|e| WindowError::Application(e.to_string()))?;
    let root = tree.root();
    tree.mount(root, build_board_view(state))
        .map_err(ui_error)?;
    let mut window = ManagedWindow::new(tree, WINDOW_SIZE, LabHost::new(state, None));
    if let Some(sink) = recording_sink {
        window = window.with_recording_sink(sink);
    }
    Ok(window)
}

/// Builds an `AppWindow` using `AppWindow::hot_hosted` when the `hot-patch` feature is active,
/// or `AppWindow::try_hosted` otherwise.
pub(crate) fn build_app_window(probe: Option<Arc<Mutex<HeadlessProbeState>>>) -> AppWindow {
    #[cfg(feature = "hot-patch")]
    {
        AppWindow::hot_hosted(window_attributes(), move |_ctx, _tree| {
            let state = BoardState::new().map_err(|e| WindowError::Application(e.to_string()))?;
            let host = LabHost::new(state, probe.clone());
            Ok((host, move |_host: &mut LabHost, _tree: &mut UiTree| {
                Ok(build_board_view(state))
            }))
        })
    }
    #[cfg(not(feature = "hot-patch"))]
    {
        AppWindow::try_hosted(window_attributes(), move |_ctx, tree| {
            let state = BoardState::new().map_err(|e| WindowError::Application(e.to_string()))?;
            let root = tree.root();
            tree.mount(root, build_board_view(state))
                .map_err(ui_error)?;
            Ok(LabHost::new(state, probe))
        })
    }
}
