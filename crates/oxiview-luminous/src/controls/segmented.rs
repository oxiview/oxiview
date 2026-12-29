//! Dual-speed segmented control: 240 Hz spring thumb + one-shot comet on pointer,
//! and strict `0 ms` instant snap on `ArrowLeft` / `ArrowRight` keyboard navigation.

use crate::comet::{CometBorderTrail, CometClock, CometMode, CometTrailOptions};
use crate::controls::button::focus_ring;
use crate::error::Error;
use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, Point, PointerCursor, Rect, Size};
use oxiview_core::{
    Action, AnimationStatus, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics,
    PointerEventKind, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{
    Alignment, BackgroundGradient, ContentAlignment, Edges, FlexDirection, GradientStop,
    LayoutStyle, Length, Overflow, Position, StateVariant, Style,
    motion::{Motion, MotionSpec},
};
use oxiview_text::{RichText, TextSpan, TextSpanStyle};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const THUMB_RADIUS: f64 = 7.0;
const TRACK_RADIUS: f64 = 10.0;
const TRACK_PADDING: f64 = 3.0;
const ONE_SHOT_COMET_MS: u64 = 680;

/// One option inside a [`DualSpeedSegmented`] control.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct LuminousSegmentOption {
    /// Stable option identifier.
    pub id: String,
    /// Visible and accessible label.
    pub label: String,
}

impl LuminousSegmentOption {
    /// Creates a new segmented option.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Recessed segmented control implementing the dual-speed desktop motion contract:
/// - Pointer clicks glide the `obsidian_core` thumb with [`LuminousSprings::SEGMENTED_PILL`]
///   and fire a `680 ms` one-shot comet sweep.
/// - `ArrowLeft` / `ArrowRight` snap immediately (`Duration::ZERO`, `0 ms` lock) with zero
///   spring lag.
#[must_use]
pub struct DualSpeedSegmented {
    palette: LuminousPalette,
    name: String,
    uniform: bool,
    compact: bool,
    selected: Signal<usize>,
    options: Vec<LuminousSegmentOption>,
    thumb_node: Rc<Cell<Option<NodeId>>>,
    option_nodes: Rc<RefCell<Vec<NodeId>>>,
    last_transition_instant: Rc<Cell<bool>>,
}

impl DualSpeedSegmented {
    /// Creates a segmented control bound to the zero-based `selected` index signal.
    ///
    /// # Errors
    /// Returns [`Error::TooFewOptions`] when fewer than two options are provided.
    pub fn new(
        palette: LuminousPalette,
        name: impl Into<String>,
        selected: Signal<usize>,
        options: Vec<LuminousSegmentOption>,
    ) -> Result<Self, Error> {
        if options.len() < 2 {
            return Err(Error::TooFewOptions { minimum: 2 });
        }
        Ok(Self {
            palette,
            name: name.into(),
            uniform: false,
            compact: false,
            selected,
            options,
            thumb_node: Rc::new(Cell::new(None)),
            option_nodes: Rc::new(RefCell::new(Vec::new())),
            last_transition_instant: Rc::new(Cell::new(false)),
        })
    }

    pub(crate) fn relabel(&mut self, name: &str, labels: &[&str]) {
        self.name = name.to_owned();
        for (option, label) in self.options.iter_mut().zip(labels) {
            option.label = (*label).to_owned();
        }
    }

    /// Divides the available track width evenly between options.
    pub const fn equal_widths(mut self) -> Self {
        self.uniform = true;
        self
    }

    /// Uses shorter options and smaller text inside a compact toolbar.
    pub const fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Returns the mounted sliding thumb node identity, if mounted.
    #[must_use]
    pub fn thumb_node(&self) -> Option<NodeId> {
        self.thumb_node.get()
    }

    /// Returns whether the most recent selection change used the `0 ms` keyboard snap path.
    #[must_use]
    pub fn last_transition_was_instant(&self) -> bool {
        self.last_transition_instant.get()
    }

