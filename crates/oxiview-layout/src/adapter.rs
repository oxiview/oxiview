//! Runs Taffy layout on the owning window thread. A pass publishes staged inputs, cache
//! entries, and geometry only after validation succeeds.

mod compute;
mod projection;
mod retention;
mod sync;
mod taffy_tree;
mod translation;

use crate::*;
use oxiview_base::Size;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::Hash,
    rc::Rc,
    sync::Arc,
};
use taffy::{LayoutPartialTree as _, NodeId};
use translation::convert_style;

/// Layout implementation that borrows the caller's topology.
///
/// The adapter retains resolved inputs and results under stable private keys.
/// A pass stages its input, cache, and geometry changes until it succeeds.
#[derive(Debug)]
pub struct TaffyLayout<I> {
    root: Option<I>,
    viewport: Size,
    ids: HashMap<I, NodeId>,
    nodes: HashMap<NodeId, Retained<I>>,
    next_identity: usize,
}

impl<I> Default for TaffyLayout<I> {
    fn default() -> Self {
        Self {
            root: None,
            viewport: Size::default(),
            ids: HashMap::new(),
            nodes: HashMap::new(),
            next_identity: 0,
        }
    }
}

impl<I: Copy + Eq + Hash> TaffyLayout<I> {
    /// Creates an adapter with an empty cache.
    pub fn new() -> Self {
        Self::default()
    }

    /// Discards all retained results and their private identity mappings.
    pub fn clear_cache(&mut self) {
        *self = Self::default();
    }

    /// Number of live-node cache records retained by the last successful pass.
    pub fn cached_node_count(&self) -> usize {
        self.nodes.len()
    }

    pub(super) fn committed_layout_boundary(&self, id: I) -> Option<bool> {
        let root = *self.ids.get(&self.root?)?;
        let key = *self.ids.get(&id)?;
        let node = self.nodes.get(&key)?;
        Some(
            key != root
                && (node.is_suppressed_boundary() || self.viewport_boundary(root, node).is_some()),
        )
    }

    fn viewport_boundary(
        &self,
        root: NodeId,
        node: &Retained<I>,
    ) -> Option<(taffy::LayoutInput, Geometry)> {
        // The viewport positions fixed-size absolute boxes without measuring
        // them or merging their overflow into the root's layout output. The
        // absolute box itself contains any absolute descendants.
        if node.geometry.hidden
            || node.geometry.hoisted_by != Some(root)
            || self.nodes.get(&root)?.inputs.style.position != Position::Static
            || node.inputs.style.position != Position::Absolute
            || !matches!(node.inputs.style.width, Length::Points(_))
            || !matches!(node.inputs.style.height, Length::Points(_))
        {
            return None;
        }
        let (input, output) = node.cache.layout.as_ref()?;
        output
            .oof_candidates
            .is_empty()
            .then_some((*input, node.geometry))
    }

    /// Validates the complete caller tree and publishes geometry for every node.
    ///
    /// Use this entry point for external trees without a mutation journal. Style,
    /// child order, structural parent and measurement revisions are compared to
    /// the last successful pass to identify reusable results.
    ///
    /// # Errors
    /// Returns an error for invalid viewport dimensions in logical points, an invalid or
    /// excessively deep tree, an invalid input or measurement, or exhausted cache identities.
    pub fn compute<T: LayoutTree<NodeId = I>>(
        &mut self,
        tree: &mut T,
        root: I,
        viewport: Size,
    ) -> Result<LayoutStats, LayoutError> {
        self.compute_with_styles(tree, root, viewport, None, &mut HashMap::new())
    }

    fn compute_with_styles<T: LayoutTree<NodeId = I>>(
        &mut self,
        tree: &mut T,
        root: I,
        viewport: Size,
        changes: Option<&HashMap<I, LayoutChange<I>>>,
        styles: &mut TaffyStyles,
    ) -> Result<LayoutStats, LayoutError> {
        if self.root.is_some_and(|previous| previous != root) {
            let mut fresh = Self::new();
            let mut fresh_styles = HashMap::new();
            let stats = fresh.run(tree, root, viewport, changes, &mut fresh_styles)?;
            *self = fresh;
            *styles = fresh_styles;
            return Ok(stats);
        }
        self.run(tree, root, viewport, changes, styles)
    }

