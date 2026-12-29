//! Tabular monospace [`RollingOdometer`] with `28pt` clipped `0..=9` damped spring reels
//! and a `360 ms` cyan burst border flash halo.

use super::styles::{
    digit_cell_style, digit_viewport_style, odometer_shell_style, reel_style, slots_row_style,
    static_glyph_style,
};
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::motion::{Motion, MotionSpec, Spring};
use std::{cell::RefCell, rc::Rc, time::Duration};

const FLASH_DURATION_MS: u64 = 360;

const ODOMETER_SPRING: Spring = Spring {
    mass: 0.40,
    stiffness: 240.0,
    damping: 24.0,
    position_epsilon: 0.005,
    velocity_epsilon: 0.005,
};

enum OdometerSlot {
    Digit {
        reel_node: Option<NodeId>,
        motion: Option<Motion>,
        current: f64,
        target: u8,
    },
    Static(char),
}

struct OdometerState {
    palette: LuminousPalette,
    root: Option<NodeId>,
    slots_host: Option<NodeId>,
    value: String,
    slots: Vec<OdometerSlot>,
    flash_start: Option<Duration>,
    last_tick: Duration,
    settled: bool,
}

impl OdometerState {
    fn new(palette: LuminousPalette, initial: String) -> Self {
        let slots = build_slots(&initial);
        Self {
            palette,
            root: None,
            slots_host: None,
            value: initial,
            slots,
            flash_start: None,
            last_tick: Duration::ZERO,
            settled: true,
        }
    }
}

fn build_slots(value: &str) -> Vec<OdometerSlot> {
    value
        .chars()
        .map(|ch| {
            if let Some(d) = ch.to_digit(10) {
                let digit = d as u8;
                OdometerSlot::Digit {
                    reel_node: None,
                    motion: Motion::new(f64::from(digit)).ok(),
                    current: f64::from(digit),
                    target: digit,
                }
            } else {
                OdometerSlot::Static(ch)
            }
        })
        .collect()
}

fn same_slot_template(slots: &[OdometerSlot], value: &str) -> bool {
    if slots.len() != value.chars().count() {
        return false;
    }
    slots
        .iter()
        .zip(value.chars())
        .all(|(slot, ch)| match slot {
            OdometerSlot::Digit { .. } => ch.is_ascii_digit(),
            OdometerSlot::Static(existing) => *existing == ch,
        })
}

struct PreparedOdometerUpdate {
    root_id: Option<NodeId>,
    host_id: Option<NodeId>,
    palette: LuminousPalette,
    needs_rebuild: bool,
    snap_updates: Vec<(NodeId, f64)>,
}

/// Handle controlling a mounted [`RollingOdometer`].
#[derive(Clone)]
#[must_use]
pub struct OdometerHandle {
    state: Rc<RefCell<OdometerState>>,
}

impl OdometerHandle {
    /// Updates the displayed tabular value, animating each decimal reel with a damped spring
    /// and triggering the `360 ms` cyan flash border halo.
    ///
    /// # Errors
    /// Returns a tree error if the mounted nodes or animation driver cannot be updated.
    pub fn set_value(
        &self,
        tree: &mut UiTree,
        value: impl Into<String>,
        at: Duration,
    ) -> Result<(), UiError> {
        let next = value.into();
        let reduced = tree.reduced_motion();
        let prep = self.prepare_value_update(&next, at, reduced)?;

        if prep.needs_rebuild
            && let Some(host) = prep.host_id
            && tree.contains(host)
        {
            let existing: Vec<NodeId> = tree.children(host)?.to_vec();
            for child in existing {
                tree.remove(child)?;
            }
            for view in build_slot_views(&self.state, prep.palette, &next) {
                tree.mount(host, view)?;
            }
        }

        for (id, pos) in prep.snap_updates {
            if tree.contains(id) {
                tree.set_style(id, reel_style(pos))?;
            }
        }

        if let Some(root) = prep.root_id
            && tree.contains(root)
        {
            let flash = if reduced { 0.0 } else { 1.0 };
            tree.set_style(root, odometer_shell_style(prep.palette, flash))?;
            if !reduced {
                tree.wake_animation_driver(root)?;
            }
        }
        Ok(())
    }

