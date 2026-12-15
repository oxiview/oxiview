//! Target-window devtools hook: shortcut/menu toggling, pick-mode interception,
//! command draining, and throttled per-frame snapshot pushes.

use super::{
    DevtoolsOptions, TOGGLE_INSPECTOR_MENU_ID, TargetSession, create_bridge,
    inspector_host::build_inspector_window,
};
use crate::AppContext;
use oxiview_core::{InspectHighlight, InspectOptions, NodeId, UiTree};
use oxiview_devtools::{
    inspector::{InspectorCommand, InspectorSnapshot},
    recording::EventRecorder,
};
use oxiview_platform::{
    DesktopCommand, DesktopEvent, DesktopRequest, KeyCode, Menu, MenuItem, PlatformCommand,
    PointerButton, RequestId, WindowAttributes, WindowEvent, WindowId,
};
use oxiview_reactive::TriggerEvent;
use oxiview_window::Scheduler;
use std::{collections::VecDeque, sync::atomic::Ordering};

const DEVTOOLS_MENU_REQUEST_ID: RequestId = RequestId(0x00DE_F701);

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickState {
    Off,
    Armed,
    SwallowRelease,
}

pub(crate) struct TargetDevtools {
    context: AppContext,
    options: DevtoolsOptions,
    session: Option<TargetSession>,
    pick: PickState,
    selected_node: Option<NodeId>,
    profiling_active: bool,
    trigger_trace_capacity: Option<usize>,
    trigger_trace: VecDeque<TriggerEvent>,
    menu_installed: bool,
    opened_on_start: bool,
}

impl TargetDevtools {
    pub(crate) fn new(context: AppContext, options: DevtoolsOptions) -> Self {
        let profiling_active = oxiview_window::WindowRunOptions::active()
            .frame_profiling_capacity
            .is_some();
        Self {
            context,
            options,
            session: None,
            pick: PickState::Off,
            selected_node: None,
            profiling_active,
            trigger_trace_capacity: None,
            trigger_trace: VecDeque::new(),
            menu_installed: false,
            opened_on_start: false,
        }
    }

