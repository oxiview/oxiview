//! Viewport geometry, scroll offsets, and incremental layout state.

use super::{NodeId, overlay, scroll, sparse};
use oxiview_base::Size;
use oxiview_layout::{IncrementalTaffyLayout, LayoutChange};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

/// Layout engine projection and per-node scroll viewports.
pub(super) struct SpatialState {
    pub(super) engine: IncrementalTaffyLayout<NodeId>,
    pub(super) viewport: Size,
    pub(super) layout_dirty: bool,
    pub(super) layout_changes: HashMap<NodeId, LayoutChange<NodeId>>,
    pub(super) layout_observers: BTreeMap<usize, Vec<Rc<super::layout::LayoutObserver>>>,
    pub(super) viewports: sparse::SparseColumn<scroll::Viewport>,
    pub(super) scroll_signals:
        std::cell::RefCell<sparse::SparseColumn<oxiview_reactive::Signal<scroll::ScrollState>>>,
    pub(super) scroll_listeners: sparse::SparseColumn<Vec<scroll::SharedScrollListener>>,
    pub(super) scroll_input: scroll::ScrollInput,
    pub(super) overlays: overlay::OverlayState,
}