    fn prepare_value_update(
        &self,
        next: &str,
        at: Duration,
        reduced: bool,
    ) -> Result<PreparedOdometerUpdate, UiError> {
        let mut guard = self
            .state
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let timestamp = at.max(guard.last_tick);
        guard.last_tick = timestamp;
        guard.value = next.to_owned();
        guard.flash_start = if reduced { None } else { Some(timestamp) };

        if !same_slot_template(&guard.slots, next) {
            guard.slots = build_slots(next);
            guard.settled = reduced;
            return Ok(PreparedOdometerUpdate {
                root_id: guard.root,
                host_id: guard.slots_host,
                palette: guard.palette,
                needs_rebuild: true,
                snap_updates: Vec::new(),
            });
        }

        let mut snaps = Vec::new();
        for (slot, ch) in guard.slots.iter_mut().zip(next.chars()) {
            if let (
                OdometerSlot::Digit {
                    reel_node,
                    motion,
                    current,
                    target,
                },
                Some(d),
            ) = (slot, ch.to_digit(10))
            {
                let digit = d as u8;
                *target = digit;
                if reduced {
                    *current = f64::from(digit);
                    *motion = Motion::new(f64::from(digit)).ok();
                    if let Some(id) = *reel_node {
                        snaps.push((id, f64::from(digit)));
                    }
                } else if let Some(m) = motion {
                    let _ = m.retarget(
                        f64::from(digit),
                        MotionSpec::Spring(ODOMETER_SPRING),
                        timestamp,
                    );
                }
            }
        }
        guard.settled = reduced;
        Ok(PreparedOdometerUpdate {
            root_id: guard.root,
            host_id: guard.slots_host,
            palette: guard.palette,
            needs_rebuild: false,
            snap_updates: snaps,
        })
    }

    /// Triggers the `360 ms` cyan burst flash border halo without altering the value.
    ///
    /// # Errors
    /// Returns a tree error if the animation driver cannot be woken.
    pub fn flash(&self, tree: &mut UiTree, at: Duration) -> Result<(), UiError> {
        if tree.reduced_motion() {
            return Ok(());
        }
        let (root_id, palette) = {
            let mut guard = self
                .state
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            let timestamp = at.max(guard.last_tick);
            guard.last_tick = timestamp;
            guard.flash_start = Some(timestamp);
            guard.settled = false;
            (guard.root, guard.palette)
        };
        if let Some(root) = root_id
            && tree.contains(root)
        {
            tree.set_style(root, odometer_shell_style(palette, 1.0))?;
            tree.wake_animation_driver(root)?;
        }
        Ok(())
    }

    /// Returns the currently displayed metric value string.
    #[must_use]
    pub fn value(&self) -> String {
        self.state.borrow().value.clone()
    }

    /// Returns whether all digit reels and flash halos have settled.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.state.borrow().settled
    }

    /// Returns whether the `360 ms` cyan flash halo is currently active.
    #[must_use]
    pub fn is_flashing(&self) -> bool {
        self.state.borrow().flash_start.is_some()
    }

    /// Returns the current continuous positions of all decimal digit reels.
    #[must_use]
    pub fn digit_positions(&self) -> Vec<f64> {
        self.state
            .borrow()
            .slots
            .iter()
            .filter_map(|slot| match slot {
                OdometerSlot::Digit { current, .. } => Some(*current),
                OdometerSlot::Static(_) => None,
            })
            .collect()
    }
}

/// Tabular monospace rolling metric strip with `28pt` clipped `0..=9` damped spring reels
/// and a `360 ms` cyan burst border flash halo.
#[must_use]
pub struct RollingOdometer {
    palette: LuminousPalette,
    unit: Option<String>,
    label: Option<String>,
    bound_signal: Option<Signal<String>>,
    state: Rc<RefCell<OdometerState>>,
}

impl RollingOdometer {
    /// Creates a rolling odometer initialized to `initial_value`.
    pub fn new(palette: LuminousPalette, initial_value: impl Into<String>) -> Self {
        let initial = initial_value.into();
        Self {
            palette,
            unit: None,
            label: None,
            bound_signal: None,
            state: Rc::new(RefCell::new(OdometerState::new(palette, initial))),
        }
    }

    /// Creates a rolling odometer reactively bound to `value`.
    pub fn reactive(palette: LuminousPalette, value: Signal<String>) -> Self {
        let initial = value.get().unwrap_or_default();
        Self {
            palette,
            unit: None,
            label: None,
            bound_signal: Some(value),
            state: Rc::new(RefCell::new(OdometerState::new(palette, initial))),
        }
    }