    pub(crate) fn is_inspector_open(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.open.load(Ordering::Acquire))
    }

    /// Handles devtools shortcuts, menu actions, Inspector commands, and pick-mode pointer input.
    ///
    /// Returns `true` when the event was consumed by devtools and must not reach the application.
    pub(crate) fn before_dispatch(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        recorder: &mut EventRecorder,
        scheduler: &mut Scheduler,
    ) -> bool {
        if matches!(event, WindowEvent::Destroyed) {
            self.close_inspector(tree);
            return false;
        }

        if self.options.open_on_start
            && !self.opened_on_start
            && matches!(event, WindowEvent::Resized { .. })
        {
            self.opened_on_start = true;
            self.open_inspector(tree, recorder);
        }

        self.drain_commands(tree, recorder);

        if is_toggle_shortcut(event) || is_toggle_menu(event) {
            self.toggle_inspector(tree, recorder);
            scheduler.set_ui_frame_demand(tree.frame_demand());
            return true;
        }

        self.handle_pick_mode(event, tree, recorder, scheduler)
    }

    /// Pushes at most one snapshot per presented target frame when the Inspector is open.
    pub(crate) fn on_frame_submitted(&mut self, tree: &UiTree, recorder: &EventRecorder) {
        if self.is_inspector_open() {
            self.push_snapshot(tree, recorder);
        }
    }

    /// Installs or appends the `Developer > Toggle Inspector` menu item when menus are supported.
    pub(crate) fn flush_platform(&mut self, commands: &mut Vec<PlatformCommand>) {
        if !self.context.capabilities().desktop.menus {
            return;
        }
        let mut appended = false;
        for command in commands.iter_mut() {
            if let PlatformCommand::Desktop(DesktopRequest {
                command: DesktopCommand::SetMenu(menus),
                ..
            }) = command
            {
                if !has_inspector_menu(menus) {
                    menus.push(developer_menu());
                }
                appended = true;
                self.menu_installed = true;
            }
        }
        if !appended && !self.menu_installed {
            commands.push(PlatformCommand::Desktop(DesktopRequest {
                id: DEVTOOLS_MENU_REQUEST_ID,
                command: DesktopCommand::SetMenu(vec![developer_menu()]),
            }));
            self.menu_installed = true;
        }
    }

    fn toggle_inspector(&mut self, tree: &mut UiTree, recorder: &EventRecorder) {
        if self.is_inspector_open() {
            self.close_inspector(tree);
        } else {
            self.open_inspector(tree, recorder);
        }
    }

    fn open_inspector(&mut self, tree: &UiTree, recorder: &EventRecorder) {
        let target_id = self.context.window_id();
        let (target_session, inspector_endpoint) = create_bridge(self.context.waker());
        let initial_snapshot = self.capture_snapshot(target_id, tree, recorder);

        let config = WindowAttributes {
            title: self.options.inspector_title.clone(),
            logical_size: self.options.inspector_size,
            resize_timeout: std::time::Duration::from_millis(50),
        };
        let window = build_inspector_window(config, initial_snapshot, inspector_endpoint);
        if self.context.open_window(window).is_ok() {
            self.session = Some(target_session);
        }
    }

    fn close_inspector(&mut self, tree: &mut UiTree) {
        self.pick = PickState::Off;
        tree.set_inspector_highlight(None);
        if let Some(session) = self.session.take() {
            session.open.store(false, Ordering::Release);
            session.close.store(true, Ordering::Release);
            wake_inspector(&session);
        }
    }

    fn drain_commands(&mut self, tree: &mut UiTree, recorder: &mut EventRecorder) {
        let mut commands = Vec::new();
        if let Some(session) = &self.session {
            while let Ok(cmd) = session.command_rx.try_recv() {
                commands.push(cmd);
            }
        }
        if commands.is_empty() {
            return;
        }
        let mut push_needed = false;
        for cmd in commands {
            match cmd {
                InspectorCommand::Highlight(highlight) => {
                    self.selected_node = highlight.as_ref().map(|h| h.node);
                    tree.set_inspector_highlight(highlight);
                }
                InspectorCommand::SetPickMode(active) => {
                    self.pick = if active {
                        PickState::Armed
                    } else {
                        PickState::Off
                    };
                    push_needed = true;
                }
                InspectorCommand::SetProfiling(active) => {
                    self.profiling_active = active;
                    oxiview_window::set_frame_profiling(
                        active.then_some(self.options.frame_profiling_capacity),
                    );
                    push_needed = true;
                }
                InspectorCommand::SetTriggerTrace(capacity) => {
                    self.trigger_trace_capacity = capacity.filter(|cap| *cap > 0);
                    let _ = oxiview_reactive::set_trigger_trace(self.trigger_trace_capacity);
                    if self.trigger_trace_capacity.is_none() {
                        self.trigger_trace.clear();
                    }
                    push_needed = true;
                }
                InspectorCommand::SetRecording(active) => {
                    if active {
                        let current = recorder.snapshot();
                        let window_id = self.context.window_id();
                        let (size, scale, prefs) = current.windows.first().map_or_else(
                            || {
                                (
                                    oxiview_platform::PhysicalSize {
                                        width: 0,
                                        height: 0,
                                    },
                                    1.0,
                                    oxiview_platform::SystemPreferences::default(),
                                )
                            },
                            |w| {
                                (
                                    oxiview_platform::PhysicalSize {
                                        width: w.initial_size.width,
                                        height: w.initial_size.height,
                                    },
                                    w.scale_factor,
                                    oxiview_platform::SystemPreferences::default(),
                                )
                            },
                        );
                        recorder.start(window_id, size, scale, prefs);
                    } else {
                        let _ = recorder.stop();
                    }
                    push_needed = true;
                }
                InspectorCommand::RequestRecordingExport => {
                    if let Some(session) = &self.session {
                        let _ = session.export_tx.send(recorder.snapshot());
                        wake_inspector(session);
                    }
                }
                InspectorCommand::RequestSnapshot => {
                    push_needed = true;
                }
            }
        }
        if push_needed && self.is_inspector_open() {
            self.push_snapshot(tree, recorder);
        }
    }

    fn handle_pick_mode(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        recorder: &EventRecorder,
        scheduler: &mut Scheduler,
    ) -> bool {
        match self.pick {
            PickState::Armed => match event {
                WindowEvent::PointerButton {
                    button: PointerButton::Primary,
                    pressed: true,
                    position,
                    ..
                } => {
                    let picked = tree.inspect_hit(*position);
                    self.selected_node = picked;
                    self.pick = PickState::SwallowRelease;
                    tree.set_inspector_highlight(picked.map(InspectHighlight::new));
                    self.push_snapshot(tree, recorder);
                    scheduler.set_ui_frame_demand(tree.frame_demand());
                    true
                }
                WindowEvent::PointerMoved { position, .. } => {
                    let hovered = tree.inspect_hit(*position);
                    tree.set_inspector_highlight(hovered.map(InspectHighlight::new));
                    scheduler.set_ui_frame_demand(tree.frame_demand());
                    true
                }
                _ => false,
            },
            PickState::SwallowRelease => {
                if matches!(
                    event,
                    WindowEvent::PointerButton {
                        button: PointerButton::Primary,
                        pressed: false,
                        ..
                    }
                ) {
                    self.pick = PickState::Off;
                    true
                } else {
                    false
                }
            }
            PickState::Off => false,
        }
    }

    fn push_snapshot(&mut self, tree: &UiTree, recorder: &EventRecorder) {
        let target_id = self.context.window_id();
        let snapshot = self.capture_snapshot(target_id, tree, recorder);
        if let Some(session) = &self.session {
            if let Ok(mut slot) = session.snapshot_slot.lock() {
                *slot = Some(snapshot);
            }
            wake_inspector(session);
        }
    }

    fn capture_snapshot(
        &mut self,
        target_window: WindowId,
        tree: &UiTree,
        recorder: &EventRecorder,
    ) -> InspectorSnapshot {
        self.drain_trigger_trace();
        let ui = tree.inspect(InspectOptions::default());
        let graph = oxiview_reactive::graph_snapshot().unwrap_or(oxiview_reactive::GraphSnapshot {
            scopes: Vec::new(),
            signals: Vec::new(),
            computations: Vec::new(),
        });
        let frame_profiles = oxiview_window::frame_profiles();
        InspectorSnapshot {
            target_window,
            ui,
            graph,
            trigger_trace: self.trigger_trace.iter().cloned().collect(),
            frame_profiles,
            recording_active: recorder.is_recording(),
            recorded_events: recorder.event_count(),
            profiling_active: self.profiling_active,
            trigger_trace_capacity: self.trigger_trace_capacity,
            pick_mode: self.pick == PickState::Armed,
            selected_node: self.selected_node,
        }
    }

    fn drain_trigger_trace(&mut self) {
        let Some(capacity) = self.trigger_trace_capacity else {
            return;
        };
        if let Ok(events) = oxiview_reactive::take_trigger_trace() {
            for event in events {
                if self.trigger_trace.len() >= capacity {
                    self.trigger_trace.pop_front();
                }
                self.trigger_trace.push_back(event);
            }
        }
    }
}

