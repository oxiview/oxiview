//! Tactile micro-primitives: [`SquishSwitch`], [`StatusCapsule`], and [`LuminousKeycap`].

use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, PointerCursor};
use oxiview_core::{
    Action, AnimationStatus, CheckedState, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId,
    NodeSemantics, PointerEventKind, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview_reactive::{ReactiveError, Signal, effect};
use oxiview_style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Position,
    Style,
};
use oxiview_widgets::{Icon, IconName};
use std::{cell::Cell, f64::consts::TAU, rc::Rc, time::Duration};

const SWITCH_WIDTH: f64 = 38.0;
const SWITCH_HEIGHT: f64 = 22.0;
const KNOB_REST_WIDTH: f64 = 16.0;
const KNOB_SQUISH_WIDTH: f64 = 20.0;
const KNOB_HEIGHT: f64 = 16.0;
const KNOB_INSET: f64 = 3.0;

/// Tactile `38x22` pill switch with press knob elongation (`16pt -> 20pt`).
#[must_use]
pub struct SquishSwitch {
    palette: LuminousPalette,
    name: String,
    checked: Signal<bool>,
    knob_node: Rc<Cell<Option<NodeId>>>,
}

impl SquishSwitch {
    /// Creates a switch bound to `checked`.
    pub fn new(palette: LuminousPalette, name: impl Into<String>, checked: Signal<bool>) -> Self {
        Self {
            palette,
            name: name.into(),
            checked,
            knob_node: Rc::new(Cell::new(None)),
        }
    }

