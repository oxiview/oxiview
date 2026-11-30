//! Automatic child-extent measurement, reactive scroll state, and viewport observers.

use super::{Viewport, clamp};
use crate::ui::{NodeId, UiError, UiTree, View, reactive_error};
use oxiview_base::{Point, Size};
use oxiview_reactive::{ReactiveError, Signal, signal};
use oxiview_style::{Display, Length};
use std::{cell::RefCell, rc::Rc};

pub(in crate::ui) type ScrollListener = dyn FnMut(ScrollState, &mut UiTree) -> Result<(), UiError>;
pub(in crate::ui) type SharedScrollListener = Rc<RefCell<Box<ScrollListener>>>;

/// Enabled automatic scroll axes for a retained scroll viewport.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollAxes {
    /// Measure scrollable horizontal content extent from direct children.
    pub horizontal: bool,
    /// Measure scrollable vertical content extent from direct children.
    pub vertical: bool,
}

impl ScrollAxes {
    /// Neither axis measures children automatically.
    pub const NONE: Self = Self {
        horizontal: false,
        vertical: false,
    };
    /// Only horizontal child extent is measured automatically.
    pub const HORIZONTAL: Self = Self {
        horizontal: true,
        vertical: false,
    };
    /// Only vertical child extent is measured automatically.
    pub const VERTICAL: Self = Self {
        horizontal: false,
        vertical: true,
    };
    /// Both axes measure child extent automatically.
    pub const BOTH: Self = Self {
        horizontal: true,
        vertical: true,
    };

    /// Whether at least one axis is enabled.
    pub const fn any(self) -> bool {
        self.horizontal || self.vertical
    }
}

/// Snapshot of a scroll viewport's visible padding box, content extent, and offset.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollState {
    /// Visible padding-box dimensions of the scroll viewport.
    pub viewport: Size,
    /// Total scrollable content dimensions.
    pub content: Size,
    /// Maximum legal scroll offset on each axis.
    pub max_offset: Point,
    /// Current scroll offset on each axis.
    pub offset: Point,
}

impl View {
    /// Configures automatic scrollable content-extent measurement from direct children.
    pub fn auto_scroll(mut self, axes: ScrollAxes) -> Self {
        self.setup
            .push(Box::new(move |tree, id, _| tree.set_auto_scroll(id, axes)));
        self
    }
}

impl UiTree {
    /// Configures automatic scrollable content-extent measurement on `id` for the selected axes.
    pub fn set_auto_scroll(&mut self, id: NodeId, axes: ScrollAxes) -> Result<(), UiError> {
        self.node(id)?;
        if self.spatial.viewports.contains(id.slot) {
            if let Some(vp) = self.spatial.viewports.get_mut(id.slot) {
                let was_auto = vp.auto_axes.any();
                let is_auto = axes.any();
                if vp.auto_axes == axes {
                    return Ok(());
                }
                vp.auto_axes = axes;
                self.spatial.scroll_input.auto_viewports += usize::from(is_auto);
                self.spatial.scroll_input.auto_viewports -= usize::from(was_auto);
            }
            if axes.any() && !self.spatial.layout_dirty {
                self.sync_single_auto_scroll_extent(id)?;
                if self.has_scroll_observers(id.slot) {
                    self.notify_scroll_viewport(id)?;
                }
            }
        } else if axes.any() {
            self.spatial.viewports.insert(
                id.slot,
                Viewport {
                    id,
                    extent: Size::default(),
                    explicit_extent: None,
                    offset: Point::default(),
                    auto_axes: axes,
                    last_notified: None,
                },
            );
            self.node_mut(id)?.painting = None;
            self.spatial.scroll_input.viewports += 1;
            self.spatial.scroll_input.auto_viewports += 1;
            self.scroll_geometry_changed();
            if !self.spatial.layout_dirty {
                self.sync_single_auto_scroll_extent(id)?;
                if self.has_scroll_observers(id.slot) {
                    self.notify_scroll_viewport(id)?;
                }
            }
        }
        Ok(())
    }

