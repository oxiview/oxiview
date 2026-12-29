//! The projected stack uses separately movable glass surfaces. The live rim,
//! wiring and three component previews are drawn in logical window coordinates.

use super::{Box2, Ink, Paint};
use oxiview::{
    CornerRadii, Point, Rect,
    window::{
        BezierPath, Brush, ColorStop, FillRule,
        PathCommand::{self, Close, CubicTo, LineTo, MoveTo, QuadTo},
        Primitive, StrokeStyle,
    },
};

fn tint(rgb: u32, alpha: f64) -> Ink {
    let [_, r, g, b] = rgb.to_be_bytes();
    Ink::from_rgba8(r, g, b, (alpha.clamp(0., 1.) * 255.).round() as u8)
}

fn solid(rgb: u32) -> Ink {
    tint(rgb, 1.)
}

fn stop(position: f64, color: Ink) -> ColorStop {
    ColorStop { position, color }
}

fn rect(b: Box2) -> Rect {
    Rect::new(b.x, b.y, b.x + b.w, b.y + b.h)
}

fn centered(b: Box2, w: f64, h: f64) -> Box2 {
    Box2::new(b.x + (b.w - w) * 0.5, b.y + (b.h - h) * 0.5, w, h)
}

fn line(p: &mut Paint<'_>, commands: Vec<PathCommand>, style: StrokeStyle, brush: Brush) {
    if let Ok(path) = BezierPath::new(commands) {
        p.primitive(Primitive::StrokePath(path, style, brush));
    }
}

pub(super) fn stack(p: &mut Paint<'_>, b: Box2) {
    if b.w <= 0. || b.h <= 0. {
        return;
    }
    p.animate = true;
    let scale = b.w / 720.;
    let area = |x, y, w, h| Box2::new(b.x + x * scale, b.y + y * scale, w * scale, h * scale);
    let theme = if p.light { "light" } else { "dark" };
    let key = |name: &str| format!("assets/stack/{theme}-{name}.webp");
    let background = area(-48., -16., 832., 592.);
    p.image(background, &key("grid"));
    p.image(background, &key("traces"));
    traces(p, b, scale);

    // Crops include the full projected shadow. The static glints and the
    // emblem travel with their own plate, as does the animated front rim.
    let lift = p.hover * 10.;
    for (name, crop, center_y, lead) in [
        ("base", area(48., 184. + lift, 624., 424.), 352. + lift, 1.),
        ("middle", b, 258., 0.),
        ("top", area(48., -7. - lift, 624., 424.), 161. - lift, 2.45),
    ] {
        p.image(crop, &key(name));
        let center = Point::new(b.x + 362. * scale, b.y + center_y * scale);
        gleam(p, center, scale, lead);
    }
}

fn traces(p: &mut Paint<'_>, b: Box2, scale: f64) {
    let at = |x, y| Point::new(b.x + scale * x, b.y + scale * y);
    let tracks = [
        vec![
            MoveTo(at(-40., 334.)),
            LineTo(at(84., 268.)),
            QuadTo(at(94., 262.), at(107., 268.)),
            LineTo(at(188., 310.)),
            LineTo(at(248., 278.)),
        ],
        vec![
            MoveTo(at(737., 371.)),
            LineTo(at(592., 294.)),
            QuadTo(at(583., 289.), at(573., 294.)),
            LineTo(at(504., 331.)),
            LineTo(at(472., 314.)),
        ],
        vec![
            MoveTo(at(666., 66.)),
            LineTo(at(554., 125.)),
            LineTo(at(475., 82.)),
            LineTo(at(392., 126.)),
        ],
        vec![
            MoveTo(at(20., 113.)),
            LineTo(at(177., 196.)),
            LineTo(at(280., 141.)),
        ],
        vec![
            MoveTo(at(149., 506.)),
            LineTo(at(149., 427.)),
            LineTo(at(254., 371.)),
        ],
        vec![
            MoveTo(at(582., 516.)),
            LineTo(at(582., 429.)),
            LineTo(at(505., 388.)),
        ],
    ];
    for (i, track) in tracks.into_iter().enumerate() {
        let phase = ((p.time + i as f64 * 1.43) / 7.).rem_euclid(1.);
        let start = 1.13 * phase - 0.14;
        let end = start + 0.13;
        if end <= 0. {
            continue;
        }
        let center = at(366., 280.);
        let stroke = StrokeStyle::new(1.4 * scale).with_trim(start.max(0.), end.min(1.));
        if let Ok(path) = BezierPath::new(track) {
            masked_segment(p, center, scale, &path, &stroke);
        }
    }
}

