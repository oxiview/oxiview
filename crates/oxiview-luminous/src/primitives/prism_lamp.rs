//! Deep obsidian volumetric prism lamp header ([`PrismLampHeader`]) with a `2pt`
//! incandescent emitter slit, dual opposing `Brush::SweepGradient` cones in `BlendMode::Screen`
//! (`LayerBlur(22.0)`), damped horizontal pointer spring steering, and color-temperature controls.

use crate::LuminousLanguage;
use crate::controls::{ButtonVariant, LuminousButton};
use crate::oklch::with_alpha;
use crate::palette::{
    LuminousAppearance, LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style,
};
use oxiview_base::{Color, CornerRadii, Point, Rect, Size};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, PointerEventKind, SemanticRole, UiError, UiTree, View,
    node, text,
};
use oxiview_scene::{Brush, ColorStop, Primitive};
use oxiview_style::{
    Alignment, BlendMode, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow,
    Position, Style,
    motion::{Easing, Motion, MotionSpec},
};
use std::{cell::RefCell, f64::consts::PI, rc::Rc, time::Duration};

const MIN_STEER_RATIO: f64 = 0.24;
const MAX_STEER_RATIO: f64 = 0.76;
const DEFAULT_STEER_RATIO: f64 = 0.50;
const CONE_BLUR_SIGMA: f64 = 22.0;
const EMITTER_Y: f64 = 24.0;
const STAGE_HEIGHT: f64 = 188.0;

/// Color temperature preset for [`PrismLampHeader`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LampTemperature {
    /// Cool 6500K cyan-white dispersion.
    #[default]
    Cyan6500K,
    /// Studio 5400K iris-indigo dispersion.
    Iris5400K,
    /// Technical 5000K emerald-mint dispersion.
    Emerald5000K,
}

impl LampTemperature {
    /// Resolves the primary optical accent color for this temperature.
    #[must_use]
    pub const fn accent_color(self, palette: LuminousPalette) -> Color {
        match self {
            Self::Cyan6500K => palette.cyan,
            Self::Iris5400K => palette.iris,
            Self::Emerald5000K => palette.emerald,
        }
    }
}

struct LampInner {
    palette: LuminousPalette,
    temperature: LampTemperature,
    x_motion: Option<Motion>,
    steer_ratio: f64,
    settled: bool,
    root_node: Option<NodeId>,
    stage_node: Option<NodeId>,
    cones_node: Option<NodeId>,
    slit_node: Option<NodeId>,
}

/// Handle controlling a mounted [`PrismLampHeader`].
#[derive(Clone)]
#[must_use]
pub struct PrismLampHandle {
    inner: Rc<RefCell<LampInner>>,
}

impl PrismLampHandle {
    /// Switches the lamp color temperature and immediately repaints the emitter and cones.
    ///
    /// # Errors
    /// Returns a tree error if repainting the optical layers fails.
    pub fn set_temperature(
        &self,
        tree: &mut UiTree,
        temperature: LampTemperature,
    ) -> Result<(), UiError> {
        let frame = {
            let mut guard = self
                .inner
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.temperature = temperature;
            LampPaintFrame {
                palette: guard.palette,
                temperature,
                ratio: guard.steer_ratio,
                stage_node: guard.stage_node,
                cones_node: guard.cones_node,
                slit_node: guard.slit_node,
            }
        };
        paint_lamp_layers(tree, frame)
    }

    /// Returns the active [`LampTemperature`].
    #[must_use]
    pub fn temperature(&self) -> LampTemperature {
        self.inner.borrow().temperature
    }

    /// Returns the current spring-steered horizontal emitter ratio (`0.24..=0.76`).
    #[must_use]
    pub fn steer_ratio(&self) -> f64 {
        self.inner.borrow().steer_ratio
    }

    /// Returns whether the horizontal pointer spring has settled (`0.0 FPS`).
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.inner.borrow().settled
    }

    /// Returns the mounted volumetric stage node identity, if mounted.
    #[must_use]
    pub fn stage_node(&self) -> Option<NodeId> {
        self.inner.borrow().stage_node
    }
}

