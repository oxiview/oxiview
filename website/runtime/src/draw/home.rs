//! Landing page layout and component previews.
mod intro;
mod performance;
use super::{Box2, Paint, art, library};
use oxiview::{PixelSize, Point, RgbaImage};
use serde_json::Value;

pub(super) fn page(p: &mut Paint<'_>, v: &Value) -> f64 {
    let bottom = intro::hero(p, v);
    let start = performance::strip(p, &v["glass"], bottom);
    let y = showcase(p, v, start);
    let y = features(p, &v["features"], y);
    let y = section(p, y + if p.w <= 680. { 35. } else { 78. }, &v["examples"]) + 26.;
    let y = library::tiles(p, v["tiles"].as_array().map_or(&[], Vec::as_slice), y);
    banner(p, &v["banner"], y + if p.w <= 680. { 45. } else { 78. })
}

// The low-contrast field is constant in normalized hero coordinates. Sample
// in sRGB before upload to preserve the dark end of the CSS color ramp.
pub(super) fn field(light: bool) -> Result<RgbaImage, oxiview::window::Error> {
    let size = PixelSize {
        width: 256,
        height: 128,
    };
    let (bg, glow, cx, cy, rx, ry, strength) = if light {
        (
            [248., 249., 252.],
            [202., 196., 255.],
            0.75,
            0.54,
            0.43,
            0.78,
            110. / 255.,
        )
    } else {
        (
            [9., 10., 14.],
            [72., 64., 174.],
            0.73,
            0.52,
            0.44,
            0.86,
            34. / 255.,
        )
    };
    let mut pixels = Vec::with_capacity(256 * 128 * 4);
    for y in 0..size.height {
        let v = (f64::from(y) + 0.5) / f64::from(size.height);
        let wash = if light {
            0.
        } else {
            0.2 * (1. - v / 0.65).max(0.)
        };
        for x in 0..size.width {
            let u = (f64::from(x) + 0.5) / f64::from(size.width);
            let k = strength * (1. - ((u - cx) / rx).hypot((v - cy) / ry)).max(0.);
            for i in 0..3 {
                let base = bg[i] + wash * ([18., 16., 34.][i] - bg[i]);
                pixels.push((base + k * (glow[i] - base)).round() as u8);
            }
            pixels.push(255);
        }
    }
    RgbaImage::new(size, pixels).map_err(|e| oxiview::window::Error::Application(e.to_string()))
}

// A normalized elliptical falloff keeps the glow soft at every card aspect
// ratio. Both the chart and the moving border share the texture.
pub(super) fn wells(light: bool) -> Result<Vec<(&'static str, RgbaImage)>, oxiview::window::Error> {
    let key = if light { "well-light" } else { "well-dark" };
    let size = PixelSize {
        width: 160,
        height: 96,
    };
    let bg = if light {
        [243., 244., 249.]
    } else {
        [12., 13., 19.]
    };
    let glow = [100., 80., 163.];
    let mut pixels = Vec::with_capacity(160 * 96 * 4);
    for y in 0..size.height {
        let v = (f64::from(y) + 0.5) / f64::from(size.height);
        for x in 0..size.width {
            let u = (f64::from(x) + 0.5) / f64::from(size.width);
            let radius = ((u - 0.5) / 0.5).hypot((v - 0.6) / 0.6);
            let opacity = 32. / 255. * (1. - radius / (0.72 * std::f64::consts::SQRT_2)).max(0.);
            for i in 0..3 {
                pixels.push((bg[i] + opacity * (glow[i] - bg[i])).round() as u8);
            }
            pixels.push(255);
        }
    }
    let image = RgbaImage::new(size, pixels)
        .map_err(|e| oxiview::window::Error::Application(e.to_string()))?;
    Ok(vec![(key, image)])
}

