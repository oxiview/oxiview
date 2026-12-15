//! Projects solver geometry into logical layout boxes and publishes validated results.

use super::{Adapter, Updates, valid_extent};
use crate::*;
use oxiview_base::{Point, Size};
use taffy::NodeId;

impl<T: LayoutTree> Adapter<'_, T> {
    fn layout_box(&self, key: NodeId) -> Result<(T::NodeId, LayoutBox), LayoutError> {
        let inputs = self.inputs(key).ok_or(LayoutError::InvalidTree)?;
        if !self.tree.contains_node(inputs.id) {
            return Err(LayoutError::InvalidTree);
        }
        let geometry = self.geometry(key).ok_or(LayoutError::InvalidGeometry)?;
        let raw = geometry.raw;
        let mut x = f64::from(raw.location.x);
        let mut y = f64::from(raw.location.y);
        if let Some(owner) = geometry.hoisted_by {
            // An out-of-flow box is positioned relative to its containing
            // block. Subtract the intervening static ancestors' translations
            // to publish geometry relative to its structural parent.
            let mut current = inputs
                .parent
                .and_then(|id| self.key(id))
                .ok_or(LayoutError::InvalidTree)?;
            let mut depth = 1;
            while current != owner {
                if depth >= MAX_LAYOUT_DEPTH {
                    return Err(LayoutError::InvalidTree);
                }
                let parent_geometry = self.geometry(current).ok_or(LayoutError::InvalidGeometry)?;
                x -= f64::from(parent_geometry.raw.location.x);
                y -= f64::from(parent_geometry.raw.location.y);
                current = self
                    .inputs(current)
                    .and_then(|node| node.parent)
                    .and_then(|id| self.key(id))
                    .ok_or(LayoutError::InvalidTree)?;
                depth += 1;
            }
        }
        let overflow = raw.scrollable_overflow_rect;
        let content_width = f64::from(overflow.right - overflow.left);
        let content_height = f64::from(overflow.bottom - overflow.top);
        if !x.is_finite()
            || !y.is_finite()
            || ![
                raw.margin.left,
                raw.margin.right,
                raw.margin.top,
                raw.margin.bottom,
            ]
            .into_iter()
            .all(f32::is_finite)
            || ![
                raw.size.width,
                raw.size.height,
                raw.padding.left,
                raw.padding.right,
                raw.padding.top,
                raw.padding.bottom,
                raw.border.left,
                raw.border.right,
                raw.border.top,
                raw.border.bottom,
            ]
            .into_iter()
            .map(f64::from)
            .all(valid_extent)
            || ![content_width, content_height]
                .into_iter()
                .all(valid_extent)
        {
            return Err(LayoutError::InvalidGeometry);
        }
        Ok((
            inputs.id,
            LayoutBox {
                location: Point::new(x, y),
                size: Size::new(f64::from(raw.size.width), f64::from(raw.size.height)),
                content_size: Size::new(content_width, content_height),
                margin: convert_edges(raw.margin),
                padding: convert_edges(raw.padding),
                border: convert_edges(raw.border),
            },
        ))
    }

    pub(super) fn finish(mut self) -> Result<Updates<T::NodeId>, LayoutError> {
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        let mut results = Vec::new();
        if self.full_order.is_empty() {
            results.reserve(self.updates.geometry.len());
            for &key in self.updates.geometry.keys() {
                results.push(self.layout_box(key)?);
            }
        } else {
            results.reserve(self.full_order.len());
            for &id in &self.full_order {
                let key = self.key(id).ok_or(LayoutError::InvalidTree)?;
                results.push(self.layout_box(key)?);
            }
        }
        for (id, geometry) in results {
            self.tree.set_layout(id, geometry);
        }
        Ok(self.updates)
    }
}

fn convert_edges(v: taffy::Rect<f32>) -> Edges<f64> {
    Edges {
        left: f64::from(v.left),
        right: f64::from(v.right),
        top: f64::from(v.top),
        bottom: f64::from(v.bottom),
    }
}
