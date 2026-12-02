//! Stroked loading ring and quarter arc in a 14-point local box.

use super::{Kind, LOADING_PERIOD, px};
use crate::controls::glyph::{adaptive_ink, circle, upper_right_arc};
use oxiview_base::{Color, Point};
use oxiview_core::{UiError, View, node};
use oxiview_scene::{Brush, Primitive, StrokeStyle};
use oxiview_style::{
    LayoutPatch, StylePatch,
    linear::{LinearMetrics, LinearPalette},
};

pub(super) fn loading_indicator(kind: Kind) -> Result<View, UiError> {
    let size = LinearMetrics::ICON_SM;
    let center = Point::new(size / 2., size / 2.);
    // The reference's radius is six units in a sixteen-unit view box.
    let radius = size * 6. / 16.;
    let ring = circle(center, radius)?;
    let arc = upper_right_arc(center, radius)?;
    let strokes = |color: Color| {
        let [r, g, b, alpha] = color.to_srgb();
        vec![
            Primitive::StrokePath(
                ring.clone(),
                StrokeStyle::new(1.65),
                Brush::Solid(Color::from_srgb([r, g, b, alpha * 0.28])),
            ),
            Primitive::StrokePath(arc.clone(), StrokeStyle::round(1.65), Brush::Solid(color)),
        ]
    };
    let light = LinearPalette::light();
    let view = match kind {
        Kind::Standard => adaptive_ink(
            strokes(light.text_secondary),
            strokes(LinearPalette::dark().text_secondary),
        ),
        Kind::Primary => node().content(strokes(light.on_accent)),
    };
    Ok(view
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                width: Some(px(size)),
                height: Some(px(size)),
                flex_shrink: Some(0.),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_setup(move |tree, id| {
            tree.set_repeating_rotation(id, center, LOADING_PERIOD)
                .map(|_| ())
        }))
}
