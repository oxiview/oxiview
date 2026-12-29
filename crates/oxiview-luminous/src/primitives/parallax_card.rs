//! Subpixel-safe 4-plane 2D affine parallax inspection card ([`MultiPlaneParallaxCard`])
//! driven by [`LuminousSprings::PARALLAX_TILT`] with diagonal specular glass sheen and
//! Reduce Motion compliance.

use crate::LuminousLanguage;
use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Affine, Color, CornerRadii};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, PointerEventKind, SemanticRole, UiError, UiTree, View,
    node, text,
};
use oxiview_style::{
    Alignment, BackgroundGradient, ContentAlignment, Edges, FlexDirection, GradientStop,
    LayoutStyle, Length, Overflow, Position, Style,
    motion::{Motion, MotionSpec},
};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// Four nominal depth planes in logical points (`Z = 0, +12, +26, +42pt`).
const PLANE_DEPTHS_PT: [f64; 4] = [0.0, 12.0, 26.0, 42.0];

/// Translation scale converting `(nx, ny)` in `-1..=1` and plane depth `Z` into 2D `Affine::translate`.
const DEPTH_SHIFT_FACTOR: f64 = 0.28;

struct ParallaxInner {
    palette: LuminousPalette,
    tilt_x: Option<Motion>,
    tilt_y: Option<Motion>,
    current_nx: f64,
    current_ny: f64,
    settled: bool,
    card_node: Option<NodeId>,
    sheen_node: Option<NodeId>,
    plane_nodes: [Option<NodeId>; 4],
}

/// Interactive inspection card separating content across 4 depth planes (`Z = 0, +12, +26, +42pt`)
/// translated purely via 2D `Affine::translate` (preserving crisp subpixel typography) driven by
/// [`LuminousSprings::PARALLAX_TILT`] plus a moving diagonal specular glass sheen.
#[derive(Clone)]
#[must_use]
pub struct MultiPlaneParallaxCard {
    lang: LuminousLanguage,
    inner: Rc<RefCell<ParallaxInner>>,
}

impl MultiPlaneParallaxCard {
    /// Creates a new [`MultiPlaneParallaxCard`] resting at `(0, 0)` with `0.0 FPS` idle cost.
    pub fn new(palette: LuminousPalette) -> Self {
        Self {
            lang: LuminousLanguage::default(),
            inner: Rc::new(RefCell::new(ParallaxInner {
                palette,
                tilt_x: Motion::new(0.0).ok(),
                tilt_y: Motion::new(0.0).ok(),
                current_nx: 0.0,
                current_ny: 0.0,
                settled: true,
                card_node: None,
                sheen_node: None,
                plane_nodes: [None; 4],
            })),
        }
    }

    /// Sets the language of the built-in labels and accessibility text.
    pub fn language(mut self, lang: LuminousLanguage) -> Self {
        self.lang = lang;
        self
    }

    /// Returns the mounted card root node identity, if mounted.
    #[must_use]
    pub fn card_node(&self) -> Option<NodeId> {
        self.inner.borrow().card_node
    }

    /// Returns the mounted node identities of the 4 depth planes (`Z = 0, +12, +26, +42pt`).
    #[must_use]
    pub fn plane_nodes(&self) -> [Option<NodeId>; 4] {
        self.inner.borrow().plane_nodes
    }

    /// Returns the current `(dx, dy)` 2D affine translation of each of the 4 planes.
    #[must_use]
    pub fn current_plane_offsets(&self) -> [(f64, f64); 4] {
        let guard = self.inner.borrow();
        PLANE_DEPTHS_PT.map(|z| {
            (
                guard.current_nx * z * DEPTH_SHIFT_FACTOR,
                guard.current_ny * z * DEPTH_SHIFT_FACTOR,
            )
        })
    }

    /// Returns whether the parallax springs have settled (`0.0 FPS`).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.inner.borrow().settled
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let lang = self.lang;
        let palette = self.inner.borrow().palette;
        let card_ref = Rc::clone(&self.inner);
        let pointer_ref = Rc::clone(&self.inner);
        let driver_ref = Rc::clone(&self.inner);
        let sheen_ref = Rc::clone(&self.inner);
        let planes = build_depth_planes(palette, Rc::clone(&self.inner), lang);

