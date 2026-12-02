//! Encodes retained scenes into painter-order commands without mutating the source tree.

use crate::{BlendMode, Brush, Clip, Error, NodeId, NodeKind, Primitive, Scene};
use oxiview_base::Affine;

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
    /// Paint geometry with its resolved transform and complete clip intersection.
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

/// Complete painter-order operation, including group blending and opacity.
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
    /// Composite the completed layer into the enclosing group.
    EndLayer,
}

/// Plain owned renderer input. References are expanded for each placement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EncodedScene {
    /// Read-only structural stream for draw and opacity inspection.
    /// Renderers use [`Self::operations`] to include the blend mode of each layer.
    pub nodes: EncodedNodes,
}

/// Owned structural stream whose layer indices stay aligned with their blend modes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EncodedNodes {
    items: Vec<EncodedNode>,
    // Entries appear in paint order; ordinary source-over scenes allocate no blend storage.
    blends: Vec<(usize, BlendMode)>,
}

impl EncodedNodes {
    /// Borrows the draw and opacity structure in paint order.
    pub fn as_slice(&self) -> &[EncodedNode] {
        &self.items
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
    /// Whether any isolated layer blends its contents with the backdrop.
    pub fn has_blend_modes(&self) -> bool {
        !self.nodes.blends.is_empty()
    }

    /// Iterates resolved draws and balanced layer boundaries in paint order.
    pub fn operations(&self) -> impl ExactSizeIterator<Item = EncodedOperation<'_>> {
        let mut blends = self.nodes.blends.iter().copied().peekable();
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

enum Work {
    Visit(NodeId),
    RestoreTransform(Affine),
    PopClip,
    EndOpacity,
}

fn resolve_primitive(primitive: &Primitive) -> Primitive {
    let mut resolved = primitive.clone();
    let brush = match &mut resolved {
        Primitive::Fill(_, _, brush)
        | Primitive::Stroke(_, _, _, brush)
        | Primitive::StrokePath(_, _, brush)
        | Primitive::FillPath(_, _, brush) => brush,
        Primitive::Glyph(_) | Primitive::Image(..) => return resolved,
    };
    let stops = match brush {
        Brush::LinearGradient(start, end, stops) if start == end => stops,
        Brush::RadialGradient {
            start_center,
            start_radius,
            end_center,
            end_radius,
            stops,
        } if start_center == end_center && start_radius == end_radius => stops,
        _ => return resolved,
    };
    if let Some(stop) = stops
        .iter()
        .rfind(|stop| stop.position == 0.0)
        .or_else(|| stops.first())
    {
        *brush = Brush::Solid(stop.color);
    }
    resolved
}

impl Scene {
    /// Encodes the selected subtree, including every reference instance.
    ///
    /// Ancestors outside `root` do not contribute state. Later draws paint over
    /// earlier draws. Transform and clip scopes are resolved into each draw;
    /// opacity and blend boundaries remain explicit so each complete group
    /// composites once, including overlapping children. Traversal is iterative.
    ///
    /// # Errors
    /// Returns an error for an absent root or subtree node.
    pub fn encode(&self, root: NodeId) -> Result<EncodedScene, Error> {
        let _span = tracing::debug_span!("scene.encode").entered();
        let mut output = EncodedScene::default();
        let mut transform = Affine::IDENTITY;
        let mut clips = Vec::new();
        let mut stack = vec![Work::Visit(root)];
        while let Some(work) = stack.pop() {
            let id = match work {
                Work::Visit(id) => id,
                Work::RestoreTransform(previous) => {
                    transform = previous;
                    continue;
                }
                Work::PopClip => {
                    clips.pop();
                    continue;
                }
                Work::EndOpacity => {
                    output.nodes.items.push(EncodedNode::EndOpacity);
                    continue;
                }
            };
            let node = self.node(id)?;
            match &node.kind {
                NodeKind::Draw(primitive) => output.nodes.items.push(EncodedNode::Draw {
                    primitive: resolve_primitive(primitive),
                    transform,
                    clips: clips.clone(),
                }),
                NodeKind::Transform(local) | NodeKind::Reference(_, local) => {
                    stack.push(Work::RestoreTransform(transform));
                    transform = local.then(transform);
                }
                NodeKind::Clip(shape) => {
                    clips.push(ResolvedClip {
                        shape: shape.clone(),
                        transform,
                    });
                    stack.push(Work::PopClip);
                }
                NodeKind::Opacity(opacity) => {
                    output.nodes.begin_layer(*opacity, BlendMode::Normal);
                    stack.push(Work::EndOpacity);
                }
                NodeKind::Composite {
                    transform: local,
                    opacity,
                    blend_mode,
                } => {
                    if *local != Affine::IDENTITY {
                        stack.push(Work::RestoreTransform(transform));
                        transform = local.then(transform);
                    }
                    if *blend_mode != BlendMode::Normal || *opacity != 1.0 {
                        output.nodes.begin_layer(*opacity, *blend_mode);
                        stack.push(Work::EndOpacity);
                    }
                }
            }
            stack.extend(node.children().iter().rev().copied().map(Work::Visit));
            if let NodeKind::Reference(target, _) = node.kind {
                stack.push(Work::Visit(target));
            }
        }
        Ok(output)
    }
}
