//! Retained composition state and transform sampling for the UI tree.

use super::{
    Node, NodeId, UiCommandSender, UiCommands, UiError, UiTree, commands::Command,
    motion::inverse_box,
};
use oxiview_base::{Affine, Point, Rect, Size};
use oxiview_style::{BlendMode, Length, Style, TransformOrigin};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Composite {
    pub(super) transform: Affine,
    pub(super) opacity: f64,
}

/// Unplaced style channels stay independent so an interrupted scale transition keeps its velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct CompositeStyle {
    pub(super) transform: Affine,
    pub(super) scale: f64,
    pub(super) opacity: f64,
}

impl From<&Style> for CompositeStyle {
    fn from(style: &Style) -> Self {
        Self {
            transform: style.transform,
            scale: style.scale,
            opacity: style.opacity,
        }
    }
}

impl CompositeStyle {
    fn resolve(self, origin: TransformOrigin, size: Size) -> Composite {
        let transform = if self.scale == 1.0 {
            self.transform
        } else {
            Affine::new([self.scale, 0.0, 0.0, self.scale, 0.0, 0.0]).then(self.transform)
        };
        let transform = if origin == TransformOrigin::TOP_LEFT || transform == Affine::IDENTITY {
            transform
        } else {
            let axis = |value, extent| match value {
                Length::Points(points) => points,
                Length::Percent(fraction) => fraction * extent,
                // Style validation excludes Auto before nodes enter the tree.
                Length::Auto => 0.0,
            };
            let anchor = Point::new(axis(origin.x, size.width()), axis(origin.y, size.height()));
            place_transform(transform, anchor)
        };
        Composite {
            transform,
            opacity: self.opacity,
        }
    }
}

#[derive(Default)]
pub(super) struct Overrides {
    explicit: Option<Composite>,
    animated: Option<CompositeStyle>,
    repeating: Option<Affine>,
    layout: Option<Affine>,
}

impl Overrides {
    fn is_empty(&self) -> bool {
        self.explicit.is_none()
            && self.animated.is_none()
            && self.repeating.is_none()
            && self.layout.is_none()
    }
}

impl UiTree {
    pub(super) fn style_composite_changed(&self, node: &Node, next: &Style) -> bool {
        // Explicit transform and opacity overrides leave the node’s filters and blend mode intact.
        if node.style.blend_mode != next.blend_mode
            || node.style.blur != next.blur
            || node.style.backdrop_blur != next.backdrop_blur
            || node.style.backdrop_quality != next.backdrop_quality
        {
            return true;
        }
        let overrides = self.visual.composites.get(node.id.slot);
        if overrides.is_some_and(|state| state.explicit.is_some()) {
            return false;
        }
        let old = &node.style;
        old.transform_origin != next.transform_origin
            || (overrides.is_none_or(|state| state.animated.is_none())
                && (old.transform != next.transform
                    || old.scale != next.scale
                    || old.opacity != next.opacity))
    }

    pub(super) fn composite(&self, node: &Node) -> Composite {
        self.resolve_composite(node, true)
    }

    fn resolve_composite(&self, node: &Node, include_layout: bool) -> Composite {
        let overrides = self.visual.composites.get(node.id.slot);
        let mut composite = overrides
            .and_then(|state| state.explicit)
            .unwrap_or_else(|| {
                overrides
                    .and_then(|state| state.animated)
                    .unwrap_or_else(|| CompositeStyle::from(&node.style))
                    .resolve(node.style.transform_origin, node.layout.size)
            });
        if let Some(rotation) = overrides.and_then(|state| state.repeating)
            && rotation != Affine::IDENTITY
        {
            let transform = rotation.then(composite.transform);
            // An extreme finite pivot or base transform can overflow the product.
            if transform.coefficients().into_iter().all(f64::is_finite) {
                composite.transform = transform;
            }
        }
        if include_layout && let Some(layout) = overrides.and_then(|state| state.layout) {
            let transform = composite.transform.then(layout);
            if transform.coefficients().into_iter().all(f64::is_finite) {
                composite.transform = transform;
            }
        }
        composite
    }

