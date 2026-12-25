//! Monochrome primary, cursor-steered incandescent secondary, and ghost buttons.

use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Affine, Color, CornerRadii, Point, PointerCursor};
use oxiview_core::{
    Action, AnimationStatus, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics,
    PointerEventKind, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{
    Alignment, BackgroundGradient, BoxShadow, ContentAlignment, Edges, FlexDirection, GradientStop,
    LayoutStyle, Length, Overflow, Style, TransformOrigin,
    motion::{Easing, Motion, MotionSpec},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const RIM_GRADIENT_RADIUS: f64 = 92.0;
const EDGE_BLOOM_RADIUS: f64 = 48.0;
const MAGNETIC_MAX_PULL: f64 = 4.5;

/// Visual hierarchy variant for [`LuminousButton`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ButtonVariant {
    /// High-contrast monochrome porcelain/ink action button (`cta_bg` / `cta_fg`).
    #[default]
    Primary,
    /// Elevated plate button with cursor-steered `1pt` incandescent rim and `48pt` edge bloom.
    Secondary,
    /// Borderless quiet ghost button with subtle hover tint.
    Ghost,
}

#[derive(Clone)]
enum LabelSource {
    Static(String),
    Reactive(Signal<String>),
}

/// Interactive Luminous Precision action button supporting magnetic spring pull
/// and blur-bridged reactive label state morphing.
#[must_use]
pub struct LuminousButton {
    palette: LuminousPalette,
    variant: ButtonVariant,
    label: LabelSource,
    magnetic: bool,
    on_click: Option<Rc<dyn Fn()>>,
}

impl LuminousButton {
    /// Creates a button with a static label.
    pub fn new(palette: LuminousPalette, label: impl Into<String>) -> Self {
        Self {
            palette,
            variant: ButtonVariant::Primary,
            label: LabelSource::Static(label.into()),
            magnetic: false,
            on_click: None,
        }
    }

    /// Creates a button whose label morphs through a short blur-bridged crossfade
    /// whenever `label` changes.
    pub fn reactive(palette: LuminousPalette, label: Signal<String>) -> Self {
        Self {
            palette,
            variant: ButtonVariant::Primary,
            label: LabelSource::Reactive(label),
            magnetic: false,
            on_click: None,
        }
    }

    /// Selects the button's visual variant.
    pub const fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Enables or disables subtle magnetic spring pull toward the pointer.
    pub const fn magnetic(mut self, enabled: bool) -> Self {
        self.magnetic = enabled;
        self
    }

    /// Installs the activation callback shared by pointer click and `Enter` / `Space`.
    pub fn on_click(mut self, callback: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(callback));
        self
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let variant = self.variant;
        let magnetic = self.magnetic;
        let on_click = self.on_click;
        let accessible_name = match &self.label {
            LabelSource::Static(s) => s.clone(),
            LabelSource::Reactive(sig) => sig.get().unwrap_or_default(),
        };

        let fg = match variant {
            ButtonVariant::Primary => palette.cta_fg,
            ButtonVariant::Secondary => palette.text_primary,
            ButtonVariant::Ghost => palette.text_secondary,
        };
        let label_view = build_label_view(self.label, fg);

        let state = Rc::new(RefCell::new(ButtonMotionState::new()));
        let pointer_state = Rc::clone(&state);
        let driver_state = Rc::clone(&state);
        let pointer_click = on_click.clone();
        let key_click = on_click;

        let pointer_ctx = ButtonPointerCtx {
            state: pointer_state,
            palette,
            variant,
            magnetic,
            on_click: pointer_click,
        };
        node()
            .style(button_style(palette, variant, None, Affine::IDENTITY))
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(SemanticRole::Button, accessible_name))
            .on_setup(move |tree, id| install_keyboard_activation(tree, id, key_click))
            .on_pointer(move |event, tree, commands| {
                pointer_ctx.handle(event, tree, commands);
            })
            .on_animation_frame(move |tree, id, at| {
                let spec = ButtonDriverSpec {
                    palette,
                    variant,
                    magnetic,
                };
                step_button_motion(tree, id, at, &driver_state, spec)
            })
            .child(label_view)
    }
}

struct ButtonMotionState {
    pointer: Option<Point>,
    pull_x: Option<Motion>,
    pull_y: Option<Motion>,
}

impl ButtonMotionState {
    fn new() -> Self {
        Self {
            pointer: None,
            pull_x: Motion::new(0.0).ok(),
            pull_y: Motion::new(0.0).ok(),
        }
    }
}

