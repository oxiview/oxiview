//! Encodes retained scenes into painter-order commands without mutating the source tree.

use crate::{BlendMode, Brush, Clip, Error, LayerId, NodeId, NodeKind, Primitive, Scene};
use oxiview_base::{Affine, Color, CornerRadii, Rect};

/// A clip with its complete local-to-scene transform.
///
/// Keeping the shape and affine together preserves rotated, sheared, and rounded
/// boundaries exactly. All clips on a draw are intersected, not unioned.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedClip {
    /// Original clip geometry.
    pub shape: Clip,
    /// Fully composed transform at the clip's declaration.
    pub transform: Affine,
}

/// An owned operation in paint order, with no retained node references.
#[derive(Clone, Debug, PartialEq)]
#[expect(
    clippy::large_enum_variant,
    reason = "draws carry their stroke geometry inline to avoid a heap allocation per encoded primitive"
)]
pub enum EncodedNode {
    /// Paint geometry with its resolved transform and clips inside the current filter surface.
    Draw {
        /// Local geometry and brush, transformed together.
        primitive: Primitive,
        /// Fully composed local-to-scene transform.
        transform: Affine,
        /// Enclosing clip boundaries with their own resolved transforms.
        clips: Vec<ResolvedClip>,
    },
    /// Begin an isolated compositing group; opacity applies once to its result.
    BeginOpacity(f64),
    /// End the most recent compositing group.
    EndOpacity,
}

/// Complete painter-order operation, including isolated groups and filter boundaries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EncodedOperation<'a> {
    /// Paint local geometry under its composed transform and enclosing clips.
    Draw {
        /// The primitive and its paint in local logical points.
        primitive: &'a Primitive,
        /// Local-to-scene transform.
        transform: &'a Affine,
        /// Intersect all enclosing clips.
        clips: &'a [ResolvedClip],
    },
    /// Open an isolated layer and paint its children on transparent black.
    BeginLayer {
        /// Group opacity in the inclusive unit interval.
        opacity: f64,
        /// Blend the completed group with the enclosing backdrop.
        blend_mode: BlendMode,
    },
    /// Begin an isolated subtree whose completed pixels are blurred before composition.
    BeginLayerBlur {
        /// Gaussian standard deviation in local logical points.
        sigma: f64,
        /// Fully composed transform at the filter declaration.
        transform: &'a Affine,
        /// Intersect these clips once when compositing the filtered result.
        clips: &'a [ResolvedClip],
    },
    /// Begin an isolated subtree whose completed pixels are masked by a local brush alpha channel.
    BeginAlphaMask {
        /// Mask geometry in local logical points.
        rect: Rect,
        /// Circular corner radii of the mask in local logical points.
        radii: CornerRadii,
        /// Brush whose rasterized alpha channel modulates the isolated subtree.
        brush: &'a Brush,
        /// Fully composed transform at the mask declaration.
        transform: &'a Affine,
        /// Intersect these clips once when compositing the masked result.
        clips: &'a [ResolvedClip],
    },
    /// Composite the completed layer into the enclosing group.
    EndLayer,
}

/// Plain owned renderer input. References are expanded for each placement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EncodedScene {
    /// Read-only structural stream for draw and opacity inspection.
    /// Renderers use [`Self::operations`] for blend modes and layer filters.
    pub nodes: EncodedNodes,
}

/// Owned structural stream whose layer indices stay aligned with their compositing metadata.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EncodedNodes {
    items: Vec<EncodedNode>,
    // Entries appear in paint order; ordinary source-over scenes allocate no blend storage.
    blends: Vec<(usize, BlendMode)>,
    // Filtered layers also appear as unit-opacity groups to structural readers.
    blurs: Vec<(usize, LayerBlur)>,
    masks: Vec<(usize, AlphaMaskLayer)>,
    boundaries: Vec<EncodedLayerBoundary>,
    has_backdrop_blur: bool,
}