/// Volumetric `#07080C` prism lamp stage with a `2pt` incandescent horizontal emitter slit,
/// dual opposing `Brush::SweepGradient` cones in `BlendMode::Screen` (`LayerBlur(22.0)`),
/// pointer-steered horizontal spring (`24%..76%`), and 3 color-temperature controls.
#[must_use]
pub struct PrismLampHeader {
    lang: LuminousLanguage,
    inner: Rc<RefCell<LampInner>>,
}

impl PrismLampHeader {
    /// Creates a new [`PrismLampHeader`] centered at `50%` in [`LampTemperature::Cyan6500K`].
    pub fn new(palette: LuminousPalette) -> Self {
        Self {
            lang: LuminousLanguage::default(),
            inner: Rc::new(RefCell::new(LampInner {
                palette,
                temperature: LampTemperature::Cyan6500K,
                x_motion: Motion::new(DEFAULT_STEER_RATIO).ok(),
                steer_ratio: DEFAULT_STEER_RATIO,
                settled: true,
                root_node: None,
                stage_node: None,
                cones_node: None,
                slit_node: None,
            })),
        }
    }

    /// Sets the language of the built-in labels and accessibility text.
    pub fn language(mut self, lang: LuminousLanguage) -> Self {
        self.lang = lang;
        self
    }

