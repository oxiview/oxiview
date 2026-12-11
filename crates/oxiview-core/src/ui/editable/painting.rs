//! Editor text, selection, and caret drawing in the retained scene.

use super::{
    EditorAppearance, EditorNode, PreparedGeometry, Rect, UiError, translate_rect, ui_layout_error,
};
use crate::ui::text::{TextScale, TextTransformKey};
use oxiview_base::{Affine, Color, CornerRadii, Point};
use oxiview_scene::{Brush, Clip, FillRule, NodeId, NodeKind, Primitive, Scene};
use oxiview_style::linear::LinearMetrics;
use oxiview_text::GlyphDraw;
use std::{ops::Range, rc::Rc};

pub(in crate::ui) struct EditorDraws {
    clip: NodeId,
    selection: DrawGroup,
    glyphs: DrawGroup,
    underline: DrawGroup,
    caret: NodeId,
    glyph_key: Option<GlyphKey>,
    glyph_transform: TextTransformKey,
    has_bitmap_glyphs: bool,
    selection_key: Option<(DrawKey, Range<usize>, Color)>,
    underline_key: Option<UnderlineKey>,
    caret_key: Option<(Rect, Color)>,
}

#[derive(Clone, Copy, PartialEq)]
struct DrawKey {
    text_revision: u64,
    weight: u16,
    secure: bool,
    origin: Point,
    viewport: Rect,
}

#[derive(PartialEq)]
struct GlyphKey {
    draw: DrawKey,
    color: Color,
    placeholder: Option<Rc<str>>,
    scale_bits: u64,
}

#[derive(PartialEq)]
struct UnderlineKey {
    draw: DrawKey,
    marked: Option<Range<usize>>,
    color: Color,
    width: f64,
    bottom_gap: f64,
}

impl EditorDraws {
    pub(in crate::ui) fn mount(
        scene: &mut Scene,
        parent: NodeId,
        editor: &EditorNode,
        viewport: Rect,
        scale: TextScale,
        muted: Color,
    ) -> Result<Self, UiError> {
        let clip = append(scene, parent, NodeKind::Clip(Clip::Rect(viewport)))?;
        let selection = DrawGroup::mount(scene, clip)?;
        let glyphs = DrawGroup::mount(scene, clip)?;
        let underline = DrawGroup::mount(scene, clip)?;
        let caret = append(scene, clip, NodeKind::Draw(hidden_caret()))?;
        let mut draws = Self {
            clip,
            selection,
            glyphs,
            underline,
            caret,
            glyph_key: None,
            glyph_transform: TextTransformKey::DeviceGrid,
            has_bitmap_glyphs: false,
            selection_key: None,
            underline_key: None,
            caret_key: None,
        };
        draws.update(scene, editor, viewport, scale, muted)?;
        Ok(draws)
    }

    pub(in crate::ui) fn update(
        &mut self,
        scene: &mut Scene,
        editor: &EditorNode,
        viewport: Rect,
        scale: TextScale,
        muted: Color,
    ) -> Result<(), UiError> {
        let geometry = editor.prepare_geometry(viewport)?;
        let model = editor.control.model()?;
        let presentation = model.presentation();
        let focused = model.session().is_some();
        let appearance = editor.appearance();
        let key = DrawKey {
            text_revision: presentation.text_revision,
            weight: appearance.weight,
            secure: editor.control.is_secure(),
            origin: geometry.origin,
            viewport,
        };
        let placeholder = editor.visible_placeholder(&model).cloned();
        let glyph_key = GlyphKey {
            draw: key,
            color: if placeholder.is_some() {
                muted
            } else {
                appearance.color
            },
            placeholder,
            scale_bits: scale.scale.to_bits(),
        };
        self.update_glyphs(scene, editor, &geometry, glyph_key, scale)?;
        let selection_color = match (appearance.decorations, focused) {
            (Some(colors), true) => colors.selection,
            (Some(colors), false) => colors.inactive_selection,
            (None, true) => Color::from_rgba8(76, 136, 252, 120),
            (None, false) => Color::from_rgba8(132, 140, 156, 86),
        };
        let display_selection = geometry.display_range(presentation.selection.range());
        let display_marked = presentation
            .marked
            .map(|range| geometry.display_range(range));
        self.update_selection(scene, &geometry, (key, display_selection, selection_color))?;
        self.update_underline(scene, &geometry, key, display_marked, appearance)?;
        let caret = if focused && presentation.selection.is_empty() && editor.blink.get().visible {
            geometry
                .layout
                .caret_rect(geometry.display_caret(presentation.selection.active))
                .map(|rect| (translate_rect(rect, geometry.origin), appearance.color))
        } else {
            None
        };
        if self.caret_key != caret {
            scene.replace(
                self.caret,
                NodeKind::Draw(caret.map_or_else(hidden_caret, |(rect, color)| fill(rect, color))),
            )?;
            self.caret_key = caret;
        }
        Ok(())
    }

