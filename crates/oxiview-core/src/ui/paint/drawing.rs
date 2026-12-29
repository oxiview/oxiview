//! Mounts retained node drawing groups, clips, text, and focus rings into the scene.

use super::{
    BorderPainting, CompositeGroup, ContentPainting, DrawHandles, NodePainting, PaintFrame,
    Placement,
    geometry::{PaddingBox, append, focus_ring_shape, normalized_radii, padding_box},
};
use crate::ui::{
    Node, NodeId, UiError, UiTree,
    composition::place_transform,
    editable::EditorDraws,
    text::{IDENTITY_LINEAR, TextScale, TextTransformKey},
    theme::PositionedFocusRing,
};
use oxiview_base::{Affine, CornerRadii, Point, Rect};
use oxiview_layout::LayoutBox;
use oxiview_scene::{BlendMode, NodeId as SceneNodeId, NodeKind, Primitive, Scene};
use oxiview_style::BlendMode as StyleBlendMode;
use std::rc::Rc;

#[derive(Clone, Copy)]
struct PaintScope {
    parent: SceneNodeId,
    context: Option<NodeId>,
    linear: [f64; 4],
}

pub(super) fn linear_of(transform: Affine) -> [f64; 4] {
    let [a, b, c, d, _, _] = transform.coefficients();
    [a, b, c, d]
}

pub(super) fn compose_linear(local: [f64; 4], parent: [f64; 4]) -> [f64; 4] {
    if parent == IDENTITY_LINEAR {
        return local;
    }
    if local == IDENTITY_LINEAR {
        return parent;
    }
    linear_of(
        Affine::new([local[0], local[1], local[2], local[3], 0.0, 0.0]).then(Affine::new([
            parent[0], parent[1], parent[2], parent[3], 0.0, 0.0,
        ])),
    )
}

impl UiTree {
    pub(super) fn paint_context(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        clip_from: Option<NodeId>,
        parent_linear: [f64; 4],
    ) -> Result<(), UiError> {
        let mut focus_rings = Vec::new();
        let root_scope = PaintScope {
            parent,
            context: clip_from,
            linear: parent_linear,
        };
        let (scope, scope_linear) = self.paint_node(frame, root_scope, id, &mut focus_rings)?;
        let child_scope = PaintScope {
            parent: scope,
            context: Some(id),
            linear: scope_linear,
        };
        for item in self.items(id)? {
            if item.context {
                self.paint_context(frame, scope, item.id, Some(id), scope_linear)?;
            } else {
                self.paint_node(frame, child_scope, item.id, &mut focus_rings)?;
            }
        }
        for node in focus_rings {
            self.paint_focus_ring(frame, scope, node, id)?;
        }
        Ok(())
    }
    pub(super) fn ancestor_clips(
        &self,
        scene: &mut Scene,
        mut parent: SceneNodeId,
        id: NodeId,
        clip_from: Option<NodeId>,
        scrolls: &mut Vec<(NodeId, SceneNodeId)>,
    ) -> Result<(SceneNodeId, Option<SceneNodeId>), UiError> {
        let Some(clip_from) = clip_from.filter(|&from| from != id) else {
            return Ok((parent, None));
        };
        let mut ancestors = Vec::new();
        for ancestor in self.ancestors(id).skip(1) {
            let ancestor = ancestor?;
            if self.clips_descendants(ancestor.id)? {
                ancestors.push(ancestor.id);
            }
            if clip_from == ancestor.id || self.is_overlay_node(ancestor.id) {
                break;
            }
        }
        let mut clip_root = None;
        for ancestor in ancestors.into_iter().rev() {
            for clip in self
                .padding_geometry(ancestor, self.paint_bounds(ancestor)?)?
                .clips()
            {
                parent = append(scene, parent, NodeKind::Clip(clip))?;
                clip_root.get_or_insert(parent);
            }
            // Clip the fixed viewport first, then translate its descendants.
            // This keeps nested clips, transforms and z-order in the same order.
            if self.retains_scroll() && self.spatial.viewports.contains(ancestor.slot) {
                parent = append(scene, parent, self.scroll_transform(ancestor)?)?;
                scrolls.push((ancestor, parent));
            }
        }
        Ok((parent, clip_root))
    }