        let sheen_layer = node()
            .style(sheen_style(palette, 0.0, 0.0))
            .on_mount(move |id| {
                if let Ok(mut guard) = sheen_ref.try_borrow_mut() {
                    guard.sheen_node = Some(id);
                }
            });

        node()
            .style(card_style(palette))
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Multi-Plane Parallax Card", "多层视差卡片"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = card_ref.try_borrow_mut() {
                    guard.card_node = Some(id);
                }
            })
            .on_pointer(move |event, tree, commands| {
                handle_parallax_pointer(event, tree, commands, &pointer_ref);
            })
            .children(planes)
            .child(sheen_layer)
            .on_animation_frame(crate::controls::scroll_area::visible_frames(
                move |tree, _id, at| step_parallax_driver(tree, at, &driver_ref),
            ))
    }
}

fn handle_parallax_pointer(
    event: &oxiview_core::UiPointerEvent,
    tree: &UiTree,
    commands: &mut oxiview_core::UiCommands,
    inner: &Rc<RefCell<ParallaxInner>>,
) {
    if tree.reduced_motion() {
        return;
    }
    let Ok(mut guard) = inner.try_borrow_mut() else {
        return;
    };
    let target = event.current_target;
    let spec = MotionSpec::Spring(LuminousSprings::PARALLAX_TILT);
    match event.kind {
        PointerEventKind::Enter | PointerEventKind::Move => {
            if let Ok(bounds) = tree.bounds(target)
                && bounds.size().width() > 1.0
                && bounds.size().height() > 1.0
            {
                let nx = ((event.local_position.x() / bounds.size().width()) - 0.5) * 2.0;
                let ny = ((event.local_position.y() / bounds.size().height()) - 0.5) * 2.0;
                if let Some(m) = &mut guard.tilt_x {
                    let _ = m.retarget(nx.clamp(-1.0, 1.0), spec, event.timestamp);
                }
                if let Some(m) = &mut guard.tilt_y {
                    let _ = m.retarget(ny.clamp(-1.0, 1.0), spec, event.timestamp);
                }
                guard.settled = false;
                crate::pointer::wake(tree, commands, target);
            }
        }
        PointerEventKind::Leave | PointerEventKind::Cancel => {
            if let Some(m) = &mut guard.tilt_x {
                let _ = m.retarget(0.0, spec, event.timestamp);
            }
            if let Some(m) = &mut guard.tilt_y {
                let _ = m.retarget(0.0, spec, event.timestamp);
            }
            guard.settled = false;
            crate::pointer::wake(tree, commands, target);
        }
        PointerEventKind::Down | PointerEventKind::Up => {}
    }
}

fn build_depth_planes(
    palette: LuminousPalette,
    inner: Rc<RefCell<ParallaxInner>>,
    lang: LuminousLanguage,
) -> Vec<View> {
    let badge = node()
        .style(Style {
            background: palette.obsidian_core,
            border_color: palette.cyan,
            border_radii: CornerRadii::uniform(8.0),
            layout: LayoutStyle {
                border_width: Edges::all(1.0),
                padding: Edges {
                    top: Length::Points(4.0),
                    right: Length::Points(10.0),
                    bottom: Length::Points(4.0),
                    left: Length::Points(10.0),
                },
                align_items: Alignment::Center,
                justify_content: ContentAlignment::Center,
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            lang.text(
                "Z = +42pt · 2D Affine Subpixel Safe",
                "Z = +42pt · 2D 仿射变换，保留亚像素精度",
            ),
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.cyan),
        ));

    vec![
        build_plane(
            0,
            Rc::clone(&inner),
            text(
                lang.text("Z = 0pt · Base Obsidian Plate", "Z = 0pt · 黑曜石底板"),
                luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_muted),
            ),
        ),
        build_plane(
            1,
            Rc::clone(&inner),
            text(
                lang.text("Z = +12pt · Optical Grid Layer", "Z = +12pt · 光学网格层"),
                luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
            ),
        ),
        build_plane(
            2,
            Rc::clone(&inner),
            text(
                lang.text(
                    "Z = +26pt · Multi-Plane Depth Card",
                    "Z = +26pt · 多层景深卡片",
                ),
                luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
            ),
        ),
        build_plane(3, inner, badge),
    ]
}

