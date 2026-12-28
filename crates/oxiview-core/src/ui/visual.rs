//! Theme, motion, composition, and paint retention for one tree.

use super::{composition, frame_clock, motion, paint, sparse, theme};
use oxiview_text::TextSystem;
use std::{
    cell::{OnceCell, RefCell},
    rc::Rc,
};

/// Retained appearance and the paint cache sampled on the window thread.
pub(super) struct VisualState {
    pub(super) theme: theme::ThemeState,
    pub(super) node_styles: sparse::SparseColumn<theme::NodeStyles>,
    pub(super) style_motion: motion::StyleMotion,
    pub(super) composites: sparse::SparseColumn<composition::Overrides>,
    pub(super) alpha_masks: sparse::SparseColumn<oxiview_style::BackgroundGradient>,
    pub(super) subtree_references: sparse::SparseColumn<(super::NodeId, oxiview_base::Affine)>,
    pub(super) reference_counts: sparse::SparseColumn<usize>,
    pub(super) native_views: super::native_views::Mounts,
    pub(super) underlay: Option<super::underlay::Mount>,
    pub(super) external: super::external_texture::ExternalSources,
    pub(super) layers: super::layers::Layers,
    pub(super) paint_cache: Option<paint::PaintCache>,
    pub(super) paint_dirty: bool,
    pub(super) inspector_highlight: Option<super::inspect::InspectHighlight>,
    pub(super) frame_clock: frame_clock::FrameClock,
    pub(super) text_system: OnceCell<Rc<RefCell<TextSystem>>>,
    pub(super) mounting_text_system: Option<Rc<RefCell<TextSystem>>>,
}
