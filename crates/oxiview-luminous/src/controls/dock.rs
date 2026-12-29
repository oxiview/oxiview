//! Floating `OpticalGlass` dock with Gaussian distance-field 240 Hz spring magnification.

use crate::controls::button::focus_ring;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{CornerRadii, PointerCursor};
use oxiview_core::{
    Action, AnimationStatus, FocusPolicy, NodeId, NodeSemantics, PointerEventKind, SemanticRole,
    UiError, UiTree, View, node, text,
};
use oxiview_style::{
    Alignment, BoxShadow, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Position,
    StateVariant, Style, TransformOrigin,
    motion::{Motion, MotionSpec},
};
use oxiview_widgets::{Icon, IconName};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// Base dock icon tile size in logical points.
const BASE_TILE_SIZE: f64 = 40.0;

/// Gaussian falloff sigma in logical points (`1 + 0.46 * exp(-d^2 / (2 * 56^2))`).
const GAUSSIAN_SIGMA: f64 = 56.0;

/// Peak magnification boost (`+46%`).
const MAGNIFICATION_BOOST: f64 = 0.46;

/// One interactive item inside [`OpticalDock`].
#[derive(Clone)]
#[must_use]
pub struct DockItem {
    /// Stable item identifier.
    pub id: String,
    /// Short glyph or monogram rendered inside the tile.
    pub glyph: String,
    /// Vector artwork taking precedence over the text glyph.
    pub icon: Option<IconName>,
    custom: Option<Icon>,
    /// Tooltip label shown above the item on hover.
    pub label: String,
    /// Callback invoked on click.
    pub on_activate: Rc<dyn Fn()>,
}

impl DockItem {
    /// Creates a dock item.
    pub fn new(
        id: impl Into<String>,
        glyph: impl Into<String>,
        label: impl Into<String>,
        on_activate: impl Fn() + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            glyph: glyph.into(),
            icon: None,
            custom: None,
            label: label.into(),
            on_activate: Rc::new(on_activate),
        }
    }

    /// Sets a custom vector icon instead of a font-dependent symbol.
    pub fn artwork(mut self, icon: Icon) -> Self {
        self.custom = Some(icon);
        self
    }

    /// Uses platform-independent vector artwork for the tile.
    pub const fn icon(mut self, name: IconName) -> Self {
        self.icon = Some(name);
        self
    }
}

/// Evaluates the Luminous Precision dock Gaussian magnification curve at horizontal distance `d`.
#[must_use]
pub fn dock_gaussian_scale(distance_pt: f64) -> f64 {
    if !distance_pt.is_finite() {
        return 1.0;
    }
    let denom = 2.0 * GAUSSIAN_SIGMA * GAUSSIAN_SIGMA;
    1.0 + MAGNIFICATION_BOOST * (-(distance_pt * distance_pt) / denom).exp()
}

/// Floating frosted-glass dock with Gaussian distance-field spring magnification and
/// hover tooltip labels. Disables scale magnification under Reduce Motion.
#[must_use]
pub struct OpticalDock {
    palette: LuminousPalette,
    items: Vec<DockItem>,
}

impl OpticalDock {
    /// Creates a dock containing `items`.
    pub fn new(palette: LuminousPalette, items: Vec<DockItem>) -> Self {
        Self { palette, items }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let count = self.items.len();
        let state = Rc::new(RefCell::new(DockState::new(count)));

        let mut dock = node()
            .style(dock_glass_style(palette))
            .semantics(NodeSemantics::new(SemanticRole::Toolbar, "Optical dock"));

        for (index, item) in self.items.into_iter().enumerate() {
            dock = dock.child(build_tile(palette, &state, index, item));
        }

        let pointer_state = Rc::clone(&state);
        let driver_state = Rc::clone(&state);

        dock.on_pointer(move |event, tree, commands| {
            let target = event.current_target;
            let Ok(mut guard) = pointer_state.try_borrow_mut() else {
                return;
            };
            match event.kind {
                PointerEventKind::Enter | PointerEventKind::Move => {
                    let px = event.position.x();
                    let reduced = tree.reduced_motion();
                    let mut closest: Option<(usize, f64)> = None;
                    let spec = MotionSpec::Spring(LuminousSprings::DOCK_WAVE);
                    for i in 0..guard.tiles.len() {
                        let Some(tile_id) = guard.tiles[i] else {
                            continue;
                        };
                        let Ok(rect) = tree.bounds(tile_id) else {
                            continue;
                        };
                        let [rx0, _, rx1, _] = rect.edges();
                        let center_x = (rx0 + rx1) * 0.5;
                        let dist = (px - center_x).abs();
                        if closest.is_none_or(|(_, best)| dist < best) {
                            closest = Some((i, dist));
                        }
                        let scale_target = if reduced {
                            1.0
                        } else {
                            dock_gaussian_scale(dist)
                        };
                        if let Some(m) = &mut guard.scales[i] {
                            let _ = m.retarget(scale_target, spec, event.timestamp);
                        }
                    }
                    guard.hovered_index = closest
                        .and_then(|(idx, dist)| (dist <= BASE_TILE_SIZE * 0.75).then_some(idx));
                    crate::pointer::wake(tree, commands, target);
                }
                PointerEventKind::Leave | PointerEventKind::Cancel => {
                    guard.hovered_index = None;
                    let spec = MotionSpec::Spring(LuminousSprings::DOCK_WAVE);
                    for motion in guard.scales.iter_mut().flatten() {
                        let _ = motion.retarget(1.0, spec, event.timestamp);
                    }
                    crate::pointer::wake(tree, commands, target);
                }
                PointerEventKind::Down | PointerEventKind::Up => {}
            }
        })
        .on_animation_frame(move |tree, _id, at| step_dock_wave(tree, at, &driver_state, palette))
    }
}

