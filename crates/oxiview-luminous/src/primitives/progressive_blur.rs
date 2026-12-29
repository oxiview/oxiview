//! 22-row monospace render-pass log inside [`LuminousScrollArea`] overlaid with 4 stacked
//! `Primitive::MaskedBackdropBlur` bands (`σ = 1.5, 4.0, 9.0, 16.0pt`) along top & bottom
//! `48pt` zones, with a live comparison toggle against legacy dark linear fades.

use crate::LuminousLanguage;
use crate::controls::{ButtonVariant, LuminousButton, LuminousScrollArea};
use crate::oklch::with_alpha;
use crate::palette::{LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, Point, Rect, Size};
use oxiview_core::{
    AnimationStatus, NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text,
};
use oxiview_scene::{Brush, ColorStop, Primitive};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position,
    Style,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const EDGE_ZONE_HEIGHT: f64 = 48.0;
const BLUR_SIGMAS: [f64; 4] = [1.5, 4.0, 9.0, 16.0];
const AUTO_SCROLL_SPEED_PT_PER_SEC: f64 = 24.0;

const RENDER_PASS_ROWS: [(&str, &str, u32); 22] = [
    ("0x01A0", "scene_encode_strip", 118),
    ("0x01A1", "path_flatten_coarse", 184),
    ("0x01A2", "tile_binning_radix", 242),
    ("0x01A3", "glyph_atlas_resolve", 164),
    ("0x01A4", "backdrop_blur_sigma_1_5", 132),
    ("0x01A5", "backdrop_blur_sigma_4_0", 198),
    ("0x01A6", "backdrop_blur_sigma_9_0", 312),
    ("0x01A7", "backdrop_blur_sigma_16_0", 418),
    ("0x01A8", "comet_trim_stroke_tail", 96),
    ("0x01A9", "comet_trim_stroke_body", 88),
    ("0x01AA", "comet_trim_stroke_core", 64),
    ("0x01AB", "halation_orb_blur_pass", 142),
    ("0x01AC", "prism_sweep_screen_blend", 226),
    ("0x01AD", "aurora_fbm4_oklch_lut", 274),
    ("0x01AE", "scroll_alpha_mask_top", 108),
    ("0x01AF", "scroll_alpha_mask_bot", 104),
    ("0x01B0", "dag_cubic_bezier_wires", 156),
    ("0x01B1", "loupe_reference_blit", 92),
    ("0x01B2", "telemetry_lttb_spline", 214),
    ("0x01B3", "spring_oscilloscope_trace", 128),
    ("0x01B4", "swapchain_srgb_encode", 148),
    ("0x01B5", "present_vsync_commit", 76),
];

/// Edge fading technique used along the top and bottom `48pt` zones of [`ProgressiveBlurScroll`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BlurEdgeMode {
    /// Four stacked `Primitive::MaskedBackdropBlur` bands (`σ = 1.5, 4.0, 9.0, 16.0pt`).
    #[default]
    OpticalProgressive,
    /// Legacy solid-color linear alpha fade for side-by-side comparison.
    LegacyDarkFade,
}

struct BlurScrollInner {
    palette: LuminousPalette,
    edge_mode: BlurEdgeMode,
    auto_scroll: bool,
    scroll_area: LuminousScrollArea,
    root_node: Option<NodeId>,
    stage_node: Option<NodeId>,
    top_overlay_node: Option<NodeId>,
    bottom_overlay_node: Option<NodeId>,
    last_tick: Option<Duration>,
    auto_offset_y: f64,
}

/// Handle controlling a mounted [`ProgressiveBlurScroll`].
#[derive(Clone)]
#[must_use]
pub struct ProgressiveBlurHandle {
    inner: Rc<RefCell<BlurScrollInner>>,
}

impl ProgressiveBlurHandle {
    /// Switches between [`BlurEdgeMode::OpticalProgressive`] and [`BlurEdgeMode::LegacyDarkFade`].
    ///
    /// # Errors
    /// Returns a tree error if updating overlay primitives fails.
    pub fn set_edge_mode(&self, tree: &mut UiTree, mode: BlurEdgeMode) -> Result<(), UiError> {
        let (palette, stage_node, top_node, bot_node) = {
            let mut guard = self
                .inner
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.edge_mode = mode;
            (
                guard.palette,
                guard.stage_node,
                guard.top_overlay_node,
                guard.bottom_overlay_node,
            )
        };
        paint_edge_overlays(tree, palette, mode, stage_node, top_node, bot_node)
    }