    pub(super) fn is_composited(&self, node: &Node) -> bool {
        let composite = self.composite(node);
        self.visual.layers.roots.contains(node.id.slot)
            || composite.opacity < 1.0
            || node.style.blur > 0.0
            || node.style.blend_mode != BlendMode::Normal
            || composite.transform != Affine::IDENTITY
            || self.repeating_transform(node.id).is_some()
    }

    fn repeating_transform(&self, id: NodeId) -> Option<Affine> {
        self.visual
            .composites
            .get(id.slot)
            .and_then(|overrides| overrides.repeating)
    }

    /// Sets an absolute transform and opacity override for this node and its subtree.
    ///
    /// The affine acts about the node's logical border-box top left and replaces both
    /// style transforms and scale. Opacity must be in `0..=1` and the affine coefficients
    /// must be finite. A singular affine excludes the subtree from geometric hit testing.
    pub fn set_composite(
        &mut self,
        id: NodeId,
        transform: Affine,
        opacity: f64,
    ) -> Result<(), UiError> {
        if !(0.0..=1.0).contains(&opacity) {
            return Err(oxiview_scene::Error::InvalidOpacity.into());
        }
        if !transform.coefficients().into_iter().all(f64::is_finite) {
            return Err(oxiview_scene::Error::InvalidTransform.into());
        }
        self.update_composite(id, Some(Composite { transform, opacity }), |state| {
            &mut state.explicit
        })?;
        Ok(())
    }

    /// Clears the explicit override, revealing the active style sample or resolved style.
    pub fn clear_composite(&mut self, id: NodeId) -> Result<(), UiError> {
        self.update_composite(id, None, |state| &mut state.explicit)?;
        Ok(())
    }

    pub(super) fn set_style_composite_sample(
        &mut self,
        id: NodeId,
        sample: Option<CompositeStyle>,
    ) -> Result<bool, UiError> {
        self.update_composite(id, sample, |state| &mut state.animated)
    }

    pub(super) fn set_repeating_transform(
        &mut self,
        id: NodeId,
        transform: Option<Affine>,
    ) -> Result<bool, UiError> {
        self.update_composite(id, transform, |state| &mut state.repeating)
    }

    /// Logical window border box after authored transforms and, optionally, layout motion.
    pub(super) fn layout_motion_bounds(
        &self,
        id: NodeId,
        include_flip: bool,
    ) -> Result<Rect, UiError> {
        let node = self.node(id)?;
        let parent_space = self.layout_motion_space(id, include_flip)?;
        let local = self.resolve_composite(node, include_flip).transform;
        Ok(project_box(local.then(parent_space), node.layout.size))
    }

    /// A faster child transition must hold its final window box while its parent still moves.
    pub(super) fn has_layout_motion_ancestor(&self, id: NodeId) -> Result<bool, UiError> {
        for node in self.ancestors(id) {
            let node = node?;
            if node.id != id
                && self
                    .visual
                    .composites
                    .get(node.id.slot)
                    .is_some_and(|entry| entry.layout.is_some())
            {
                return Ok(true);
            }
            if self.is_overlay_node(node.id) {
                break;
            }
        }
        Ok(false)
    }

    /// Fits the node to a sampled window box after its moving ancestors have been sampled.
    pub(super) fn set_layout_presentation(
        &mut self,
        id: NodeId,
        desired: Option<Rect>,
    ) -> Result<bool, UiError> {
        let transform = if let Some(desired) = desired {
            let node = self.node(id)?;
            let parent_space = self.layout_motion_space(id, true)?;
            let local = self.resolve_composite(node, false).transform;
            let current = project_box(local.then(parent_space), node.layout.size);
            // Conjugation expresses the window-space correction just outside the
            // node's authored transform. A singular parent cannot project it back.
            local_box_correction(parent_space, current, desired)
        } else {
            None
        };
        self.update_composite(id, transform, |state| &mut state.layout)
    }

