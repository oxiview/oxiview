//! Bento card with fluid cursor-steered proximity rim, subsurface glow, and optional spring tilt.

use crate::controls::button::focus_ring;
use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousSprings};
use oxiview_base::{Affine, Color, CornerRadii, Point, PointerCursor};
use oxiview_core::{
    Action, AnimationStatus, FocusPolicy, NodeId, NodeSemantics, PointerEventKind, SemanticRole,
    UiError, UiTree, View, node,
};
use oxiview_style::{
    Alignment, BackgroundGradient, BoxShadow, ContentAlignment, Edges, FlexDirection, GradientStop,
    LayoutStyle, Length, Overflow, Position, StateVariant, Style, TransformOrigin,
    motion::{Motion, MotionSpec},
};
use oxiview_widgets::{Icon, IconName};
use std::{cell::RefCell, rc::Rc, time::Duration};

const PROXIMITY_RADIUS: f64 = 260.0;
const SUBSURFACE_RADIUS: f64 = 340.0;
const MAX_TILT_SKEW: f64 = 0.014;
const MAX_TILT_SHIFT: f64 = 3.0;

/// Bento card featuring a cursor-steered fluid radial border gradient, subtle subsurface
/// radial tint, opt-in spring tilt, and an optional `⤢` FLIP inspect trigger.
#[must_use]
pub struct ProximityRimCard {
    language: crate::LuminousLanguage,
    palette: LuminousPalette,
    radius: f64,
    padding: f64,
    tilt_enabled: bool,
    rim: Option<oxiview_reactive::Signal<bool>>,
    shared_layout_key: Option<String>,
    on_inspect: Option<Rc<dyn Fn()>>,
    child: View,
}

impl ProximityRimCard {
    /// Creates a new Bento proximity-rim card wrapping `child`.
    pub fn new(palette: LuminousPalette, child: View) -> Self {
        Self {
            language: crate::LuminousLanguage::default(),
            palette,
            radius: 14.0,
            padding: 18.0,
            tilt_enabled: false,
            rim: None,
            shared_layout_key: None,
            on_inspect: None,
            child,
        }
    }

    /// Selects the language of the inspection action.
    pub const fn language(mut self, language: crate::LuminousLanguage) -> Self {
        self.language = language;
        self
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

    /// Gates cursor lighting independently from the optional tilt sample.
    pub const fn rim_signal(mut self, enabled: oxiview_reactive::Signal<bool>) -> Self {
        self.rim = Some(enabled);
        self
    }

    /// Enables spring tilt for a dedicated motion sample. By default only the rim and
    /// interior tint follow the pointer, keeping content and hit targets stationary.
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
        let tilt = self
            .tilt_enabled
            .then(|| Rc::new(RefCell::new(RimTiltState::new())));
        let pointer_tilt = tilt.clone();
        let rim = self.rim;

        let mut root = node()
            .style(resting_card_style(palette, radius, padding))
            .on_pointer(move |event, tree, commands| {
                let target = event.current_target;
                let pointer = match event.kind {
                    PointerEventKind::Enter | PointerEventKind::Move => Some(event.local_position),
                    PointerEventKind::Leave | PointerEventKind::Cancel => None,
                    PointerEventKind::Down | PointerEventKind::Up => return,
                };
                let mut style = match pointer {
                    Some(local) if rim.is_none_or(|s| s.get().unwrap_or(true)) => {
                        active_card_style(palette, radius, padding, local)
                    }
                    _ => resting_card_style(palette, radius, padding),
                };
                if let Some(tilt) = &pointer_tilt
                    && let Ok(mut state) = tilt.try_borrow_mut()
                {
                    if tree.reduced_motion() {
                        *state = RimTiltState::new();
                    } else {
                        state.retarget(tree, target, pointer, event.timestamp);
                        // Preserve the last sample between pointer events and the next frame.
                        if let Ok(current) = tree.style(target) {
                            style.transform = current.transform;
                        }
                        crate::pointer::wake(tree, commands, target);
                    }
                }
                crate::pointer::set_style(tree, commands, target, style);
            })
            .child(self.child);

        if let Some(tilt) = tilt {
            root = root.on_animation_frame(crate::controls::scroll_area::visible_frames(
                move |tree, id, at| step_rim_tilt(tree, id, at, &tilt),
            ));
        }

        if let Some(callback) = self.on_inspect {
            root = root.child(inspect_trigger(palette, callback, self.language));
        }

        if let Some(key) = self.shared_layout_key {
            root = root.shared_layout(key, MotionSpec::Spring(LuminousSprings::CARD_MORPH));
        }
        root
    }
}

struct RimTiltState {
    tilt_x: Option<Motion>,
    tilt_y: Option<Motion>,
}

impl RimTiltState {
    fn new() -> Self {
        Self {
            tilt_x: Motion::new(0.0).ok(),
            tilt_y: Motion::new(0.0).ok(),
        }
    }

    fn retarget(&mut self, tree: &UiTree, target: NodeId, pointer: Option<Point>, at: Duration) {
        let (nx, ny) = match (pointer, tree.bounds(target)) {
            (Some(local), Ok(rect)) if rect.size().width() > 1.0 && rect.size().height() > 1.0 => (
                2.0 * local.x() / rect.size().width() - 1.0,
                2.0 * local.y() / rect.size().height() - 1.0,
            ),
            _ => (0.0, 0.0),
        };
        let spec = MotionSpec::Spring(LuminousSprings::PARALLAX_TILT);
        if let Some(tx) = &mut self.tilt_x {
            let _ = tx.retarget(nx.clamp(-1.0, 1.0), spec, at);
        }
        if let Some(ty) = &mut self.tilt_y {
            let _ = ty.retarget(ny.clamp(-1.0, 1.0), spec, at);
        }
    }
}

fn step_rim_tilt(
    tree: &mut UiTree,
    id: NodeId,
    at: Duration,
    state: &RefCell<RimTiltState>,
) -> Result<AnimationStatus, UiError> {
    let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
    if tree.reduced_motion() {
        *guard = RimTiltState::new();
    }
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
    drop(guard);
    let current = tree.style(id)?;
    if current.transform != transform {
        let mut style = current.clone();
        style.transform = transform;
        tree.set_style(id, style)?;
    }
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
        box_shadow: vec![
            BoxShadow {
                color: palette.catchlight,
                offset_x: 0.0,
                offset_y: 1.0,
                blur: 0.0,
                spread: 0.0,
                inset: true,
            },
            BoxShadow {
                color: Color::from_rgba8(0, 0, 0, 60),
                offset_x: 0.,
                offset_y: 14.,
                blur: 36.,
                spread: -14.,
                inset: false,
            },
        ],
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

fn active_card_style(palette: LuminousPalette, radius: f64, padding: f64, local: Point) -> Style {
    let mut style = resting_card_style(palette, radius, padding);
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

fn inspect_trigger(
    palette: LuminousPalette,
    on_inspect: Rc<dyn Fn()>,
    language: crate::LuminousLanguage,
) -> View {
    let label = language.text("Inspect card", "查看卡片详情");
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
                top: Length::Points(18.0),
                right: Length::Points(18.0),
                left: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    };
    node()
        .style(style)
        .style_variant(StateVariant::Focused, focus_ring(palette))
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, label))
        .on_action(Action::new("luminous.inspect", label), move |_, _, _| {
            on_inspect();
        })
        .activate_with("luminous.inspect")
        .child(
            Icon::new(IconName::ExternalLink)
                .size(14.0)
                .color(palette.text_primary)
                .view(),
        )
}
