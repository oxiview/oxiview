//! Mounts the measured image surface and keeps its source, clip and foreground in sync.

use super::{ImageFit, geometry, mask::MaskCache};
use crate::ui::{NodeId, UiError, UiTree, View, node, text::TextNode};
use oxiview_base::{CornerRadii, Rect, RgbaImage, Size};
use oxiview_scene::{Clip, Primitive};
use oxiview_style::{Length, Style};
use std::rc::Rc;

struct ImageNode {
    surface: NodeId,
    source: RgbaImage,
    scale: f64,
    fit: ImageFit,
    mask: Option<Mask>,
    layout_listener: usize,
}

struct Mask {
    foreground: Rc<TextNode>,
    cache: MaskCache,
}

pub(super) fn viewport() -> View {
    let mut style = Style {
        hit_test: false,
        ..Style::default()
    };
    style.layout.width = Length::Percent(1.0);
    style.layout.height = Length::Percent(1.0);
    node().style(style)
}

impl UiTree {
    pub(super) fn install_image(
        &mut self,
        id: NodeId,
        source: RgbaImage,
        fit: ImageFit,
        scale: f64,
    ) -> Result<(), UiError> {
        let size = logical_size(&source, scale)?;
        let surface = *self.children(id)?.first().ok_or(UiError::StaleNode)?;
        self.set_intrinsic_size(surface, size)?;
        let mask = self.arena.texts.get(id.slot).map(|text| Mask {
            foreground: Rc::clone(text),
            cache: MaskCache::default(),
        });
        self.set_attachment(
            id,
            ImageNode {
                surface,
                source,
                scale,
                fit,
                mask,
                layout_listener: 0,
            },
        )?;
        // A content-sized viewport keeps the image clip inside the host's padding.
        // Its zero scroll extent leaves wheel input available to scrolling ancestors.
        self.set_scroll_content_extent(surface, Size::default())?;
        self.observe_image_layout(id, surface)
    }

    /// Replaces a mounted image's straight-sRGB RGBA8 source or a mask's alpha template.
    /// A size change updates the intrinsic logical dimensions on the window thread.
    ///
    /// # Errors
    /// Returns an error for a stale or non-image node, an unrepresentable logical
    /// size, or a failure to invalidate the retained layout or drawing state.
    pub fn set_image(&mut self, id: NodeId, source: RgbaImage) -> Result<(), UiError> {
        let state = self
            .attachment::<ImageNode>(id)?
            .ok_or_else(|| UiError::View("node has no image source".into()))?;
        if source == state.source {
            return Ok(());
        }
        let surface = state.surface;
        let size = logical_size(&source, state.scale)?;
        self.set_intrinsic_size(surface, size)?;
        self.attachment_mut::<ImageNode>(id)?
            .ok_or(UiError::StaleNode)?
            .source = source;
        self.refresh_image(id)
    }

    pub(in crate::ui) fn image_style_applied(
        &mut self,
        id: NodeId,
        radii_changed: bool,
        insets_changed: bool,
    ) -> Result<(), UiError> {
        let Some(state) = self
            .arena
            .attachments
            .get(id.slot)
            .and_then(|slot| slot.get::<ImageNode>())
        else {
            return Ok(());
        };
        if !self.contains(state.surface) {
            return Ok(());
        }
        let mask = state.mask.is_some();
        if insets_changed {
            let surface = state.surface;
            let index = state.layout_listener;
            // Redistributing padding can move the surface without resizing it.
            // Observe the next committed box even when viewport dimensions match.
            if let Some(listeners) = self.spatial.scroll_listeners.get_mut(surface.slot)
                && index < listeners.len()
            {
                listeners.remove(index);
            }
            self.observe_image_layout(id, surface)?;
        } else if radii_changed {
            self.refresh_image(id)?;
        }
        // Text appearance is committed immediately after the box style. Its paint
        // or measure invalidation then publishes the new mask pixels.
        self.pending_mask = mask.then_some(id);
        Ok(())
    }

    pub(in crate::ui) fn refresh_pending_mask(&mut self) -> Result<(), UiError> {
        if let Some(id) = self.pending_mask.take()
            && let Ok(Some(state)) = self.attachment::<ImageNode>(id)
            && self.contains(state.surface)
        {
            self.refresh_image(id)?;
        }
        Ok(())
    }

    fn observe_image_layout(&mut self, id: NodeId, surface: NodeId) -> Result<(), UiError> {
        let index = self
            .spatial
            .scroll_listeners
            .get(surface.slot)
            .map_or(0, Vec::len);
        self.attachment_mut::<ImageNode>(id)?
            .ok_or(UiError::StaleNode)?
            .layout_listener = index;
        self.add_scroll_listener(surface, move |_, tree| tree.refresh_image(id))
    }

    fn refresh_image(&mut self, id: NodeId) -> Result<(), UiError> {
        let host = self.node(id)?;
        let layout = host.layout;
        let radii = host.style.border_radii;
        let state = self
            .attachment_mut::<ImageNode>(id)?
            .ok_or(UiError::StaleNode)?;
        let surface = state.surface;
        let intrinsic = geometry::intrinsic_size(&state.source, state.scale);
        let Some(placement) = geometry::placement(layout, radii, state.fit, intrinsic) else {
            return self.set_content(surface, Vec::new());
        };
        let image = match &mut state.mask {
            Some(mask) => mask
                .cache
                .resolve(&state.source, mask.foreground.appearance().color)?,
            None => state.source.clone(),
        };
        let corners = match placement.clip {
            Some(Clip::RoundedRect(_, corners)) => corners,
            _ => CornerRadii::default(),
        };
        if self.node(surface)?.style.border_radii != corners {
            let mut style = self.node(surface)?.style.clone();
            style.border_radii = corners;
            self.apply_style(surface, style)?;
        }
        let origin = self.node(surface)?.layout.location;
        let [x0, y0, x1, y1] = placement.target.edges();
        let rect = Rect::new(
            x0 - origin.x(),
            y0 - origin.y(),
            x1 - origin.x(),
            y1 - origin.y(),
        );
        self.set_content(surface, vec![Primitive::Image(rect, image)])
    }
}

fn logical_size(source: &RgbaImage, scale: f64) -> Result<Size, UiError> {
    let size = geometry::intrinsic_size(source, scale);
    if !scale.is_finite()
        || scale <= 0.0
        || ![size.width(), size.height()]
            .into_iter()
            .all(|length| length <= f64::from(f32::MAX))
    {
        return Err(UiError::View(
            "invalid intrinsic image scale or dimensions".into(),
        ));
    }
    Ok(size)
}