    /// Maps the node's local border box into the window, excluding its own transform.
    fn layout_motion_space(&self, id: NodeId, include_flip: bool) -> Result<Affine, UiError> {
        let mut transform = Affine::IDENTITY;
        for node in self.ancestors(id) {
            let node = node?;
            if node.id != id {
                transform = transform.then(self.resolve_composite(node, include_flip).transform);
            }
            let location = node.layout.location;
            if self.is_overlay_node(node.id) {
                transform = transform.then(translation(location.x(), location.y()));
                break;
            }
            let offset = node
                .parent
                .and_then(|parent| self.spatial.viewports.get(parent.slot))
                .map_or(Point::default(), |view| view.offset);
            transform = transform.then(translation(
                location.x() - offset.x(),
                location.y() - offset.y(),
            ));
        }
        Ok(transform)
    }

    fn update_composite<T: Copy + PartialEq>(
        &mut self,
        id: NodeId,
        value: Option<T>,
        slot: fn(&mut Overrides) -> &mut Option<T>,
    ) -> Result<bool, UiError> {
        let previous = self.composite(self.node(id)?);
        let was_repeating = self.repeating_transform(id).is_some();
        let overrides = if value.is_some() {
            self.visual
                .composites
                .get_or_insert_with(id.slot, Overrides::default)?
        } else if let Some(overrides) = self.visual.composites.get_mut(id.slot) {
            overrides
        } else {
            return Ok(false);
        };
        let field = slot(overrides);
        if *field == value {
            return Ok(false);
        }
        *field = value;
        let repeating = overrides.repeating.is_some();
        if overrides.is_empty() {
            self.visual.composites.remove(id.slot);
        }
        let current = self.composite(self.node(id)?);
        // A repeating identity still establishes a context for its future samples.
        let changed = current != previous
            || (was_repeating != repeating
                && current.transform == Affine::IDENTITY
                && current.opacity == 1.0);
        if changed {
            self.dirty_composite(id);
        }
        Ok(changed)
    }
}

fn project_box(transform: Affine, size: Size) -> Rect {
    let [a, b, c, d, x, y] = transform.coefficients();
    let (ax, cy) = (a * size.width(), c * size.height());
    let (bx, dy) = (b * size.width(), d * size.height());
    Rect::new(
        x + ax.min(0.0) + cy.min(0.0),
        y + bx.min(0.0) + dy.min(0.0),
        x + ax.max(0.0) + cy.max(0.0),
        y + bx.max(0.0) + dy.max(0.0),
    )
}

fn local_box_correction(parent_space: Affine, current: Rect, desired: Rect) -> Option<Affine> {
    let delta = inverse_box(desired, current);
    if delta == Affine::IDENTITY {
        // A running parent can cross its destination with nonzero velocity.
        return Some(Affine::IDENTITY);
    }
    let inverse = parent_space.inverse().ok()?;
    let correction = place_transform(delta, current.origin());
    let transform = parent_space.then(correction).then(inverse);
    transform
        .coefficients()
        .into_iter()
        .all(f64::is_finite)
        .then_some(transform)
}

/// Scene draws and clips use scroll-adjusted logical geometry. Conjugating
/// around that geometry's origin applies a node-local affine in the same space.
pub(super) fn place_transform(transform: Affine, origin: Point) -> Affine {
    if transform.coefficients()[..4] == [1.0, 0.0, 0.0, 1.0] {
        return transform;
    }
    translation(-origin.x(), -origin.y())
        .then(transform)
        .then(translation(origin.x(), origin.y()))
}

fn translation(x: f64, y: f64) -> Affine {
    Affine::new([1.0, 0.0, 0.0, 1.0, x, y])
}

impl UiCommands {
    /// Queues an explicit transform and opacity override for a node and its subtree.
    pub fn set_composite(&mut self, id: NodeId, transform: Affine, opacity: f64) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.set_composite(id, transform, opacity)),
        ));
    }

    /// Queues clearing of an explicit transform and opacity override.
    pub fn clear_composite(&mut self, id: NodeId) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.clear_composite(id)),
        ));
    }
}

impl UiCommandSender {
    /// Queues an explicit transform and opacity override for a node and its subtree.
    pub fn set_composite(
        &self,
        node: NodeId,
        transform: Affine,
        opacity: f64,
    ) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.set_composite(node, transform, opacity)),
        )
    }

    /// Queues clearing of an explicit transform and opacity override.
    pub fn clear_composite(&self, node: NodeId) -> Result<(), UiError> {
        self.mutate(node, Box::new(move |tree, _, _| tree.clear_composite(node)))
    }
}
