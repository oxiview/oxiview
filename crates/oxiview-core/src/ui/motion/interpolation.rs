//! Interpolates retained style properties with per-channel bounds.

mod gradient;

use super::{StyleChange, StyleTarget};
use crate::ui::{composition::CompositeStyle, text::TextAppearance, theme::PositionedFocusRing};
use oxiview_base::{Affine, Color, CornerRadii};
use oxiview_style::{BoxShadow, Edges, FocusRing, LayoutStyle, Length, TrackBreadth, TrackSize};

const LIMIT: f64 = f32::MAX as f64;
const POSITIVE: f64 = f32::from_bits(1) as f64;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Property(&'static str, usize, usize);

impl Property {
    pub(super) fn is_composite(&self) -> bool {
        matches!(self.0, "transform" | "opacity" | "scale")
    }
}

pub(super) fn interpolate(
    from: &StyleTarget,
    to: &StyleTarget,
    change: StyleChange,
    channel: impl FnMut(Property, f64, f64) -> f64,
) -> StyleTarget {
    let mut mix = Mixer { channel };
    let mut result = to.clone();
    if !change.steps_layout() {
        mix.layout(
            &mut result.style.layout,
            &from.style.layout,
            &to.style.layout,
        );
    }

    let a = &from.style;
    let b = &to.style;
    if change.declared_spec().is_some() {
        mix.gradient(
            0,
            &mut result.style.background_gradient,
            a.background_gradient.as_ref(),
            b.background_gradient.as_ref(),
        );
        mix.gradient(
            1,
            &mut result.style.border_gradient,
            a.border_gradient.as_ref(),
            b.border_gradient.as_ref(),
        );
    }
    result.style.background = mix.color("background", a.background, b.background);
    result.style.border_color = mix.color("border_color", a.border_color, b.border_color);
    result.style.blur = mix.number(Property("blur", 0, 0), a.blur, b.blur, 0.0, f64::MAX);
    result.style.backdrop_blur = mix.number(
        Property("backdrop_blur", 0, 0),
        a.backdrop_blur,
        b.backdrop_blur,
        0.0,
        f64::MAX,
    );
    mix.shadows(&mut result.style.box_shadow, &a.box_shadow, &b.box_shadow);
    let a_radii = a.border_radii.values();
    let b_radii = b.border_radii.values();
    let [tl, tr, br, bl] = std::array::from_fn(|index| {
        mix.number(
            Property("border_radii", 0, index),
            a_radii[index],
            b_radii[index],
            0.0,
            LIMIT,
        )
    });
    result.style.border_radii = CornerRadii::new(tl, tr, br, bl);
    let composite = mix.composite(from.composite(), to.composite());
    result.style.transform = composite.transform;
    result.style.opacity = composite.opacity;
    result.style.scale = composite.scale;

    if let (Some(a), Some(b)) = (from.ring, to.ring) {
        result.ring = Some(PositionedFocusRing {
            ring: FocusRing {
                color: mix.color("focus_ring_color", a.ring.color, b.ring.color),
                width: mix.number(
                    Property("focus_ring_width", 0, 0),
                    a.ring.width,
                    b.ring.width,
                    0.0,
                    LIMIT,
                ),
            },
            offset: b.offset,
        });
    }
    if let (Some(a), Some(b)) = (from.text, to.text) {
        result.text = Some(TextAppearance {
            weight: b.weight,
            color: mix.color("text_color", a.color, b.color),
            font_size: if change.steps_layout() {
                b.font_size
            } else {
                mix.number(
                    Property("font_size", 0, 0),
                    a.font_size,
                    b.font_size,
                    POSITIVE,
                    1024.0,
                )
            },
            scale: b.scale,
        });
    }
    result
}

pub(super) fn interpolate_composite(
    from: CompositeStyle,
    to: CompositeStyle,
    channel: impl FnMut(Property, f64, f64) -> f64,
) -> CompositeStyle {
    Mixer { channel }.composite(from, to)
}

struct Mixer<F> {
    channel: F,
}

impl<F: FnMut(Property, f64, f64) -> f64> Mixer<F> {
    fn shadows(&mut self, result: &mut Vec<BoxShadow>, from: &[BoxShadow], to: &[BoxShadow]) {
        result.clear();
        let mut length = to.len();
        for index in 0..from.len().max(to.len()) {
            // A missing layer fades in place, retaining the visible endpoint's silhouette.
            let (a, b) = match (from.get(index), to.get(index)) {
                (Some(a), Some(b)) => (*a, *b),
                (Some(a), None) => (*a, transparent_shadow(*a)),
                (None, Some(b)) => (transparent_shadow(*b), *b),
                (None, None) => break,
            };
            let sample = self.shadow(index, a, b);
            if sample.color.to_srgb()[3] > 0.0 {
                length = length.max(index + 1);
            }
            result.push(sample);
        }
        result.truncate(length);
    }

    fn shadow(&mut self, index: usize, a: BoxShadow, b: BoxShadow) -> BoxShadow {
        if a.inset != b.inset {
            let inset = self.number(
                Property("shadow_inset", index, 0),
                f64::from(a.inset),
                f64::from(b.inset),
                0.0,
                1.0,
            ) >= 0.5;
            return if inset == a.inset { a } else { b };
        }
        BoxShadow {
            inset: a.inset,
            color: self.indexed_color("shadow_color", index, a.color, b.color),
            offset_x: self.number(
                Property("shadow_x", index, 0),
                a.offset_x,
                b.offset_x,
                -LIMIT,
                LIMIT,
            ),
            offset_y: self.number(
                Property("shadow_y", index, 0),
                a.offset_y,
                b.offset_y,
                -LIMIT,
                LIMIT,
            ),
            blur: self.number(
                Property("shadow_blur", index, 0),
                a.blur,
                b.blur,
                0.0,
                LIMIT,
            ),
            spread: self.number(
                Property("shadow_spread", index, 0),
                a.spread,
                b.spread,
                -LIMIT,
                LIMIT,
            ),
        }
    }

    fn layout(&mut self, layout: &mut LayoutStyle, a: &LayoutStyle, b: &LayoutStyle) {
        macro_rules! lengths {
            ($($field:ident),+ $(,)?) => {$(
                layout.$field = self.length(Property(stringify!($field), 0, 0), a.$field, b.$field, 0.0);
            )+};
        }
        lengths!(
            width, height, min_width, min_height, max_width, max_height, flex_basis, row_gap,
            column_gap
        );
        if let (Some(a), Some(b)) = (a.aspect_ratio, b.aspect_ratio) {
            layout.aspect_ratio =
                Some(self.number(Property("aspect_ratio", 0, 0), a, b, POSITIVE, LIMIT));
        }
        layout.inset = self.edges("inset", a.inset, b.inset, -LIMIT);
        layout.margin = self.edges("margin", a.margin, b.margin, -LIMIT);
        layout.padding = self.edges("padding", a.padding, b.padding, 0.0);
        let a_widths = a.border_width.values();
        let b_widths = b.border_width.values();
        let [left, right, top, bottom] = std::array::from_fn(|index| {
            self.number(
                Property("border_width", 0, index),
                a_widths[index],
                b_widths[index],
                0.0,
                LIMIT,
            )
        });
        layout.border_width = Edges {
            left,
            right,
            top,
            bottom,
        };
        layout.flex_grow = self.number(
            Property("flex_grow", 0, 0),
            a.flex_grow,
            b.flex_grow,
            0.0,
            LIMIT,
        );
        layout.flex_shrink = self.number(
            Property("flex_shrink", 0, 0),
            a.flex_shrink,
            b.flex_shrink,
            0.0,
            LIMIT,
        );

        macro_rules! tracks {
            ($($field:ident),+ $(,)?) => {$(
                if a.$field.len() == b.$field.len() {
                    for (index, ((item, &a), &b)) in layout.$field.iter_mut().zip(&a.$field).zip(&b.$field).enumerate() {
                        *item = self.track(stringify!($field), index, a, b);
                    }
                }
            )+};
        }
        tracks!(
            grid_template_columns,
            grid_template_rows,
            grid_auto_columns,
            grid_auto_rows
        );
    }

    fn number(&mut self, key: Property, from: f64, to: f64, min: f64, max: f64) -> f64 {
        let sample = (self.channel)(key, from, to);
        if sample == to || !sample.is_finite() {
            return to;
        }
        sample.clamp(min, max)
    }

    fn composite(&mut self, from: CompositeStyle, to: CompositeStyle) -> CompositeStyle {
        let a = from.transform.coefficients();
        let b = to.transform.coefficients();
        CompositeStyle {
            transform: Affine::new(std::array::from_fn(|index| {
                self.number(
                    Property("transform", 0, index),
                    a[index],
                    b[index],
                    f64::MIN,
                    f64::MAX,
                )
            })),
            scale: self.number(Property("scale", 0, 0), from.scale, to.scale, 0.0, f64::MAX),
            opacity: self.number(
                Property("opacity", 0, 0),
                from.opacity,
                to.opacity,
                0.0,
                1.0,
            ),
        }
    }

    fn length(&mut self, key: Property, from: Length, to: Length, min: f64) -> Length {
        match (from, to) {
            (Length::Points(a), Length::Points(b)) => {
                Length::Points(self.number(key, a, b, min, LIMIT))
            }
            (Length::Percent(a), Length::Percent(b)) => {
                Length::Percent(self.number(key, a, b, min, LIMIT))
            }
            _ => to,
        }
    }

    fn edges(
        &mut self,
        field: &'static str,
        from: Edges<Length>,
        to: Edges<Length>,
        min: f64,
    ) -> Edges<Length> {
        let a = from.values();
        let b = to.values();
        let [left, right, top, bottom] = std::array::from_fn(|index| {
            self.length(Property(field, 0, index), a[index], b[index], min)
        });
        Edges {
            left,
            right,
            top,
            bottom,
        }
    }

    fn color(&mut self, field: &'static str, from: Color, to: Color) -> Color {
        self.indexed_color(field, 0, from, to)
    }

    fn indexed_color(
        &mut self,
        field: &'static str,
        layer: usize,
        from: Color,
        to: Color,
    ) -> Color {
        let mut a = from.to_srgb();
        let mut b = to.to_srgb();
        // A fully transparent endpoint has no visible RGB. Carry the visible
        // endpoint's RGB through the fade so transparency does not darken it.
        if a[3] == 0.0 {
            if b[3] == 0.0 {
                return to;
            }
            a[..3].copy_from_slice(&b[..3]);
        } else if b[3] == 0.0 {
            b[..3].copy_from_slice(&a[..3]);
        }
        let sample = std::array::from_fn(|index| {
            let (min, max) = if index == 3 {
                (0.0, 1.0)
            } else {
                (-LIMIT, LIMIT)
            };
            self.number(
                Property(field, layer, index),
                f64::from(a[index]),
                f64::from(b[index]),
                min,
                max,
            ) as f32
        });
        if sample == b {
            to
        } else if sample == a {
            from
        } else {
            Color::from_srgb(sample)
        }
    }

    fn track(
        &mut self,
        field: &'static str,
        index: usize,
        from: TrackSize,
        to: TrackSize,
    ) -> TrackSize {
        let key = Property(field, index, 0);
        match (from, to) {
            (TrackSize::Points(a), TrackSize::Points(b)) => {
                TrackSize::Points(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackSize::Percent(a), TrackSize::Percent(b)) => {
                TrackSize::Percent(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackSize::Fr(a), TrackSize::Fr(b)) => {
                TrackSize::Fr(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackSize::MinMax(a_min, a_max), TrackSize::MinMax(b_min, b_max)) => {
                TrackSize::MinMax(
                    self.breadth(Property(field, index, 1), a_min, b_min),
                    self.breadth(Property(field, index, 2), a_max, b_max),
                )
            }
            _ => to,
        }
    }

    fn breadth(&mut self, key: Property, from: TrackBreadth, to: TrackBreadth) -> TrackBreadth {
        match (from, to) {
            (TrackBreadth::Points(a), TrackBreadth::Points(b)) => {
                TrackBreadth::Points(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackBreadth::Percent(a), TrackBreadth::Percent(b)) => {
                TrackBreadth::Percent(self.number(key, a, b, 0.0, LIMIT))
            }
            (TrackBreadth::Fr(a), TrackBreadth::Fr(b)) => {
                TrackBreadth::Fr(self.number(key, a, b, 0.0, LIMIT))
            }
            _ => to,
        }
    }
}

fn transparent_shadow(shadow: BoxShadow) -> BoxShadow {
    let [r, g, b, _] = shadow.color.to_srgb();
    BoxShadow {
        color: Color::from_srgb([r, g, b, 0.0]),
        ..shadow
    }
}