    pub(crate) fn last_transition_instant_flag(&self) -> Rc<Cell<bool>> {
        Rc::clone(&self.last_transition_instant)
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let selected = self.selected;
        let count = self.options.len();
        let thumb_cell = Rc::clone(&self.thumb_node);
        let option_nodes = Rc::clone(&self.option_nodes);
        let instant_flag = Rc::clone(&self.last_transition_instant);

        let state = Rc::new(RefCell::new(ThumbState::new()));
        let comet_node: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));
        let comet_mount = Rc::clone(&comet_node);
        let thumb_mount = Rc::clone(&thumb_cell);

        let thumb_view = node()
            .style(thumb_style(palette, 0.0, 0.0, None))
            .on_mount(move |id| thumb_mount.set(Some(id)))
            .child(
                node()
                    .style(comet_overlay_style())
                    .on_mount(move |id| comet_mount.set(Some(id))),
            );

        let nav_ctx = Rc::new(NavContext {
            selected,
            count,
            state: Rc::clone(&state),
            instant_flag: Rc::clone(&instant_flag),
            thumb: Rc::clone(&thumb_cell),
            options: Rc::clone(&option_nodes),
            palette,
        });

        let option_views = build_option_views(self.options, &nav_ctx, self.uniform, self.compact);
        let setup_nav = Rc::clone(&nav_ctx);
        let bind_nav = Rc::clone(&nav_ctx);
        let driver_state = Rc::clone(&state);
        let driver_thumb = Rc::clone(&thumb_cell);

