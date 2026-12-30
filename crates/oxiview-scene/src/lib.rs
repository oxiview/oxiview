//! Defines the retained scene port shared by painting and renderers.
//! Scenes contain owned values and need no thread-local services.
//! Edits preserve an acyclic forest with stable node identities and reusable subtree references.

use oxiview_base::{Affine, CornerRadii, Glyph, Rect};
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::Arc,
};

pub use oxiview_base::{
    BezierPath, ExternalTextureId, LayerId, PathCommand, PixelSize, RgbaImage, TextureEncoding,
};

mod arena;
mod blur;
mod brush;
mod encoding;
mod external_texture;
mod revision;
pub use external_texture::ExternalTexture;
mod stroke;
mod trim;
pub use blur::{BackdropGroup, GaussianKernel};
pub use brush::{Brush, ColorStop};
pub use encoding::{
    EncodedLayerBoundary, EncodedNode, EncodedNodes, EncodedOperation, EncodedScene, ResolvedClip,
};
pub use oxiview_base::BlurQuality;
pub use stroke::{StrokeCap, StrokeDash, StrokeJoin, StrokeStyle};

/// Stable identity within the scene that allocated it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(u64);

/// A clipping shape in local coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Clip {
    /// Axis-aligned rectangle.
    Rect(Rect),
    /// Rectangle with circular corner radii.
    RoundedRect(Rect, CornerRadii),
}

/// Determines which regions of a Bézier path are filled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FillRule {
    /// Fill where the signed winding count is nonzero.
    #[default]
    NonZero,
    /// Fill where the crossing count is odd.
    EvenOdd,
}

/// A draw operation, with its geometry and brush in the same local space.
#[derive(Clone, Debug, PartialEq)]
pub enum Primitive {
    /// Filter a single backdrop once through the union of the given panes.
    BackdropGroup(BackdropGroup),
    /// Filter previously painted pixels of the current target under a local rounded rectangle.
    BackdropBlur {
        /// Output mask in local logical points.
        rect: Rect,
        /// Circular corner radii of the output mask in local logical points.
        radii: CornerRadii,
        /// Gaussian standard deviation in local logical points. Zero passes through.
        sigma: f64,
    },
    /// Filter previously painted pixels of the current target under a local rounded rectangle,
    /// modulating blend coverage by the alpha channel of `mask` in local coordinates.
    MaskedBackdropBlur {
        /// Output mask in local logical points.
        rect: Rect,
        /// Circular corner radii of the output mask in local logical points.
        radii: CornerRadii,
        /// Gaussian standard deviation in local logical points. Zero passes through.
        sigma: f64,
        /// Brush whose rasterized alpha channel modulates blur coverage inside `rect`.
        mask: Brush,
    },
    /// Filled rounded rectangle.
    Fill(Rect, CornerRadii, Brush),
    /// Filled Bézier path. Any open contours are implicitly closed.
    FillPath(BezierPath, FillRule, Brush),
    /// Centered Bézier path stroke. Open subpaths use the selected cap at both endpoints.
    /// Only an explicit [`PathCommand::Close`] joins the endpoints of a subpath.
    StrokePath(BezierPath, StrokeStyle, Brush),
    /// Rounded rectangle with a centered stroke of the given width.
    Stroke(Rect, CornerRadii, f64, Brush),
    /// Straight-sRGB image sampled into a logical destination rectangle.
    /// Image storage is shared by clones; adapters filter premultiplied pixels.
    Image(Rect, RgbaImage),
    /// External content mapped into a destination in local logical points.
    ExternalTexture(Rect, ExternalTexture),
    /// Vector outline or OpenType COLR glyph at a local logical baseline.
    Glyph(Glyph),
}

