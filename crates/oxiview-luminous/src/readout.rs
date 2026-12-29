//! Fixed-width readout values change the glyphs painted in a cell without
//! invalidating layout for every frame of the surrounding workbench.

use crate::palette::{LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, Point};
use oxiview_core::{NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node};
use oxiview_scene::{Brush, FillRule, Primitive};
use oxiview_style::{Alignment, LayoutStyle, Length, Style};
use oxiview_text::GlyphDraw;

/// Bind a fixed-width, left-aligned monospace readout on the window thread.
/// Width is in logical points. The foreground uses straight sRGB. Keep the
/// longest value within the supplied width to avoid clipping.
pub fn bind(
    width: f64,
    color: Color,
    mut value: impl FnMut() -> Result<String, oxiview_reactive::ReactiveError> + 'static,
) -> View {
    let cell = Readout::new(width, 14., Alignment::Start);
    cell.view().on_binding(move |id, sender| {
        oxiview_reactive::effect(move || {
            let label = value()?;
            sender
                .update(id, move |tree| cell.paint(tree, Some(id), label, color))
                .map_err(|e| oxiview_reactive::ReactiveError::User(e.to_string()))
        })
        .map(|_| ())
        .map_err(|e| UiError::Reactive(e.to_string()))
    })
}

#[derive(Clone, Copy)]
pub(crate) struct Readout {
    width: f64,
    height: f64,
    alignment: Alignment,
    role: LuminousTypeRole,
}

impl Readout {
    pub(crate) const fn new(width: f64, height: f64, alignment: Alignment) -> Self {
        Self {
            width,
            height,
            alignment,
            role: LuminousTypeRole::MonoMeta,
        }
    }

    pub(crate) const fn keycap(width: f64) -> Self {
        Self {
            role: LuminousTypeRole::Keycap,
            ..Self::new(width, 14., Alignment::Start)
        }
    }

    pub(crate) fn view(self) -> View {
        node().style(Style {
            hit_test: false,
            overflow: oxiview_style::Overflow::Clip,
            layout: LayoutStyle {
                width: Length::Points(self.width),
                height: Length::Points(self.height),
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        })
    }

    pub(crate) fn paint(
        self,
        tree: &mut UiTree,
        node: Option<NodeId>,
        value: String,
        color: Color,
    ) -> Result<(), UiError> {
        let Some(id) = node.filter(|id| tree.contains(*id)) else {
            return Ok(());
        };
        if tree.semantics(id)?.is_some_and(|s| s.label == value) {
            return Ok(());
        }
        let system = tree.text_system();
        let mut system = system.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
        let mut style = luminous_text_style(self.role, color);
        style.line_height = self.height / style.font_size;
        let layout = system
            .layout(&value, &style, None)
            .map_err(|e| UiError::Text(e.to_string()))?;
        let x = if self.alignment == Alignment::End {
            self.width - layout.size().width()
        } else {
            0.
        };
        let glyphs = system
            .vector_glyph_draws(&layout, Point::new(x, 0.), 1.)
            .map_err(|e| UiError::Text(e.to_string()))?;
        drop(system);
        let mut primitives: Vec<_> = glyphs
            .into_iter()
            .map(|draw| match draw {
                GlyphDraw::Image(glyph) => Primitive::Image(glyph.rect, glyph.image),
                GlyphDraw::Vector(glyph) => Primitive::Glyph(glyph),
                GlyphDraw::Path(path, color) => {
                    Primitive::FillPath(path, FillRule::NonZero, Brush::Solid(color))
                }
            })
            .collect();
        // Estimate the digit budget from the mono advance. Keep the common
        // case stable without imposing a character limit on fallback faces.
        let slots = (self.width / (style.font_size * 0.6)).ceil().clamp(0., 48.) as usize;
        reserve_draws(&mut primitives, slots);
        tree.set_content(id, primitives)?;
        tree.set_semantics(id, Some(NodeSemantics::new(SemanticRole::Label, value)))
    }
}

// Changing the number of primitives on an ordinary node discards the complete
// Scene. Reserve its predictable draw count with zero-area transparent fills,
// without truncating unusually long values or overlapping pulse bursts.
pub(crate) fn reserve_draws(draws: &mut Vec<Primitive>, capacity: usize) {
    if draws.len() < capacity {
        draws.resize_with(capacity, || {
            Primitive::Fill(
                oxiview_base::Rect::new(0., 0., 0., 0.),
                oxiview_base::CornerRadii::uniform(0.),
                Brush::Solid(Color::from_rgba8(0, 0, 0, 0)),
            )
        });
    }
}