    /// Returns the mounted inner knob node identity, if mounted.
    #[must_use]
    pub fn knob_node(&self) -> Option<NodeId> {
        self.knob_node.get()
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let checked = self.checked;
        let pressed = Rc::new(Cell::new(false));
        let knob_cell = Rc::clone(&self.knob_node);
        let initial = checked.get().unwrap_or(false);

        let knob_mount = Rc::clone(&knob_cell);
        let knob = node()
            .style(knob_style(palette, initial, false))
            .on_mount(move |id| knob_mount.set(Some(id)));

        let pointer_pressed = Rc::clone(&pressed);
        let pointer_knob = Rc::clone(&knob_cell);
        let bind_pressed = Rc::clone(&pressed);
        let bind_knob = Rc::clone(&knob_cell);

        node()
            .style(switch_track_style(palette, initial))
            .focusable(FocusPolicy::Tab)
            .semantics(
                NodeSemantics::new(SemanticRole::Switch, self.name).with_checked(if initial {
                    CheckedState::Checked
                } else {
                    CheckedState::Unchecked
                }),
            )
            .on_setup(move |tree, id| install_switch_keys(tree, id, checked))
            .on_binding(move |id, sender| {
                effect(move || {
                    let is_on = checked.get()?;
                    let is_pressed = bind_pressed.get();
                    let knob_ref = Rc::clone(&bind_knob);
                    sender
                        .update(id, move |tree| {
                            tree.set_style(id, switch_track_style(palette, is_on))?;
                            if let Some(knob_id) = knob_ref.get()
                                && tree.contains(knob_id)
                            {
                                tree.set_style(knob_id, knob_style(palette, is_on, is_pressed))?;
                            }
                            Ok(())
                        })
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .on_pointer(move |event, tree, commands| {
                let target = event.current_target;
                let is_on = checked.get().unwrap_or(false);
                match event.kind {
                    PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                        pointer_pressed.set(true);
                        if let Some(knob_id) = pointer_knob.get()
                            && tree.contains(knob_id)
                        {
                            crate::pointer::set_style(
                                tree,
                                commands,
                                knob_id,
                                knob_style(palette, is_on, true),
                            );
                        }
                    }
                    PointerEventKind::Up if event.button == Some(PointerButton::Primary) => {
                        pointer_pressed.set(false);
                        let next = !is_on;
                        let _ = checked.set_if_changed(next);
                        crate::pointer::set_style(
                            tree,
                            commands,
                            target,
                            switch_track_style(palette, next),
                        );
                        if let Some(knob_id) = pointer_knob.get()
                            && tree.contains(knob_id)
                        {
                            crate::pointer::set_style(
                                tree,
                                commands,
                                knob_id,
                                knob_style(palette, next, false),
                            );
                        }
                    }
                    PointerEventKind::Leave | PointerEventKind::Cancel => {
                        if pointer_pressed.replace(false)
                            && let Some(knob_id) = pointer_knob.get()
                            && tree.contains(knob_id)
                        {
                            crate::pointer::set_style(
                                tree,
                                commands,
                                knob_id,
                                knob_style(palette, is_on, false),
                            );
                        }
                    }
                    _ => {}
                }
            })
            .child(knob)
    }
}

fn install_switch_keys(
    tree: &mut UiTree,
    id: NodeId,
    checked: Signal<bool>,
) -> Result<(), UiError> {
    let action_id = "oxiview.luminous.switch.toggle";
    tree.register_action(
        id,
        Action::new(action_id, "Toggle switch"),
        move |_, _, _| {
            let current = checked.get().unwrap_or(false);
            let _ = checked.set_if_changed(!current);
        },
    )?;
    let space = KeyChord::logical(LogicalKey::Named(KeyCode::Space), KeyModifiers::default());
    let enter = KeyChord::logical(LogicalKey::Named(KeyCode::Enter), KeyModifiers::default());
    let keymap = Keymap::new([
        KeyBinding::new(action_id, [space]),
        KeyBinding::new(action_id, [enter]),
    ])
    .map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(id, keymap)
}

fn switch_track_style(palette: LuminousPalette, checked: bool) -> Style {
    Style {
        background: if checked { palette.iris } else { palette.well },
        border_color: if checked {
            palette.iris
        } else {
            palette.border_strong
        },
        border_radii: CornerRadii::uniform(SWITCH_HEIGHT * 0.5),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Points(SWITCH_WIDTH),
            height: Length::Points(SWITCH_HEIGHT),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn knob_style(palette: LuminousPalette, checked: bool, pressed: bool) -> Style {
    let width = if pressed {
        KNOB_SQUISH_WIDTH
    } else {
        KNOB_REST_WIDTH
    };
    let left = if checked {
        SWITCH_WIDTH - KNOB_INSET - width - 1.0
    } else {
        KNOB_INSET - 1.0
    };
    Style {
        hit_test: false,
        background: palette.incandescent,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        border_radii: CornerRadii::uniform(KNOB_HEIGHT * 0.5),
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(width),
            height: Length::Points(KNOB_HEIGHT),
            inset: Edges {
                left: Length::Points(left),
                top: Length::Points(KNOB_INSET - 1.0),
                right: Length::Auto,
                bottom: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

/// Semantic status tone for [`StatusCapsule`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StatusTone {
    /// Quiet or inactive state.
    Neutral,
    /// Verified / healthy status (`emerald`).
    #[default]
    Verified,
    /// Telemetry / active optical accent (`cyan`).
    Telemetry,
    /// Warning / frame-budget threshold (`amber`).
    Warning,
    /// Error / failure (`rose`).
    Error,
}

/// Pulsing telemetry dot paired with a monospace status label.
#[must_use]
pub struct StatusCapsule {
    palette: LuminousPalette,
    label: String,
    tone: StatusTone,
    pulsing: bool,
}

impl StatusCapsule {
    /// Creates a status capsule with a written label (never relies on hue alone).
    pub fn new(palette: LuminousPalette, label: impl Into<String>) -> Self {
        Self {
            palette,
            label: label.into(),
            tone: StatusTone::Verified,
            pulsing: true,
        }
    }

    /// Selects the semantic status tone.
    pub const fn tone(mut self, tone: StatusTone) -> Self {
        self.tone = tone;
        self
    }

    /// Enables or disables the gentle dot pulse (automatically disabled under Reduce Motion).
    pub const fn pulsing(mut self, pulsing: bool) -> Self {
        self.pulsing = pulsing;
        self
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let accent = match self.tone {
            StatusTone::Neutral => palette.text_muted,
            StatusTone::Verified => palette.emerald,
            StatusTone::Telemetry => palette.cyan,
            StatusTone::Warning => palette.amber,
            StatusTone::Error => palette.rose,
        };
        let pulsing = self.pulsing;
        let mut start: Option<Duration> = None;

        let dot = node()
            .style(dot_style(accent, 1.0))
            .on_animation_frame(move |tree, id, at| {
                if !pulsing || tree.reduced_motion() {
                    tree.set_style(id, dot_style(accent, 1.0))?;
                    return Ok(AnimationStatus::Settled);
                }
                let origin = *start.get_or_insert(at);
                let elapsed = at.saturating_sub(origin).as_secs_f64();
                let wave = 0.65 + 0.35 * (elapsed * TAU / 1.8).sin();
                tree.set_style(id, dot_style(accent, wave))?;
                Ok(AnimationStatus::Active)
            });

        let capsule_style = Style {
            background: palette.well,
            border_color: palette.border_hairline,
            border_radii: CornerRadii::uniform(999.0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(6.0),
                padding: Edges::symmetric(Length::Points(9.0), Length::Points(4.0)),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        };

        node()
            .style(capsule_style)
            .semantics(NodeSemantics::new(SemanticRole::Label, &self.label))
            .child(dot)
            .child(text(
                self.label,
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_secondary),
            ))
    }
}

fn dot_style(color: Color, opacity: f64) -> Style {
    Style {
        hit_test: false,
        background: color,
        opacity: opacity.clamp(0.0, 1.0),
        border_color: Color::from_rgba8(0, 0, 0, 0),
        border_radii: CornerRadii::uniform(3.5),
        box_shadow: vec![BoxShadow {
            color: with_alpha(color, 0.45),
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 4.0,
            spread: 0.0,
            inset: false,
        }],
        layout: LayoutStyle {
            width: Length::Points(7.0),
            height: Length::Points(7.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

/// Bottom-lipped monospace shortcut keycap (`⌘K`, `ESC`, `⇧⌘L`).
#[must_use]
pub struct LuminousKeycap {
    palette: LuminousPalette,
    label: String,
}

impl LuminousKeycap {
    /// Creates a keycap displaying `label`.
    pub fn new(palette: LuminousPalette, label: impl Into<String>) -> Self {
        Self {
            palette,
            label: label.into(),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let style = Style {
            background: palette.well,
            border_color: palette.border_strong,
            border_radii: CornerRadii::uniform(4.0),
            box_shadow: vec![BoxShadow {
                color: palette.border_strong,
                offset_x: 0.0,
                offset_y: -1.5,
                blur: 0.0,
                spread: 0.0,
                inset: true,
            }],
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::Center,
                column_gap: Length::Points(2.0),
                min_width: Length::Points(20.0),
                min_height: Length::Points(18.0),
                padding: Edges::symmetric(Length::Points(5.0), Length::Points(2.0)),
                border_width: Edges::all(1.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        };

        let mut keycap = node()
            .style(style)
            .semantics(NodeSemantics::new(SemanticRole::Label, &self.label));
        let mut label = self.label.as_str();
        for (glyph, name) in [
            ('⇧', IconName::ArrowUp),
            ('⌘', IconName::Command),
            ('⤢', IconName::ExternalLink),
        ] {
            if let Some(rest) = label.strip_prefix(glyph) {
                keycap = keycap.child(
                    Icon::new(name)
                        .size(11.0)
                        .stroke_width(1.1)
                        .color(palette.text_secondary)
                        .view(),
                );
                label = rest;
            }
        }
        if label.is_empty() {
            return keycap;
        }
        keycap.child(text(
            label,
            luminous_text_style(LuminousTypeRole::Keycap, palette.text_secondary),
        ))
    }
}
