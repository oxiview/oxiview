//! Top-most Scene overlay painter for the inspector box-model highlight and label.

use super::{InspectHighlight, compute_box_model};
use crate::ui::{UiError, UiTree};
use oxiview_base::{Affine, Color, CornerRadii, Point, Rect};
use oxiview_scene::{Brush, FillRule, NodeId as SceneNodeId, NodeKind, Primitive, Scene};
use oxiview_text::{GlyphDraw, TextStyle};

const MARGIN_FILL_SRGB: [f32; 4] = [0.96, 0.65, 0.30, 0.28];
const BORDER_FILL_SRGB: [f32; 4] = [0.95, 0.80, 0.35, 0.36];
const PADDING_FILL_SRGB: [f32; 4] = [0.45, 0.78, 0.50, 0.32];
const CONTENT_FILL_SRGB: [f32; 4] = [0.32, 0.60, 0.96, 0.30];
const OUTLINE_STROKE_SRGB: [f32; 4] = [0.24, 0.52, 0.95, 0.92];
const LABEL_BG_SRGB: [f32; 4] = [0.10, 0.11, 0.14, 0.92];
const LABEL_BORDER_SRGB: [f32; 4] = [0.28, 0.31, 0.38, 0.90];
const LABEL_TEXT_SRGB: [f32; 4] = [0.98, 0.98, 0.99, 1.0];
const LABEL_PAD_X: f64 = 6.0;
const LABEL_PAD_Y: f64 = 3.0;
const LABEL_GAP: f64 = 4.0;
const LABEL_FONT_SIZE: f64 = 11.0;

impl UiTree {
    /// Appends the top-most inspector highlight group under `root`, if a live visible
    /// node is currently highlighted. Returns `Ok(None)` when no highlight is active
    /// or the target node is stale or suppressed.
    pub(in crate::ui) fn paint_inspector_highlight(
        &self,
        scene: &mut Scene,
        root: SceneNodeId,
        scale: f64,
    ) -> Result<Option<SceneNodeId>, UiError> {
        let Some(highlight) = &self.visual.inspector_highlight else {
            return Ok(None);
        };
        let Ok(node) = self.node(highlight.node) else {
            return Ok(None);
        };
        if self.suppressed(highlight.node).unwrap_or(true) {
            return Ok(None);
        }
        let bounds = self.bounds(highlight.node)?;
        let box_model = compute_box_model(bounds, node.layout);
        let padding_rect = box_model.padding_rect(bounds);
        let margin_rect = box_model.margin_rect(bounds);

        let mut primitives = Vec::with_capacity(16);
        if highlight.show_margin {
            push_frame_bands(
                &mut primitives,
                margin_rect,
                bounds,
                Color::from_srgb(MARGIN_FILL_SRGB),
            );
        }
        push_frame_bands(
            &mut primitives,
            bounds,
            padding_rect,
            Color::from_srgb(BORDER_FILL_SRGB),
        );
        if highlight.show_padding {
            push_frame_bands(
                &mut primitives,
                padding_rect,
                box_model.content,
                Color::from_srgb(PADDING_FILL_SRGB),
            );
        }
        if has_area(box_model.content) {
            primitives.push(Primitive::Fill(
                box_model.content,
                CornerRadii::default(),
                Brush::Solid(Color::from_srgb(CONTENT_FILL_SRGB)),
            ));
        }
        if has_area(bounds) {
            primitives.push(Primitive::Stroke(
                bounds,
                CornerRadii::default(),
                1.0,
                Brush::Solid(Color::from_srgb(OUTLINE_STROKE_SRGB)),
            ));
        }

        let anchor = if highlight.show_margin {
            margin_rect
        } else {
            bounds
        };
        let label = self.highlight_label(highlight, bounds);
        self.push_highlight_label(&mut primitives, anchor, &label, scale);

        let index = scene.children(Some(root))?.len();
        let group = scene.insert(Some(root), index, NodeKind::Transform(Affine::IDENTITY))?;
        for (draw_index, primitive) in primitives.into_iter().enumerate() {
            scene.insert(Some(group), draw_index, NodeKind::Draw(primitive))?;
        }
        Ok(Some(group))
    }

    fn highlight_label(&self, highlight: &InspectHighlight, bounds: Rect) -> String {
        if let Some(custom) = &highlight.label {
            return custom.clone();
        }
        let name = self
            .node_debug_name(highlight.node)
            .or_else(|| {
                self.arena
                    .semantics
                    .get(highlight.node.slot)
                    .map(|semantics| semantics.role.as_str().to_owned())
            })
            .unwrap_or_else(|| {
                self.node(highlight.node)
                    .map_or("node", |node| self.node_kind(node).as_str())
                    .to_owned()
            });
        let size = bounds.size();
        format!("{name} {:.0}x{:.0}", size.width(), size.height())
    }