// Clip to the moving dash first, then evaluate the elliptical field at
// its ends. This avoids a full offscreen mask for six short wiring pulses.
fn masked_segment(
    p: &mut Paint<'_>,
    center: Point,
    scale: f64,
    path: &BezierPath,
    stroke: &StrokeStyle,
) {
    let Ok(segment) = stroke.trimmed_commands(path) else {
        return;
    };
    let Some(MoveTo(start)) = segment.first().copied() else {
        return;
    };
    let Some(LineTo(end) | QuadTo(_, end)) = segment.last().copied() else {
        return;
    };
    let color = |point: Point| {
        let dx = (point.x() - center.x()) / (405. * scale);
        let dy = (point.y() - center.y()) / (285. * scale);
        let a = ((1. - dx.hypot(dy)) / 0.65).clamp(0., 1.);
        let opacity = if p.light {
            a * (1.16 - 0.16 * a)
        } else {
            a * (0.09 + 0.91 * a)
        };
        tint(0xa5a0ff, opacity)
    };
    let fade = Brush::LinearGradient(
        start,
        end,
        vec![stop(0., color(start)), stop(1., color(end))],
    );
    line(p, segment.into_owned(), StrokeStyle::new(1.4 * scale), fade);
}

// Invert x for the source cubic-bezier(.42, 0, .32, 1) timing curve.
fn shine(t: f64) -> f64 {
    let (mut low, mut high) = (0., 1.);
    for _ in 0..16 {
        let u = (low + high) * 0.5;
        let x = 3. * (1. - u) * u * (0.42 * (1. - u) + 0.32 * u) + u * u * u;
        if x < t {
            low = u;
        } else {
            high = u;
        }
    }
    let u = (low + high) * 0.5;
    u * u * (3. - 2. * u)
}

fn gleam(p: &mut Paint<'_>, center: Point, scale: f64, lead: f64) {
    let phase = ((p.time + lead) / 5.).rem_euclid(1.);
    if phase >= 0.78 {
        return;
    }
    let intensity = if phase < 0.15 {
        shine(phase / 0.15)
    } else if phase > 0.62 {
        1. - shine((phase - 0.62) / 0.16)
    } else {
        1.
    };
    let at = |x, y| Point::new(center.x() + scale * x, center.y() + scale * y);
    let Ok(path) = BezierPath::new(vec![
        MoveTo(at(-230.5, 0.)),
        QuadTo(at(-230.5, 9.5), at(-213., 19.)),
        LineTo(at(-24., 119.)),
        QuadTo(at(0., 132.), at(24., 119.)),
        LineTo(at(213., 19.)),
        QuadTo(at(230.5, 9.5), at(230.5, 0.)),
    ]) else {
        return;
    };
    const LENGTH: f64 = 531.865;
    let start = 510. * shine(phase / 0.78) - 20.;
    for x in [start, start + 518.] {
        if x < LENGTH && x + 18. > 0. {
            let stroke = StrokeStyle::round(2. * scale)
                .with_trim(x.max(0.) / LENGTH, ((x + 18.) / LENGTH).min(1.));
            p.primitive(Primitive::StrokePath(
                path.clone(),
                stroke,
                Brush::Solid(tint(0xf1eaff, 0.88 * intensity)),
            ));
        }
    }
}

pub(super) fn preview(p: &mut Paint<'_>, b: Box2, kind: &str) {
    if b.w <= 0. || b.h <= 0. {
        return;
    }
    match kind {
        "scenic" => scenic(p, b),
        "chart" => {
            dotted_well(p, b);
            chart(p, b);
        }
        "orbit" => {
            dotted_well(p, b);
            orbit(p, b);
        }
        _ => {}
    }
}

fn dotted_well(p: &mut Paint<'_>, b: Box2) {
    let key = if p.light { "well-light" } else { "well-dark" };
    if let Some(image) = p.images.get(key) {
        p.primitive(Primitive::Image(b.rect(), image.clone()));
    } else {
        p.fill(b, 0., p.colors.well);
    }
    let spacing = 14.;
    let start = b.x + (b.w / 2.).rem_euclid(spacing);
    let mut y = b.y + (b.h / 2.).rem_euclid(spacing);
    let mut dots = Vec::new();
    while y < b.y + b.h {
        dots.push(MoveTo(Point::new(start, y)));
        dots.push(LineTo(Point::new(b.x + b.w, y)));
        y += spacing;
    }
    line(
        p,
        dots,
        StrokeStyle::round(1.8).dashed(0.05, spacing - 0.05),
        Brush::Solid(tint(0xa9a1ff, if p.light { 0.16 } else { 0.038 })),
    );
}