fn build_tile(
    palette: LuminousPalette,
    state: &Rc<RefCell<DockState>>,
    index: usize,
    item: DockItem,
) -> View {
    let mount_state = Rc::clone(state);
    let tooltip_state = Rc::clone(state);
    let click_cb = Rc::clone(&item.on_activate);

    let tooltip = node()
        .style(tooltip_style(palette, false))
        .on_mount(move |id| {
            if let Ok(mut guard) = tooltip_state.try_borrow_mut()
                && index < guard.tooltips.len()
            {
                guard.tooltips[index] = Some(id);
            }
        })
        .child(
            text(
                &item.label,
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_primary),
            )
            .style(Style {
                hit_test: false,
                ..Style::default()
            }),
        );

    let artwork = if let Some(custom) = item.custom {
        custom.view()
    } else {
        match item.icon {
            Some(name) => Icon::new(name)
                .color(palette.text_primary)
                .size(18.0)
                .view(),
            None => text(
                item.glyph,
                luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
            ),
        }
    };
    let tile = node()
        .style(tile_style(palette, 1.0))
        .style_variant(StateVariant::Focused, focus_ring(palette))
        .focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, &item.label))
        .on_mount(move |id| {
            if let Ok(mut guard) = mount_state.try_borrow_mut()
                && index < guard.tiles.len()
            {
                guard.tiles[index] = Some(id);
            }
        })
        .on_action(
            Action::new("luminous.dock.activate", item.label),
            move |_, _, _| click_cb(),
        )
        .activate_with("luminous.dock.activate")
        .child(artwork);
    node()
        .style(Style {
            layout: LayoutStyle {
                position: Position::Relative,
                justify_content: ContentAlignment::Center,
                align_items: Alignment::Center,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(tile)
        .child(tooltip)
}

struct DockState {
    tiles: Vec<Option<NodeId>>,
    tooltips: Vec<Option<NodeId>>,
    scales: Vec<Option<Motion>>,
    hovered_index: Option<usize>,
}

impl DockState {
    fn new(count: usize) -> Self {
        Self {
            tiles: vec![None; count],
            tooltips: vec![None; count],
            scales: (0..count).map(|_| Motion::new(1.0).ok()).collect(),
            hovered_index: None,
        }
    }
}

fn step_dock_wave(
    tree: &mut UiTree,
    at: Duration,
    state: &Rc<RefCell<DockState>>,
    palette: LuminousPalette,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let guard = state.try_borrow().map_err(|_| UiError::HandlerBusy)?;
    let hovered = guard.hovered_index;
    let mut any_active = false;

    for i in 0..guard.tiles.len() {
        let sample = guard.scales[i].as_ref().map(|m| m.sample(at));
        let scale = if reduced {
            1.0
        } else {
            sample.map_or(1.0, |s| s.value)
        };
        if !reduced && sample.is_some_and(|s| s.active) {
            any_active = true;
        }
        if let Some(tile_id) = guard.tiles[i]
            && tree.contains(tile_id)
        {
            tree.set_style(tile_id, tile_style(palette, scale))?;
        }
        if let Some(tip_id) = guard.tooltips[i]
            && tree.contains(tip_id)
        {
            let visible = hovered == Some(i);
            if (tree.style(tip_id)?.opacity > 0.0) != visible {
                tree.set_style(tip_id, tooltip_style(palette, visible))?;
            }
        }
    }

    Ok(if any_active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn dock_glass_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.glass_fill,
        backdrop_blur: 24.0,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(18.0),
        box_shadow: vec![BoxShadow {
            color: palette.catchlight,
            offset_x: 0.0,
            offset_y: 1.0,
            blur: 0.0,
            spread: 0.0,
            inset: true,
        }],
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::End,
            justify_content: ContentAlignment::Center,
            column_gap: Length::Points(8.0),
            padding: Edges::symmetric(Length::Points(12.0), Length::Points(8.0)),
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn tile_style(palette: LuminousPalette, scale: f64) -> Style {
    Style {
        background: palette.plate,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(11.0),
        scale: scale.clamp(1.0, 1.6),
        transform: oxiview_base::Affine::new([1., 0., 0., 1., 0., -(scale - 1.) * 14.]),
        transform_origin: TransformOrigin::new(Length::Percent(0.5), Length::Percent(1.0)),
        cursor: Some(PointerCursor::Hand),
        layout: LayoutStyle {
            position: Position::Relative,
            width: Length::Points(BASE_TILE_SIZE),
            height: Length::Points(BASE_TILE_SIZE),
            align_items: Alignment::Center,
            justify_content: ContentAlignment::Center,
            border_width: Edges::all(1.0),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn tooltip_style(palette: LuminousPalette, visible: bool) -> Style {
    Style {
        hit_test: false,
        background: palette.obsidian_core,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(6.0),
        opacity: if visible { 1.0 } else { 0.0 },
        layout: LayoutStyle {
            position: Position::Absolute,
            width: Length::Points(148.0),
            justify_content: ContentAlignment::Center,
            padding: Edges::symmetric(Length::Points(8.0), Length::Points(4.0)),
            border_width: Edges::all(1.0),
            inset: Edges {
                bottom: Length::Points(BASE_TILE_SIZE * (1.0 + MAGNIFICATION_BOOST) + 6.0),
                left: Length::Auto,
                right: Length::Auto,
                top: Length::Auto,
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