    /// Returns the active [`BlurEdgeMode`].
    #[must_use]
    pub fn edge_mode(&self) -> BlurEdgeMode {
        self.inner.borrow().edge_mode
    }

    /// Enables or disables continuous auto-scrolling (`0.0 FPS` when `false`).
    ///
    /// # Errors
    /// Returns a tree error if waking the animation driver fails.
    pub fn set_auto_scroll(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        let root = {
            let mut guard = self
                .inner
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            guard.auto_scroll = enabled;
            if !enabled {
                guard.last_tick = None;
            }
            guard.root_node
        };
        if let Some(root_id) = root
            && tree.contains(root_id)
        {
            tree.wake_animation_driver(root_id)?;
        }
        Ok(())
    }

    /// Returns whether auto-scroll streaming is currently active.
    #[must_use]
    pub fn is_auto_scrolling(&self) -> bool {
        self.inner.borrow().auto_scroll
    }

    /// Returns the mounted top `48pt` blur overlay node identity, if mounted.
    #[must_use]
    pub fn top_overlay_node(&self) -> Option<NodeId> {
        self.inner.borrow().top_overlay_node
    }

    /// Returns the mounted bottom `48pt` blur overlay node identity, if mounted.
    #[must_use]
    pub fn bottom_overlay_node(&self) -> Option<NodeId> {
        self.inner.borrow().bottom_overlay_node
    }

    /// Returns the number of monospace render-pass log rows (`22`).
    #[must_use]
    pub const fn row_count(&self) -> usize {
        RENDER_PASS_ROWS.len()
    }
}

/// Dense 22-row monospace render-pass log inside [`LuminousScrollArea`] with 4-band
/// [`Primitive::MaskedBackdropBlur`] top/bottom optical progressive blur edges and live toggles.
#[must_use]
pub struct ProgressiveBlurScroll {
    lang: LuminousLanguage,
    inner: Rc<RefCell<BlurScrollInner>>,
}

impl ProgressiveBlurScroll {
    /// Creates a new [`ProgressiveBlurScroll`] in [`BlurEdgeMode::OpticalProgressive`] with
    /// auto-scroll paused (`0.0 FPS` at rest).
    pub fn new(palette: LuminousPalette) -> Self {
        Self {
            lang: LuminousLanguage::default(),
            inner: Rc::new(RefCell::new(BlurScrollInner {
                palette,
                edge_mode: BlurEdgeMode::OpticalProgressive,
                auto_scroll: false,
                scroll_area: LuminousScrollArea::new(palette),
                root_node: None,
                stage_node: None,
                top_overlay_node: None,
                bottom_overlay_node: None,
                last_tick: None,
                auto_offset_y: 0.0,
            })),
        }
    }

    /// Sets the language of the built-in labels and accessibility text.
    pub fn language(mut self, lang: LuminousLanguage) -> Self {
        self.lang = lang;
        self
    }