fn chart(p: &mut Paint<'_>, b: Box2) {
    let at = |x, y| Point::new(b.x + x * b.w / 400., b.y + y * b.h / 190.);
    let scale = (b.w / 400. * b.h / 190.).sqrt();
    let grid = [32., 65., 98., 131., 164.]
        .into_iter()
        .flat_map(|y| [MoveTo(at(0., y)), LineTo(at(400., y))])
        .collect();
    line(
        p,
        grid,
        StrokeStyle::new(scale).dashed(3. * scale, 5. * scale),
        Brush::Solid(solid(if p.light { 0xc9cddd } else { 0x363844 })),
    );
    let wave = vec![
        MoveTo(at(-6., 139.)),
        CubicTo(at(15., 142.), at(21., 115.), at(37., 116.)),
        CubicTo(at(53., 117.), at(52., 133.), at(72., 128.)),
        CubicTo(at(92., 123.), at(95., 83.), at(116., 84.)),
        CubicTo(at(137., 85.), at(132., 115.), at(149., 108.)),
        CubicTo(at(166., 101.), at(168., 79.), at(178., 82.)),
        CubicTo(at(188., 85.), at(201., 97.), at(219., 87.)),
        CubicTo(at(237., 77.), at(241., 45.), at(266., 50.)),
        CubicTo(at(291., 55.), at(288., 94.), at(311., 87.)),
        CubicTo(at(334., 80.), at(335., 83.), at(347., 69.)),
        CubicTo(at(359., 55.), at(373., 50.), at(406., 59.)),
    ];
    let mut area = wave.clone();
    area.extend([LineTo(at(406., 190.)), LineTo(at(-6., 190.)), Close]);
    if let Ok(path) = BezierPath::new(area) {
        let wash = Brush::LinearGradient(
            at(0., 49.),
            at(0., 190.),
            // The source SVG fades in sRGB. The scene blends in linear
            // light, so a straight alpha ramp would overlight the shadow.
            if p.light {
                vec![stop(0., tint(0x7960fa, 0.56)), stop(1., tint(0x9f7aff, 0.))]
            } else {
                vec![
                    stop(0., tint(0x7960fa, 0.27)),
                    stop(0.33, tint(0x8669fb, 0.14)),
                    stop(0.66, tint(0x9171fd, 0.055)),
                    stop(1., tint(0x9f7aff, 0.)),
                ]
            },
        );
        p.primitive(Primitive::FillPath(path, FillRule::NonZero, wash));
    }
    let mut trail = vec![MoveTo(at(-5., 161.)), QuadTo(at(24., 147.), at(36., 153.))];
    let (mut cx, mut cy) = (24., 147.);
    let (mut x, mut y) = (36., 153.);
    for point in [
        (71., 151.),
        (110., 135.),
        (153., 129.),
        (198., 117.),
        (233., 119.),
        (277., 101.),
        (316., 112.),
        (360., 103.),
        (410., 87.),
    ] {
        (cx, cy) = (2. * x - cx, 2. * y - cy);
        (x, y) = point;
        trail.push(QuadTo(at(cx, cy), at(x, y)));
    }
    line(
        p,
        trail,
        StrokeStyle::new(1.6 * scale),
        Brush::Solid(tint(0x38b9cb, 0.9)),
    );
    line(
        p,
        wave,
        StrokeStyle::new(2.4 * scale),
        Brush::LinearGradient(
            at(-6., 0.),
            at(406., 0.),
            vec![
                stop(0., solid(0x6967ec)),
                stop(0.65, solid(0xb7abff)),
                stop(1., solid(0x8171fd)),
            ],
        ),
    );
    line(
        p,
        vec![MoveTo(at(266., 8.)), LineTo(at(266., 182.))],
        StrokeStyle::new(scale).dashed(3. * scale, 4. * scale),
        Brush::Solid(tint(0xc7c0ff, 0.6)),
    );
    chart_marker(p, at(266., 50.), scale);
}

fn chart_marker(p: &mut Paint<'_>, cursor: Point, scale: f64) {
    for (radius, color) in [
        (13., tint(0x8d7eff, 0.29)),
        (6., solid(0x8b7cff)),
        (4., solid(0xded8ff)),
    ] {
        let r = radius * scale;
        p.fill(
            Box2::new(cursor.x() - r, cursor.y() - r, r * 2., r * 2.),
            r,
            color,
        );
    }
}

fn shadow(p: &mut Paint<'_>, b: Box2, radius: f64, offset: f64, alpha: f64) {
    for i in 0..8 {
        let grow = f64::from(i) * 3.;
        let mut layer = centered(b, b.w + grow * 2., b.h + grow * 2.);
        layer.y += offset;
        p.fill(layer, radius + grow, tint(0x060c1f, alpha / 8.));
    }
}