/// Content of a subtree node. Children are supported by every variant.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    /// Paint a primitive, then its children.
    Draw(Primitive),
    /// Transform the entire subtree.
    Transform(Affine),
    /// Intersect this clip with all enclosing clips.
    Clip(Clip),
    /// Composite the entire group once with this opacity.
    Opacity(f64),
    /// Isolate the subtree on transparent black and composite its result source-over.
    Layer(LayerId),
    /// Isolate the subtree on transparent black and mask the result to a local rectangle.
    /// Descendants sample only pixels painted inside this surface.
    SurfaceLayer {
        /// Retained identity shared across placements.
        id: LayerId,
        /// Surface bounds in local logical points.
        rect: Rect,
    },
    /// Blur the isolated subtree in premultiplied linear light before compositing it.
    /// The standard deviation is in local logical points. Zero passes through.
    LayerBlur(f64),
    /// Isolate the subtree and modulate its composited alpha by a local rounded-rectangle brush mask.
    AlphaMask {
        /// Mask geometry in local logical points.
        rect: Rect,
        /// Circular corner radii of the mask in local logical points.
        radii: CornerRadii,
        /// Brush whose rasterized alpha channel masks the isolated subtree.
        brush: Brush,
    },
    /// Apply a retained transform and composite the subtree as a group.
    /// Normal blending at unit opacity passes through without an isolated layer.
    Composite {
        /// Transform applied to the entire subtree.
        transform: Affine,
        /// Group opacity in the inclusive unit interval.
        opacity: f64,
        /// How the group's pixels combine with the backdrop.
        blend_mode: BlendMode,
    },
    /// Visit an existing subtree under a placement transform.
    Reference(NodeId, Affine),
}

/// How an isolated group's color combines with its backdrop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlendMode {
    /// Composite the source over the backdrop.
    #[default]
    Normal,
    /// Multiply each source and backdrop color channel.
    Multiply,
    /// Multiply the complements of the channels, then take the complement.
    Screen,
    /// Multiply over darker backdrop channels and screen over lighter ones.
    Overlay,
    /// Select the darker of each source and backdrop color channel.
    Darken,
    /// Select the lighter of each source and backdrop color channel.
    Lighten,
    /// Add premultiplied color and alpha channels, saturating at one.
    PlusLighter,
}

/// A rejected scene edit or lookup.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Pixel byte length does not match its dimensions.
    #[error("invalid RGBA8 image length")]
    InvalidImage,
    /// Glyph size, origin, color, or font storage is invalid.
    #[error("invalid glyph description")]
    InvalidGlyph,
    /// The identity does not exist in this scene.
    #[error("scene node does not exist: {0:?}")]
    MissingNode(NodeId),
    /// An insertion position exceeds the child count.
    #[error("child index {index} exceeds child count {len}")]
    ChildIndex {
        /// Requested position.
        index: usize,
        /// Available positions end here, inclusively.
        len: usize,
    },
    /// A proposed order must contain each of the current children once.
    #[error("child order must contain each current child once")]
    InvalidChildOrder,
    /// Ownership and reference edges would form a cycle.
    #[error("scene edit would create a cycle")]
    Cycle,
    /// A surviving reference targets a node being removed.
    #[error("subtree is still referenced: {0:?}")]
    SubtreeReferenced(NodeId),
    /// Invalid gradient geometry or fewer than two ordered stops in the unit interval.
    #[error("invalid gradient geometry or stops (requires at least two ordered stops in 0..=1)")]
    InvalidGradient,
    /// Opacity must be finite and in range.
    #[error("opacity must lie in 0..=1")]
    InvalidOpacity,
    /// Gaussian standard deviations must be finite and nonnegative.
    #[error("blur sigma must be finite and nonnegative")]
    InvalidBlur,
    /// A backdrop mask requires finite coordinates and finite nonnegative radii.
    #[error("invalid backdrop mask geometry")]
    InvalidBackdropMask,
    /// All affine coefficients must be finite.
    #[error("transform coefficients must be finite")]
    InvalidTransform,
    /// Stroke widths must be finite and nonnegative.
    #[error("stroke width must be finite and nonnegative")]
    InvalidStrokeWidth,
    /// The stroke's dimensionless miter limit must be finite and at least one.
    #[error("stroke miter limit must be finite and at least one")]
    InvalidMiterLimit,
    /// Stroke trim fractions must be finite, ordered, and within the inclusive unit interval.
    #[error("stroke trim requires 0 <= start <= end <= 1")]
    InvalidStrokeTrim,
    /// A dash needs two or four nonnegative lengths, a finite positive period and a finite offset.
    #[error("invalid stroke dash intervals or offset")]
    InvalidDashPattern,
    /// A subpath's arc length exceeds the finite range in path-local logical points.
    #[error("stroke subpath length exceeds the finite range")]
    InvalidPathLength,
    /// No further unique identities can be allocated.
    #[error("scene node identities exhausted")]
    IdentityExhausted,
}