    fn run<T: LayoutTree<NodeId = I>>(
        &mut self,
        tree: &mut T,
        root: I,
        viewport: Size,
        changes: Option<&HashMap<I, LayoutChange<I>>>,
        styles: &mut TaffyStyles,
    ) -> Result<LayoutStats, LayoutError> {
        if ![viewport.width(), viewport.height()]
            .into_iter()
            .all(valid_extent)
        {
            return Err(LayoutError::InvalidViewport);
        }
        let viewport_changed = self.viewport != viewport;
        let track_order = changes.is_none();
        let changes = changes.filter(|_| self.root.is_some());
        let mut adapter = Adapter::new(self, tree, styles);
        {
            let _span = tracing::trace_span!("layout.inputs").entered();
            if let Some(changes) = changes {
                adapter.sync_changes(changes, root, viewport_changed)?;
            } else {
                adapter.sync_tree(root, track_order)?;
            }
        }
        let root_key = adapter.key(root).ok_or(LayoutError::InvalidTree)?;
        let boundary = changes
            .filter(|_| !viewport_changed)
            .and_then(|changes| adapter.viewport_boundary(root_key, changes));
        adapter.invalidate(root_key, boundary.map(|(id, _, _)| id))?;
        if viewport_changed {
            // Taffy skips reporting viewport-relative hoists on a root cache
            // hit. Re-run the root so every placed box records its owner.
            adapter.updates.dirty.insert(root_key);
        }
        {
            let _span = tracing::debug_span!("layout.compute").entered();
            if !adapter.updates.dirty.is_empty() {
                adapter.resolve_taffy_styles();
            }
            if adapter.updates.dirty.contains(&root_key)
                && adapter.style(root_key).display == taffy::Display::None
            {
                adapter.compute_child_layout(root_key, taffy::LayoutInput::HIDDEN);
            } else if adapter.updates.dirty.contains(&root_key) {
                taffy::compute_root_layout(
                    &mut adapter,
                    root_key,
                    taffy::Size {
                        width: taffy::AvailableSpace::Definite(viewport.width() as f32),
                        height: taffy::AvailableSpace::Definite(viewport.height() as f32),
                    },
                );
            } else if let Some((id, input, mut geometry)) =
                boundary.filter(|(id, _, _)| adapter.updates.dirty.contains(id))
            {
                let output = adapter.compute_child_layout(id, input);
                geometry.raw.scrollable_overflow_rect = output.scrollable_overflow_rect;
                adapter.updates.geometry.insert(id, geometry);
            } else if adapter.updates.dirty.is_empty() && changes.is_none() {
                // A validated, unchanged external tree gets every box from
                // the previously completed layout without running Taffy.
                adapter.stats.cache_hits += 1;
            }
            let mut hidden_boundaries: Vec<_> = adapter.hidden_boundaries.drain().collect();
            hidden_boundaries.sort_unstable_by_key(|id| usize::from(*id));
            for id in hidden_boundaries {
                if !adapter
                    .updates
                    .geometry
                    .get(&id)
                    .is_some_and(|geometry| geometry.hidden)
                {
                    taffy::LayoutPartialTree::compute_child_layout(
                        &mut adapter,
                        id,
                        taffy::LayoutInput::HIDDEN,
                    );
                }
            }
        }
        let stats = adapter.stats;
        let converted_styles = adapter.updates.styles.len();
        let changes = adapter.finish()?;
        changes.commit(self, styles);
        self.root = Some(root);
        self.viewport = viewport;
        tracing::trace!(
            input_visits = stats.visited_nodes,
            resolved_styles = stats.resolved_styles,
            converted_styles,
            layout_visits = stats.layout_visits,
            computed_nodes = stats.computed_nodes,
            cache_hits = stats.cache_hits,
            measured_nodes = stats.measured_nodes,
            "layout work"
        );
        Ok(stats)
    }
}

// Taffy's converted Style contains pointer-backed values and is thread-local.
type TaffyStyles = HashMap<NodeId, Rc<taffy::Style>>;

