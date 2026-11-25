use super::UiTree;
use crate::{
    FrameDemand, FrameTiming,
    window_runtime::{WindowFrames, current_paint_frame},
};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
};

#[derive(Default)]
pub(super) struct FrameClock {
    window: Weak<WindowFrames>,
    demand: Option<Rc<Cell<FrameDemand>>>,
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
        if let Some(token) = &self.demand {
            let mut demand = token.get();
            update(&mut demand);
            token.set(demand);
        }
    }
}

impl UiTree {
    pub(super) fn register_painted_tree(&mut self, window: &Rc<WindowFrames>) {
        let demand = self.frame_demand();
        self.frame_clock.window = Rc::downgrade(window);
        let token = self.frame_clock.demand.get_or_insert_with(Default::default);
        token.set(demand);
        window.register(token);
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