// The stack plates originate in an sRGB SVG. The scene blends uploaded
// textures in linear light. Adjust coverage once at upload so that shadows
// and luminous edges reach the intended value over their local backdrop.
// Keep the unassociated colors and fully clear or opaque pixels intact.
pub(crate) fn linearize_layer(key: &str, pixels: &mut [u8]) {
    let (ambient, width, under) = match key {
        "assets/stack/dark-top.webp" => (23, 1248, Some((530, 199))),
        "assets/stack/light-top.webp" => (238, 1248, Some((530, 199))),
        "assets/stack/dark-middle.webp" => (23, 1440, Some((704, 100))),
        "assets/stack/light-middle.webp" => (238, 1440, Some((704, 100))),
        "assets/stack/dark-base.webp"
        | "assets/stack/dark-grid.webp"
        | "assets/stack/dark-traces.webp" => (23, 0, None),
        "assets/stack/light-base.webp"
        | "assets/stack/light-grid.webp"
        | "assets/stack/light-traces.webp" => (238, 0, None),
        _ => return,
    };
    // A small transfer table avoids exponentiation for millions of pixels.
    let linear: [f32; 256] =
        std::array::from_fn(|i| super::Ink::from_rgba8(i as u8, 0, 0, 255).to_linear()[0]);
    let compensate = |pixel: &mut [u8], bg: usize| {
        let a = usize::from(pixel[3]);
        if a == 0 || a == 255 {
            return;
        }
        let fg = (usize::from(pixel[0]) + usize::from(pixel[1]) + 2 * usize::from(pixel[2])) / 4;
        if fg.abs_diff(bg) < 4 {
            return;
        }
        let mixed = (a * fg + (255 - a) * bg + 127) / 255;
        let alpha = (linear[mixed] - linear[bg]) / (linear[fg] - linear[bg]);
        pixel[3] = (alpha * 255.).round() as u8;
    };
    if let Some((center, inner)) = under {
        // Coordinates are in the 2x plate crops. Fade across the projected
        // lower plate's edge so the cast shadow stays soft during hover.
        for (y, row) in pixels.chunks_mut(width * 4).enumerate() {
            let dy = y.abs_diff(center) as i32;
            for (x, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                if pixel[3] == 0 || pixel[3] == 255 {
                    continue;
                }
                let dx = x.abs_diff(width / 2 + 4) as i32;
                let distance = dy + dx * 100 / 189;
                let coverage = (304 - distance).clamp(0, 96) as usize;
                let bg = (coverage * inner + (96 - coverage) * ambient) / 96;
                compensate(pixel, bg);
            }
        }
    } else {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            compensate(pixel, ambient);
        }
    }
}

fn section(p: &mut Paint<'_>, y: f64, v: &Value) -> f64 {
    let title = v["title"].as_str().unwrap_or_default();
    let text = v["link"]["text"].as_str().unwrap_or_default();
    let size = if p.w <= 560. {
        23.
    } else {
        (p.w * 0.023).clamp(25., 33.)
    };
    let row_height = intro::unit(size * 1.14);
    let tracking = if p.zh { -0.018 } else { -0.032 };
    let mut left = 0.;
    if let Some(layout) = p.tracked_layout(
        title,
        size,
        600,
        p.wrap,
        row_height,
        false,
        p.colors.ink,
        tracking,
    ) {
        left = layout.size().width();
        if p.visible(Box2::new(p.left, y, left, row_height)) {
            p.glyphs(&layout, Point::new(p.left, y));
        }
    }
    let action = v["link"]["action"].as_str().unwrap_or_default();
    let color = if p.hot(action) {
        p.colors.ink
    } else {
        p.colors.accent
    };
    let fs = if p.w <= 560. { 13. } else { 14. };
    let line = intro::unit(fs * 1.6);
    let mut bottom = y + row_height;
    if let Some(label) = p.tracked_layout(text, fs, 550, p.wrap, line, false, color, 0.) {
        let w = label.size().width() + 22.;
        let (x, top) = if p.w <= 560. && left + w + 6. > p.wrap {
            bottom += 6. + line;
            (p.left, bottom - line)
        } else {
            (p.left + p.wrap - w, y + (row_height - line) / 2.)
        };
        if p.visible(Box2::new(x, top, w, line)) {
            p.glyphs(&label, Point::new(x, top));
        }
        p.icon(
            Box2::new(x + w - 16., top + (line - 16.) / 2., 16., 16.),
            "arrow",
            color,
        );
        p.hit(Box2::new(x, top, w, line), action);
    }
    bottom
}

