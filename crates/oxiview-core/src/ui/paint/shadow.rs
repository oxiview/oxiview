//! Paints front-to-back shadow stacks on opposite sides of the node background.

use super::{
    DrawHandles, NodePainting, SceneNodeId, UiError,
    geometry::{PaddingBox, Winding, contour, inset, normalized_radii, padding_box, reduce_radii},
};
use oxiview_base::{BezierPath, Color, CornerRadii, Rect};
use oxiview_scene::{Brush, FillRule, NodeKind, Primitive, Scene};
use oxiview_style::{BoxShadow, Style};

pub(super) struct InsetGroup {
    root: SceneNodeId,
    draws: SceneNodeId,
}

impl NodePainting {
    pub(super) fn update_outer_shadow(
        &self,
        scene: &mut Scene,
        group: SceneNodeId,
        previous: usize,
        shadows: &[BoxShadow],
    ) -> Result<usize, UiError> {
        let mut layers = Layers::new(scene, group, previous);
        for &shadow in shadows.iter().rev().filter(|shadow| !shadow.inset) {
            outer_fills(
                self.rect,
                self.background_radii.unwrap_or_default(),
                shadow,
                &mut layers,
            )?;
        }
        layers.finish()
    }
}

impl DrawHandles {
    pub(super) fn update_inset(
        &mut self,
        scene: &mut Scene,
        group: SceneNodeId,
        painting: &NodePainting,
        style: &Style,
    ) -> Result<(), UiError> {
        let mut shadows = style
            .box_shadow
            .iter()
            .rev()
            .filter(|shadow| shadow.inset && shadow.color.to_srgb()[3] > 0.0)
            .peekable();
        if shadows.peek().is_none() || self.background.is_none() {
            if let Some(old) = self.inset_shadow.take() {
                scene.remove(old.root)?;
            }
            return Ok(());
        }
        let padding = padding_box(
            painting.rect,
            painting.background_radii.unwrap_or_default(),
            style.layout.border_width,
        );
        if padding.rect.size().width() <= 0.0 || padding.rect.size().height() <= 0.0 {
            return Ok(());
        }
        if self.inset_shadow.is_none() {
            let index = scene
                .children(Some(group))?
                .iter()
                .position(|id| Some(*id) == self.background)
                .ok_or(UiError::StaleNode)?
                + 1;
            let mut clips = padding.clips();
            let first = clips.next().ok_or(UiError::StaleNode)?;
            let root = scene.insert(Some(group), index, NodeKind::Clip(first))?;
            let mut draws = root;
            for clip in clips {
                draws = scene.insert(Some(draws), 0, NodeKind::Clip(clip))?;
            }
            self.inset_shadow = Some(InsetGroup { root, draws });
        }
        let draws = self.inset_shadow.as_ref().ok_or(UiError::StaleNode)?.draws;
        let previous = scene.children(Some(draws))?.len();
        let mut layers = Layers::new(scene, draws, previous);
        for &shadow in shadows {
            shadow_samples(shadow, |distance, ink| {
                inset_fill(&padding, shadow, distance, ink, &mut layers)
            })?;
        }
        layers.finish()?;
        Ok(())
    }
}

struct Layers<'a> {
    scene: &'a mut Scene,
    group: SceneNodeId,
    previous: usize,
    count: usize,
}

impl<'a> Layers<'a> {
    fn new(scene: &'a mut Scene, group: SceneNodeId, previous: usize) -> Self {
        Self {
            scene,
            group,
            previous,
            count: 0,
        }
    }

    fn draw(&mut self, primitive: Primitive) -> Result<(), UiError> {
        let kind = NodeKind::Draw(primitive);
        if self.count < self.previous {
            self.scene.replace(self.at(self.count)?, kind)?;
        } else {
            self.scene.insert(Some(self.group), self.count, kind)?;
        }
        self.count += 1;
        Ok(())
    }

    fn at(&self, index: usize) -> Result<SceneNodeId, UiError> {
        self.scene
            .children(Some(self.group))?
            .get(index)
            .copied()
            .ok_or(UiError::StaleNode)
    }

    fn finish(self) -> Result<usize, UiError> {
        // Draws after this prefix can belong to descendant stacking contexts.
        for index in (self.count..self.previous).rev() {
            self.scene.remove(self.at(index)?)?;
        }
        Ok(self.count)
    }
}

fn outer_fills(
    rect: Rect,
    radii: CornerRadii,
    shadow: BoxShadow,
    layers: &mut Layers<'_>,
) -> Result<(), UiError> {
    let [left, top, right, bottom] = rect.edges();
    let base = Rect::new(
        left + shadow.offset_x - shadow.spread,
        top + shadow.offset_y - shadow.spread,
        right + shadow.offset_x + shadow.spread,
        bottom + shadow.offset_y + shadow.spread,
    );
    if base.size().width() <= 0.0 || base.size().height() <= 0.0 {
        return Ok(());
    }
    let base_radii = normalized_radii(base, reduce_radii(radii, -shadow.spread));
    shadow_samples(shadow, |distance, ink| {
        let bounds = inset(base, -distance);
        let corners = normalized_radii(bounds, reduce_radii(base_radii, -distance));
        layers.draw(Primitive::Fill(bounds, corners, ink))
    })
}

fn inset_fill(
    padding: &PaddingBox,
    shadow: BoxShadow,
    distance: f64,
    ink: Brush,
    layers: &mut Layers<'_>,
) -> Result<(), UiError> {
    // A positive vertical offset moves the hole down, exposing a highlight at the top.
    let contraction = shadow.spread + distance;
    let [left, top, right, bottom] = inset(padding.rect, contraction).edges();
    let hole = Rect::new(
        left + shadow.offset_x,
        top + shadow.offset_y,
        right + shadow.offset_x,
        bottom + shadow.offset_y,
    );
    let mut commands = Vec::with_capacity(20);
    contour(
        &mut commands,
        padding.rect,
        padding.radii,
        Winding::Clockwise,
    );
    if hole.size().width() > 0.0 && hole.size().height() > 0.0 {
        let radii = normalized_radii(hole, reduce_radii(padding.radii, contraction));
        contour(&mut commands, hole, radii, Winding::Counterclockwise);
    }
    // The rounded padding clip discards the portion of a displaced hole outside the box.
    let path = BezierPath::new(commands).map_err(|err| UiError::Style(err.to_string()))?;
    layers.draw(Primitive::FillPath(path, FillRule::EvenOdd, ink))
}

fn shadow_samples(
    shadow: BoxShadow,
    mut draw: impl FnMut(f64, Brush) -> Result<(), UiError>,
) -> Result<(), UiError> {
    let [r, g, b, alpha] = shadow.color.to_srgb();
    if alpha == 0.0 {
        return Ok(());
    }
    if shadow.blur == 0.0 {
        return draw(0.0, Brush::Solid(shadow.color));
    }
    // Correct each binomial contribution for source-over so a fully covered
    // pixel reaches the requested opacity for both outer fills and inner rings.
    let mut accumulated = 0.0;
    for (fraction, weight) in [(1.0, 1.0), (0.75, 4.0), (0.5, 6.0), (0.25, 4.0), (0.0, 1.0)] {
        let gain = f64::from(alpha) * weight / 16.0;
        let layer_alpha = (gain / (1.0 - accumulated)) as f32;
        draw(
            fraction * shadow.blur,
            Brush::Solid(Color::from_srgb([r, g, b, layer_alpha])),
        )?;
        accumulated += gain;
    }
    Ok(())
}