        node()
            .style(track_style(palette))
            .style_variant(StateVariant::Focused, focus_ring(palette))
            .focusable(FocusPolicy::Tab)
            .on_layout_change(move |tree, track, bounds| {
                if bounds.size().width() <= 0.0 {
                    return Ok(());
                }
                let selected = nav_ctx
                    .selected
                    .get()
                    .map_err(|e| UiError::Reactive(e.to_string()))?;
                nav_ctx
                    .state
                    .try_borrow_mut()
                    .map_err(|_| UiError::HandlerBusy)?
                    .pending_instant = true;
                sync_thumb_target(tree, track, selected, &nav_ctx)
            })
            .semantics(NodeSemantics::new(SemanticRole::RadioGroup, self.name))
            .child(thumb_view)
            .children(option_views)
            .on_setup(move |tree, track_id| install_arrow_navigation(tree, track_id, setup_nav))
            .on_binding(move |track_id, sender| {
                effect(move || {
                    let index = selected.get()?;
                    let nav = Rc::clone(&bind_nav);
                    sender
                        .update(track_id, move |tree| {
                            sync_thumb_target(tree, track_id, index, &nav)
                        })
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .on_pointer(move |event, tree, commands| {
                handle_track_hover(event, tree, commands, &state, &thumb_cell, palette);
            })
            .on_animation_frame(move |tree, _track_id, at| {
                step_thumb_driver(
                    tree,
                    at,
                    &driver_state,
                    driver_thumb.get(),
                    comet_node.get(),
                    palette,
                )
            })
    }
}

fn build_option_views(
    options: Vec<LuminousSegmentOption>,
    nav: &Rc<NavContext>,
    uniform: bool,
    compact: bool,
) -> Vec<View> {
    options
        .into_iter()
        .enumerate()
        .map(|(index, option)| {
            let opt_nodes = Rc::clone(&nav.options);
            let click_state = Rc::clone(&nav.state);
            let click_instant = Rc::clone(&nav.instant_flag);
            let selected = nav.selected;
            let palette = nav.palette;
            let mut label_style =
                luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_primary);
            if compact {
                label_style.font_size = 11.;
            }
            node()
                .style(option_style(uniform, compact))
                .semantics(NodeSemantics::new(SemanticRole::Radio, &option.label))
                .on_mount(move |id| {
                    if let Ok(mut list) = opt_nodes.try_borrow_mut() {
                        if list.len() <= index {
                            list.resize(index + 1, id);
                        }
                        list[index] = id;
                    }
                })
                .on_pointer(move |event, _, commands| {
                    if event.kind == PointerEventKind::Down
                        && event.button == Some(PointerButton::Primary)
                    {
                        click_instant.set(false);
                        if let Ok(mut guard) = click_state.try_borrow_mut() {
                            guard.pending_instant = false;
                            guard.pending_timestamp = event.timestamp;
                            guard.trigger_comet = true;
                        }
                        let _ = selected.set_if_changed(index);
                        commands.stop_propagation();
                    }
                })
                // Color glyphs directly. Group opacity would composite a separate
                // layer for every inactive segment in a glass-backed window.
                .child(text("", label_style).bind_rich_text(move || {
                    if selected.get()? == index || option.label.is_empty() {
                        return Ok(RichText::plain(option.label.as_str()));
                    }
                    RichText::new(
                        option.label.as_str(),
                        vec![TextSpan {
                            range: 0..option.label.len(),
                            style: TextSpanStyle {
                                color: Some(palette.text_secondary),
                                ..Default::default()
                            },
                        }],
                    )
                    .map_err(|error| ReactiveError::User(error.to_string()))
                }))
        })
        .collect()
}

fn handle_track_hover(
    event: &oxiview_core::UiPointerEvent,
    tree: &UiTree,
    commands: &mut oxiview_core::UiCommands,
    state: &Rc<RefCell<ThumbState>>,
    thumb_cell: &Rc<Cell<Option<NodeId>>>,
    palette: LuminousPalette,
) {
    if let Ok(mut guard) = state.try_borrow_mut() {
        match event.kind {
            PointerEventKind::Enter | PointerEventKind::Move => {
                guard.pointer = Some(event.local_position);
            }
            PointerEventKind::Leave | PointerEventKind::Cancel => {
                guard.pointer = None;
            }
            PointerEventKind::Down | PointerEventKind::Up => {}
        }
        if let Some(thumb_id) = thumb_cell.get()
            && tree.contains(thumb_id)
        {
            let x = guard.current_x;
            let w = guard.current_w;
            let local = guard.pointer.map(|p| Point::new(p.x() - x, p.y()));
            crate::pointer::set_style(tree, commands, thumb_id, thumb_style(palette, x, w, local));
        }
    }
}

struct ThumbState {
    x_motion: Option<Motion>,
    w_motion: Option<Motion>,
    current_x: f64,
    current_w: f64,
    initialized: bool,
    pending_instant: bool,
    pending_timestamp: Duration,
    trigger_comet: bool,
    comet: Option<CometClock>,
    pointer: Option<Point>,
}

impl ThumbState {
    fn new() -> Self {
        Self {
            x_motion: Motion::new(0.0).ok(),
            w_motion: Motion::new(0.0).ok(),
            current_x: 0.0,
            current_w: 0.0,
            initialized: false,
            pending_instant: false,
            pending_timestamp: Duration::ZERO,
            trigger_comet: false,
            comet: None,
            pointer: None,
        }
    }
}

struct NavContext {
    selected: Signal<usize>,
    count: usize,
    state: Rc<RefCell<ThumbState>>,
    instant_flag: Rc<Cell<bool>>,
    thumb: Rc<Cell<Option<NodeId>>>,
    options: Rc<RefCell<Vec<NodeId>>>,
    palette: LuminousPalette,
}

fn install_arrow_navigation(
    tree: &mut UiTree,
    track_id: NodeId,
    ctx: Rc<NavContext>,
) -> Result<(), UiError> {
    let mut bindings = Vec::new();
    for (key, action_id, delta) in [
        (
            KeyCode::ArrowLeft,
            "oxiview.luminous.segmented.prev",
            -1isize,
        ),
        (
            KeyCode::ArrowRight,
            "oxiview.luminous.segmented.next",
            1isize,
        ),
    ] {
        let chord = KeyChord::logical(LogicalKey::Named(key), KeyModifiers::default());
        bindings.push(KeyBinding::new(action_id, [chord]).repeatable());
        let nav = Rc::clone(&ctx);
        tree.register_action(
            track_id,
            Action::new(action_id, "Switch segment"),
            move |_, _, commands| {
                let current = nav.selected.get().unwrap_or(0);
                let current = current.min(nav.count - 1);
                let next = if delta < 0 {
                    (current + nav.count - 1) % nav.count
                } else {
                    (current + 1) % nav.count
                };
                if next == current {
                    return;
                }
                // Mandatory 0 ms keyboard iron law: bypass spring and snap immediately.
                nav.instant_flag.set(true);
                if let Ok(mut guard) = nav.state.try_borrow_mut() {
                    guard.pending_instant = true;
                    guard.trigger_comet = false;
                    guard.comet = None;
                }
                let _ = nav.selected.set_if_changed(next);
                let nav_apply = Rc::clone(&nav);
                commands.update(track_id, move |tree| {
                    sync_thumb_target(tree, track_id, next, &nav_apply)
                });
            },
        )?;
    }
    let keymap = Keymap::new(bindings).map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(track_id, keymap)
}

fn sync_thumb_target(
    tree: &mut UiTree,
    track_id: NodeId,
    index: usize,
    nav: &NavContext,
) -> Result<(), UiError> {
    if let Some(thumb) = nav.thumb.get() {
        tree.set_visible(thumb, index < nav.count)?;
    }
    let track_bounds = tree.bounds(track_id)?;
    let opt_id = nav
        .options
        .try_borrow()
        .map_err(|_| UiError::HandlerBusy)?
        .get(index)
        .copied();
    let Some(opt_id) = opt_id else {
        return Ok(());
    };
    if !tree.contains(opt_id) {
        return Ok(());
    }
    let opt_bounds = tree.bounds(opt_id)?;
    let [ox0, _, _, _] = opt_bounds.edges();
    let [tx0, _, _, _] = track_bounds.edges();
    if opt_bounds.size().width() <= 0.0 {
        return Ok(());
    }
    let border = tree.style(track_id)?.layout.border_width.left;
    let target_x = (ox0 - tx0 - border - TRACK_PADDING).max(0.0);
    let target_w = opt_bounds.size().width().max(0.0);

    let mut guard = nav
        .state
        .try_borrow_mut()
        .map_err(|_| UiError::HandlerBusy)?;
    let snap = !guard.initialized || guard.pending_instant || tree.reduced_motion();
    guard.initialized = true;
    guard.pending_instant = false;

    if snap {
        guard.x_motion = Motion::new(target_x).ok();
        guard.w_motion = Motion::new(target_w).ok();
        guard.current_x = target_x;
        guard.current_w = target_w;
        guard.comet = None;
        guard.trigger_comet = false;
        let local = guard.pointer.map(|p| Point::new(p.x() - target_x, p.y()));
        drop(guard);
        if let Some(thumb_id) = nav.thumb.get()
            && tree.contains(thumb_id)
        {
            tree.set_style(
                thumb_id,
                thumb_style(nav.palette, target_x, target_w, local),
            )?;
        }
        return Ok(());
    }

    let at = guard.pending_timestamp;
    let spec = MotionSpec::Spring(LuminousSprings::SEGMENTED_PILL);
    if let Some(xm) = &mut guard.x_motion {
        let _ = xm.retarget(target_x, spec, at);
    }
    if let Some(wm) = &mut guard.w_motion {
        let _ = wm.retarget(target_w, spec, at);
    }
    if guard.trigger_comet {
        guard
            .comet
            .get_or_insert_with(CometClock::default)
            .restart(at);
        guard.trigger_comet = false;
    }
    drop(guard);
    tree.wake_animation_driver(track_id)
}

fn step_thumb_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<ThumbState>>,
    thumb_id: Option<NodeId>,
    comet_id: Option<NodeId>,
    palette: LuminousPalette,
) -> Result<AnimationStatus, UiError> {
    let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
    let sx = guard.x_motion.as_ref().map(|m| m.sample(at));
    let sw = guard.w_motion.as_ref().map(|m| m.sample(at));
    let x = sx.map_or(guard.current_x, |s| s.value);
    let w = sw.map_or(guard.current_w, |s| s.value);
    guard.current_x = x;
    guard.current_w = w;

    let mut active = sx.is_some_and(|s| s.active) || sw.is_some_and(|s| s.active);
    let options = CometTrailOptions::default()
        .mode(CometMode::OneShot)
        .period_ms(ONE_SHOT_COMET_MS)
        .radius(THUMB_RADIUS);
    if tree.reduced_motion() {
        guard.comet = None;
    }
    let frame = guard
        .comet
        .as_mut()
        .map(|clock| clock.sample(at, &options, true))
        .filter(|f| f.active);
    if frame.is_none() {
        guard.comet = None;
    }
    active |= frame.is_some();

    let local = guard.pointer.map(|p| Point::new(p.x() - x, p.y()));
    drop(guard);

    if let Some(thumb) = thumb_id
        && tree.contains(thumb)
    {
        tree.set_style(thumb, thumb_style(palette, x, w, local))?;
        if let Some(comet) = comet_id
            && tree.contains(comet)
        {
            if let Some(frame) = frame {
                let bounds = tree.bounds(thumb)?;
                let rect = Rect::from_origin_size(Point::new(0.0, 0.0), bounds.size());
                if let Ok(prims) = CometBorderTrail::primitives(rect, frame, &options, &palette) {
                    tree.set_content(comet, prims)?;
                }
            } else {
                tree.set_content(comet, Vec::new())?;
            }
        }
    }

    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn track_style(palette: LuminousPalette) -> Style {
    Style {
        z_index: Some(0),
        background: palette.well,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(TRACK_RADIUS),
        layout: LayoutStyle {
            position: Position::Relative,
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            padding: Edges::all(Length::Points(TRACK_PADDING)),
            column_gap: Length::Points(2.),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn option_style(uniform: bool, compact: bool) -> Style {
    Style {
        z_index: Some(1),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            padding: Edges::symmetric(
                Length::Points(if compact { 8. } else { 11. }),
                Length::Points(0.),
            ),
            min_height: Length::Points(if compact { 20. } else { 26. }),
            flex_basis: if uniform {
                Length::Points(0.)
            } else {
                Length::Auto
            },
            flex_grow: if uniform { 1. } else { 0. },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn thumb_style(palette: LuminousPalette, x: f64, width: f64, pointer: Option<Point>) -> Style {
    let border_gradient = pointer.map(|local| BackgroundGradient::Radial {
        start_center: local,
        start_radius: 0.0,
        end_center: local,
        end_radius: 76.0,
        stops: vec![
            GradientStop {
                position: 0.0,
                color: palette.incandescent,
            },
            GradientStop {
                position: 0.5,
                color: with_alpha(palette.cyan, 0.75),
            },
            GradientStop {
                position: 1.0,
                color: palette.border_strong,
            },
        ],
    });
    Style {
        hit_test: false,
        z_index: Some(0),
        background: if palette.appearance == crate::LuminousAppearance::ObsidianDark {
            palette.plate
        } else {
            palette.obsidian_core
        },
        border_color: palette.border_strong,
        border_gradient,
        border_radii: CornerRadii::uniform(THUMB_RADIUS),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(width),
            border_width: Edges::all(1.0),
            inset: Edges {
                left: Length::Points(TRACK_PADDING + x),
                top: Length::Points(TRACK_PADDING),
                bottom: Length::Points(TRACK_PADDING),
                right: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn comet_overlay_style() -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

/// Computes the thumb rectangle size for deterministic tests.
#[must_use]
pub fn segment_thumb_size(width: f64, height: f64) -> Size {
    Size::new(width.max(0.0), height.max(0.0))
}
