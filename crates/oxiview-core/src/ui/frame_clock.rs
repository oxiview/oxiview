//! Window-frame timing and scheduling state driven by supplied timestamps.

use super::{NodeId, UiError, UiTree};
use oxiview_platform::PointerCursor;
use oxiview_window::{
    FrameDemand, FrameTiming, WindowFrameContext, WindowFrameLink, WindowFrameSlot,
};
use std::rc::Rc;

pub(super) struct FrameClock {
    window: WindowFrameLink,
    slot: Option<Rc<WindowFrameSlot>>,
}

impl Default for FrameClock {
    fn default() -> Self {
        Self {
            window: WindowFrameLink::new(),
            slot: WindowFrameSlot::for_current_window().map(Rc::new),
        }
    }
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
    /// Requested display policy for this tree's window.
    pub fn frame_policy(&self) -> oxiview_platform::FramePolicy {
        self.visual
            .frame_clock
            .slot
            .as_ref()
            .map_or(oxiview_platform::FramePolicy::OnDemand, |slot| {
                slot.frame_policy()
            })
    }

    /// Requests a new window display policy on the tree's owning thread.
    pub fn set_frame_policy(&mut self, policy: oxiview_platform::FramePolicy) {
        self.visual
            .frame_clock
            .slot
            .get_or_insert_with(|| Rc::new(WindowFrameSlot::new()))
            .set_frame_policy(policy);
    }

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
        let cursor = if let Some(position) = window.pointer_position()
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

    /// Resolves the window cursor for a hit-tested node and its containing surface.
    ///
    /// # Errors
    /// Returns an error if the target is no longer live or belongs to another tree.
    pub fn cursor_for_hit(&self, target: NodeId) -> Result<PointerCursor, UiError> {
        if self.interaction.disabled_nodes != 0 && self.effectively_disabled(target)? {
            return Ok(PointerCursor::NotAllowed);
        }
        for node in self.ancestors(target) {
            let node = node?;
            if let Some(cursor) = node.style.cursor {
                return Ok(cursor);
            }
            if self.interaction.editors.contains(node.id.slot) || self.is_text_selectable(node.id) {
                return Ok(PointerCursor::Text);
            }
            if self.interaction.activation_nodes != 0 && self.activation_action(node.id)?.is_some()
            {
                return Ok(PointerCursor::Hand);
            }
            // The overlay owns its hit surface independently of the mounting control.
            if self.is_overlay_node(node.id) {
                break;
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