fn scenic(p: &mut Paint<'_>, b: Box2) {
    let width = b.w.max(b.h * 16. / 9.);
    p.image(
        centered(b, width, width * 9. / 16.),
        "assets/luminous/alpine-ridge.webp",
    );
    let chip = centered(b, (0.68 * b.w).max(205.), 56.);
    shadow(p, chip, 18., 12., 0.29);
    p.blur(chip, 18., 17.);
    // The leading diagonal of the translucent material is darker than
    // the lower edge. Keep this tint as a separate pass over the live blur.
    let center = Point::new(chip.x + chip.w * 0.5, chip.y + chip.h * 0.5);
    let glass = Brush::LinearGradient(
        Point::new(center.x() - chip.w * 0.12, chip.y),
        Point::new(center.x() + chip.w * 0.12, chip.y + chip.h),
        vec![
            stop(0., tint(0x132036, 0.69)),
            stop(1., tint(0x5c7890, 0.44)),
        ],
    );
    p.primitive(Primitive::Fill(
        rect(chip),
        CornerRadii::uniform(18.),
        glass,
    ));
    p.stroke(
        centered(chip, chip.w - 1., chip.h - 1.),
        17.5,
        1.,
        tint(0xffffff, 0.66),
    );
    p.icon(
        Box2::new(chip.x + 17., chip.y + 15., 26., 26.),
        "layers",
        solid(0xffffff),
    );
    let name = if p.zh { "玻璃" } else { "Glass" };
    let w = p.width(name, 16., 600);
    p.label(
        Box2::new(chip.x + 55., chip.y, w, chip.h),
        name,
        16.,
        600,
        solid(0xffffff),
    );
    let switch = Box2::new(chip.x + chip.w - 52., chip.y + 17.5, 35., 21.);
    p.fill(switch, 10.5, solid(0x796aff));
    p.fill(
        Box2::new(switch.x + 17., switch.y + 3., 15., 15.),
        7.5,
        solid(0xffffff),
    );
}

fn orbit(p: &mut Paint<'_>, b: Box2) {
    p.animate = true;
    let pill = centered(b, 220., 58.);
    shadow(p, pill, 13., 6., 0.14);
    p.fill(pill, 13., solid(0x0c0d15));
    p.stroke(centered(pill, 219., 57.), 12.5, 1., solid(0x41425e));
    let ink = solid(0xf6f4ff);
    let title = if p.zh { "光迹" } else { "Luminous" };
    let w = p.width(title, 15., 530);
    let x = pill.x + (pill.w - w - 81.) * 0.5;
    p.icon(
        Box2::new(x, pill.y + 18.5, 21., 21.),
        "spark",
        solid(0xb9aeff),
    );
    p.label(Box2::new(x + 34., pill.y, w, 58.), title, 15., 530, ink);
    p.icon(
        Box2::new(x + 65. + w, pill.y + 21., 16., 16.),
        "command",
        solid(0x898a9d),
    );
    orbit_strokes(p, pill);
}

fn orbit_strokes(p: &mut Paint<'_>, b: Box2) {
    let at = |x, y| Point::new(b.x + x, b.y + y);
    let k = 13. * 0.552_284_749_830_793_6;
    let Ok(path) = BezierPath::new(vec![
        MoveTo(at(14., 1.)),
        LineTo(at(206., 1.)),
        CubicTo(at(206. + k, 1.), at(219., 14. - k), at(219., 14.)),
        LineTo(at(219., 44.)),
        CubicTo(at(219., 44. + k), at(206. + k, 57.), at(206., 57.)),
        LineTo(at(14., 57.)),
        CubicTo(at(14. - k, 57.), at(1., 44. + k), at(1., 44.)),
        LineTo(at(1., 14.)),
        CubicTo(at(1., 14. - k), at(14. - k, 1.), at(14., 1.)),
        Close,
    ]) else {
        return;
    };
    let phase = (p.time / 4.6).rem_euclid(1.);
    for (width, alpha) in [(12., 0.004), (7., 0.012), (4., 0.024)] {
        p.primitive(Primitive::StrokePath(
            path.clone(),
            StrokeStyle::round(width)
                .with_trim(0., 0.13)
                .with_trim_offset(phase + 0.064),
            Brush::Solid(tint(0x7062ef, alpha)),
        ));
    }
    for i in 0..20 {
        let color = match i {
            19 => 0xffffff,
            13..=18 => 0x71deff,
            _ => 0x8d75ff,
        };
        let opacity = ((f64::from(i) + 1.) / 20.).powf(3.2);
        let offset = phase + f64::from(i) * 0.045 / 4.6;
        let stroke = StrokeStyle::new(1.8)
            .with_trim(0., 0.011)
            .with_trim_offset(offset);
        p.primitive(Primitive::StrokePath(
            path.clone(),
            stroke,
            Brush::Solid(tint(color, opacity)),
        ));
    }
}