    fn push_highlight_label(
        &self,
        primitives: &mut Vec<Primitive>,
        anchor: Rect,
        text: &str,
        scale: f64,
    ) {
        let style = TextStyle {
            font_size: LABEL_FONT_SIZE,
            color: Color::from_srgb(LABEL_TEXT_SRGB),
            tabular_nums: true,
            ..TextStyle::default()
        };
        let system = self.text_system();
        let layout = system
            .try_borrow_mut()
            .ok()
            .and_then(|mut ts| ts.layout(text, &style, None).ok());
        let text_size = layout.as_ref().map_or_else(
            || oxiview_base::Size::new((text.len() as f64) * 6.5, LABEL_FONT_SIZE * 1.3),
            |laid| laid.size(),
        );
        let pill_w = text_size.width().max(12.0) + LABEL_PAD_X * 2.0;
        let pill_h = text_size.height().max(LABEL_FONT_SIZE) + LABEL_PAD_Y * 2.0;
        let pill_origin = place_label_pill(anchor, pill_w, pill_h, self.spatial.viewport);
        let pill = Rect::from_origin_size(pill_origin, oxiview_base::Size::new(pill_w, pill_h));
        let radii = CornerRadii::uniform(4.0);
        primitives.push(Primitive::Fill(
            pill,
            radii,
            Brush::Solid(Color::from_srgb(LABEL_BG_SRGB)),
        ));
        primitives.push(Primitive::Stroke(
            pill,
            radii,
            1.0,
            Brush::Solid(Color::from_srgb(LABEL_BORDER_SRGB)),
        ));

        if let Some(laid) = layout
            && let Ok(mut ts) = system.try_borrow_mut()
        {
            let text_origin =
                Point::new(pill_origin.x() + LABEL_PAD_X, pill_origin.y() + LABEL_PAD_Y);
            let transform = Affine::new([scale, 0.0, 0.0, scale, 0.0, 0.0]);
            if let Ok(draws) = ts.glyph_draws(&laid, text_origin, transform) {
                for draw in draws {
                    match draw {
                        GlyphDraw::Vector(glyph) => primitives.push(Primitive::Glyph(glyph)),
                        GlyphDraw::Image(glyph) => {
                            primitives.push(Primitive::Image(glyph.rect, glyph.image));
                        }
                        GlyphDraw::Path(path, color) => {
                            primitives.push(Primitive::FillPath(
                                path,
                                FillRule::NonZero,
                                Brush::Solid(color),
                            ));
                        }
                    }
                }
            }
        }
    }
}

fn push_frame_bands(primitives: &mut Vec<Primitive>, outer: Rect, inner: Rect, color: Color) {
    let [ox0, oy0, ox1, oy1] = outer.edges();
    let [ix0, iy0, ix1, iy1] = inner.edges();
    let bands = [
        Rect::new(ox0, oy0, ox1, iy0.max(oy0)),
        Rect::new(ox0, iy1.min(oy1), ox1, oy1),
        Rect::new(ox0, iy0.max(oy0), ix0.max(ox0), iy1.min(oy1)),
        Rect::new(ix1.min(ox1), iy0.max(oy0), ox1, iy1.min(oy1)),
    ];
    for band in bands {
        if has_area(band) {
            primitives.push(Primitive::Fill(
                band,
                CornerRadii::default(),
                Brush::Solid(color),
            ));
        }
    }
}

fn has_area(rect: Rect) -> bool {
    let size = rect.size();
    size.width() > 0.0 && size.height() > 0.0
}

fn place_label_pill(anchor: Rect, pill_w: f64, pill_h: f64, viewport: oxiview_base::Size) -> Point {
    let [ax0, ay0, _, ay1] = anchor.edges();
    let preferred_y = if ay0 >= pill_h + LABEL_GAP {
        ay0 - pill_h - LABEL_GAP
    } else if ay1 + LABEL_GAP + pill_h <= viewport.height() {
        ay1 + LABEL_GAP
    } else {
        LABEL_GAP
    };
    let max_x = (viewport.width() - pill_w).max(0.0);
    let max_y = (viewport.height() - pill_h).max(0.0);
    let x = if ax0.is_finite() {
        ax0.clamp(0.0, max_x)
    } else {
        0.0
    };
    let y = if preferred_y.is_finite() {
        preferred_y.clamp(0.0, max_y)
    } else {
        0.0
    };
    Point::new(x, y)
}