/// One placement of a repaint boundary in the encoded painter-order stream.
#[derive(Clone, Debug, PartialEq)]
pub struct EncodedLayerBoundary {
    /// Retained identity, shared by references to the same layer.
    pub id: LayerId,
    /// Local bounds of an isolated surface, or `None` for an ordinary repaint boundary.
    pub surface: Option<Rect>,
    /// Version of all content inside this placement, including referenced definitions.
    pub subtree_revision: u64,
    /// Number of enclosing clips already owned by an enclosing filter.
    pub filter_clip_count: usize,
    /// Boundary-local to scene transform.
    pub transform: Affine,
    /// All enclosing clips, including clips applied when an ancestor filter composites.
    pub clips: Vec<ResolvedClip>,
    /// Index of the opening operation.
    pub opening: usize,
    /// Index of its matching end operation, inclusive.
    pub closing: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct LayerBlur {
    sigma: f64,
    transform: Affine,
    clips: Vec<ResolvedClip>,
}

#[derive(Clone, Debug, PartialEq)]
struct AlphaMaskLayer {
    rect: Rect,
    radii: CornerRadii,
    brush: Brush,
    transform: Affine,
    clips: Vec<ResolvedClip>,
}

impl EncodedNodes {
    /// Borrows the draw and opacity structure in paint order.
    pub fn as_slice(&self) -> &[EncodedNode] {
        &self.items
    }

    fn draw(&mut self, primitive: &Primitive, transform: Affine, clips: &[ResolvedClip]) {
        self.has_backdrop_blur |= is_backdrop_blur(primitive);
        self.items.push(EncodedNode::Draw {
            primitive: resolve_primitive(primitive),
            transform,
            clips: clips.to_vec(),
        });
    }

    fn begin_blur(&mut self, sigma: f64, transform: Affine, clips: &[ResolvedClip]) {
        self.blurs.push((
            self.items.len(),
            LayerBlur {
                sigma,
                transform,
                clips: clips.to_vec(),
            },
        ));
        self.begin_layer(1.0, BlendMode::Normal);
    }

    fn begin_alpha_mask(
        &mut self,
        rect: Rect,
        radii: CornerRadii,
        brush: &Brush,
        transform: Affine,
        clips: &[ResolvedClip],
    ) {
        let mut resolved = brush.clone();
        resolve_brush_in_place(&mut resolved);
        self.masks.push((
            self.items.len(),
            AlphaMaskLayer {
                rect,
                radii,
                brush: resolved,
                transform,
                clips: clips.to_vec(),
            },
        ));
        self.begin_layer(1.0, BlendMode::Normal);
    }

    fn begin_layer(&mut self, opacity: f64, blend_mode: BlendMode) {
        if blend_mode != BlendMode::Normal {
            self.blends.push((self.items.len(), blend_mode));
        }
        self.items.push(EncodedNode::BeginOpacity(opacity));
    }
}

impl std::ops::Deref for EncodedNodes {
    type Target = [EncodedNode];

    fn deref(&self) -> &Self::Target {
        self.as_slice()
    }
}

impl IntoIterator for EncodedNodes {
    type Item = EncodedNode;
    type IntoIter = std::vec::IntoIter<EncodedNode>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter()
    }
}

impl<'a> IntoIterator for &'a EncodedNodes {
    type Item = &'a EncodedNode;
    type IntoIter = std::slice::Iter<'a, EncodedNode>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl EncodedScene {
    /// Repaint boundaries in opening order, including each reference placement.
    pub fn repaint_boundaries(&self) -> &[EncodedLayerBoundary] {
        &self.nodes.boundaries
    }

    /// Looks up the boundary that begins at a painter-order operation index.
    pub fn repaint_boundary_at(&self, opening: usize) -> Option<&EncodedLayerBoundary> {
        let boundaries = self.repaint_boundaries();
        let index = boundaries
            .binary_search_by_key(&opening, |boundary| boundary.opening)
            .ok()?;
        boundaries.get(index)
    }

