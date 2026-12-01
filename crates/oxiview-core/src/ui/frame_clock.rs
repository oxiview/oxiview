//! Window-frame timing and scheduling state driven by supplied timestamps.

use super::{NodeId, UiError, UiTree};
use oxiview_platform::PointerCursor;
use oxiview_window::{
    FrameDemand, FrameTiming, WindowFrameContext, WindowFrameLink, WindowFrameSlot,
};
use std::rc::Rc;

#[derive(Default)]
pub(super) struct FrameClock {
    window: WindowFrameLink,
    slot: Option<Rc<WindowFrameSlot>>,
}

impl FrameClock {
    #[inline]
    pub(super) fn has_active_paint_frame(&self) -> bool {
        WindowFrameContext::has_active_paint()
    }

    #[inline]
    pub(super) fn paint_frame(&self) -> Option<(WindowFrameContext, FrameTiming)> {
        let (window, timing) = WindowFrameContext::current_paint()?;
        if let Some(owner) = self.window.upgrade()
            && !owner.ptr_eq(&window)
        {
            return None;
        }
        Some((window, timing))
    }

    pub(super) fn update(&self, update: impl FnOnce(&mut FrameDemand)) {
        if let Some(slot) = &self.slot {
            slot.update_demand(update);
        }
    }
}

impl UiTree {
    pub(super) fn register_painted_tree(&mut self, window: &WindowFrameContext) {
        let demand = self.frame_demand();
        self.visual.frame_clock.window = window.downgrade();
        let slot = self
            .visual
            .frame_clock
            .slot
            .get_or_insert_with(|| Rc::new(WindowFrameSlot::new()));
        slot.set_demand(demand);
        window.register(slot);
        self.publish_pointer_cursor();
    }

    pub(super) fn publish_pointer_cursor(&self) {
        let (Some(window), Some(slot)) = (
            self.visual.frame_clock.window.upgrade(),
            &self.visual.frame_clock.slot,
        ) else {
            return;
        };
        if !window.is_current() {
            return;
        }
        let cursor = if (self.interaction.disabled_nodes != 0
            || !self.interaction.editors.is_empty()
            || self.interaction.activation_nodes != 0)
            && let Some(position) = window.pointer_position()
            && position.x() >= 0.0
            && position.y() >= 0.0
            && position.x() < self.spatial.viewport.width()
            && position.y() < self.spatial.viewport.height()
            && let Ok(Some(target)) = self.hit_test(position)
        {
            self.cursor_for_hit(target).unwrap_or_default()
        } else {
            PointerCursor::Default
        };
        slot.set_cursor(cursor);
    }

    pub(super) fn cursor_for_hit(&self, target: NodeId) -> Result<PointerCursor, UiError> {
        if self.effectively_disabled(target)? {
            return Ok(PointerCursor::NotAllowed);
        }
        for id in self.surface_path(target)?.into_iter().rev() {
            if self.interaction.editors.contains(id.slot) {
                return Ok(PointerCursor::Text);
            }
            if self.activation_action(id)?.is_some() {
                return Ok(PointerCursor::Hand);
            }
        }
        Ok(PointerCursor::Default)
    }

    pub(super) fn set_paint_dirty(&mut self, dirty: bool) {
        if self.visual.paint_dirty != dirty {
            self.visual.paint_dirty = dirty;
            self.visual
                .frame_clock
                .update(|demand| demand.needs_paint = dirty);
        }
    }

    pub(super) fn publish_scroll_demand(&self) {
        self.visual
            .frame_clock
            .update(|demand| demand.scroll_animation = self.scroll_animation_active());
    }
}
