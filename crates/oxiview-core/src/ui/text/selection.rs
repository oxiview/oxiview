//! Tracks read-only selection on the window thread and composites its tint into cached text.

use super::{RasterCache, TextNode, content_geometry};
use crate::ui::{FocusPolicy, NodeId, UiError, UiTree, View};
use oxiview_base::{Color, CornerRadii, Point, Rect};
use oxiview_scene::{Brush, Primitive};
use oxiview_text::TextLayout;
use std::ops::Range;

#[derive(Clone, Copy, Default)]
pub(super) struct TextSelection {
    // A double or triple press keeps the original word or paragraph selected
    // even when the pointer reverses direction across it.
    anchor_start: usize,
    anchor_end: usize,
    active: usize,
}

impl TextSelection {
    fn anchored(range: Range<usize>) -> Self {
        Self {
            anchor_start: range.start,
            anchor_end: range.end,
            active: range.end,
        }
    }

    fn extend(self, range: Range<usize>) -> Self {
        let active = if range.start < self.anchor_start {
            range.start
        } else {
            range.end
        };
        Self { active, ..self }
    }

    fn range(self) -> Option<Range<usize>> {
        let range = self.anchor_start.min(self.active)..self.anchor_end.max(self.active);
        (!range.is_empty()).then_some(range)
    }
}

impl View {
    /// Enables pointer selection and copy shortcuts on this plain or rich text node.
    /// Window hosts forward copies through [`UiTree::drain_text_clipboard_commands`].
    pub fn selectable(self, selectable: bool) -> Self {
        self.on_setup(move |tree, id| tree.set_text_selectable(id, selectable))
    }
}

impl UiTree {
    /// Enables or disables read-only text selection. Disabling clears the selection.
    ///
    /// # Errors
    /// Returns an error for an invalid text node or a failed capture or focus transition.
    pub fn set_text_selectable(&mut self, id: NodeId, selectable: bool) -> Result<(), UiError> {
        let previous = self.text_node(id)?.selection.get();
        if previous.is_some() == selectable {
            return Ok(());
        }
        self.update_text_selection(id, selectable.then(TextSelection::default))?;
        self.invalidate_focus_order();
        if !selectable {
            return self.direct_interaction(|tree| {
                tree.cancel_text_gesture(id)?;
                if tree.focused_node() == Some(id)
                    && tree.node(id)?.focus_policy == FocusPolicy::None
                {
                    tree.transition_focus(None, None)?;
                }
                Ok(())
            });
        }
        self.publish_pointer_cursor();
        Ok(())
    }

    /// Returns the ascending UTF-8 source byte range for a nonempty selection.
    ///
    /// # Errors
    /// Returns an error if the identity does not address a live static text node.
    pub fn text_selection(&self, id: NodeId) -> Result<Option<Range<usize>>, UiError> {
        Ok(self
            .text_node(id)?
            .selection
            .get()
            .and_then(TextSelection::range))
    }

    /// Copies the selected plain UTF-8 source, including any selected hard line breaks.
    ///
    /// # Errors
    /// Returns an error for an invalid text node or a busy text source.
    pub fn selected_text(&self, id: NodeId) -> Result<Option<String>, UiError> {
        let Some(range) = self.text_selection(id)? else {
            return Ok(None);
        };
        let text = self.text_node(id)?;
        let source = text.source.try_borrow().map_err(|_| UiError::HandlerBusy)?;
        Ok(source.as_str().get(range).map(str::to_owned))
    }

    pub(in crate::ui) fn is_text_selectable(&self, id: NodeId) -> bool {
        self.arena
            .texts
            .get(id.slot)
            .is_some_and(|text| text.selection.get().is_some())
    }

    pub(in crate::ui) fn begin_text_selection(
        &mut self,
        id: NodeId,
        local: Point,
        clicks: u8,
    ) -> Result<(), UiError> {
        let range = self.text_unit_at(id, local, clicks)?;
        self.update_text_selection(id, Some(TextSelection::anchored(range)))
    }

    pub(in crate::ui) fn extend_text_selection(
        &mut self,
        id: NodeId,
        local: Point,
        clicks: u8,
    ) -> Result<(), UiError> {
        let Some(selection) = self.text_node(id)?.selection.get() else {
            return Ok(());
        };
        let range = self.text_unit_at(id, local, clicks)?;
        self.update_text_selection(id, Some(selection.extend(range)))
    }

    pub(in crate::ui) fn clear_text_selection(&mut self, id: NodeId) -> Result<(), UiError> {
        if self.is_text_selectable(id) {
            self.update_text_selection(id, Some(TextSelection::default()))?;
        }
        Ok(())
    }

    pub(in crate::ui) fn select_all_text(&mut self, id: NodeId) -> Result<(), UiError> {
        let len = self
            .text_node(id)?
            .source
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?
            .as_str()
            .len();
        self.update_text_selection(id, Some(TextSelection::anchored(0..len)))
    }

    fn text_unit_at(&self, id: NodeId, local: Point, clicks: u8) -> Result<Range<usize>, UiError> {
        let text = self.text_node(id)?;
        let (origin, width) = content_geometry(self.node(id)?.layout);
        let layout = text.paragraph(Some(width))?;
        let top = text
            .raster
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?
            .as_ref()
            .filter(|r| r.width == width && r.top == origin.y())
            .map_or(origin.y(), |r| r.paint_top);
        let point = Point::new(local.x() - origin.x(), local.y() - top);
        Ok(selection_unit(&layout, point, clicks))
    }

    fn update_text_selection(
        &mut self,
        id: NodeId,
        selection: Option<TextSelection>,
    ) -> Result<(), UiError> {
        let previous = self.text_node(id)?.selection.replace(selection);
        if previous.and_then(TextSelection::range) != selection.and_then(TextSelection::range) {
            self.node_mut(id)?.painting = None;
            self.dirty_paint();
        }
        Ok(())
    }
}

fn selection_unit(layout: &TextLayout, point: Point, clicks: u8) -> Range<usize> {
    match clicks {
        2 => layout.word_range_at_point(point),
        3.. => layout.paragraph_range_at(layout.hit_test_point(point)),
        _ => {
            let offset = layout.hit_test_point(point);
            offset..offset
        }
    }
}

impl RasterCache {
    pub(super) fn with_selection(&self, text: &TextNode) -> Result<Vec<Primitive>, UiError> {
        let mut primitives = self.primitives.clone();
        if let Some(range) = text.selection.get().and_then(TextSelection::range) {
            let layout = text.paragraph(Some(self.width))?;
            let tint = Brush::Solid(Color::from_rgba8(94, 106, 210, 61));
            let highlights = layout.selection_rects(range).into_iter().map(|rect| {
                let [x0, y0, x1, y1] = rect.edges();
                Primitive::Fill(
                    Rect::new(
                        self.left + x0,
                        self.paint_top + y0,
                        self.left + x1,
                        self.paint_top + y1,
                    ),
                    CornerRadii::default(),
                    tint.clone(),
                )
            });
            primitives.splice(self.selection_index..self.selection_index, highlights);
        }
        Ok(primitives)
    }
}