    /// Copies the contents of a surface without its isolation layer or rectangular mask.
    /// Composes `offset` after every resolved scene transform. Enclosing clips stay
    /// with the outer mask. Nested boundaries retain their local IDs and revisions.
    ///
    /// Returns `None` unless `opening` starts a surface. Skipped surfaces are empty.
    pub fn surface_content(&self, opening: usize, offset: Affine) -> Option<Self> {
        let surface = self.repaint_boundary_at(opening)?;
        surface.surface?;
        // The layer and its mask each occupy one slot at either end.
        let start = opening + 2;
        let end = surface.closing - 1;
        let mut nodes = EncodedNodes {
            items: self.nodes.items.get(start..end)?.to_vec(),
            blends: local_entries(&self.nodes.blends, start, end),
            blurs: local_entries(&self.nodes.blurs, start, end),
            masks: local_entries(&self.nodes.masks, start, end),
            ..Default::default()
        };
        let rebase = |transform: &mut Affine, clips: &mut [ResolvedClip]| {
            *transform = transform.then(offset);
            for clip in clips {
                clip.transform = clip.transform.then(offset);
            }
        };
        for item in &mut nodes.items {
            if let EncodedNode::Draw {
                primitive,
                transform,
                clips,
            } = item
            {
                rebase(transform, clips);
                nodes.has_backdrop_blur |= is_backdrop_blur(primitive);
            }
        }
        for (_, blur) in &mut nodes.blurs {
            rebase(&mut blur.transform, &mut blur.clips);
        }
        for (_, mask) in &mut nodes.masks {
            rebase(&mut mask.transform, &mut mask.clips);
        }
        // Only repaint metadata carries the complete clip stack across filters.
        let inherited = surface.clips.len();
        let boundaries = self.repaint_boundaries();
        let first = boundaries.partition_point(|b| b.opening < start);
        for b in boundaries[first..].iter().take_while(|b| b.opening < end) {
            let mut nested = EncodedLayerBoundary {
                opening: b.opening - start,
                closing: b.closing - start,
                clips: b.clips[inherited..].to_vec(),
                filter_clip_count: b.filter_clip_count - inherited,
                ..*b
            };
            rebase(&mut nested.transform, &mut nested.clips);
            nodes.boundaries.push(nested);
        }
        Some(Self { nodes })
    }

    /// Whether rendering requires repaint-boundary isolation.
    pub fn has_repaint_boundaries(&self) -> bool {
        !self.nodes.boundaries.is_empty()
    }

    /// Whether this stream requires sampling an isolated layer or backdrop for blur or masking.
    pub fn has_blurs(&self) -> bool {
        self.nodes.has_backdrop_blur || !self.nodes.blurs.is_empty() || !self.nodes.masks.is_empty()
    }

    /// Whether any isolated layer blends its contents with the backdrop.
    pub fn has_blend_modes(&self) -> bool {
        !self.nodes.blends.is_empty()
    }

    /// Iterates resolved draws and balanced layer boundaries in paint order.
    pub fn operations(&self) -> impl ExactSizeIterator<Item = EncodedOperation<'_>> {
        let mut blends = self.nodes.blends.iter().copied().peekable();
        let mut blurs = self.nodes.blurs.iter().peekable();
        let mut masks = self.nodes.masks.iter().peekable();
        self.nodes
            .iter()
            .enumerate()
            .map(move |(index, node)| match node {
                EncodedNode::Draw {
                    primitive,
                    transform,
                    clips,
                } => EncodedOperation::Draw {
                    primitive,
                    transform,
                    clips,
                },
                EncodedNode::BeginOpacity(opacity) => {
                    while blurs.next_if(|(opening, _)| *opening < index).is_some() {}
                    if let Some((_, blur)) = blurs.next_if(|(opening, _)| *opening == index) {
                        return EncodedOperation::BeginLayerBlur {
                            sigma: blur.sigma,
                            transform: &blur.transform,
                            clips: &blur.clips,
                        };
                    }
                    while masks.next_if(|(opening, _)| *opening < index).is_some() {}
                    if let Some((_, mask)) = masks.next_if(|(opening, _)| *opening == index) {
                        return EncodedOperation::BeginAlphaMask {
                            rect: mask.rect,
                            radii: mask.radii,
                            brush: &mask.brush,
                            transform: &mask.transform,
                            clips: &mask.clips,
                        };
                    }
                    // nth/skip may have advanced the structural iterator past some openings.
                    while blends.next_if(|(opening, _)| *opening < index).is_some() {}
                    let blend_mode = blends
                        .next_if(|(opening, _)| *opening == index)
                        .map_or(BlendMode::Normal, |(_, mode)| mode);
                    EncodedOperation::BeginLayer {
                        opacity: *opacity,
                        blend_mode,
                    }
                }
                EncodedNode::EndOpacity => EncodedOperation::EndLayer,
            })
    }
}

fn local_entries<T: Clone>(entries: &[(usize, T)], start: usize, end: usize) -> Vec<(usize, T)> {
    let first = entries.partition_point(|(index, _)| *index < start);
    entries[first..]
        .iter()
        .take_while(|(index, _)| *index < end)
        .map(|(index, value)| (index - start, value.clone()))
        .collect()
}

fn is_backdrop_blur(primitive: &Primitive) -> bool {
    matches!(
        primitive,
        Primitive::BackdropBlur { .. }
            | Primitive::MaskedBackdropBlur { .. }
            | Primitive::BackdropGroup(_)
    )
}