fn build_label_view(source: LabelSource, color: Color) -> View {
    let style = luminous_text_style(LuminousTypeRole::ControlLabel, color);
    match source {
        LabelSource::Static(content) => text(content, style),
        LabelSource::Reactive(signal) => {
            let initial = signal.get().unwrap_or_default();
            text(initial, style).on_binding(move |id, sender| {
                let mut previous: Option<String> = None;
                effect(move || {
                    let next = signal.get()?;
                    if previous.as_deref() == Some(next.as_str()) {
                        return Ok(());
                    }
                    let changed = previous.replace(next.clone()).is_some();
                    sender
                        .update(id, move |tree| {
                            tree.set_text(id, next)?;
                            if changed && !tree.reduced_motion() {
                                let blurred = Style {
                                    blur: 3.0,
                                    opacity: 0.35,
                                    ..Style::default()
                                };
                                let clear = Style::default();
                                tree.set_style(id, blurred)?;
                                tree.transition_style(
                                    id,
                                    clear,
                                    MotionSpec::Timed {
                                        duration: Duration::from_millis(180),
                                        easing: Easing::EaseOut,
                                    },
                                )?;
                            }
                            Ok(())
                        })
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
        }
    }
}

fn install_keyboard_activation(
    tree: &mut UiTree,
    id: NodeId,
    on_click: Option<Rc<dyn Fn()>>,
) -> Result<(), UiError> {
    let action_id = "oxiview.luminous.button.activate";
    tree.register_action(
        id,
        Action::new(action_id, "Activate button"),
        move |_, _, _| {
            if let Some(callback) = &on_click {
                callback();
            }
        },
    )?;
    let enter = KeyChord::logical(LogicalKey::Named(KeyCode::Enter), KeyModifiers::default());
    let space = KeyChord::logical(LogicalKey::Named(KeyCode::Space), KeyModifiers::default());
    let keymap = Keymap::new([
        KeyBinding::new(action_id, [enter]),
        KeyBinding::new(action_id, [space]),
    ])
    .map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(id, keymap)
}

struct ButtonPointerCtx {
    state: Rc<RefCell<ButtonMotionState>>,
    palette: LuminousPalette,
    variant: ButtonVariant,
    magnetic: bool,
    on_click: Option<Rc<dyn Fn()>>,
}

impl ButtonPointerCtx {
    fn handle(
        &self,
        event: &oxiview_core::UiPointerEvent,
        tree: &UiTree,
        commands: &mut oxiview_core::UiCommands,
    ) {
        let target = event.current_target;
        match event.kind {
            PointerEventKind::Enter | PointerEventKind::Move => {
                if let Ok(mut guard) = self.state.try_borrow_mut() {
                    guard.pointer = Some(event.local_position);
                    if self.magnetic
                        && !tree.reduced_motion()
                        && let Ok(rect) = tree.bounds(target)
                        && rect.size().width() > 1.0
                        && rect.size().height() > 1.0
                    {
                        let nx = ((event.local_position.x() / rect.size().width()) - 0.5) * 2.0;
                        let ny = ((event.local_position.y() / rect.size().height()) - 0.5) * 2.0;
                        let spec = MotionSpec::Spring(LuminousSprings::PARALLAX_TILT);
                        if let Some(mx) = &mut guard.pull_x {
                            let _ = mx.retarget(
                                nx.clamp(-1.0, 1.0) * MAGNETIC_MAX_PULL,
                                spec,
                                event.timestamp,
                            );
                        }
                        if let Some(my) = &mut guard.pull_y {
                            let _ = my.retarget(
                                ny.clamp(-1.0, 1.0) * MAGNETIC_MAX_PULL,
                                spec,
                                event.timestamp,
                            );
                        }
                    }
                }
                let style = button_style(
                    self.palette,
                    self.variant,
                    Some(event.local_position),
                    Affine::IDENTITY,
                );
                commands.set_style(target, style);
                if self.magnetic && !tree.reduced_motion() {
                    commands.update(target, move |tree| tree.wake_animation_driver(target));
                }
            }
            PointerEventKind::Leave | PointerEventKind::Cancel => {
                if let Ok(mut guard) = self.state.try_borrow_mut() {
                    guard.pointer = None;
                    let spec = MotionSpec::Spring(LuminousSprings::PARALLAX_TILT);
                    if let Some(mx) = &mut guard.pull_x {
                        let _ = mx.retarget(0.0, spec, event.timestamp);
                    }
                    if let Some(my) = &mut guard.pull_y {
                        let _ = my.retarget(0.0, spec, event.timestamp);
                    }
                }
                commands.set_style(
                    target,
                    button_style(self.palette, self.variant, None, Affine::IDENTITY),
                );
                if self.magnetic && !tree.reduced_motion() {
                    commands.update(target, move |tree| tree.wake_animation_driver(target));
                }
            }
            PointerEventKind::Up if event.button == Some(PointerButton::Primary) => {
                if let Some(callback) = &self.on_click {
                    callback();
                }
            }
            PointerEventKind::Down | PointerEventKind::Up => {}
        }
    }
}

#[derive(Clone, Copy)]
struct ButtonDriverSpec {
    palette: LuminousPalette,
    variant: ButtonVariant,
    magnetic: bool,
}

fn step_button_motion(
    tree: &mut UiTree,
    id: NodeId,
    at: Duration,
    state: &Rc<RefCell<ButtonMotionState>>,
    spec: ButtonDriverSpec,
) -> Result<AnimationStatus, UiError> {
    if !spec.magnetic || tree.reduced_motion() {
        return Ok(AnimationStatus::Settled);
    }
    let guard = state.try_borrow().map_err(|_| UiError::HandlerBusy)?;
    let sx = guard.pull_x.as_ref().map(|m| m.sample(at));
    let sy = guard.pull_y.as_ref().map(|m| m.sample(at));
    let dx = sx.map_or(0.0, |s| s.value);
    let dy = sy.map_or(0.0, |s| s.value);
    let active = sx.is_some_and(|s| s.active) || sy.is_some_and(|s| s.active);
    let transform = if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
        Affine::IDENTITY
    } else {
        Affine::new([1.0, 0.0, 0.0, 1.0, dx, dy])
    };
    let pointer = guard.pointer;
    drop(guard);
    tree.set_style(
        id,
        button_style(spec.palette, spec.variant, pointer, transform),
    )?;
    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn button_style(
    palette: LuminousPalette,
    variant: ButtonVariant,
    pointer: Option<Point>,
    transform: Affine,
) -> Style {
    let mut style = Style {
        border_radii: CornerRadii::uniform(8.0),
        transform,
        transform_origin: TransformOrigin::CENTER,
        overflow: Overflow::Clip,
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            padding: Edges::symmetric(Length::Points(14.0), Length::Points(8.0)),
            min_height: Length::Points(34.0),
            border_width: Edges::all(if variant == ButtonVariant::Ghost {
                0.0
            } else {
                1.0
            }),
            ..LayoutStyle::default()
        },
        ..Style::default()
    };

    match variant {
        ButtonVariant::Primary => {
            style.background = palette.cta_bg;
            style.border_color = palette.cta_bg;
        }
        ButtonVariant::Secondary => {
            style.background = palette.plate;
            style.border_color = palette.border_strong;
            style.box_shadow = vec![BoxShadow {
                color: palette.catchlight,
                offset_x: 0.0,
                offset_y: 1.0,
                blur: 0.0,
                spread: 0.0,
                inset: true,
            }];
            if let Some(local) = pointer {
                style.border_gradient = Some(BackgroundGradient::Radial {
                    start_center: local,
                    start_radius: 0.0,
                    end_center: local,
                    end_radius: RIM_GRADIENT_RADIUS,
                    stops: vec![
                        GradientStop {
                            position: 0.0,
                            color: palette.incandescent,
                        },
                        GradientStop {
                            position: 0.45,
                            color: with_alpha(palette.iris, 0.85),
                        },
                        GradientStop {
                            position: 1.0,
                            color: palette.border_strong,
                        },
                    ],
                });
                style.background_gradient = Some(BackgroundGradient::Radial {
                    start_center: local,
                    start_radius: 0.0,
                    end_center: local,
                    end_radius: EDGE_BLOOM_RADIUS,
                    stops: vec![
                        GradientStop {
                            position: 0.0,
                            color: with_alpha(palette.incandescent, 0.13),
                        },
                        GradientStop {
                            position: 1.0,
                            color: with_alpha(palette.incandescent, 0.0),
                        },
                    ],
                });
            }
        }
        ButtonVariant::Ghost => {
            style.background = if pointer.is_some() {
                with_alpha(palette.border_strong, 0.35)
            } else {
                Color::from_rgba8(0, 0, 0, 0)
            };
            style.border_color = Color::from_rgba8(0, 0, 0, 0);
        }
    }
    style
}
