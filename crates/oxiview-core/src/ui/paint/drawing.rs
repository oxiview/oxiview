//! Mounts retained node drawing groups, clips, text, and focus rings into the scene.

use super::{
    BorderPainting, CompositeGroup, ContentPainting, DrawHandles, NodePainting, PaintFrame,
    Placement,
    geometry::{PaddingBox, append, focus_ring_shape, normalized_radii, padding_box},
};
use crate::ui::{
    Node, NodeId, UiError, UiTree, composition::place_transform, editable::EditorDraws,
    theme::PositionedFocusRing,
};
use oxiview_base::{Affine, CornerRadii, Point, Rect};
use oxiview_layout::LayoutBox;
use oxiview_scene::{BlendMode, NodeId as SceneNodeId, NodeKind, Primitive, Scene};
use oxiview_style::BlendMode as StyleBlendMode;
use std::rc::Rc;

impl UiTree {
    pub(super) fn paint_context(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        clip_from: Option<NodeId>,
    ) -> Result<(), UiError> {
        let mut focus_rings = Vec::new();
        let scope = self.paint_node(frame, parent, id, clip_from, &mut focus_rings)?;
        for item in self.items(id)? {
            if item.context {
                self.paint_context(frame, scope, item.id, Some(id))?;
            } else {
                self.paint_node(frame, scope, item.id, Some(id), &mut focus_rings)?;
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
        mut index: usize,
        id: NodeId,
        clip_from: Option<NodeId>,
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
            for clip in self.padding_geometry(ancestor)?.clips() {
                parent = scene.insert(Some(parent), index, NodeKind::Clip(clip))?;
                clip_root.get_or_insert(parent);
                index = 0;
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
        let index = scene.children(Some(parent))?.len();
        let (scope, clip_root) = self.ancestor_clips(scene, parent, index, id, context)?;
        Ok(Placement {
            node: append(scene, scope, kind)?,
            clip_root,
            scope: parent,
        })
    }

    fn paint_node(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        context: Option<NodeId>,
        focus_rings: &mut Vec<NodeId>,
    ) -> Result<SceneNodeId, UiError> {
        let node = self.node(id)?;
        let rect = self.bounds(id)?;
        let origin = rect.origin();
        let placement = self.mount_placement(
            &mut frame.scene,
            parent,
            id,
            context,
            composite_kind(self.composite(node), origin, node.style.blend_mode),
        )?;
        let blur_layer = if node.style.blur > 0.0 {
            Some(append(
                &mut frame.scene,
                placement.node,
                NodeKind::LayerBlur(node.style.blur),
            )?)
        } else {
            None
        };
        let group = blur_layer.unwrap_or(placement.node);
        // Absolute logical origin is part of rect. A fractional ancestor
        // translation can change device glyph phase even with a clean local box.
        let text_key = self
            .arena
            .texts
            .contains(node.id.slot)
            .then_some((node.layout, frame.scale));
        let draws = if let Some(painting) = &node.painting
            && painting.rect == rect
            && painting.text_key == text_key
        {
            painting.emit(&mut frame.scene, group, node, frame.backdrop_surface)?
        } else {
            let painting = Box::new(NodePainting::prepare(
                node,
                rect,
                text_key,
                self.arena.texts.get(node.id.slot),
                self.clips_descendants(node.id)?,
            )?);
            let draws = painting.emit(&mut frame.scene, group, node, frame.backdrop_surface)?;
            frame.prepared.push((id, painting));
            draws
        };
        if !self.interaction.editors.is_empty()
            && let Some(editor) = self.interaction.editors.get(id.slot)
        {
            let viewport = self.editor_viewport(id)?;
            frame.editors.insert(
                id,
                EditorDraws::mount(
                    &mut frame.scene,
                    group,
                    editor,
                    viewport,
                    frame.scale,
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
                ring: None,
                draws,
                origin,
                own_draws: frame.scene.children(Some(group))?.len(),
                context: context.is_none() || self.stacking_context(node)?,
                composite_dirty: false,
            },
        );
        Ok(group)
    }

    fn paint_focus_ring(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        context: NodeId,
    ) -> Result<(), UiError> {
        let node = self.node(id)?;
        let rect = self.bounds(id)?;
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
    pub(in crate::ui) fn padding_clip(&self, id: NodeId) -> Result<(Rect, CornerRadii), UiError> {
        let padding = self.padding_geometry(id)?;
        Ok((padding.rect, padding.radii))
    }

    fn padding_geometry(&self, id: NodeId) -> Result<PaddingBox, UiError> {
        let node = self.node(id)?;
        let rect = self.bounds(id)?;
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

impl NodePainting {
    pub(super) fn prepare(
        node: &Node,
        rect: Rect,
        text_key: Option<(LayoutBox, f64)>,
        text: Option<&Rc<crate::ui::text::TextNode>>,
        clips: bool,
    ) -> Result<Self, UiError> {
        let radii = normalized_radii(rect, node.style.border_radii);
        let border_width = node.style.layout.border_width;
        let size = rect.size();
        let background_radii = (size.width() > 0.0 && size.height() > 0.0).then_some(radii);
        let border = BorderPainting::prepare(rect, radii, border_width)?;
        let content = if node.content.is_empty() && text.is_none() {
            None
        } else {
            let origin = rect.origin();
            let glyphs = match (text, text_key) {
                (Some(text), Some((layout, scale))) => text.primitives(layout, origin, scale)?,
                _ => Vec::new(),
            };
            Some(ContentPainting {
                clips_content: clips,
                transform: Affine::new([1.0, 0.0, 0.0, 1.0, origin.x(), origin.y()]),
                glyphs,
            })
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
        backdrop_surface: Option<oxiview_base::Color>,
    ) -> Result<DrawHandles, UiError> {
        let mut draws = DrawHandles {
            shadow_layers: self.update_outer_shadow(scene, parent, 0, &node.style.box_shadow)?,
            ..DrawHandles::default()
        };
        draws.update_backdrop(
            scene,
            parent,
            self.backdrop(node.style.backdrop_blur, backdrop_surface),
        )?;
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
            border.paint(scene, scope, self.rect, node.style.border_color)?;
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
            for primitive in &content.glyphs {
                append(scene, scope, NodeKind::Draw(primitive.clone()))?;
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