enum Work {
    Visit(NodeId),
    RestoreTransform(Affine),
    PopClip,
    EndOpacity,
    EndBlur(usize),
    EndBoundary(usize),
}

fn resolve_primitive(primitive: &Primitive) -> Primitive {
    let mut resolved = primitive.clone();
    let brush = match &mut resolved {
        Primitive::Fill(_, _, brush)
        | Primitive::Stroke(_, _, _, brush)
        | Primitive::StrokePath(_, _, brush)
        | Primitive::FillPath(_, _, brush)
        | Primitive::MaskedBackdropBlur { mask: brush, .. } => brush,
        Primitive::Glyph(_)
        | Primitive::Image(..)
        | Primitive::ExternalTexture(..)
        | Primitive::BackdropGroup(_)
        | Primitive::BackdropBlur { .. } => {
            return resolved;
        }
    };
    resolve_brush_in_place(brush);
    resolved
}

fn resolve_brush_in_place(brush: &mut Brush) {
    let stops = match brush {
        Brush::LinearGradient(start, end, stops) if start == end => stops,
        Brush::RadialGradient {
            start_center,
            start_radius,
            end_center,
            end_radius,
            stops,
        } if start_center == end_center && start_radius == end_radius => stops,
        _ => return,
    };
    if let Some(stop) = stops
        .iter()
        .rfind(|stop| stop.position == 0.0)
        .or_else(|| stops.first())
    {
        *brush = Brush::Solid(stop.color);
    }
}

impl Scene {
    /// Encodes the selected subtree, including every reference instance.
    ///
    /// Ancestors outside `root` do not contribute state. Later draws paint over
    /// earlier draws. Transforms and clips are resolved into draws. A blur boundary
    /// takes ownership of its inherited clips for the final filtered composite.
    /// Opacity, blend and filter boundaries remain explicit so each complete group
    /// composites once, including overlapping children. Traversal is iterative.
    ///
    /// # Errors
    /// Returns an error for an absent root or subtree node.
    pub fn encode(&self, root: NodeId) -> Result<EncodedScene, Error> {
        self.encode_with_boundary_filter(root, |_| false)
    }

    /// Encodes a placement without visiting its descendants when the filter returns true.
    /// A skipped boundary retains its opening, closing, placement and revision metadata.
    /// A surface retains its mask even when skipped. Its descendants always encode
    /// together so a surface miss can render independently of the outer cache.
    ///
    /// # Errors
    /// Returns an error for an absent root or subtree node.
    pub fn encode_with_boundary_filter(
        &self,
        root: NodeId,
        mut skip: impl FnMut(&EncodedLayerBoundary) -> bool,
    ) -> Result<EncodedScene, Error> {
        let _span = tracing::debug_span!("scene.encode").entered();
        let mut encoder = Encoder {
            output: EncodedScene::default(),
            transform: Affine::IDENTITY,
            clips: Vec::new(),
            clip_start: 0,
            surface_depth: 0,
            stack: vec![Work::Visit(root)],
        };
        while let Some(work) = encoder.stack.pop() {
            match work {
                Work::Visit(id) => encoder.visit(self, id, &mut skip)?,
                Work::RestoreTransform(previous) => encoder.transform = previous,
                Work::PopClip => {
                    encoder.clips.pop();
                }
                Work::EndOpacity => encoder.output.nodes.items.push(EncodedNode::EndOpacity),
                Work::EndBoundary(index) => {
                    if let Some(boundary) = encoder.output.nodes.boundaries.get_mut(index) {
                        boundary.closing = encoder.output.nodes.items.len();
                        if boundary.surface.is_some() {
                            encoder.surface_depth -= 1;
                        }
                    }
                    encoder.output.nodes.items.push(EncodedNode::EndOpacity);
                }
                Work::EndBlur(previous) => {
                    encoder.output.nodes.items.push(EncodedNode::EndOpacity);
                    encoder.clip_start = previous;
                }
            }
        }
        Ok(encoder.output)
    }
}

struct Encoder {
    output: EncodedScene,
    transform: Affine,
    clips: Vec<ResolvedClip>,
    clip_start: usize,
    surface_depth: usize,
    stack: Vec<Work>,
}