#[derive(Clone, Debug)]
struct Node {
    kind: NodeKind,
    parent: Option<NodeId>,
    children: Children,
}

impl Node {
    fn children(&self) -> &[NodeId] {
        self.children.as_slice()
    }
}

/// Most draw and scope nodes have at most one child. Store that case inline
/// and share the larger lists across snapshots.
#[derive(Clone, Debug, Default)]
enum Children {
    #[default]
    Empty,
    One(NodeId),
    Many(Arc<Vec<NodeId>>),
}

impl Children {
    fn as_slice(&self) -> &[NodeId] {
        match self {
            Self::Empty => &[],
            Self::One(id) => std::slice::from_ref(id),
            Self::Many(ids) => ids,
        }
    }

    fn insert(&mut self, index: usize, id: NodeId) {
        match self {
            Self::Empty => *self = Self::One(id),
            Self::One(sibling) => {
                let ids = if index == 0 {
                    vec![id, *sibling]
                } else {
                    vec![*sibling, id]
                };
                *self = Self::Many(Arc::new(ids));
            }
            Self::Many(ids) => Arc::make_mut(ids).insert(index, id),
        }
    }

    fn remove(&mut self, id: NodeId) {
        match self {
            Self::Empty => {}
            Self::One(child) if *child == id => *self = Self::Empty,
            Self::One(_) => {}
            Self::Many(ids) => {
                Arc::make_mut(ids).retain(|child| *child != id);
                match ids.as_slice() {
                    [] => *self = Self::Empty,
                    [child] => *self = Self::One(*child),
                    _ => {}
                }
            }
        }
    }
}

/// An editable retained forest, including reusable subtree definitions.
///
/// Each node's content is visited before its ordered children, with scopes enclosing
/// all descendants. A reference visits its target before its own children, under the
/// reference transform and without inheriting the target's ownership ancestors.
///
/// Equality compares ordered structure, content, and reference topology, ignoring
/// allocated identity values and removed-node history. It does not compare pixels.
/// Clones share nodes and child lists. Edits preserve already published scenes.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    nodes: arena::Arena,
    roots: Children,
    next_id: u64,
    edits: revision::SiblingEdits,
    clock: revision::Clock,
    referrers: Option<Arc<BTreeMap<NodeId, BTreeSet<NodeId>>>>,
}

impl Scene {
    /// Creates an empty scene.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns roots in their ownership order.
    pub fn roots(&self) -> &[NodeId] {
        self.roots.as_slice()
    }

    /// Returns a node's content.
    ///
    /// # Errors
    /// Returns an error when the node is absent.
    pub fn content(&self, id: NodeId) -> Result<&NodeKind, Error> {
        Ok(&self.node(id)?.kind)
    }

    /// Returns ordered children, or roots when `parent` is `None`.
    ///
    /// # Errors
    /// Returns an error when the supplied parent is absent.
    pub fn children(&self, parent: Option<NodeId>) -> Result<&[NodeId], Error> {
        match parent {
            Some(id) => Ok(self.node(id)?.children()),
            None => Ok(self.roots()),
        }
    }

