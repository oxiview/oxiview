//! Retained composition state and transform sampling for the UI tree.

use super::{Node, NodeId, UiCommandSender, UiCommands, UiError, UiTree, commands::Command};
use oxiview_base::{Affine, Point};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Composite {
    pub(super) transform: Affine,
    pub(super) opacity: f64,
}

#[derive(Default)]
pub(super) struct Overrides {
    explicit: Option<Composite>,
    animated: Option<Composite>,
    repeating: Option<Affine>,
}

impl Overrides {
    fn is_empty(&self) -> bool {
        self.explicit.is_none() && self.animated.is_none() && self.repeating.is_none()
    }
}

fn sample(overrides: Option<&Overrides>) -> Option<&Composite> {
    let overrides = overrides?;
    overrides.explicit.as_ref().or(overrides.animated.as_ref())
}

fn compose(transform: Affine, opacity: f64, overrides: Option<&Overrides>) -> Composite {
    let mut composite = sample(overrides)
        .copied()
        .unwrap_or(Composite { transform, opacity });
    if let Some(rotation) = overrides.and_then(|overrides| overrides.repeating)
        && rotation != Affine::IDENTITY
    {
        let transform = rotation.then(composite.transform);
        // An extreme finite pivot or base transform can overflow the product.
        if transform.coefficients().into_iter().all(f64::is_finite) {
            composite.transform = transform;
        }
    }
    composite
}

impl UiTree {
    pub(super) fn has_composite_override(&self, slot: usize) -> bool {
        sample(self.visual.composites.get(slot)).is_some()
    }

    pub(super) fn composite(&self, node: &Node) -> Composite {
        compose(
            node.style.transform,
            node.style.opacity,
            self.visual.composites.get(node.id.slot),
        )
    }

    pub(super) fn is_composited(&self, node: &Node) -> bool {
        let overrides = self.visual.composites.get(node.id.slot);
        let (transform, opacity) = sample(overrides)
            .map_or((&node.style.transform, node.style.opacity), |sample| {
                (&sample.transform, sample.opacity)
            });
        opacity < 1.0
            || transform != &Affine::IDENTITY
            || overrides.is_some_and(|overrides| overrides.repeating.is_some())
    }

    fn repeating_transform(&self, id: NodeId) -> Option<Affine> {
        self.visual
            .composites
            .get(id.slot)
            .and_then(|overrides| overrides.repeating)
    }
}

impl UiTree {
    /// Sets an absolute transform and opacity override for this node and its subtree.
    ///
    /// The affine acts about the node's logical border-box origin. Opacity must
    /// be in `0..=1` and the affine coefficients must be finite. A singular affine
    /// is accepted and excludes the subtree from geometric hit testing.
    pub fn set_composite(
        &mut self,
        id: NodeId,
        transform: Affine,
        opacity: f64,
    ) -> Result<(), UiError> {
        self.update_composite(id, Some((transform, opacity)), |state| &mut state.explicit)
    }

    /// Clears the explicit override, revealing the active style sample or resolved style.
    pub fn clear_composite(&mut self, id: NodeId) -> Result<(), UiError> {
        self.update_composite(id, None, |state| &mut state.explicit)
    }

    pub(crate) fn set_animated_composite(
        &mut self,
        id: NodeId,
        sample: Option<(Affine, f64)>,
    ) -> Result<(), UiError> {
        self.update_composite(id, sample, |state| &mut state.animated)
    }

    fn update_composite(
        &mut self,
        id: NodeId,
        sample: Option<(Affine, f64)>,
        slot: fn(&mut Overrides) -> &mut Option<Composite>,
    ) -> Result<(), UiError> {
        let (style_transform, style_opacity) = {
            let style = &self.node(id)?.style;
            (style.transform, style.opacity)
        };
        let changed = if let Some((transform, opacity)) = sample {
            if !(0.0..=1.0).contains(&opacity) {
                return Err(oxiview_scene::Error::InvalidOpacity.into());
            }
            if !transform.coefficients().into_iter().all(f64::is_finite) {
                return Err(oxiview_scene::Error::InvalidTransform.into());
            }
            let overrides = self
                .visual
                .composites
                .get_or_insert_with(id.slot, Overrides::default)?;
            let previous = compose(style_transform, style_opacity, Some(overrides));
            *slot(overrides) = Some(Composite { transform, opacity });
            let current = compose(style_transform, style_opacity, Some(overrides));
            current != previous
        } else if let Some(overrides) = self.visual.composites.get_mut(id.slot) {
            let previous = compose(style_transform, style_opacity, Some(overrides));
            *slot(overrides) = None;
            let current = compose(style_transform, style_opacity, Some(overrides));
            if overrides.is_empty() {
                self.visual.composites.remove(id.slot);
            }
            current != previous
        } else {
            false
        };
        if changed {
            self.dirty_composite(id);
        }
        Ok(())
    }

    pub(super) fn set_repeating_transform(
        &mut self,
        id: NodeId,
        transform: Option<Affine>,
    ) -> Result<bool, UiError> {
        self.node(id)?;
        if self.repeating_transform(id) == transform {
            return Ok(false);
        }
        let (style_transform, style_opacity) = {
            let style = &self.node(id)?.style;
            (style.transform, style.opacity)
        };
        let previous = compose(
            style_transform,
            style_opacity,
            self.visual.composites.get(id.slot),
        );
        let was_composited = {
            let node = self.node(id)?;
            self.is_composited(node)
        };
        let mut remove = false;
        if let Some(transform) = transform {
            self.visual
                .composites
                .get_or_insert_with(id.slot, Overrides::default)?
                .repeating = Some(transform);
        } else if let Some(overrides) = self.visual.composites.get_mut(id.slot) {
            overrides.repeating = None;
            remove = overrides.is_empty();
        }
        if remove {
            self.visual.composites.remove(id.slot);
        }
        let current = compose(
            style_transform,
            style_opacity,
            self.visual.composites.get(id.slot),
        );
        let now_composited = {
            let node = self.node(id)?;
            self.is_composited(node)
        };
        let changed = current != previous || now_composited != was_composited;
        if changed {
            self.dirty_composite(id);
        }
        Ok(changed)
    }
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