fn build_plane(idx: usize, inner: Rc<RefCell<ParallaxInner>>, child: View) -> View {
    node()
        .style(plane_style(Affine::IDENTITY))
        .on_mount(move |id| {
            if let Ok(mut guard) = inner.try_borrow_mut() {
                guard.plane_nodes[idx] = Some(id);
            }
        })
        .child(child)
}

fn step_parallax_driver(
    tree: &mut UiTree,
    at: Duration,
    inner: &Rc<RefCell<ParallaxInner>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (palette, nx, ny, active, planes, sheen_node) = {
        let mut guard = inner.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        if reduced {
            guard.current_nx = 0.0;
            guard.current_ny = 0.0;
            guard.settled = true;
            (
                guard.palette,
                0.0,
                0.0,
                false,
                guard.plane_nodes,
                guard.sheen_node,
            )
        } else {
            let sx = guard.tilt_x.as_ref().map(|m| m.sample(at));
            let sy = guard.tilt_y.as_ref().map(|m| m.sample(at));
            let vx = sx.map_or(0.0, |s| s.value.clamp(-1.0, 1.0));
            let vy = sy.map_or(0.0, |s| s.value.clamp(-1.0, 1.0));
            let active = sx.is_some_and(|s| s.active) || sy.is_some_and(|s| s.active);
            guard.current_nx = vx;
            guard.current_ny = vy;
            guard.settled = !active;
            (
                guard.palette,
                vx,
                vy,
                active,
                guard.plane_nodes,
                guard.sheen_node,
            )
        }
    };

    for (idx, maybe_id) in planes.into_iter().enumerate() {
        if let Some(id) = maybe_id
            && tree.contains(id)
        {
            let z = PLANE_DEPTHS_PT[idx];
            let dx = nx * z * DEPTH_SHIFT_FACTOR;
            let dy = ny * z * DEPTH_SHIFT_FACTOR;
            let transform = if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
                Affine::IDENTITY
            } else {
                Affine::new([1.0, 0.0, 0.0, 1.0, dx, dy])
            };
            tree.set_style(id, plane_style(transform))?;
        }
    }

    if let Some(id) = sheen_node
        && tree.contains(id)
    {
        tree.set_style(id, sheen_style(palette, nx, ny))?;
    }

    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn card_style(palette: LuminousPalette) -> Style {
    Style {
        background: palette.plate,
        border_color: palette.border_strong,
        border_radii: CornerRadii::uniform(14.0),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Relative,
            flex_direction: FlexDirection::Column,
            align_items: Alignment::Start,
            justify_content: ContentAlignment::SpaceBetween,
            row_gap: Length::Points(10.0),
            min_height: Length::Points(168.0),
            border_width: Edges::all(1.0),
            padding: Edges::all(Length::Points(20.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn plane_style(transform: Affine) -> Style {
    Style {
        transform,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            align_items: Alignment::Center,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn sheen_style(palette: LuminousPalette, nx: f64, ny: f64) -> Style {
    let center = (0.5 + nx * 0.28 + ny * 0.14).clamp(0.15, 0.85);
    let low = (center - 0.16).max(0.0);
    let high = (center + 0.16).min(1.0);
    let peak_alpha = if nx.abs() + ny.abs() < 0.01 {
        0.04
    } else {
        0.16
    };
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        background_gradient: Some(BackgroundGradient::Linear {
            angle_deg: 135.0,
            stops: vec![
                GradientStop {
                    position: 0.0,
                    color: with_alpha(palette.incandescent, 0.0),
                },
                GradientStop {
                    position: low,
                    color: with_alpha(palette.incandescent, 0.0),
                },
                GradientStop {
                    position: center,
                    color: with_alpha(palette.incandescent, peak_alpha),
                },
                GradientStop {
                    position: high,
                    color: with_alpha(palette.incandescent, 0.0),
                },
                GradientStop {
                    position: 1.0,
                    color: with_alpha(palette.incandescent, 0.0),
                },
            ],
        }),
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges::all(Length::Points(0.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