fn wake_inspector(session: &TargetSession) {
    if let Ok(guard) = session.inspector_waker.lock()
        && let Some(waker) = guard.as_ref()
    {
        let _ = waker.wake();
    }
}

fn is_toggle_shortcut(event: &WindowEvent) -> bool {
    let WindowEvent::Key {
        code,
        modifiers,
        pressed: true,
        repeat: false,
        ..
    } = event
    else {
        return false;
    };
    if *code != KeyCode::KeyI {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        modifiers.meta && modifiers.alt && !modifiers.control && !modifiers.shift
    }
    #[cfg(not(target_os = "macos"))]
    {
        modifiers.control && modifiers.shift && !modifiers.alt && !modifiers.meta
    }
}

fn is_toggle_menu(event: &WindowEvent) -> bool {
    matches!(
        event,
        WindowEvent::Desktop(DesktopEvent::MenuActivated(id)) if *id == TOGGLE_INSPECTOR_MENU_ID
    )
}

fn has_inspector_menu(menus: &[Menu]) -> bool {
    menus.iter().any(|menu| {
        menu.items.iter().any(
            |item| matches!(item, MenuItem::Action { id, .. } if *id == TOGGLE_INSPECTOR_MENU_ID),
        )
    })
}

fn developer_menu() -> Menu {
    Menu {
        title: "Developer".to_owned(),
        items: vec![MenuItem::Action {
            id: TOGGLE_INSPECTOR_MENU_ID,
            title: "Toggle Inspector".to_owned(),
            enabled: true,
        }],
    }
}
