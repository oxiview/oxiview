//! Monochrome primary, cursor-steered incandescent secondary, and ghost buttons.

use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Affine, Color, CornerRadii, Point, PointerCursor};
use oxiview_core::{
    Action, AnimationStatus, FocusPolicy, NodeId, NodeSemantics, PointerEventKind, SemanticRole,
    UiCommands, UiError, UiTree, View, node, text,
};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{
    Alignment, BackgroundGradient, BoxShadow, ContentAlignment, Edges, FlexDirection, FocusRing,
    GradientStop, LayoutStyle, Length, Overflow, StateVariant, Style, StylePatch, TransformOrigin,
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

type ButtonActivation = Rc<dyn Fn(NodeId, Duration, &mut UiCommands)>;

/// Interactive Luminous Precision action button supporting magnetic spring pull
/// and blur-bridged reactive label state morphing.
#[must_use]
pub struct LuminousButton {
    palette: LuminousPalette,
    variant: ButtonVariant,
    label: LabelSource,
    magnetic: bool,
    on_click: Option<ButtonActivation>,
    prominent: bool,
}

impl LuminousButton {
    /// Creates a button with a static label.
    pub fn new(palette: LuminousPalette, label: impl Into<String>) -> Self {
        Self {
            palette,
            variant: ButtonVariant::Primary,
            label: LabelSource::Static(label.into()),
            magnetic: false,
            prominent: false,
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
            prominent: false,
            on_click: None,
        }
    }

    /// Sets a 36-point call-to-action face and 13-point label for full-size controls.
    pub const fn prominent(mut self) -> Self {
        self.prominent = true;
        self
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
        self.on_click = Some(Rc::new(move |_, _, _| callback()));
        self
    }

    /// Queues a tree change with the input's monotonic capture time on the window thread.
    /// Programmatic activations pass zero when the action has no input timestamp.
    pub fn on_activate(
        mut self,
        callback: impl Fn(&mut UiTree, Duration) -> Result<(), UiError> + 'static,
    ) -> Self {
        let callback = Rc::new(callback);
        self.on_click = Some(Rc::new(move |id, at, commands| {
            let apply = Rc::clone(&callback);
            commands.update(id, move |tree| apply(tree, at));
        }));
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
        let mut label_view = build_label_view(self.label, fg);
        if self.prominent {
            label_view = label_view.style_patch(StylePatch {
                text_size: Some(13.),
                ..Default::default()
            });
        }

        let state = Rc::new(RefCell::new(ButtonMotionState::new()));
        let pointer_state = Rc::clone(&state);
        let driver_state = Rc::clone(&state);
        const ACTIVATE: &str = "oxiview.luminous.button.activate";

        let pointer_ctx = ButtonPointerCtx {
            state: pointer_state,
            palette,
            variant,
            magnetic,
        };
        node()
            .style(button_style(palette, variant, None, Affine::IDENTITY))
            .style_patch(StylePatch {
                layout: oxiview_style::LayoutPatch {
                    height: Some(Length::Points(if self.prominent { 36. } else { 31. })),
                    padding: Some(Edges::symmetric(
                        Length::Points(if self.prominent { 15. } else { 12. }),
                        Length::Points(0.),
                    )),
                    ..Default::default()
                },
                ..Default::default()
            })
            .style_variant(StateVariant::Focused, focus_ring(palette))
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(SemanticRole::Button, accessible_name))
            .on_action(
                Action::new(ACTIVATE, "Activate button"),
                move |event, _, commands| {
                    if let Some(callback) = &on_click {
                        callback(event.target, event.timestamp.unwrap_or_default(), commands);
                    }
                },
            )
            .activate_with(ACTIVATE)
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

pub(crate) fn focus_ring(palette: LuminousPalette) -> StylePatch {
    StylePatch {
        focus_ring: Some(FocusRing {
            color: palette.iris,
            width: 2.0,
        }),
        ..StylePatch::default()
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

struct ButtonPointerCtx {
    state: Rc<RefCell<ButtonMotionState>>,
    palette: LuminousPalette,
    variant: ButtonVariant,
    magnetic: bool,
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
                crate::pointer::set_style(tree, commands, target, style);
                if self.magnetic && !tree.reduced_motion() {
                    crate::pointer::wake(tree, commands, target);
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
                crate::pointer::set_style(
                    tree,
                    commands,
                    target,
                    button_style(self.palette, self.variant, None, Affine::IDENTITY),
                );
                if self.magnetic && !tree.reduced_motion() {
                    crate::pointer::wake(tree, commands, target);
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
            min_height: Length::Points(0.0),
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
            style.border_color = palette.border_hairline;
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