/// Window-thread Taffy adapter with retained converted styles.
#[derive(Debug)]
pub struct IncrementalTaffyLayout<I> {
    layout: TaffyLayout<I>,
    styles: TaffyStyles,
}

impl<I> Default for IncrementalTaffyLayout<I> {
    fn default() -> Self {
        Self {
            layout: TaffyLayout::default(),
            styles: HashMap::new(),
        }
    }
}

impl<I: Copy + Eq + Hash> IncrementalTaffyLayout<I> {
    /// Discards all retained results, styles, and private identity mappings.
    pub fn clear_cache(&mut self) {
        *self = Self::default();
    }

    /// Number of live-node cache records retained by the last successful pass.
    pub fn cached_node_count(&self) -> usize {
        self.layout.cached_node_count()
    }

    /// Whether the last committed layout contains this node's identity.
    pub fn contains_cached_node(&self, id: I) -> bool {
        self.layout.ids.contains_key(&id)
    }

    /// Reports a node's boundary status under the last committed constraints.
    /// See [`LayoutEngine::layout_boundary`] for the meaning of the result.
    pub fn layout_boundary(&self, id: I) -> Option<bool> {
        self.layout.committed_layout_boundary(id)
    }

    /// Computes layout using mutations since this adapter's last successful pass.
    ///
    /// Maintain a valid rooted tree, report both changed child lists for a
    /// move, and report every changed input and removed node. Keep the journal
    /// on failure and discard it on success. An empty cache or newly selected
    /// root bootstraps with a full traversal. Subsequent passes publish only
    /// touched geometry. A viewport change also refreshes the root's projection.
    /// Use [TaffyLayout::compute] when the caller does not supply a complete
    /// journal or needs every box republished.
    ///
    /// # Errors
    /// Returns an error for invalid viewport dimensions in logical points, inconsistent tree
    /// changes, invalid input or measurement, or exhausted cache identities. The previous pass
    /// stays committed.
    pub fn compute<T: LayoutTree<NodeId = I>>(
        &mut self,
        tree: &mut T,
        root: I,
        viewport: Size,
        changes: &HashMap<I, LayoutChange<I>>,
    ) -> Result<LayoutStats, LayoutError> {
        self.layout
            .compute_with_styles(tree, root, viewport, Some(changes), &mut self.styles)
    }
}

fn valid_extent(value: f64) -> bool {
    value.is_finite() && value >= 0.0 && value <= f64::from(f32::MAX)
}

#[derive(Debug)]
struct Inputs<I> {
    id: I,
    // The dependency used to propagate invalidation and project hoisted geometry.
    parent: Option<I>,
    // Only the scanning adapter needs to detect order changes without a journal.
    sibling_index: Option<usize>,
    style: Arc<LayoutInput>,
    revision: u64,
}

#[derive(Debug)]
struct Retained<I> {
    inputs: Inputs<I>,
    cache: NodeCache,
    geometry: Geometry,
}

impl<I> Retained<I> {
    fn is_suppressed_boundary(&self) -> bool {
        self.geometry.hidden && self.inputs.style.display == Display::None
    }
}

#[derive(Clone, Copy, Debug)]
struct Geometry {
    raw: taffy::Layout,
    hoisted_by: Option<NodeId>,
    hidden: bool,
}

impl Default for Geometry {
    fn default() -> Self {
        Self {
            raw: taffy::Layout::new(),
            hoisted_by: None,
            hidden: false,
        }
    }
}

// Keep the complete constraint in both caches. In particular, Taffy's
// size-only key ignores the parent's height, which can resolve percentages,
// and can merge available-space values visible to custom measurement.
#[derive(Clone, Debug, Default)]
struct NodeCache {
    layout: Option<(taffy::LayoutInput, taffy::LayoutOutput)>,
    sizes: VecDeque<(taffy::LayoutInput, taffy::LayoutOutput)>,
}

struct Updates<I> {
    inputs: HashMap<NodeId, Inputs<I>>,
    added: HashMap<I, NodeId>,
    removed: HashSet<I>,
    next_identity: usize,
    dirty: HashSet<NodeId>,
    caches: HashMap<NodeId, NodeCache>,
    geometry: HashMap<NodeId, Geometry>,
    styles: TaffyStyles,
}

