use super::{NodeId, UiError, UiTree};
use crate::{
    FrameDemand, FrameTiming,
    window_runtime::{TreeFrame, WindowFrames, current_paint_frame, is_current_window},
};
use oxiview_platform::PointerCursor;
use std::rc::{Rc, Weak};

#[derive(Default)]
pub(super) struct FrameClock {
    window: Weak<WindowFrames>,
    frame: Option<Rc<TreeFrame>>,
}

impl FrameClock {
    pub(super) fn paint_frame(&self) -> Option<(Rc<WindowFrames>, FrameTiming)> {
        let (window, timing) = current_paint_frame()?;
        if let Some(owner) = self.window.upgrade()
            && !Rc::ptr_eq(&owner, &window)
        {
            return None;
        }
        Some((window, timing))
    }

    pub(super) fn update(&self, update: impl FnOnce(&mut FrameDemand)) {
        if let Some(frame) = &self.frame {
            let mut demand = frame.demand.get();
            update(&mut demand);
            frame.demand.set(demand);
        }
    }
}

impl UiTree {
    pub(super) fn register_painted_tree(&mut self, window: &Rc<WindowFrames>) {
        let demand = self.frame_demand();
        self.frame_clock.window = Rc::downgrade(window);
        let frame = self.frame_clock.frame.get_or_insert_with(Default::default);
        frame.demand.set(demand);
        window.register(frame);
        self.publish_pointer_cursor();
    }

    pub(super) fn publish_pointer_cursor(&self) {
        let (Some(window), Some(frame)) =
            (self.frame_clock.window.upgrade(), &self.frame_clock.frame)
        else {
            return;
        };
        if !is_current_window(&window) {
            return;
        }
        let cursor =
            if (self.disabled_nodes != 0 || !self.editors.is_empty() || self.activation_nodes != 0)
                && let Some(position) = window.pointer_position()
                && position.x() >= 0.0
                && position.y() >= 0.0
                && position.x() < self.viewport.width()
                && position.y() < self.viewport.height()
                && let Ok(Some(target)) = self.hit_test(position)
            {
                self.cursor_for_hit(target).unwrap_or_default()
            } else {
                PointerCursor::Default
            };
        frame.cursor.set(cursor);
    }

    fn cursor_for_hit(&self, target: NodeId) -> Result<PointerCursor, UiError> {
        let mut cursor = PointerCursor::Default;
        for node in self.ancestors(target) {
            let node = node?;
            if node.disabled {
                return Ok(PointerCursor::NotAllowed);
            }
            if cursor != PointerCursor::Default {
                continue;
            }
            if self.editors.contains_key(&node.id) {
                cursor = PointerCursor::Text;
            } else if node.activation_action().is_some() {
                cursor = PointerCursor::Hand;
            }
        }
        Ok(cursor)
    }

    pub(super) fn set_paint_dirty(&mut self, dirty: bool) {
        self.paint_dirty = dirty;
        self.frame_clock.update(|demand| demand.needs_paint = dirty);
    }

    pub(super) fn publish_scroll_demand(&self) {
        self.frame_clock
            .update(|demand| demand.scroll_animation = self.scroll_animation_active());
    }
}