    /// Returns a cloneable handle for controlling and inspecting the scroll log.
    pub fn handle(&self) -> ProgressiveBlurHandle {
        ProgressiveBlurHandle {
            inner: Rc::clone(&self.inner),
        }
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let lang = self.lang;
        let (palette, scroll_area) = {
            let guard = self.inner.borrow();
            (guard.palette, guard.scroll_area.clone())
        };

        let list_content = build_log_content(palette);
        let top_ref = Rc::clone(&self.inner);
        let top_overlay = node().style(edge_overlay_style(true)).on_mount(move |id| {
            if let Ok(mut guard) = top_ref.try_borrow_mut() {
                guard.top_overlay_node = Some(id);
            }
        });

        let bot_ref = Rc::clone(&self.inner);
        let bottom_overlay = node().style(edge_overlay_style(false)).on_mount(move |id| {
            if let Ok(mut guard) = bot_ref.try_borrow_mut() {
                guard.bottom_overlay_node = Some(id);
            }
        });

        let stage_ref = Rc::clone(&self.inner);
        let layout_ref = Rc::clone(&self.inner);
        let stage = node()
            .style(Style {
                background: palette.well,
                border_color: palette.border_hairline,
                border_radii: CornerRadii::uniform(10.0),
                overflow: Overflow::Clip,
                layout: LayoutStyle {
                    position: Position::Relative,
                    height: Length::Points(240.0),
                    border_width: Edges::all(1.0),
                    flex_direction: FlexDirection::Column,
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .on_mount(move |id| {
                if let Ok(mut guard) = stage_ref.try_borrow_mut() {
                    guard.stage_node = Some(id);
                }
            })
            .on_layout_change(move |tree, id, _| {
                let state = layout_ref.try_borrow().map_err(|_| UiError::HandlerBusy)?;
                paint_edge_overlays(
                    tree,
                    palette,
                    state.edge_mode,
                    Some(id),
                    state.top_overlay_node,
                    state.bottom_overlay_node,
                )
            })
            .child(scroll_area.vertical(lang.text("Render Pass Log", "渲染通道日志"), list_content))
            .child(top_overlay)
            .child(bottom_overlay);

        let controls = build_toolbar(palette, Rc::clone(&self.inner), lang);
        let mount_ref = Rc::clone(&self.inner);
        let driver_ref = Rc::clone(&self.inner);

        node()
            .style(Style {
                background: palette.plate,
                border_color: palette.border_hairline,
                border_radii: CornerRadii::uniform(14.0),
                layout: LayoutStyle {
                    flex_direction: FlexDirection::Column,
                    row_gap: Length::Points(12.0),
                    border_width: Edges::all(1.0),
                    padding: Edges::all(Length::Points(16.0)),
                    ..LayoutStyle::default()
                },
                ..Style::default()
            })
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Progressive Blur Scroll", "滚动渐进模糊"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = mount_ref.try_borrow_mut() {
                    guard.root_node = Some(id);
                }
            })
            .child(controls)
            .child(stage)
            .on_animation_frame(move |tree, _id, at| step_blur_scroll(tree, at, &driver_ref))
    }
}

fn build_toolbar(
    palette: LuminousPalette,
    inner: Rc<RefCell<BlurScrollInner>>,
    lang: LuminousLanguage,
) -> View {
    let optical = ProgressiveBlurHandle { inner };
    let legacy = optical.clone();
    let auto = optical.clone();
    let optical_btn = LuminousButton::new(palette, lang.text("Optical Progressive", "渐进模糊"))
        .variant(ButtonVariant::Secondary)
        .on_activate(move |tree, _| optical.set_edge_mode(tree, BlurEdgeMode::OpticalProgressive))
        .view();
    let legacy_btn = LuminousButton::new(palette, lang.text("Legacy Dark Fade", "传统暗色渐隐"))
        .variant(ButtonVariant::Secondary)
        .on_activate(move |tree, _| legacy.set_edge_mode(tree, BlurEdgeMode::LegacyDarkFade))
        .view();
    let auto_btn = LuminousButton::new(palette, lang.text("Auto-Scroll Stream", "自动滚动"))
        .variant(ButtonVariant::Ghost)
        .on_activate(move |tree, _| auto.set_auto_scroll(tree, !auto.is_auto_scrolling()))
        .view();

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
        .child(optical_btn)
        .child(legacy_btn)
        .child(auto_btn)
}

fn build_log_content(palette: LuminousPalette) -> View {
    let rows: Vec<View> = RENDER_PASS_ROWS
        .iter()
        .map(|&(addr, pass, micros)| build_log_row(palette, addr, pass, micros))
        .collect();

    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                padding: Edges {
                    top: Length::Points(14.0),
                    right: Length::Points(18.0),
                    bottom: Length::Points(14.0),
                    left: Length::Points(14.0),
                },
                row_gap: Length::Points(6.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .children(rows)
}

fn build_log_row(palette: LuminousPalette, addr: &str, pass: &str, micros: u32) -> View {
    let timing_color = if micros >= 300 {
        palette.amber
    } else if micros >= 180 {
        palette.cyan
    } else {
        palette.emerald
    };
    node()
        .style(Style {
            border_color: Color::from_rgba8(0, 0, 0, 0),
            layout: LayoutStyle {
                flex_direction: FlexDirection::Row,
                align_items: Alignment::Center,
                justify_content: ContentAlignment::SpaceBetween,
                column_gap: Length::Points(12.0),
                height: Length::Points(22.0),
                ..LayoutStyle::default()
            },
            ..Style::default()
        })
        .child(text(
            addr,
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_muted),
        ))
        .child(text(
            pass,
            luminous_text_style(LuminousTypeRole::MonoMeta, palette.text_primary),
        ))
        .child(text(
            format!("{micros} µs"),
            luminous_text_style(LuminousTypeRole::MonoMeta, timing_color),
        ))
}