    fn mount_placement(
        &self,
        scene: &mut Scene,
        parent: SceneNodeId,
        id: NodeId,
        context: Option<NodeId>,
        kind: NodeKind,
    ) -> Result<Placement, UiError> {
        let mut scrolls = Vec::new();
        let (scope, clip_root) = self.ancestor_clips(scene, parent, id, context, &mut scrolls)?;
        Ok(Placement {
            scrolls: scrolls.into_boxed_slice(),
            node: append(scene, scope, kind)?,
            clip_root,
            scope: parent,
        })
    }

    fn paint_bounds(&self, id: NodeId) -> Result<Rect, UiError> {
        if self.retains_scroll() {
            self.layout_bounds(id)
        } else {
            self.bounds(id)
        }
    }

    pub(super) fn scroll_transform(&self, id: NodeId) -> Result<NodeKind, UiError> {
        let offset = self.scroll_offset(id)?;
        Ok(NodeKind::Transform(Affine::new([
            1.,
            0.,
            0.,
            1.,
            -offset.x(),
            -offset.y(),
        ])))
    }

    fn paint_node(
        &self,
        frame: &mut PaintFrame,
        scope: PaintScope,
        id: NodeId,
        focus_rings: &mut Vec<NodeId>,
    ) -> Result<(SceneNodeId, [f64; 4]), UiError> {
        let node = self.node(id)?;
        let rect = self.paint_bounds(id)?;
        let origin = rect.origin();
        let composite = self.composite(node);
        let own_linear = linear_of(composite.transform);
        let linear = compose_linear(own_linear, scope.linear);
        let text_scale = TextScale::new(frame.scale, linear);
        let placement = self.mount_placement(
            &mut frame.scene,
            scope.parent,
            id,
            scope.context,
            composite_kind(composite, origin, node.style.blend_mode),
        )?;
        let layer = if let Some(&layer) = self.visual.layers.roots.get(id.slot) {
            let kind = if self.visual.layers.surfaces.contains(id.slot) {
                NodeKind::SurfaceLayer { id: layer, rect }
            } else {
                NodeKind::Layer(layer)
            };
            append(&mut frame.scene, placement.node, kind)?
        } else {
            placement.node
        };
        let blur_layer = if node.style.blur > 0.0 {
            Some(append(
                &mut frame.scene,
                layer,
                NodeKind::LayerBlur(node.style.blur),
            )?)
        } else {
            None
        };
        let mask_parent = blur_layer.unwrap_or(layer);
        let alpha_mask_layer = if let Some(mask) = self.visual.alpha_masks.get(id.slot) {
            let radii = normalized_radii(rect, node.style.border_radii);
            let brush = super::background::gradient_brush(rect, mask);
            Some(append(
                &mut frame.scene,
                mask_parent,
                NodeKind::AlphaMask { rect, radii, brush },
            )?)
        } else {
            None
        };
        let group = alpha_mask_layer.unwrap_or(mask_parent);
        let draws = self.mount_draws(frame, group, node, rect, text_scale)?;
        if !self.interaction.editors.is_empty()
            && let Some(editor) = self.interaction.editors.get(id.slot)
        {
            let viewport = self.editor_viewport_at(id, origin)?;
            frame.editors.insert(
                id,
                EditorDraws::mount(
                    &mut frame.scene,
                    group,
                    editor,
                    viewport,
                    text_scale,
                    self.linear_palette().text_muted,
                )?,
            );
        }
        if self
            .visual
            .node_styles
            .get(node.id.slot)
            .and_then(|styles| styles.focus_ring)
            .is_some()
        {
            focus_rings.push(id);
        }
        frame.groups.insert(
            id.slot,
            CompositeGroup {
                placement,
                blur_layer,
                alpha_mask_layer,
                draw_scope: group,
                ring: None,
                reference: None,
                draws,
                origin,
                own_linear,
                own_draws: frame.scene.children(Some(group))?.len(),
                context: scope.context.is_none() || self.stacking_context(node)?,
                composite_dirty: false,
            },
        );
        Ok((group, linear))
    }