    /// Returns the committed scroll state snapshot of a configured viewport.
    pub fn scroll_state(&self, id: NodeId) -> Result<ScrollState, UiError> {
        let node = self.node(id)?;
        let vp = self
            .spatial
            .viewports
            .get(id.slot)
            .ok_or(UiError::ScrollUnavailable)?;
        let border = node.style.layout.border_width;
        let viewport = Size::new(
            (node.layout.size.width() - 2.0 * border).max(0.0),
            (node.layout.size.height() - 2.0 * border).max(0.0),
        );
        let max_offset = vp.max_offset(node.layout.size, border);
        Ok(ScrollState {
            viewport,
            content: vp.extent,
            max_offset,
            offset: vp.offset,
        })
    }

    /// Returns a lazy reactive `Signal` tracking `id`'s scroll state, disposed with `id`.
    pub fn scroll_signal(&self, id: NodeId) -> Result<Signal<ScrollState>, UiError> {
        let initial = self.scroll_state(id)?;
        if let Some(existing) = self
            .spatial
            .scroll_signals
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?
            .get(id.slot)
            .copied()
        {
            return Ok(existing);
        }
        let created = self
            .lifetime_owner(id)?
            .run(|| signal(initial))
            .map_err(reactive_error)?;
        self.spatial
            .scroll_signals
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?
            .insert(id.slot, created);
        Ok(created)
    }

    /// Registers a synchronous scroll observer invoked on layout and scroll geometry changes.
    pub fn add_scroll_listener(
        &mut self,
        id: NodeId,
        listener: impl FnMut(ScrollState, &mut UiTree) -> Result<(), UiError> + 'static,
    ) -> Result<(), UiError> {
        self.node(id)?;
        if !self.spatial.viewports.contains(id.slot) {
            return Err(UiError::ScrollUnavailable);
        }
        let shared: SharedScrollListener = Rc::new(RefCell::new(Box::new(listener)));
        self.spatial
            .scroll_listeners
            .get_or_insert_with(id.slot, Vec::new)?
            .push(shared);
        if let Some(vp) = self.spatial.viewports.get_mut(id.slot) {
            vp.last_notified = None;
        }
        if !self.spatial.layout_dirty && !self.spatial.overlays.dirty {
            self.notify_scroll_viewport(id)?;
        }
        Ok(())
    }

    pub(in crate::ui) fn sync_auto_scroll_extents(&mut self) -> Result<(), UiError> {
        if self.spatial.scroll_input.auto_viewports == 0 {
            return Ok(());
        }
        let auto_ids: Vec<NodeId> = self
            .spatial
            .viewports
            .iter()
            .filter_map(|(_, vp)| vp.auto_axes.any().then_some(vp.id))
            .collect();
        for id in auto_ids {
            if self.contains(id) {
                self.sync_single_auto_scroll_extent(id)?;
            }
        }
        Ok(())
    }

    fn sync_single_auto_scroll_extent(&mut self, id: NodeId) -> Result<(), UiError> {
        let Some((axes, explicit)) = self
            .spatial
            .viewports
            .get(id.slot)
            .map(|vp| (vp.auto_axes, vp.explicit_extent))
        else {
            return Ok(());
        };
        if !axes.any() {
            return Ok(());
        }
        let (layout, border, next_extent) = {
            let node = self.node(id)?;
            let layout = node.layout;
            let border = node.style.layout.border_width;
            let pad_w = (layout.size.width() - 2.0 * border).max(0.0);
            let pad_h = (layout.size.height() - 2.0 * border).max(0.0);
            let mut max_right = 0.0_f64;
            let mut max_bottom = 0.0_f64;
            for &child_id in &node.children {
                if self.is_overlay_node(child_id) {
                    continue;
                }
                let Ok(child) = self.node(child_id) else {
                    continue;
                };
                if child.hidden || child.style.layout.display == Display::None {
                    continue;
                }
                let margin_right = match child.style.layout.margin.right {
                    Length::Points(m) if m.is_finite() => m,
                    _ => 0.0,
                };
                let margin_bottom = match child.style.layout.margin.bottom {
                    Length::Points(m) if m.is_finite() => m,
                    _ => 0.0,
                };
                let child_right = (child.layout.location.x() - layout.border.left)
                    + child.layout.size.width()
                    + margin_right
                    + layout.padding.right;
                let child_bottom = (child.layout.location.y() - layout.border.top)
                    + child.layout.size.height()
                    + margin_bottom
                    + layout.padding.bottom;
                if child_right.is_finite() {
                    max_right = max_right.max(child_right);
                }
                if child_bottom.is_finite() {
                    max_bottom = max_bottom.max(child_bottom);
                }
            }
            let next_w = if axes.horizontal {
                max_right.max(pad_w)
            } else {
                explicit.map_or(pad_w, |ext| ext.width())
            };
            let next_h = if axes.vertical {
                max_bottom.max(pad_h)
            } else {
                explicit.map_or(pad_h, |ext| ext.height())
            };
            (layout, border, Size::new(next_w, next_h))
        };
        let mut changed_offset = false;
        if let Some(vp) = self.spatial.viewports.get_mut(id.slot) {
            vp.extent = next_extent;
            let max = vp.max_offset(layout.size, border);
            let clamped = clamp(vp.offset, max);
            if vp.offset != clamped {
                vp.offset = clamped;
                changed_offset = true;
            }
        }
        if changed_offset {
            self.scroll_geometry_changed();
        }
        Ok(())
    }