fn showcase(p: &mut Paint<'_>, v: &Value, top: f64) -> f64 {
    let gap = if p.w <= 1080. { 14. } else { 20. };
    let y = section(
        p,
        top + if p.w <= 680. {
            35.
        } else if p.w >= 1024. && p.h <= 920. {
            40.
        } else {
            54.
        },
        &v["shelf"],
    ) + if p.h <= 920. && p.w >= 1024. {
        21.
    } else {
        26.
    };
    let cols = if p.w <= 680. {
        1
    } else if p.w <= 820. {
        2
    } else {
        3
    };
    let cw = (p.wrap + gap) / f64::from(cols) - gap;
    let ah = ((cw - 2.) / 2.08).max(if p.w <= 1080. { 154. } else { 184. });
    let mut bottom = y;
    let chrome = if p.w <= 680. { 61. } else { 62. };
    for (index, kind) in ["chart", "scenic", "orbit"].into_iter().enumerate() {
        let wide = cols == 2 && index == 2;
        let x = p.left + (index % cols as usize) as f64 * (cw + gap);
        let top = y + (index / cols as usize) as f64 * (ah + chrome + gap);
        let h = if wide {
            ((p.wrap - 2.) / 4.).max(154.)
        } else {
            ah
        };
        let b = Box2::new(x, top, if wide { p.wrap } else { cw }, h + chrome);
        bottom = top + b.h;
        let spot = &v["spots"][index];
        for action in ["action", "play"] {
            p.anchor(spot[action].as_str().unwrap_or_default(), top);
        }
        if p.visible(b) {
            preview(p, &v["spots"][index], kind, b);
        }
    }
    bottom + if p.w <= 680. { 45. } else { 78. }
}

fn preview(p: &mut Paint<'_>, v: &Value, kind: &str, b: Box2) {
    let c = p.colors;
    let text = v["text"].as_str().unwrap_or_default();
    let a = v["action"].as_str().unwrap_or_default();
    let play = v["play"].as_str().unwrap_or_default();
    let hot = p.hot(a) || p.hot(play);
    let b = Box2 {
        y: b.y
            - if hot && p.data["reduced"] != true {
                2.
            } else {
                0.
            },
        ..b
    };
    let (pad, fs, header) = if p.w <= 680. {
        (19., 16., 59.)
    } else if p.w <= 1080. {
        (15., 15., 60.)
    } else {
        (20., 16., 60.)
    };
    p.fill(b, 15., c.surface);
    p.clip(b, 15.);
    let picture = Box2::new(b.x + 1., b.y + header + 1., b.w - 2., b.h - header - 2.);
    if p.visible(picture) {
        p.clip(picture, 0.);
        art::preview(p, picture, kind);
        p.pop();
    }
    p.pop();
    p.stroke(
        Box2::new(b.x + 0.5, b.y + 0.5, b.w - 1., b.h - 1.),
        14.5,
        1.,
        if hot { c.accent } else { c.line },
    );
    let tw = p.width(text, fs, 550);
    let mid = b.y + header - 0.5 * 29. - 14.;
    let title = Box2::new(b.x + pad, mid - header / 2., tw, header);
    p.label(
        title,
        text,
        fs,
        550,
        if p.hot(a) { c.accent } else { c.ink },
    );
    if p.w > 820. {
        p.icon(
            Box2::new(title.x + tw + 8., mid - 8., 16., 16.),
            "external",
            c.muted,
        );
    }
    let circle = Box2::new(b.x + b.w - pad - 28.5, mid - 14., 28., 28.);
    if p.hot(play) {
        p.fill(circle, 14., c.primary);
    } else {
        p.stroke(circle, 14., 1., c.hard);
    }
    p.icon(
        Box2::new(circle.x + 8., circle.y + 8., 12., 12.),
        "play",
        if p.hot(play) { c.on_primary } else { c.text },
    );
    super::glow::card(p, b, 15.);
    p.hit(b, play);
    p.hit(
        Box2 {
            w: tw + 24.,
            ..title
        },
        a,
    );
}