    fn mount_draws(
        &self,
        frame: &mut PaintFrame,
        group: SceneNodeId,
        node: &Node,
        rect: Rect,
        text_scale: TextScale,
    ) -> Result<DrawHandles, UiError> {
        let (text_transform, _) = text_scale.transform_key();
        let text = self.arena.texts.get(node.id.slot);
        let text_key = text
            .is_some()
            .then_some((node.layout, frame.scale, text_transform));
        let layer_content = self.enclosing_layer(node.id).is_some();
        if node.style.backdrop_blur > 0.0 {
            frame.frosted.push(node.id);
        }
        let backdrop = self.backdrop_treatment(node, frame.underlay_rect)?;
        if let Some(painting) = &node.painting
            && (!layer_content || painting.content.is_some())
            && can_reuse_painting(painting, rect, text_key)
        {
            return painting.emit(&mut frame.scene, group, node, backdrop, text_transform);
        }

        let has_content = layer_content || !node.content.is_empty() || text.is_some();
        let content_clip = has_content
            .then(|| self.clips_descendants(node.id))
            .transpose()?;
        let painting = Box::new(NodePainting::prepare(
            node,
            rect,
            text_key,
            text_scale,
            text,
            content_clip,
        )?);
        let draws = painting.emit(&mut frame.scene, group, node, backdrop, text_transform)?;
        frame.prepared.push((node.id, painting));
        Ok(draws)
    }