    pub(in crate::ui) fn notify_changed_scroll_viewports(&mut self) -> Result<(), UiError> {
        if !self.any_scroll_observers() {
            return Ok(());
        }
        let ids: Vec<NodeId> = self
            .spatial
            .viewports
            .iter()
            .filter_map(|(slot, vp)| self.has_scroll_observers(slot).then_some(vp.id))
            .collect();
        for id in ids {
            if self.contains(id) {
                self.notify_scroll_viewport(id)?;
            }
        }
        Ok(())
    }

    fn any_scroll_observers(&self) -> bool {
        !self.spatial.scroll_listeners.is_empty()
            || self
                .spatial
                .scroll_signals
                .try_borrow()
                .is_ok_and(|signals| !signals.is_empty())
    }

    pub(super) fn has_scroll_observers(&self, slot: usize) -> bool {
        self.spatial
            .scroll_listeners
            .get(slot)
            .is_some_and(|list| !list.is_empty())
            || self
                .spatial
                .scroll_signals
                .try_borrow()
                .is_ok_and(|signals| signals.contains(slot))
    }

    pub(super) fn publish_scroll_signal_only(&self, id: NodeId) -> Result<(), UiError> {
        let signal = self
            .spatial
            .scroll_signals
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?
            .get(id.slot)
            .copied();
        if let Some(signal) = signal {
            let state = self.scroll_state(id)?;
            match signal.set_if_changed(state) {
                Ok(_) | Err(ReactiveError::Disposed) => {}
                Err(error) => return Err(reactive_error(error)),
            }
        }
        Ok(())
    }

    pub(super) fn notify_scroll_viewport(&mut self, id: NodeId) -> Result<(), UiError> {
        if !self.contains(id) {
            return Ok(());
        }
        let state = self.scroll_state(id)?;
        if self
            .spatial
            .viewports
            .get(id.slot)
            .is_some_and(|vp| vp.last_notified == Some(state))
        {
            return Ok(());
        }
        if let Some(vp) = self.spatial.viewports.get_mut(id.slot) {
            vp.last_notified = Some(state);
        }
        self.publish_scroll_signal_only(id)?;
        let Some(listeners) = self.spatial.scroll_listeners.get(id.slot).cloned() else {
            return Ok(());
        };
        let saved_hover_pending =
            std::mem::replace(&mut self.spatial.scroll_input.hover_pending, false);
        let mut saved_queue = std::mem::take(&mut self.commands.queue);
        let mut call_result = Ok(());
        for listener in listeners {
            if !self.contains(id) {
                break;
            }
            let Ok(mut cb) = listener.try_borrow_mut() else {
                call_result = Err(UiError::HandlerBusy);
                break;
            };
            if let Err(error) = cb(state, self) {
                call_result = Err(error);
                break;
            }
        }
        let listener_hover_pending = self.spatial.scroll_input.hover_pending;
        saved_queue.append(&mut self.commands.queue);
        self.commands.queue = saved_queue;
        self.spatial.scroll_input.hover_pending = saved_hover_pending || listener_hover_pending;
        call_result
    }
}