#[derive(Clone, Copy, PartialEq)]
struct GridBaseline {
    offset: f32,
    margin_top: f32,
}

// Direct child calls made by the pinned Grid algorithm. A probe and a
// placed item use different constraints even if they share a child ID.
struct GridBaselinePass {
    depth: usize,
    align_items: taffy::AlignItems,
    probes: HashMap<NodeId, GridBaseline>,
    placed: HashMap<NodeId, GridBaseline>,
}

struct Adapter<'a, T: LayoutTree> {
    retained: &'a TaffyLayout<T::NodeId>,
    styles: &'a TaffyStyles,
    tree: &'a mut T,
    updates: Updates<T::NodeId>,
    full_order: Vec<T::NodeId>,
    hidden_boundaries: HashSet<NodeId>,
    default_style: taffy::Style,
    stats: LayoutStats,
    error: Option<LayoutError>,
    depth: usize,
    grid_baselines: Option<GridBaselinePass>,
    speculative_cache: Option<HashMap<NodeId, NodeCache>>,
}

impl<T: LayoutTree> Adapter<'_, T> {
    fn new<'a>(
        retained: &'a TaffyLayout<T::NodeId>,
        tree: &'a mut T,
        styles: &'a TaffyStyles,
    ) -> Adapter<'a, T> {
        Adapter {
            retained,
            styles,
            tree,
            updates: Updates {
                inputs: HashMap::new(),
                added: HashMap::new(),
                removed: HashSet::new(),
                next_identity: retained.next_identity,
                dirty: HashSet::new(),
                caches: HashMap::new(),
                geometry: HashMap::new(),
                styles: HashMap::new(),
            },
            full_order: Vec::new(),
            hidden_boundaries: HashSet::new(),
            default_style: taffy::Style::default(),
            stats: LayoutStats::default(),
            error: None,
            depth: 0,
            grid_baselines: None,
            speculative_cache: None,
        }
    }
    fn key(&self, id: T::NodeId) -> Option<NodeId> {
        self.updates
            .added
            .get(&id)
            .or_else(|| {
                if self.updates.removed.contains(&id) {
                    None
                } else {
                    self.retained.ids.get(&id)
                }
            })
            .copied()
    }

    fn inputs(&self, key: NodeId) -> Option<&Inputs<T::NodeId>> {
        self.updates
            .inputs
            .get(&key)
            .or_else(|| self.retained.nodes.get(&key).map(|node| &node.inputs))
    }

    fn resolve_taffy_styles(&mut self) {
        for (&key, inputs) in &self.updates.inputs {
            let unchanged = self
                .retained
                .nodes
                .get(&key)
                .is_some_and(|old| Arc::ptr_eq(&old.inputs.style, &inputs.style));
            if !unchanged || !self.styles.contains_key(&key) {
                self.updates
                    .styles
                    .insert(key, Rc::new(convert_style(&inputs.style)));
            }
        }
        // The external adapter keeps its result cache portable. Its converted
        // styles are pass-local, and a clean pass needs none.
        if self.styles.is_empty() {
            for (&key, old) in &self.retained.nodes {
                if !self.updates.inputs.contains_key(&key)
                    && !self.updates.removed.contains(&old.inputs.id)
                {
                    self.updates
                        .styles
                        .insert(key, Rc::new(convert_style(&old.inputs.style)));
                }
            }
        }
    }

    fn converted_style(&self, id: NodeId) -> Option<&Rc<taffy::Style>> {
        self.updates
            .styles
            .get(&id)
            .or_else(|| self.styles.get(&id))
    }

    fn style(&self, id: NodeId) -> &taffy::Style {
        self.converted_style(id)
            .map_or(&self.default_style, Rc::as_ref)
    }

    fn node(&self, id: NodeId) -> Option<T::NodeId> {
        self.inputs(id).map(|inputs| inputs.id)
    }

    fn geometry(&self, id: NodeId) -> Option<&Geometry> {
        self.updates
            .geometry
            .get(&id)
            .or_else(|| self.retained.nodes.get(&id).map(|node| &node.geometry))
    }
}

#[cfg(test)]
mod tests;