impl Encoder {
    fn begin_boundary(
        &mut self,
        id: LayerId,
        surface: Option<Rect>,
        subtree_revision: u64,
        skip: &mut impl FnMut(&EncodedLayerBoundary) -> bool,
    ) -> bool {
        let nodes = &mut self.output.nodes;
        let opening = nodes.items.len();
        let boundary = EncodedLayerBoundary {
            id,
            surface,
            subtree_revision,
            filter_clip_count: self.clip_start,
            transform: self.transform,
            clips: self.clips.clone(),
            opening,
            closing: opening,
        };
        let skipped = self.surface_depth == 0 && skip(&boundary);
        self.stack.push(Work::EndBoundary(nodes.boundaries.len()));
        nodes.boundaries.push(boundary);
        nodes.begin_layer(1., BlendMode::Normal);
        if let Some(rect) = surface {
            self.surface_depth += 1;
            self.begin_mask(
                rect,
                CornerRadii::default(),
                &Brush::Solid(Color::from_rgba8(255, 255, 255, 255)),
            );
        }
        skipped
    }

    fn begin_mask(&mut self, rect: Rect, radii: CornerRadii, brush: &Brush) {
        self.output.nodes.begin_alpha_mask(
            rect,
            radii,
            brush,
            self.transform,
            &self.clips[self.clip_start..],
        );
        self.stack.push(Work::EndBlur(self.clip_start));
        self.clip_start = self.clips.len();
    }

    fn visit(
        &mut self,
        scene: &Scene,
        id: NodeId,
        skip: &mut impl FnMut(&EncodedLayerBoundary) -> bool,
    ) -> Result<(), Error> {
        let entry = scene.nodes.entry(id).ok_or(Error::MissingNode(id))?;
        let node = &entry.node;
        match &node.kind {
            NodeKind::Draw(Primitive::BackdropGroup(group))
                if group.sigma == 0.
                    || !group.panes.iter().any(|(r, _)| {
                        let [x, y, u, v] = r.edges();
                        x != u && y != v
                    }) => {}
            NodeKind::Draw(
                Primitive::BackdropBlur { sigma: 0.0, .. }
                | Primitive::MaskedBackdropBlur { sigma: 0.0, .. },
            ) => {}
            NodeKind::Draw(primitive) => {
                self.output
                    .nodes
                    .draw(primitive, self.transform, &self.clips[self.clip_start..]);
            }
            NodeKind::Transform(local) | NodeKind::Reference(_, local) => {
                self.stack.push(Work::RestoreTransform(self.transform));
                self.transform = local.then(self.transform);
            }
            NodeKind::Clip(shape) => {
                self.clips.push(ResolvedClip {
                    shape: shape.clone(),
                    transform: self.transform,
                });
                self.stack.push(Work::PopClip);
            }
            NodeKind::Opacity(opacity) => {
                self.output.nodes.begin_layer(*opacity, BlendMode::Normal);
                self.stack.push(Work::EndOpacity);
            }
            NodeKind::Layer(id) | NodeKind::SurfaceLayer { id, .. } => {
                let surface = match node.kind {
                    NodeKind::SurfaceLayer { rect, .. } => Some(rect),
                    _ => None,
                };
                let revision = scene.edits.resolve(entry.subtree_revision);
                if self.begin_boundary(*id, surface, revision, skip) {
                    return Ok(());
                }
            }
            NodeKind::LayerBlur(0.0) => {}
            NodeKind::LayerBlur(sigma) => {
                self.output.nodes.begin_blur(
                    *sigma,
                    self.transform,
                    &self.clips[self.clip_start..],
                );
                self.stack.push(Work::EndBlur(self.clip_start));
                self.clip_start = self.clips.len();
            }
            NodeKind::AlphaMask { rect, radii, brush } => {
                self.begin_mask(*rect, *radii, brush);
            }
            NodeKind::Composite {
                transform: local,
                opacity,
                blend_mode,
            } => {
                if *local != Affine::IDENTITY {
                    self.stack.push(Work::RestoreTransform(self.transform));
                    self.transform = local.then(self.transform);
                }
                if *blend_mode != BlendMode::Normal || *opacity != 1.0 {
                    self.output.nodes.begin_layer(*opacity, *blend_mode);
                    self.stack.push(Work::EndOpacity);
                }
            }
        }
        self.stack
            .extend(node.children().iter().rev().copied().map(Work::Visit));
        if let NodeKind::Reference(target, _) = node.kind {
            self.stack.push(Work::Visit(target));
        }
        Ok(())
    }
}
