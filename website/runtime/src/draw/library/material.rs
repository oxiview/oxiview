//! Browser borders sit inside their box. Align their outside edges and the
//! associated image bounds at the current device scale, preserving scroll units.
use super::{Box2, Ink, Paint};
use oxiview::{
    CornerRadii, Point,
    window::{Brush, ColorStop, Primitive},
};

pub(super) fn aligned(p: &Paint<'_>, b: Box2) -> Box2 {
    let snap = |x: f64| (x * p.scale).round() / p.scale;
    let x = snap(b.x);
    let y = snap(b.y);
    Box2::new(x, y, snap(b.x + b.w) - x, snap(b.y + b.h) - y)
}

pub(super) fn border(p: &mut Paint<'_>, rect: Box2, radius: f64, ink: Ink) {
    let b = aligned(p, rect);
    if b.w > 1. && b.h > 1. {
        p.stroke(
            Box2::new(b.x + 0.5, b.y + 0.5, b.w - 1., b.h - 1.),
            radius - 0.5,
            1.,
            ink,
        );
    }
}

// CSS gradients composite translucent stops in sRGB. Resolve each stop
// against the known opaque card surface before the linear-light GPU pass.
pub(super) fn over(background: Ink, foreground: Ink) -> Ink {
    let bg = background.to_srgb();
    let fg = foreground.to_srgb();
    let mix = |i: usize| bg[i] + fg[3] * (fg[i] - bg[i]);
    Ink::from_srgb([mix(0), mix(1), mix(2), 1.])
}

pub(super) fn diagonal(p: &mut Paint<'_>, b: Box2, radius: f64, start: Ink, end: Ink) {
    // For 135 degrees the two opposite corners project onto a line of slope 1.
    let cx = b.x + b.w * 0.5;
    let cy = b.y + b.h * 0.5;
    let offset = (b.w + b.h) * 0.25;
    let stops = [
        ColorStop {
            position: 0.,
            color: start,
        },
        ColorStop {
            position: 1.,
            color: end,
        },
    ];
    let brush = Brush::LinearGradient(
        Point::new(cx - offset, cy - offset),
        Point::new(cx + offset, cy + offset),
        stops.into(),
    );
    p.primitive(Primitive::Fill(
        b.rect(),
        CornerRadii::uniform(radius),
        brush,
    ));
}

#[cfg(test)]
mod tests {
    use super::{Ink, over};

    #[test]
    fn translucent_preview_keeps_the_dark_surface_neutral() {
        let surface = Ink::from_rgba8(17, 18, 24, 255);
        let tint = Ink::from_rgba8(136, 141, 255, 34);
        let channels = over(surface, tint)
            .to_srgb()
            .map(|f| (f * 255.).round() as u8);
        assert_eq!(channels, [33, 34, 55, 255]);
    }
}