    fn update_glyphs(
        &mut self,
        scene: &mut Scene,
        editor: &EditorNode,
        geometry: &PreparedGeometry,
        glyph_key: GlyphKey,
        scale: TextScale,
    ) -> Result<(), UiError> {
        let viewport = glyph_key.draw.viewport;
        if self
            .glyph_key
            .as_ref()
            .is_none_or(|old| old.draw.viewport != viewport)
        {
            scene.replace(self.clip, NodeKind::Clip(Clip::Rect(viewport)))?;
        }
        let (transform, display_scale) = scale.transform_key();
        let transform_matches = self
            .glyph_transform
            .matches(transform, self.has_bitmap_glyphs);
        if self.glyph_key.as_ref() != Some(&glyph_key) || !transform_matches {
            let mut fonts = editor
                .system
                .try_borrow_mut()
                .map_err(|_| UiError::HandlerBusy)?;
            // The hint has its own unwrapped layout so it cannot affect hit-testing or the caret.
            let hint;
            let (layout, origin, visible) = if let Some(text) = &glyph_key.placeholder {
                hint = fonts
                    .layout_editable(text, &editor.style, None)
                    .map_err(ui_layout_error)?;
                (&hint, viewport.origin(), 0.0..viewport.size().height())
            } else {
                (&geometry.layout, geometry.origin, visible_y(geometry))
            };
            let glyphs = if transform == TextTransformKey::DeviceGrid {
                let s = scale.scale;
                fonts.editable_glyph_draws_with_color(
                    layout,
                    origin,
                    Affine::new([s, 0.0, 0.0, s, 0.0, 0.0]),
                    visible,
                    Some(glyph_key.color),
                )
            } else {
                fonts.editable_vector_glyph_draws_with_color(
                    layout,
                    origin,
                    display_scale,
                    visible,
                    Some(glyph_key.color),
                )
            }
            .map_err(ui_layout_error)?;
            self.has_bitmap_glyphs = glyphs
                .iter()
                .any(|draw| matches!(draw, GlyphDraw::Image(_)));
            self.glyphs.update(
                scene,
                glyphs.into_iter().map(|draw| match draw {
                    GlyphDraw::Image(glyph) => Primitive::Image(glyph.rect, glyph.image),
                    GlyphDraw::Vector(glyph) => Primitive::Glyph(glyph),
                    GlyphDraw::Path(path, color) => {
                        Primitive::FillPath(path, FillRule::NonZero, Brush::Solid(color))
                    }
                }),
            )?;
            self.glyph_key = Some(glyph_key);
            self.glyph_transform = transform;
        }
        Ok(())
    }

    fn update_selection(
        &mut self,
        scene: &mut Scene,
        geometry: &PreparedGeometry,
        selection_key: (DrawKey, Range<usize>, Color),
    ) -> Result<(), UiError> {
        let visible_y = visible_y(geometry);
        let selection_color = selection_key.2;
        if self.selection_key.as_ref() != Some(&selection_key) {
            let selection = geometry
                .layout
                .visible_selection_rects(selection_key.1.clone(), visible_y);
            self.selection.update(
                scene,
                selection
                    .into_iter()
                    .map(|rect| fill(translate_rect(rect, geometry.origin), selection_color)),
            )?;
            self.selection_key = Some(selection_key);
        }
        Ok(())
    }

    fn update_underline(
        &mut self,
        scene: &mut Scene,
        geometry: &PreparedGeometry,
        key: DrawKey,
        marked: Option<Range<usize>>,
        appearance: EditorAppearance,
    ) -> Result<(), UiError> {
        let visible_y = visible_y(geometry);
        let (color, width, bottom_gap) =
            appearance
                .decorations
                .map_or((appearance.color, 1.0, 1.0), |colors| {
                    (
                        colors.ime_underline,
                        LinearMetrics::IME_UNDERLINE_WIDTH,
                        0.0,
                    )
                });
        let underline_key = UnderlineKey {
            draw: key,
            marked,
            color,
            width,
            bottom_gap,
        };
        if self.underline_key.as_ref() != Some(&underline_key) {
            let underline = underline_key
                .marked
                .as_ref()
                .map_or_else(Vec::new, |range| {
                    geometry
                        .layout
                        .visible_selection_rects(range.clone(), visible_y)
                });
            self.underline.update(
                scene,
                underline.into_iter().map(|rect| {
                    let [x0, y0, x1, y1] = translate_rect(rect, geometry.origin).edges();
                    fill(
                        Rect::new(
                            x0,
                            (y1 - bottom_gap - width).max(y0),
                            x1,
                            (y1 - bottom_gap).max(y0),
                        ),
                        color,
                    )
                }),
            )?;
            self.underline_key = Some(underline_key);
        }
        Ok(())
    }
}

fn visible_y(geometry: &PreparedGeometry) -> Range<f64> {
    let [_, top, _, bottom] = geometry.viewport.edges();
    top - geometry.origin.y()..bottom - geometry.origin.y()
}

struct DrawGroup {
    root: NodeId,
    draws: Vec<NodeId>,
}

impl DrawGroup {
    fn mount(scene: &mut Scene, parent: NodeId) -> Result<Self, UiError> {
        Ok(Self {
            root: append(scene, parent, NodeKind::Transform(Affine::IDENTITY))?,
            draws: Vec::new(),
        })
    }

    fn update(
        &mut self,
        scene: &mut Scene,
        primitives: impl Iterator<Item = Primitive>,
    ) -> Result<(), UiError> {
        let mut count = 0;
        for (index, primitive) in primitives.enumerate() {
            let kind = NodeKind::Draw(primitive);
            if let Some(&draw) = self.draws.get(index) {
                scene.replace(draw, kind)?;
            } else {
                self.draws.push(scene.insert(Some(self.root), index, kind)?);
            }
            count += 1;
        }
        for draw in self.draws.drain(count..).rev() {
            scene.remove(draw)?;
        }
        Ok(())
    }
}

fn fill(rect: Rect, color: Color) -> Primitive {
    Primitive::Fill(rect, CornerRadii::default(), Brush::Solid(color))
}

fn hidden_caret() -> Primitive {
    fill(Rect::default(), Color::from_rgba8(0, 0, 0, 0))
}

fn append(scene: &mut Scene, parent: NodeId, kind: NodeKind) -> Result<NodeId, UiError> {
    Ok(scene.insert(Some(parent), scene.children(Some(parent))?.len(), kind)?)
}