fn features(p: &mut Paint<'_>, v: &Value, y: f64) -> f64 {
    let c = p.colors;
    let mobile = p.w <= 820.;
    let pad = if mobile { 54. } else { 88. };
    let gap = if p.w <= 1080. { 0.05 } else { 0.09 } * p.wrap;
    let w = if mobile {
        p.wrap
    } else {
        intro::unit((p.wrap - gap) / 2.1)
    };
    let right = if mobile { p.left } else { p.left + w + gap };
    let width = p.wrap + p.left - right;
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    let hsize = (p.w * 0.03).clamp(30., 43.);
    let header = p.tracked_layout(
        text("title"),
        hsize,
        600,
        w,
        intro::unit(hsize * 1.14),
        false,
        c.ink,
        if p.zh { -0.018 } else { -0.032 },
    );
    let heading = header.as_ref().map_or(0., |layout| layout.size().height());
    let mut height = 34. + heading;
    let title_height = intro::unit(17. * 1.14);
    let mut rows = Vec::new();
    for row in v["rows"].as_array().into_iter().flatten() {
        let desc = row["desc"].as_str().unwrap_or_default();
        let h = p.measure(desc, 15., 400, w - 33., 23.25, false).1;
        rows.push((row, h));
        height += 26. + title_height + 7. + h;
    }
    let link_h = intro::unit(14. * 1.6);
    let code_height = library::source_height(p.w, &v["code"]) + 18. + link_h;
    let top = y + 1. + pad;
    let (mut at, code_top, total) = if mobile {
        (top, top + height + 30., height + 30. + code_height)
    } else {
        let total = height.max(code_height);
        (
            top + (total - height) * 0.5,
            top + (total - code_height) * 0.5,
            total,
        )
    };
    let end = top + total + pad + 1.;
    p.fill(Box2::new(0., y, p.w, end - y), 0., c.well);
    p.fill(Box2::new(0., y, p.w, 1.), 0., c.line);
    p.fill(Box2::new(0., end - 1., p.w, 1.), 0., c.line);
    p.icon(Box2::new(p.left, at, 18., 18.), "code", c.accent);
    p.text(
        Box2::new(p.left + 26., at + 1., w - 26., 16.),
        text("overline"),
        11.5,
        500,
        c.accent,
        intro::unit(11.5 * 1.4),
        true,
    );
    at += 34.;
    if let Some(layout) = header
        && p.visible(Box2::new(p.left, at, w, heading))
    {
        p.glyphs(&layout, Point::new(p.left, at));
    }
    at += heading;
    feature_rows(p, at, w, rows);
    feature_source(p, v, Box2::new(right, code_top, width, code_height), link_h);
    end
}

fn feature_rows(p: &mut Paint<'_>, mut at: f64, w: f64, rows: Vec<(&Value, f64)>) {
    let title_height = intro::unit(17. * 1.14);
    let c = p.colors;
    for (i, (row, h)) in rows.into_iter().enumerate() {
        at += 26.;
        let icon = ["branches", "cube", "pulse"]
            .get(i)
            .copied()
            .unwrap_or("code");
        p.icon(Box2::new(p.left, at, 20., 20.), icon, c.accent);
        p.tracked_text(
            Box2::new(p.left + 33., at, w - 33., title_height),
            row["title"].as_str().unwrap_or_default(),
            17.,
            600,
            c.ink,
            title_height,
            false,
            if p.zh { -0.018 } else { -0.023 },
        );
        at += title_height + 7.;
        p.text(
            Box2::new(p.left + 33., at, w - 33., h),
            row["desc"].as_str().unwrap_or_default(),
            15.,
            400,
            c.text,
            23.25,
            false,
        );
        at += h;
    }
}

fn feature_source(p: &mut Paint<'_>, v: &Value, frame: Box2, link_h: f64) {
    let c = p.colors;
    let right = frame.x;
    let after = library::source(p, frame, &v["code"]);
    let title = v["link"]["text"].as_str().unwrap_or_default();
    let action = v["link"]["action"].as_str().unwrap_or_default();
    let tw = p.width(title, 14., 550);
    let color = if p.hot(action) { c.ink } else { c.accent };
    p.text(
        Box2::new(right, after + 18., tw + 2., link_h),
        title,
        14.,
        550,
        color,
        link_h,
        false,
    );
    p.icon(
        Box2::new(right + tw + 6., after + 18. + (link_h - 16.) / 2., 16., 16.),
        "arrow",
        color,
    );
    p.hit(Box2::new(right, after + 18., tw + 22., link_h), action);
}