    /// Returns a cloneable handle for controlling and inspecting the lamp header.
    pub fn handle(&self) -> PrismLampHandle {
        PrismLampHandle {
            inner: Rc::clone(&self.inner),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let lang = self.lang;
        let palette = self.inner.borrow().palette;
        let root_ref = Rc::clone(&self.inner);
        let driver_ref = Rc::clone(&self.inner);
        let stage = build_lamp_stage(palette, self.inner, lang);

        node()
            .style(Style {
                border_color: Color::from_rgba8(0, 0, 0, 0),
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Prism Lamp Header", "棱镜灯标题"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = root_ref.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .child(stage)
            .on_animation_frame(crate::controls::scroll_area::visible_frames(
                move |tree, _id, at| step_lamp_driver(tree, at, &driver_ref),
            ))
    }
}

fn build_lamp_stage(
    palette: LuminousPalette,
    inner: Rc<RefCell<LampInner>>,
    lang: LuminousLanguage,
) -> View {
    let cones_ref = Rc::clone(&inner);
    let slit_ref = Rc::clone(&inner);
    let stage_ref = Rc::clone(&inner);
    let pointer_ref = Rc::clone(&inner);

    let cones_layer = node()
        .style(Style {
            hit_test: false,
            blur: CONE_BLUR_SIGMA,
            blend_mode: BlendMode::Screen,
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges::all(Length::Points(0.0)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .on_mount(move |id| {
            if let Ok(mut guard) = cones_ref.try_borrow_mut() {
                guard.cones_node = Some(id);
            }
        });

    let slit_layer = node()
        .style(Style {
            hit_test: false,
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                position: Position::Absolute,
                inset: Edges::all(Length::Points(0.0)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .on_mount(move |id| {
            if let Ok(mut guard) = slit_ref.try_borrow_mut() {
                guard.slit_node = Some(id);
            }
        });

    let heading = node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::End,
                flex_grow: 1.0,
                row_gap: Length::Points(10.0),
                padding: Edges::all(Length::Points(20.0)),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            lang.text("oxiview Optical Pack", "oxiview 光学组件包"),
            luminous_text_style(LuminousTypeRole::SectionTitle, palette.text_primary),
        ))
        .child(build_temperature_controls(palette, inner, lang));

    node()
        .style(stage_style(palette))
        .on_mount(move |id| {
            if let Ok(mut guard) = stage_ref.try_borrow_mut() {
                guard.stage_node = Some(id);
            }
        })
        .on_pointer(move |event, tree, commands| {
            handle_lamp_pointer(event, tree, commands, &pointer_ref);
        })
        .child(cones_layer)
        .child(slit_layer)
        .child(heading)
}

fn handle_lamp_pointer(
    event: &oxiview_core::UiPointerEvent,
    tree: &UiTree,
    commands: &mut oxiview_core::UiCommands,
    inner: &Rc<RefCell<LampInner>>,
) {
    let Ok(mut guard) = inner.try_borrow_mut() else {
        return;
    };
    let target_root = guard.root_node;
    let spec = if tree.reduced_motion() {
        MotionSpec::Timed {
            duration: Duration::ZERO,
            easing: Easing::Linear,
        }
    } else {
        MotionSpec::Spring(LuminousSprings::PARALLAX_TILT)
    };
    match event.kind {
        PointerEventKind::Enter | PointerEventKind::Move => {
            if let Ok(bounds) = tree.bounds(event.current_target)
                && bounds.size().width() > 1.0
            {
                let raw = event.local_position.x() / bounds.size().width();
                let clamped = raw.clamp(MIN_STEER_RATIO, MAX_STEER_RATIO);
                if let Some(m) = &mut guard.x_motion {
                    let _ = m.retarget(clamped, spec, event.timestamp);
                }
                guard.settled = false;
                if let Some(root_id) = target_root {
                    crate::pointer::wake(tree, commands, root_id);
                }
            }
        }
        PointerEventKind::Leave | PointerEventKind::Cancel => {
            if let Some(m) = &mut guard.x_motion {
                let _ = m.retarget(DEFAULT_STEER_RATIO, spec, event.timestamp);
            }
            guard.settled = false;
            if let Some(root_id) = target_root {
                crate::pointer::wake(tree, commands, root_id);
            }
        }
        PointerEventKind::Down | PointerEventKind::Up => {}
    }
}

fn build_temperature_controls(
    palette: LuminousPalette,
    inner: Rc<RefCell<LampInner>>,
    lang: LuminousLanguage,
) -> View {
    let presets = [
        (
            LampTemperature::Cyan6500K,
            lang.text("6500K Cyan", "6500K 青色"),
        ),
        (
            LampTemperature::Iris5400K,
            lang.text("5400K Iris", "5400K 鸢尾紫"),
        ),
        (
            LampTemperature::Emerald5000K,
            lang.text("5000K Emerald", "5000K 翠绿"),
        ),
    ];
    let buttons: Vec<View> = presets
        .into_iter()
        .map(|(temp, label)| {
            let handle = PrismLampHandle {
                inner: Rc::clone(&inner),
            };
            LuminousButton::new(palette, label)
                .variant(ButtonVariant::Secondary)
                .on_activate(move |tree, _| handle.set_temperature(tree, temp))
                .view()
        })
        .collect();

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                column_gap: Length::Points(8.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .children(buttons)
}

struct LampPaintFrame {
    palette: LuminousPalette,
    temperature: LampTemperature,
    ratio: f64,
    stage_node: Option<NodeId>,
    cones_node: Option<NodeId>,
    slit_node: Option<NodeId>,
}

fn step_lamp_driver(
    tree: &mut UiTree,
    at: Duration,
    inner: &Rc<RefCell<LampInner>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (frame, active) = {
        let mut guard = inner.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let sample = guard.x_motion.as_ref().map(|m| m.sample(at));
        let ratio = if reduced {
            DEFAULT_STEER_RATIO
        } else {
            sample.map_or(DEFAULT_STEER_RATIO, |s| {
                s.value.clamp(MIN_STEER_RATIO, MAX_STEER_RATIO)
            })
        };
        let active = !reduced && sample.is_some_and(|s| s.active);
        guard.steer_ratio = ratio;
        guard.settled = !active;
        let frame = LampPaintFrame {
            palette: guard.palette,
            temperature: guard.temperature,
            ratio,
            stage_node: guard.stage_node,
            cones_node: guard.cones_node,
            slit_node: guard.slit_node,
        };
        (frame, active)
    };

    paint_lamp_layers(tree, frame)?;
    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn paint_lamp_layers(tree: &mut UiTree, frame: LampPaintFrame) -> Result<(), UiError> {
    let size = frame
        .stage_node
        .and_then(|id| tree.bounds(id).ok())
        .map_or(Size::new(560.0, STAGE_HEIGHT), |r| r.size());
    let w = size.width().max(1.0);
    let h = size.height().max(1.0);
    let emitter_x = w * frame.ratio.clamp(MIN_STEER_RATIO, MAX_STEER_RATIO);
    let accent = frame.temperature.accent_color(frame.palette);

    if let Some(cones_id) = frame.cones_node
        && tree.contains(cones_id)
    {
        tree.set_content(cones_id, build_cone_primitives(w, h, emitter_x, accent))?;
    }
    if let Some(slit_id) = frame.slit_node
        && tree.contains(slit_id)
    {
        tree.set_content(slit_id, vec![build_slit_primitive(w, emitter_x, accent)])?;
    }
    Ok(())
}

fn build_cone_primitives(w: f64, h: f64, emitter_x: f64, accent: Color) -> Vec<Primitive> {
    let center = Point::new(emitter_x, EMITTER_Y);
    let left_rect = Rect::from_origin_size(
        Point::new(0.0, EMITTER_Y),
        Size::new(emitter_x, h - EMITTER_Y),
    );
    let right_rect = Rect::from_origin_size(
        Point::new(emitter_x, EMITTER_Y),
        Size::new((w - emitter_x).max(1.0), h - EMITTER_Y),
    );
    let left_cone = Brush::SweepGradient {
        center,
        start_angle: PI * 0.5,
        end_angle: PI,
        stops: vec![
            ColorStop {
                position: 0.0,
                color: with_alpha(accent, 0.52),
            },
            ColorStop {
                position: 0.45,
                color: with_alpha(accent, 0.18),
            },
            ColorStop {
                position: 1.0,
                color: with_alpha(accent, 0.0),
            },
        ],
    };
    let right_cone = Brush::SweepGradient {
        center,
        start_angle: 0.0,
        end_angle: PI * 0.5,
        stops: vec![
            ColorStop {
                position: 0.0,
                color: with_alpha(accent, 0.0),
            },
            ColorStop {
                position: 0.55,
                color: with_alpha(accent, 0.18),
            },
            ColorStop {
                position: 1.0,
                color: with_alpha(accent, 0.52),
            },
        ],
    };
    vec![
        Primitive::Fill(left_rect, CornerRadii::uniform(0.0), left_cone),
        Primitive::Fill(right_rect, CornerRadii::uniform(0.0), right_cone),
    ]
}

fn build_slit_primitive(w: f64, emitter_x: f64, accent: Color) -> Primitive {
    let slit_w = (w * 0.42).clamp(120.0, 280.0);
    let sx0 = (emitter_x - slit_w * 0.5).clamp(8.0, (w - slit_w - 8.0).max(8.0));
    let slit_rect =
        Rect::from_origin_size(Point::new(sx0, EMITTER_Y - 1.0), Size::new(slit_w, 2.0));
    let slit_brush = Brush::LinearGradient(
        Point::new(sx0, EMITTER_Y),
        Point::new(sx0 + slit_w, EMITTER_Y),
        vec![
            ColorStop {
                position: 0.0,
                color: with_alpha(accent, 0.0),
            },
            ColorStop {
                position: 0.25,
                color: accent,
            },
            ColorStop {
                position: 0.50,
                color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF),
            },
            ColorStop {
                position: 0.75,
                color: accent,
            },
            ColorStop {
                position: 1.0,
                color: with_alpha(accent, 0.0),
            },
        ],
    );
    Primitive::Fill(slit_rect, CornerRadii::uniform(1.0), slit_brush)
}

fn stage_surface_color(palette: LuminousPalette) -> Color {
    match palette.appearance {
        LuminousAppearance::ObsidianDark => Color::from_rgba8(0x07, 0x08, 0x0C, 0xFF),
        LuminousAppearance::PorcelainLight => palette.obsidian_core,
    }
}

fn stage_style(palette: LuminousPalette) -> Style {
    Style {
        background: stage_surface_color(palette),
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(16.0),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            position: Position::Relative,
            height: Length::Points(STAGE_HEIGHT),
            border_width: Edges::all(1.0),
            flex_direction: FlexDirection::Column,
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
