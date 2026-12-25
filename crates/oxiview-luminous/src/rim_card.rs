//! Bento card with fluid cursor-steered proximity rim, subsurface glow, and 2D affine spring tilt.

use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Affine, Color, CornerRadii, Point, PointerCursor};
use oxiview_core::{
    AnimationStatus, FocusPolicy, NodeId, NodeSemantics, PointerEventKind, SemanticRole, UiError,
    UiTree, View, node, text,
};
use oxiview_platform::PointerButton;
use oxiview_style::{
    Alignment, BackgroundGradient, BoxShadow, ContentAlignment, Edges, FlexDirection, GradientStop,
    LayoutStyle, Length, Overflow, Position, Style, TransformOrigin,
    motion::{Motion, MotionSpec},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const PROXIMITY_RADIUS: f64 = 180.0;
const SUBSURFACE_RADIUS: f64 = 220.0;
const MAX_TILT_SKEW: f64 = 0.014;
const MAX_TILT_SHIFT: f64 = 3.0;

/// Bento card featuring a cursor-steered fluid radial border gradient, subtle subsurface
/// radial tint, 2D affine spring tilt, and an optional `⤢` FLIP inspect trigger.
#[must_use]
pub struct ProximityRimCard {
    palette: LuminousPalette,
    radius: f64,
    padding: f64,
    tilt_enabled: bool,
    shared_layout_key: Option<String>,
    on_inspect: Option<Rc<dyn Fn()>>,
    child: View,
}

impl ProximityRimCard {
    /// Creates a new Bento proximity-rim card wrapping `child`.
    pub fn new(palette: LuminousPalette, child: View) -> Self {
        Self {
            palette,
            radius: 14.0,
            padding: 18.0,
            tilt_enabled: true,
            shared_layout_key: None,
            on_inspect: None,
            child,
        }
    }

    /// Sets the card corner radius in logical points (default `14.0`).
    pub const fn radius(mut self, radius: f64) -> Self {
        self.radius = radius;
        self
    }

    /// Sets uniform inner padding in logical points (default `18.0`).
    pub const fn padding(mut self, padding: f64) -> Self {
        self.padding = padding;
        self
    }

    /// Enables or disables 2D affine spring tilt on pointer movement.
    pub const fn tilt(mut self, enabled: bool) -> Self {
        self.tilt_enabled = enabled;
        self
    }

    /// Attaches a shared layout FLIP key for seamless morphing into a modal dialog.
    pub fn shared_layout_key(mut self, key: impl Into<String>) -> Self {
        self.shared_layout_key = Some(key.into());
        self
    }

    /// Adds a top-right `⤢` inspect button invoking `callback` on activation.
    pub fn on_inspect(mut self, callback: impl Fn() + 'static) -> Self {
        self.on_inspect = Some(Rc::new(callback));
        self
    }

    /// Builds the retained [`View`] with zero-frame idle discipline.
    pub fn view(self) -> View {
        let palette = self.palette;
        let radius = self.radius;
        let padding = self.padding;
        let tilt_enabled = self.tilt_enabled;

        let state = Rc::new(RefCell::new(RimTiltState::new()));
        let pointer_state = Rc::clone(&state);
        let driver_state = Rc::clone(&state);

        let mut root = node()
            .style(resting_card_style(palette, radius, padding))
            .on_pointer(move |event, tree, commands| {
                let Ok(mut guard) = pointer_state.try_borrow_mut() else {
                    return;
                };
                let target = event.current_target;
                match event.kind {
                    PointerEventKind::Enter | PointerEventKind::Move => {
                        guard.pointer = Some(event.local_position);
                        let bounds = tree.bounds(target).ok();
                        if tilt_enabled
                            && !tree.reduced_motion()
                            && let Some(rect) = bounds
                            && rect.size().width() > 1.0
                            && rect.size().height() > 1.0
                        {
                            let nx = ((event.local_position.x() / rect.size().width()) - 0.5) * 2.0;
                            let ny =
                                ((event.local_position.y() / rect.size().height()) - 0.5) * 2.0;
                            let spec = MotionSpec::Spring(LuminousSprings::PARALLAX_TILT);
                            if let Some(tx) = &mut guard.tilt_x {
                                let _ = tx.retarget(nx.clamp(-1.0, 1.0), spec, event.timestamp);
                            }
                            if let Some(ty) = &mut guard.tilt_y {
                                let _ = ty.retarget(ny.clamp(-1.0, 1.0), spec, event.timestamp);
                            }
                        }
                        let local = event.local_position;
                        let style =
                            active_card_style(palette, radius, padding, local, Affine::IDENTITY);
                        commands.set_style(target, style);
                        if tilt_enabled && !tree.reduced_motion() {
                            commands.update(target, move |tree| tree.wake_animation_driver(target));
                        }
                    }
                    PointerEventKind::Leave | PointerEventKind::Cancel => {
                        guard.pointer = None;
                        let spec = MotionSpec::Spring(LuminousSprings::PARALLAX_TILT);
                        if let Some(tx) = &mut guard.tilt_x {
                            let _ = tx.retarget(0.0, spec, event.timestamp);
                        }
                        if let Some(ty) = &mut guard.tilt_y {
                            let _ = ty.retarget(0.0, spec, event.timestamp);
                        }
                        commands.set_style(target, resting_card_style(palette, radius, padding));
                        if tilt_enabled && !tree.reduced_motion() {
                            commands.update(target, move |tree| tree.wake_animation_driver(target));
                        }
                    }
                    PointerEventKind::Down | PointerEventKind::Up => {}
                }
            })
            .on_animation_frame(move |tree, id, at| {
                let appearance = RimAppearance {
                    palette,
                    radius,
                    padding,
                    tilt_enabled,
                };
                step_rim_tilt(tree, id, at, &driver_state, appearance)
            })
            .child(self.child);

        if let Some(callback) = self.on_inspect {
            root = root.child(inspect_trigger(palette, callback));
        }

        if let Some(key) = self.shared_layout_key {
            root = root.shared_layout(key, MotionSpec::Spring(LuminousSprings::DYNAMIC_ISLAND));
        }
        root
    }
}

#[derive(Clone, Copy)]
struct RimAppearance {
    palette: LuminousPalette,
    radius: f64,
    padding: f64,
    tilt_enabled: bool,
}

struct RimTiltState {
    pointer: Option<Point>,
    tilt_x: Option<Motion>,
    tilt_y: Option<Motion>,
}

impl RimTiltState {
    fn new() -> Self {
        Self {
            pointer: None,
            tilt_x: Motion::new(0.0).ok(),
            tilt_y: Motion::new(0.0).ok(),
        }
    }
}

fn step_rim_tilt(
    tree: &mut UiTree,
    id: NodeId,
    at: Duration,
    state: &Rc<RefCell<RimTiltState>>,
    appearance: RimAppearance,
) -> Result<AnimationStatus, UiError> {
    if !appearance.tilt_enabled || tree.reduced_motion() {
        return Ok(AnimationStatus::Settled);
    }
    let guard = state.try_borrow().map_err(|_| UiError::HandlerBusy)?;
    let sx = guard.tilt_x.as_ref().map(|m| m.sample(at));
    let sy = guard.tilt_y.as_ref().map(|m| m.sample(at));
    let vx = sx.map_or(0.0, |s| s.value);
    let vy = sy.map_or(0.0, |s| s.value);
    let active = sx.is_some_and(|s| s.active) || sy.is_some_and(|s| s.active);
    let transform = if vx.abs() < 1e-4 && vy.abs() < 1e-4 {
        Affine::IDENTITY
    } else {
        Affine::new([
            1.0,
            vy * MAX_TILT_SKEW,
            -vx * MAX_TILT_SKEW,
            1.0,
            vx * MAX_TILT_SHIFT,
            vy * MAX_TILT_SHIFT,
        ])
    };
    let style = match guard.pointer {
        Some(local) => active_card_style(
            appearance.palette,
            appearance.radius,
            appearance.padding,
            local,
            transform,
        ),
        None => {
            let mut s =
                resting_card_style(appearance.palette, appearance.radius, appearance.padding);
            s.transform = transform;
            s
        }
    };
    drop(guard);
    tree.set_style(id, style)?;
    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn resting_card_style(palette: LuminousPalette, radius: f64, padding: f64) -> Style {
    Style {
        background: palette.plate,
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(radius),
        transform_origin: TransformOrigin::CENTER,
        overflow: Overflow::Clip,
        box_shadow: vec![BoxShadow {
            color: palette.catchlight,
            offset_x: 0.0,
            offset_y: 1.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        }],
        layout: LayoutStyle {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            border_width: Edges::all(1.0),
            padding: Edges::all(Length::Points(padding)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn active_card_style(
    palette: LuminousPalette,
    radius: f64,
    padding: f64,
    local: Point,
    transform: Affine,
) -> Style {
    let mut style = resting_card_style(palette, radius, padding);
    style.transform = transform;
    style.border_gradient = Some(BackgroundGradient::Radial {
        start_center: local,
        start_radius: 0.0,
        end_center: local,
        end_radius: PROXIMITY_RADIUS,
        stops: vec![
            GradientStop {
                position: 0.0,
                color: Color::from_rgba8(0xE0, 0xF9, 0xFF, 0xFF),
            },
            GradientStop {
                position: 0.26,
                color: palette.iris,
            },
            GradientStop {
                position: 0.52,
                color: palette.cyan,
            },
            GradientStop {
                position: 0.76,
                color: with_alpha(palette.cyan, 0.0),
            },
        ],
    });
    style.background_gradient = Some(BackgroundGradient::Radial {
        start_center: local,
        start_radius: 0.0,
        end_center: local,
        end_radius: SUBSURFACE_RADIUS,
        stops: vec![
            GradientStop {
                position: 0.0,
                color: with_alpha(palette.iris, 0.11),
            },
            GradientStop {
                position: 1.0,
                color: with_alpha(palette.iris, 0.0),
            },
        ],
    });
    style
}

fn inspect_trigger(palette: LuminousPalette, on_inspect: Rc<dyn Fn()>) -> View {
    let style = Style {
        background: palette.well,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(6.0),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(26.0),
            height: Length::Points(26.0),
            border_width: Edges::all(1.0),
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            inset: Edges {
                top: Length::Points(12.0),
                right: Length::Points(12.0),
                left: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    };
    node()
        .style(style)
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, "Inspect card"))
        .on_pointer(move |event, _, commands| {
            if event.kind == PointerEventKind::Up && event.button == Some(PointerButton::Primary) {
                commands.stop_propagation();
                on_inspect();
            }
        })
        .child(text(
            "⤢",
            luminous_text_style(LuminousTypeRole::ControlLabel, palette.text_secondary),
        ))
}