    /// Inserts content at a child index, or at a root index for `None`.
    /// References must target nodes that exist before this edit.
    ///
    /// # Errors
    /// Returns an error for an absent parent, an out-of-range index, invalid content or
    /// references, a cycle, or exhausted node identities.
    pub fn insert(
        &mut self,
        parent: Option<NodeId>,
        index: usize,
        kind: NodeKind,
    ) -> Result<NodeId, Error> {
        self.validate_kind(&kind)?;
        let next = self
            .next_id
            .checked_add(1)
            .ok_or(Error::IdentityExhausted)?;
        let len = self.children(parent)?.len();
        if index > len {
            return Err(Error::ChildIndex { index, len });
        }
        // A new leaf cannot close a cycle unless it references an existing
        // subtree that reaches its parent. Root insertions have no incoming edge.
        if let (Some(parent), NodeKind::Reference(target, _)) = (parent, &kind) {
            self.validate_edge(parent, *target)?;
        }
        self.finish_siblings()?;
        let id = NodeId(self.next_id);
        self.attach(parent, index, id)?;
        self.link_reference(id, &kind);
        let revision = self.clock.next();
        self.nodes.insert(
            id,
            Node {
                kind,
                parent,
                children: Children::Empty,
            },
            revision,
        );
        self.touch(parent, revision)?;
        self.next_id = next;
        Ok(id)
    }

    /// Replaces content while preserving identity, parent, and children.
    ///
    /// # Errors
    /// Returns an error if the node is absent, the new content is invalid, or a new reference
    /// would create a cycle.
    #[inline]
    pub fn replace(&mut self, id: NodeId, kind: NodeKind) -> Result<(), Error> {
        if let Err(error) = self.validate_kind(&kind) {
            self.node(id)?;
            return Err(error);
        }
        if let NodeKind::Reference(target, _) = &kind {
            self.node(id)?;
            self.validate_edge(id, *target)?;
        }
        if self.referrers.is_some() {
            self.unlink_reference(id)?;
        }
        self.link_reference(id, &kind);
        let revision = self.clock.next();
        let parent = self.nodes.replace_kind(id, kind, revision)?;
        if self.referrers.is_none() {
            self.touch_siblings(parent, revision)?;
        } else {
            self.finish_siblings()?;
            self.touch_dependents(id, parent, revision)?;
        }
        Ok(())
    }

    /// Moves a subtree. The index addresses the destination after detaching it.
    ///
    /// # Errors
    /// Returns an error for an absent node or parent, an out-of-range destination index, or a
    /// cycle.
    pub fn reparent(
        &mut self,
        id: NodeId,
        parent: Option<NodeId>,
        index: usize,
    ) -> Result<(), Error> {
        let old_parent = self.node(id)?.parent;
        let len = self.children(parent)?.len() - usize::from(parent == old_parent);
        if index > len {
            return Err(Error::ChildIndex { index, len });
        }
        if let Some(parent) = parent
            && old_parent != Some(parent)
        {
            self.validate_edge(parent, id)?;
        }
        // Both nodes and the post-detach index are validated before mutation.
        // Removing the old edge cannot introduce a cycle or invalidate a node.
        self.finish_siblings()?;
        self.detach(id)?;
        self.attach(parent, index, id)?;
        self.node_mut(id)?.parent = parent;
        let revision = self.clock.next();
        self.touch(old_parent, revision)?;
        self.touch(parent, revision)?;
        Ok(())
    }

    /// Changes only the order of an existing child list, preserving all node
    /// identities and edges. A parent of `None` reorders the roots.
    ///
    /// # Errors
    /// Returns an error for an absent parent or an order that fails to preserve the existing
    /// child set.
    pub fn reorder_children(
        &mut self,
        parent: Option<NodeId>,
        order: Vec<NodeId>,
    ) -> Result<(), Error> {
        let children = self.children(parent)?;
        if children == order {
            return Ok(());
        }
        let _span = tracing::trace_span!("scene.retain_update", children = order.len()).entered();
        let mut seen = HashSet::with_capacity(order.len());
        if children.len() != order.len()
            || order.iter().any(|&id| {
                !seen.insert(id) || self.node(id).map_or(true, |node| node.parent != parent)
            })
        {
            return Err(Error::InvalidChildOrder);
        }
        // With zero or one child, any valid order equals the current order.
        self.finish_siblings()?;
        *self.children_mut(parent)? = Children::Many(Arc::new(order));
        let revision = self.clock.next();
        self.touch(parent, revision)?;
        Ok(())
    }