    /// Appends an optional monospace unit suffix (e.g. `"ms"`, `"µs"`).
    pub fn unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }

    /// Sets the visible, accessible metric label above the digit reels.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Returns a cloneable handle for updating or inspecting the odometer.
    pub fn handle(&self) -> OdometerHandle {
        OdometerHandle {
            state: Rc::clone(&self.state),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let state = Rc::clone(&self.state);
        let initial_value = state.borrow().value.clone();
        let slot_views = build_slot_views(&state, palette, &initial_value);

        let mount_root = Rc::clone(&state);
        let mount_host = Rc::clone(&state);
        let driver_state = Rc::clone(&state);

        let slots_row = node()
            .style(slots_row_style())
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_host.try_borrow_mut() {
                    guard.slots_host = Some(id);
                }
            })
            .children(slot_views);

        let sem_label = self
            .label
            .clone()
            .unwrap_or_else(|| format!("Metric {initial_value}"));

        let mut root = node()
            .style(odometer_shell_style(palette, 0.0))
            .semantics(NodeSemantics::new(SemanticRole::Label, sem_label))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_root.try_borrow_mut() {
                    guard.root = Some(id);
                }
            });
        if let Some(title) = self.label {
            let mut style = luminous_text_style(LuminousTypeRole::Body, palette.text_muted);
            style.font_size = 11.;
            style.line_height = 14. / 11.;
            root = root.child(text(title, style));
        }
        let mut row = slots_row_style();
        row.layout.column_gap = oxiview_style::Length::Points(6.);
        row.layout.align_items = oxiview_style::Alignment::Baseline;
        let mut value = node().style(row).child(slots_row);
        if let Some(unit) = self.unit {
            value = value.child(text(
                unit,
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
            ));
        }

        root = root.child(value);
        if let Some(sig) = self.bound_signal {
            let handle = OdometerHandle {
                state: Rc::clone(&state),
            };
            root = root.on_binding(move |root_id, sender| {
                effect(move || {
                    let next = sig.get()?;
                    let h = handle.clone();
                    sender
                        .update(root_id, move |tree| {
                            let at = h.state.borrow().last_tick;
                            h.set_value(tree, next, at)
                        })
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            });
        }

        root.on_animation_frame(move |tree, root_id, at| {
            step_odometer_driver(tree, root_id, at, &driver_state)
        })
    }
}

fn build_slot_views(
    state: &Rc<RefCell<OdometerState>>,
    palette: LuminousPalette,
    value: &str,
) -> Vec<View> {
    let digit_style = luminous_text_style(LuminousTypeRole::OdometerDigit, palette.text_primary);
    value
        .chars()
        .enumerate()
        .map(|(index, ch)| {
            if let Some(d) = ch.to_digit(10) {
                let reel_state = Rc::clone(state);
                let cells: Vec<View> = (0u8..=9u8)
                    .map(|n| {
                        node()
                            .style(digit_cell_style())
                            .child(text(n.to_string(), digit_style.clone()))
                    })
                    .collect();
                let reel = node()
                    .style(reel_style(f64::from(d)))
                    .on_mount(move |id| {
                        if let Ok(mut guard) = reel_state.try_borrow_mut()
                            && let Some(OdometerSlot::Digit { reel_node, .. }) =
                                guard.slots.get_mut(index)
                        {
                            *reel_node = Some(id);
                        }
                    })
                    .children(cells);
                node().style(digit_viewport_style()).child(reel)
            } else {
                node()
                    .style(static_glyph_style())
                    .child(text(ch.to_string(), digit_style.clone()))
            }
        })
        .collect()
}

fn step_odometer_driver(
    tree: &mut UiTree,
    root_id: NodeId,
    at: Duration,
    state: &Rc<RefCell<OdometerState>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let mut reel_updates: Vec<(NodeId, f64)> = Vec::new();
    let mut any_active = false;
    let (palette, flash_intensity) = {
        let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        guard.last_tick = at;
        for slot in &mut guard.slots {
            if let OdometerSlot::Digit {
                reel_node,
                motion,
                current,
                target,
            } = slot
            {
                if reduced {
                    *current = f64::from(*target);
                    *motion = Motion::new(f64::from(*target)).ok();
                } else if let Some(m) = motion {
                    let sample = m.sample(at);
                    *current = sample.value;
                    any_active |= sample.active;
                }
                if let Some(id) = *reel_node {
                    reel_updates.push((id, *current));
                }
            }
        }
        let flash_alpha = resolve_flash(&mut guard, at, reduced, &mut any_active);
        guard.settled = !any_active;
        (guard.palette, flash_alpha)
    };

    for (id, pos) in reel_updates {
        if tree.contains(id) {
            tree.set_style(id, reel_style(pos))?;
        }
    }
    if tree.contains(root_id) {
        tree.set_style(root_id, odometer_shell_style(palette, flash_intensity))?;
    }
    Ok(if any_active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn resolve_flash(
    guard: &mut OdometerState,
    at: Duration,
    reduced: bool,
    any_active: &mut bool,
) -> f64 {
    if reduced {
        guard.flash_start = None;
        return 0.0;
    }
    let Some(start) = guard.flash_start else {
        return 0.0;
    };
    let elapsed_ms = at.saturating_sub(start).as_secs_f64() * 1000.0;
    if elapsed_ms >= FLASH_DURATION_MS as f64 {
        guard.flash_start = None;
        0.0
    } else {
        *any_active = true;
        (1.0 - elapsed_ms / (FLASH_DURATION_MS as f64)).clamp(0.0, 1.0)
    }
}
