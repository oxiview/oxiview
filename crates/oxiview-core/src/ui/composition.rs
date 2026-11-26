use super::{Node, NodeId, UiError, UiTree};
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

impl Node {
    pub(super) fn composite_override(&self) -> Option<&Composite> {
        let overrides = self.composite_overrides.as_deref()?;
        overrides.explicit.as_ref().or(overrides.animated.as_ref())
    }

    pub(super) fn composite(&self) -> Composite {
        let mut composite = self.composite_override().copied().unwrap_or(Composite {
            transform: self.style.transform,
            opacity: self.style.opacity,
        });
        if let Some(rotation) = self.repeating_transform()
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

    fn repeating_transform(&self) -> Option<Affine> {
        self.composite_overrides.as_ref()?.repeating
    }

    pub(super) fn is_composited(&self) -> bool {
        let (transform, opacity) = self
            .composite_override()
            .map_or((&self.style.transform, self.style.opacity), |sample| {
                (&sample.transform, sample.opacity)
            });
        opacity < 1.0 || transform != &Affine::IDENTITY || self.repeating_transform().is_some()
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
        let node = self.node_mut(id)?;
        let previous = node.composite();
        if let Some((transform, opacity)) = sample {
            if !(0.0..=1.0).contains(&opacity) {
                return Err(oxiview_scene::Error::InvalidOpacity.into());
            }
            if !transform.coefficients().into_iter().all(f64::is_finite) {
                return Err(oxiview_scene::Error::InvalidTransform.into());
            }
            let overrides = node
                .composite_overrides
                .get_or_insert_with(Default::default);
            *slot(overrides) = Some(Composite { transform, opacity });
        } else if let Some(overrides) = &mut node.composite_overrides {
            *slot(overrides) = None;
            if overrides.is_empty() {
                node.composite_overrides = None;
            }
        }
        if node.composite() != previous {
            self.dirty_composite(id);
        }
        Ok(())
    }

    pub(super) fn set_repeating_transform(
        &mut self,
        id: NodeId,
        transform: Option<Affine>,
    ) -> Result<bool, UiError> {
        let node = self.node_mut(id)?;
        if node.repeating_transform() == transform {
            return Ok(false);
        }
        let previous = node.composite();
        let was_composited = node.is_composited();
        if let Some(transform) = transform {
            node.composite_overrides
                .get_or_insert_with(Default::default)
                .repeating = Some(transform);
        } else if let Some(overrides) = &mut node.composite_overrides {
            overrides.repeating = None;
            if overrides.is_empty() {
                node.composite_overrides = None;
            }
        }
        let changed = node.composite() != previous || node.is_composited() != was_composited;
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