fn step_blur_scroll(
    tree: &mut UiTree,
    at: Duration,
    inner: &Rc<RefCell<BlurScrollInner>>,
) -> Result<AnimationStatus, UiError> {
    let reduced = tree.reduced_motion();
    let (viewport, next_y) = {
        let mut guard = inner.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let Some(root) = guard.root_node else {
            return Ok(AnimationStatus::Settled);
        };
        if !guard.auto_scroll
            || reduced
            || crate::controls::scroll_area::defer_clipped_frame(tree, root)?
        {
            guard.last_tick = None;
            return Ok(AnimationStatus::Settled);
        }
        let dt = guard
            .last_tick
            .map_or(0.0, |prev| at.saturating_sub(prev).as_secs_f64());
        guard.last_tick = Some(at);
        guard.auto_offset_y =
            (guard.auto_offset_y + dt * AUTO_SCROLL_SPEED_PT_PER_SEC).rem_euclid(360.0);
        (guard.scroll_area.viewport().node(), guard.auto_offset_y)
    };
    if let Some(vp_node) = viewport {
        tree.set_scroll_offset(vp_node, Point::new(0.0, next_y))?;
    }
    Ok(AnimationStatus::Active)
}

fn paint_edge_overlays(
    tree: &mut UiTree,
    palette: LuminousPalette,
    mode: BlurEdgeMode,
    stage_node: Option<NodeId>,
    top_node: Option<NodeId>,
    bot_node: Option<NodeId>,
) -> Result<(), UiError> {
    let width = stage_node
        .and_then(|id| tree.bounds(id).ok())
        .map_or(420.0, |r| r.size().width().max(1.0));
    let rect = Rect::from_origin_size(Point::new(0.0, 0.0), Size::new(width, EDGE_ZONE_HEIGHT));

    if let Some(top_id) = top_node
        && tree.contains(top_id)
    {
        tree.set_content(top_id, edge_primitives(palette, mode, rect, true))?;
    }
    if let Some(bot_id) = bot_node
        && tree.contains(bot_id)
    {
        tree.set_content(bot_id, edge_primitives(palette, mode, rect, false))?;
    }
    Ok(())
}

fn edge_primitives(
    palette: LuminousPalette,
    mode: BlurEdgeMode,
    rect: Rect,
    is_top: bool,
) -> Vec<Primitive> {
    let h = rect.size().height();
    let (start, end) = if is_top {
        (Point::new(0.0, 0.0), Point::new(0.0, h))
    } else {
        (Point::new(0.0, h), Point::new(0.0, 0.0))
    };
    match mode {
        BlurEdgeMode::OpticalProgressive => BLUR_SIGMAS
            .iter()
            .enumerate()
            .map(|(idx, &sigma)| {
                let stop_end = 1.0 - (idx as f64) * 0.18;
                let mask = Brush::LinearGradient(
                    start,
                    end,
                    vec![
                        ColorStop {
                            position: 0.0,
                            color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF),
                        },
                        ColorStop {
                            position: stop_end.clamp(0.2, 1.0),
                            color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0x00),
                        },
                    ],
                );
                Primitive::MaskedBackdropBlur {
                    rect,
                    radii: CornerRadii::uniform(0.0),
                    sigma,
                    mask,
                }
            })
            .collect(),
        BlurEdgeMode::LegacyDarkFade => vec![Primitive::Fill(
            rect,
            CornerRadii::uniform(0.0),
            Brush::LinearGradient(
                start,
                end,
                vec![
                    ColorStop {
                        position: 0.0,
                        color: with_alpha(palette.well, 0.96),
                    },
                    ColorStop {
                        position: 1.0,
                        color: with_alpha(palette.well, 0.0),
                    },
                ],
            ),
        )],
    }
}

fn edge_overlay_style(is_top: bool) -> Style {
    Style {
        hit_test: false,
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            position: Position::Absolute,
            height: Length::Points(EDGE_ZONE_HEIGHT),
            inset: Edges {
                top: if is_top {
                    Length::Points(0.0)
                } else {
                    Length::Auto
                },
                bottom: if is_top {
                    Length::Auto
                } else {
                    Length::Points(0.0)
                },
                left: Length::Points(0.0),
                right: Length::Points(12.0),
            },
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}