    fn paint_focus_ring(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        context: NodeId,
    ) -> Result<(), UiError> {
        let node = self.node(id)?;
        let rect = self.paint_bounds(id)?;
        let radii = normalized_radii(rect, node.style.border_radii);
        if let Some(ring) = self
            .visual
            .node_styles
            .get(node.id.slot)
            .and_then(|styles| styles.focus_ring)
            .and_then(|ring| focus_ring_shape(rect, radii, ring))
            && let Some(group) = frame.groups.get_mut(id.slot)
        {
            let ring = self.mount_placement(
                &mut frame.scene,
                parent,
                id,
                Some(context),
                NodeKind::Draw(ring),
            )?;
            group.ring = Some(Box::new(ring));
        }
        Ok(())
    }
    pub(super) fn mount_subtree_references(&self, frame: &mut PaintFrame) -> Result<(), UiError> {
        if self.visual.subtree_references.is_empty() {
            return Ok(());
        }
        for (referrer_slot, &(target_id, affine)) in self.visual.subtree_references.iter() {
            let Some(target_scene_node) = frame
                .groups
                .get(target_id.slot)
                .map(|group| group.placement.node)
            else {
                continue;
            };
            let Some((draw_scope, insert_at)) = frame
                .groups
                .get(referrer_slot)
                .map(|group| (group.draw_scope, group.own_draws))
            else {
                continue;
            };
            let Some(Some(referrer_node)) = self.arena.nodes.get(referrer_slot) else {
                continue;
            };
            let referrer_id = referrer_node.id;
            let mut scope = draw_scope;
            let mut index = insert_at;
            if self.clips_descendants(referrer_id)? {
                for clip in self
                    .padding_geometry(referrer_id, self.paint_bounds(referrer_id)?)?
                    .clips()
                {
                    scope = frame
                        .scene
                        .insert(Some(scope), index, NodeKind::Clip(clip))?;
                    index = 0;
                }
            }
            let ref_node = frame.scene.insert(
                Some(scope),
                index,
                NodeKind::Reference(target_scene_node, affine),
            )?;
            if let Some(group) = frame.groups.get_mut(referrer_slot) {
                group.own_draws += 1;
                group.reference = Some(ref_node);
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn padding_clip(&self, id: NodeId) -> Result<(Rect, CornerRadii), UiError> {
        let padding = self.padding_geometry(id, self.bounds(id)?)?;
        Ok((padding.rect, padding.radii))
    }

    fn padding_geometry(&self, id: NodeId, rect: Rect) -> Result<PaddingBox, UiError> {
        let node = self.node(id)?;
        let radii = normalized_radii(rect, node.style.border_radii);
        Ok(padding_box(rect, radii, node.style.layout.border_width))
    }
}

pub(super) fn composite_kind(
    composite: crate::ui::composition::Composite,
    origin: Point,
    mode: StyleBlendMode,
) -> NodeKind {
    NodeKind::Composite {
        transform: place_transform(composite.transform, origin),
        opacity: composite.opacity,
        blend_mode: match mode {
            StyleBlendMode::Normal => BlendMode::Normal,
            StyleBlendMode::Multiply => BlendMode::Multiply,
            StyleBlendMode::Screen => BlendMode::Screen,
            StyleBlendMode::Overlay => BlendMode::Overlay,
            StyleBlendMode::Darken => BlendMode::Darken,
            StyleBlendMode::Lighten => BlendMode::Lighten,
            StyleBlendMode::PlusLighter => BlendMode::PlusLighter,
        },
    }
}

fn can_reuse_painting(
    painting: &NodePainting,
    rect: Rect,
    text_key: Option<(LayoutBox, f64, TextTransformKey)>,
) -> bool {
    if painting.rect != rect {
        return false;
    }
    match (painting.text_key, text_key) {
        (None, None) => true,
        (Some((a_box, a_scale, a_tf)), Some((b_box, b_scale, b_tf))) => {
            let has_bitmaps = painting
                .content
                .as_ref()
                .is_some_and(|c| c.has_bitmap_glyphs);
            a_box == b_box
                && a_tf.matches(b_tf, has_bitmaps)
                && (b_tf != TextTransformKey::DeviceGrid || a_scale == b_scale)
        }
        _ => false,
    }
}

impl NodePainting {
    pub(super) fn prepare(
        node: &Node,
        rect: Rect,
        text_key: Option<(LayoutBox, f64, TextTransformKey)>,
        text_scale: TextScale,
        text: Option<&Rc<crate::ui::text::TextNode>>,
        content_clip: Option<bool>,
    ) -> Result<Self, UiError> {
        let radii = normalized_radii(rect, node.style.border_radii);
        let border_width = node.style.layout.border_width;
        let size = rect.size();
        let background_radii = (size.width() > 0.0 && size.height() > 0.0).then_some(radii);
        let border = BorderPainting::prepare(rect, radii, border_width)?;
        let content = if let Some(clips_content) = content_clip {
            let origin = rect.origin();
            let (glyphs, text_transform, has_bitmap_glyphs) = match (text, text_key) {
                (Some(text), Some((layout, _, tf))) => {
                    let (glyphs, has_bitmaps) = text.primitives(layout, origin, text_scale)?;
                    (glyphs, tf, has_bitmaps)
                }
                _ => (Vec::new(), TextTransformKey::DeviceGrid, false),
            };
            Some(ContentPainting {
                clips_content,
                transform: Affine::new([1.0, 0.0, 0.0, 1.0, origin.x(), origin.y()]),
                glyphs,
                text_transform,
                has_bitmap_glyphs,
            })
        } else {
            None
        };
        Ok(Self {
            rect,
            text_key,
            background_radii,
            border,
            content,
        })
    }

    pub(super) fn focus_ring(&self, ring: Option<PositionedFocusRing>) -> Option<Primitive> {
        focus_ring_shape(self.rect, self.background_radii?, ring?)
    }

    pub(super) fn emit(
        &self,
        scene: &mut Scene,
        parent: SceneNodeId,
        node: &Node,
        backdrop: super::background::Backdrop,
        text_transform: TextTransformKey,
    ) -> Result<DrawHandles, UiError> {
        let mut draws = DrawHandles {
            shadow_layers: self.update_outer_shadow(scene, parent, 0, &node.style.box_shadow)?,
            ..DrawHandles::default()
        };
        draws.update_backdrop(scene, parent, self.backdrop(backdrop))?;
        if let Some(background) = self.background(&node.style) {
            draws.background = Some(background.mount(scene, parent)?);
        }
        draws.update_inset(scene, parent, self, &node.style)?;
        if let Some(border) = &self.border {
            let scope = append(
                scene,
                parent,
                border.scope(self.rect, self.background_radii.unwrap_or_default()),
            )?;
            border.paint(
                scene,
                scope,
                self.rect,
                node.style.border_color,
                node.style.border_gradient.as_ref(),
            )?;
            draws.border = Some(scope);
        }
        if let Some(content) = &self.content {
            let mut scope = parent;
            if content.clips_content {
                let padding = padding_box(
                    self.rect,
                    self.background_radii.unwrap_or_default(),
                    node.style.layout.border_width,
                );
                for clip in padding.clips() {
                    scope = append(scene, scope, NodeKind::Clip(clip))?;
                }
            }
            let scope = append(scene, scope, NodeKind::Transform(content.transform))?;
            draws.content_root = Some(scope);
            draws.text_transform = if content.has_bitmap_glyphs {
                content.text_transform
            } else {
                text_transform
            };
            draws.has_bitmap_glyphs = content.has_bitmap_glyphs;
            for primitive in &content.glyphs {
                draws
                    .text_draws
                    .push(append(scene, scope, NodeKind::Draw(primitive.clone()))?);
            }
            for primitive in &node.content {
                draws
                    .custom
                    .push(append(scene, scope, NodeKind::Draw(primitive.clone()))?);
            }
        }
        Ok(draws)
    }
}
