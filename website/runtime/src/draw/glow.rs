//! A shared pointer light. Its footprint is bounded even on a large canvas.
//! The card edge and the page field sample the same viewport coordinates.
use super::{Box2, Ink, Paint};
use oxiview::{
    CornerRadii, PixelSize, Point, RgbaImage,
    window::{Brush, ColorStop, Primitive},
};

use std::sync::OnceLock;

const FIELD_RADIUS: f64 = 264.;
const RIM_RADIUS: f64 = 166.;

fn pointer(p: &Paint<'_>) -> Option<(f64, f64)> {
    if p.data["reduced"] == true || p.data["viewer"].is_object() || p.data["search"].is_object() {
        return None;
    }
    let position = p.data["pointer"].as_array()?;
    let [x, y] = position.as_slice() else {
        return None;
    };
    let (x, y) = (x.as_f64()?, y.as_f64()?);
    (x >= 0. && x < p.w && y >= p.header && y < p.h).then_some((x, y))
}

fn footprint(x: f64, y: f64, r: f64) -> Box2 {
    Box2::new(x - r, y - r, 2. * r, 2. * r)
}

fn radial(at: Point, radius: f64, stops: &[(f64, [u8; 4])]) -> Brush {
    let stops = stops
        .iter()
        .map(|&(position, [r, g, b, a])| ColorStop {
            position,
            color: Ink::from_rgba8(r, g, b, a),
        })
        .collect::<Vec<_>>();
    Brush::RadialGradient {
        start_center: at,
        end_center: at,
        start_radius: 0.,
        end_radius: radius,
        stops,
    }
}

// A gradient brush can quantize nearly black linear-light colors into
// visible rings. A reusable RGBA image keeps the hue and coverage separate
// until sampling. Build the ramp once for each size and appearance.
type Texture = OnceLock<Result<RgbaImage, String>>;
type Stop = (f64, [u8; 4]);

fn paint_light(p: &mut Paint<'_>, bounds: Box2, inner: bool) {
    static PAGE: [Texture; 2] = [const { OnceLock::new() }; 2];
    static CARD: [Texture; 2] = [const { OnceLock::new() }; 2];
    let backgrounds = if inner { &CARD } else { &PAGE };
    let image = backgrounds[usize::from(p.light)].get_or_init(|| texture(p.light, inner));
    match image {
        Ok(image) => p.primitive(Primitive::Image(bounds.rect(), image.clone())),
        Err(message) => p.failure = Some(message.clone()),
    }
}

fn texture(light: bool, inner: bool) -> Result<RgbaImage, String> {
    let stops: &[Stop] = match (light, inner) {
        (false, false) => &[
            (0., [117, 213, 253, 38]),
            (0.26, [112, 132, 250, 28]),
            (0.56, [144, 110, 250, 16]),
            (0.82, [133, 97, 253, 5]),
            (1., [133, 97, 253, 0]),
        ],
        (true, false) => &[
            (0., [43, 159, 238, 25]),
            (0.26, [73, 90, 248, 18]),
            (0.56, [128, 94, 239, 9]),
            (0.82, [128, 94, 239, 2]),
            (1., [128, 94, 239, 0]),
        ],
        (false, true) => &[
            (0., [126, 219, 255, 22]),
            (0.5, [152, 124, 255, 10]),
            (1., [152, 124, 255, 0]),
        ],
        (true, true) => &[
            (0., [56, 137, 243, 16]),
            (0.5, [104, 86, 255, 7]),
            (1., [104, 86, 255, 0]),
        ],
    };
    let colors = super::Colors::new(light);
    let background = if inner { colors.surface } else { colors.bg };
    let ramp: Vec<[u8; 4]> = (0..=1024)
        .map(|i| texel(stops, f64::from(i) / 1024., background, light))
        .collect();
    let side = if inner { 144 } else { 256 };
    let coord = |value| (2. * f64::from(value) + 1.) / f64::from(side) - 1.;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for row in 0..side {
        let y = coord(row);
        for col in 0..side {
            let x = coord(col);
            let distance = (x * x + y * y).sqrt().min(1.);
            let i = (distance * 1024.).round() as usize;
            pixels.extend_from_slice(&ramp[i]);
        }
    }
    RgbaImage::new(
        PixelSize {
            width: side,
            height: side,
        },
        pixels,
    )
    .map_err(|e| e.to_string())
}

fn texel(stops: &[Stop], t: f64, background: Ink, light: bool) -> [u8; 4] {
    let Some(pair) = stops.windows(2).find(|stop| t <= stop[1].0) else {
        return [0; 4];
    };
    let [(a, left), (b, right)] = pair else {
        return [0; 4];
    };
    let f = ((t - a) / (b - a)) as f32;
    // Recreate premultiplied sRGB interpolation over the local surface.
    let (l, r) = (
        (1. - f) * f32::from(left[3]) / 255.,
        f * f32::from(right[3]) / 255.,
    );
    let alpha = l + r;
    let coverage = (alpha * if light { 1.9 } else { 0.68 } * 255.).round() as u8;
    if coverage == 0 {
        return [0; 4];
    }
    let bg = background.to_srgb();
    let channel =
        |i: usize| bg[i] * (1. - alpha) + (f32::from(left[i]) * l + f32::from(right[i]) * r) / 255.;
    let target = Ink::from_srgb([channel(0), channel(1), channel(2), 1.]).to_linear();
    let base = background.to_linear();
    let src =
        |i: usize| (base[i] + (target[i] - base[i]) * 255. / f32::from(coverage)).clamp(0., 1.);
    let color = Ink::from_linear([src(0), src(1), src(2), 1.])
        .to_srgb()
        .map(|n| (n * 255.).round() as u8);
    [color[0], color[1], color[2], coverage]
}

pub(super) fn draw(p: &mut Paint<'_>) {
    let Some((x, y)) = pointer(p) else {
        return;
    };
    paint_light(p, footprint(x, y, FIELD_RADIUS), false);
}

pub(super) fn card(p: &mut Paint<'_>, b: Box2, radius: f64) {
    let Some((x, y)) = pointer(p) else {
        return;
    };
    let area = b.intersect(footprint(x, y, RIM_RADIUS));
    if !area.valid() || !p.visible(area) {
        return;
    }
    let at = Point::new(x, y);
    p.clip(b, radius);
    paint_light(p, footprint(x, y, RIM_RADIUS), true);
    p.pop();
    let rim = if p.light {
        [
            (0., [61, 107, 236, 220]),
            (0.44, [108, 82, 229, 158]),
            (1., [108, 82, 229, 0]),
        ]
    } else {
        [
            (0., [157, 231, 255, 220]),
            (0.44, [151, 140, 255, 129]),
            (1., [137, 117, 245, 0]),
        ]
    };
    let edge = Box2::new(b.x + 0.5, b.y + 0.5, b.w - 1., b.h - 1.);
    if edge.valid() {
        p.primitive(Primitive::Stroke(
            edge.rect(),
            CornerRadii::uniform(radius - 0.5),
            1.,
            radial(at, RIM_RADIUS, &rim),
        ));
    }
}