fn banner(p: &mut Paint<'_>, v: &Value, y: f64) -> f64 {
    let c = p.colors;
    let mobile = p.w <= 820.;
    let pad = if mobile { 33. } else { 49. };
    let link = &v["link"];
    let label = link["text"].as_str().unwrap_or_default();
    let width = p.width(label, 14., 550) + 63.;
    let w = p.wrap - pad * 2. - if mobile { 0. } else { width + 24. };
    let fs = (p.w * 0.03).clamp(30., 43.);
    let title = "Linear + Luminous";
    let desc = v["desc"].as_str().unwrap_or_default();
    let line = intro::unit(11.5 * 1.4);
    let heading_line = intro::unit(fs * 1.14);
    let spacing = if p.zh { -0.018 } else { -0.032 };
    let heading = p.tracked_layout(title, fs, 600, w, heading_line, false, c.ink, spacing);
    let heading_h = heading.as_ref().map_or(0., |layout| layout.size().height());
    let block = line + 16. + heading_h + 12. + p.measure(desc, 15., 400, w, 23.25, false).1;
    let button_h = 24. + intro::unit(14. * 1.3);
    let h = block + 2. * pad + if mobile { button_h + 24. } else { 0. };
    let b = Box2::new(p.left, y, p.wrap, h);
    let x = p.left + pad;
    banner_fill(p, b);
    p.text(
        Box2::new(x, y + pad, w, line),
        v["label"].as_str().unwrap_or_default(),
        11.5,
        500,
        c.accent,
        line,
        true,
    );
    let top = y + pad + line + 16.;
    if let Some(layout) = heading
        && p.visible(Box2::new(x, top, w, heading_h))
    {
        p.glyphs(&layout, Point::new(x, top));
    }
    p.text(
        Box2::new(x, top + heading_h + 12., w, block),
        desc,
        15.,
        400,
        c.text,
        23.25,
        false,
    );
    let button = if mobile {
        Box2::new(x, y + h - pad - button_h, width, button_h)
    } else {
        Box2::new(
            p.left + p.wrap - pad - width,
            y + (h - button_h) / 2.,
            width,
            button_h,
        )
    };
    let id = link["action"].as_str().unwrap_or_default();
    let hot = p.hot(id);
    p.fill(button, 9., if hot { c.raised } else { c.surface });
    p.stroke(
        Box2::new(button.x + 0.5, button.y + 0.5, width - 1., button_h - 1.),
        8.5,
        1.,
        if hot { c.muted } else { c.hard },
    );
    p.label(
        Box2 {
            w: width - 27.,
            ..button
        },
        label,
        14.,
        550,
        c.ink,
    );
    p.icon(
        Box2::new(
            button.x + width - 36.,
            button.y + (button_h - 18.) / 2.,
            18.,
            18.,
        ),
        "arrow",
        c.ink,
    );
    super::glow::card(p, b, 16.);
    p.hit(button, id);
    y + h + if p.w <= 680. { 45. } else { 72. }
}

fn banner_fill(p: &mut Paint<'_>, b: Box2) {
    use oxiview::{
        CornerRadii,
        window::{Brush, ColorStop, Primitive},
    };
    if !p.visible(b) {
        return;
    }
    let (dy, dx) = 25_f64.to_radians().sin_cos();
    let reach = (b.w * dx + b.h * dy) / 2.;
    let at = |t: f64| Point::new(b.x + b.w / 2. + t * dx, b.y + b.h / 2. + t * dy);
    let gradient = Brush::LinearGradient(
        at(-reach),
        at(reach),
        vec![
            ColorStop {
                position: 0.,
                color: p.colors.surface,
            },
            ColorStop {
                position: 1.,
                color: p.colors.tint,
            },
        ],
    );
    p.primitive(Primitive::Fill(
        b.rect(),
        CornerRadii::uniform(16.),
        gradient,
    ));
    p.stroke(
        Box2::new(b.x + 0.5, b.y + 0.5, b.w - 1., b.h - 1.),
        15.5,
        1.,
        p.colors.line,
    );
}

#[cfg(test)]
mod tests {
    use super::linearize_layer;

    #[test]
    fn stack_coverage_matches_srgb_edges_without_mutating_other_assets() {
        let original = [228, 224, 248, 128, 1, 2, 3, 0, 1, 2, 3, 255];
        let mut data = original;
        linearize_layer("assets/luminous/alpine-ridge.webp", &mut data);
        assert_eq!(data, original);
        linearize_layer("assets/stack/dark-grid.webp", &mut data);
        assert!(data[3] < original[3]);
        assert_eq!(&data[..3], &original[..3]);
        assert_eq!(&data[4..], &original[4..]);
        let mut shadow = [15, 12, 24, 128];
        linearize_layer("assets/stack/light-top.webp", &mut shadow);
        assert!(shadow[3] > 128);
    }
}