    /// Removes the ownership subtree, but not referenced definitions.
    /// Fails atomically if any surviving node references a removed node.
    ///
    /// # Errors
    /// Returns an error for an absent node or a surviving reference into the subtree.
    pub fn remove(&mut self, id: NodeId) -> Result<(), Error> {
        self.node(id)?;
        let mut removed = BTreeSet::new();
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            removed.insert(current);
            stack.extend(self.node(current)?.children());
        }
        if let Some(referrers) = &self.referrers {
            for target in &removed {
                if referrers
                    .get(target)
                    .is_some_and(|refs| refs.iter().any(|id| !removed.contains(id)))
                {
                    return Err(Error::SubtreeReferenced(*target));
                }
            }
        }
        self.finish_siblings()?;
        let revision = self.clock.next();
        self.touch(self.node(id)?.parent, revision)?;
        self.detach(id)?;
        for id in removed {
            self.unlink_reference(id)?;
            self.nodes.remove(id);
        }
        Ok(())
    }

    fn node(&self, id: NodeId) -> Result<&Node, Error> {
        self.nodes.get(id).ok_or(Error::MissingNode(id))
    }
    fn node_mut(&mut self, id: NodeId) -> Result<&mut Node, Error> {
        self.nodes.get_mut(id).ok_or(Error::MissingNode(id))
    }
    fn children_mut(&mut self, parent: Option<NodeId>) -> Result<&mut Children, Error> {
        match parent {
            Some(id) => Ok(&mut self.node_mut(id)?.children),
            None => Ok(&mut self.roots),
        }
    }
    fn attach(&mut self, parent: Option<NodeId>, index: usize, id: NodeId) -> Result<(), Error> {
        let children = self.children_mut(parent)?;
        let len = children.as_slice().len();
        if index > len {
            return Err(Error::ChildIndex { index, len });
        }
        children.insert(index, id);
        Ok(())
    }
    fn detach(&mut self, id: NodeId) -> Result<(), Error> {
        let parent = self.node(id)?.parent;
        self.children_mut(parent)?.remove(id);
        Ok(())
    }
    fn validate_kind(&self, kind: &NodeKind) -> Result<(), Error> {
        match kind {
            NodeKind::LayerBlur(sigma) => blur::validate_sigma(*sigma)?,
            NodeKind::SurfaceLayer { rect, .. } => {
                validate_mask_geometry(*rect, CornerRadii::default())?;
            }
            NodeKind::AlphaMask { rect, radii, brush } => {
                validate_mask_geometry(*rect, *radii)?;
                brush.validate()?;
            }
            NodeKind::Reference(id, _) => {
                self.node(*id)?;
            }
            NodeKind::Opacity(value) | NodeKind::Composite { opacity: value, .. }
                if !(0.0..=1.0).contains(value) =>
            {
                return Err(Error::InvalidOpacity);
            }
            NodeKind::Composite { transform, .. }
                if !transform.coefficients().into_iter().all(f64::is_finite) =>
            {
                return Err(Error::InvalidTransform);
            }
            NodeKind::Draw(primitive) => {
                let brush = match primitive {
                    Primitive::BackdropGroup(group) => {
                        blur::validate_sigma(group.sigma)?;
                        for &(rect, radii) in group.panes.iter() {
                            validate_mask_geometry(rect, radii)?;
                        }
                        return Ok(());
                    }
                    Primitive::BackdropBlur { rect, radii, sigma } => {
                        blur::validate_sigma(*sigma)?;
                        validate_mask_geometry(*rect, *radii)?;
                        return Ok(());
                    }
                    Primitive::MaskedBackdropBlur {
                        rect,
                        radii,
                        sigma,
                        mask,
                    } => {
                        blur::validate_sigma(*sigma)?;
                        validate_mask_geometry(*rect, *radii)?;
                        mask
                    }
                    Primitive::Fill(_, _, brush) | Primitive::FillPath(_, _, brush) => brush,
                    Primitive::StrokePath(_, style, brush) => {
                        style.validate()?;
                        brush
                    }
                    Primitive::Stroke(_, _, width, brush) => {
                        StrokeStyle::new(*width).validate()?;
                        brush
                    }
                    Primitive::Image(rect, image) => return validate_image(*rect, Some(image)),
                    Primitive::ExternalTexture(rect, external) => {
                        return validate_image(*rect, external.fallback.as_ref());
                    }
                    Primitive::Glyph(glyph) => {
                        if glyph.font.bytes().is_empty()
                            || !glyph.size.is_finite()
                            || glyph.size <= 0.0
                            || !glyph.origin.x().is_finite()
                            || !glyph.origin.y().is_finite()
                            || !glyph.color.to_srgb().into_iter().all(f32::is_finite)
                        {
                            return Err(Error::InvalidGlyph);
                        }
                        return Ok(());
                    }
                };
                brush.validate()?;
            }
            _ => {}
        }
        Ok(())
    }
    fn validate_edge(&self, source: NodeId, target: NodeId) -> Result<(), Error> {
        // The existing graph is acyclic. An added edge can only create a cycle
        // if its target already reaches its source through children/references.
        if self.referrers.is_none() {
            let mut ancestor = Some(source);
            while let Some(id) = ancestor {
                if id == target {
                    return Err(Error::Cycle);
                }
                ancestor = self.node(id)?.parent;
            }
            return Ok(());
        }
        let mut visited = BTreeSet::new();
        let mut stack = vec![target];
        while let Some(current) = stack.pop() {
            if current == source {
                return Err(Error::Cycle);
            }
            if !visited.insert(current) {
                continue;
            }
            let node = self.node(current)?;
            stack.extend(node.children());
            if let NodeKind::Reference(target, _) = node.kind {
                stack.push(target);
            }
        }
        Ok(())
    }
    fn canonical(&self) -> Vec<(NodeKind, usize)> {
        let mut order = Vec::new();
        let mut stack: Vec<_> = self.roots().iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            if let Some(node) = self.nodes.get(id) {
                order.push(id);
                stack.extend(node.children().iter().rev());
            }
        }
        let ids: BTreeMap<_, _> = order
            .iter()
            .enumerate()
            .map(|(i, id)| (*id, NodeId(i as u64)))
            .collect();
        order
            .iter()
            .filter_map(|id| self.nodes.get(*id))
            .map(|node| {
                let mut kind = node.kind.clone();
                if let NodeKind::Reference(target, _) = &mut kind
                    && let Some(canonical) = ids.get(target)
                {
                    *target = *canonical;
                }
                (kind, node.children().len())
            })
            .collect()
    }
}
impl PartialEq for Scene {
    fn eq(&self, other: &Self) -> bool {
        self.canonical() == other.canonical()
    }
}

fn validate_mask_geometry(rect: Rect, radii: CornerRadii) -> Result<(), Error> {
    if !rect.edges().into_iter().all(f64::is_finite)
        || !radii
            .values()
            .into_iter()
            .all(|r| r.is_finite() && r >= 0.0)
    {
        return Err(Error::InvalidBackdropMask);
    }
    Ok(())
}

fn validate_image(rect: Rect, image: Option<&RgbaImage>) -> Result<(), Error> {
    if image.is_some_and(|image| image.width() == 0 || image.height() == 0)
        || !rect.edges().iter().all(|value| value.is_finite())
        || rect.size().width() <= 0.0
        || rect.size().height() <= 0.0
    {
        return Err(Error::InvalidImage);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
