//! Layout and drawing of the landing-page headline and calls to action.
use super::super::{Box2, Ink, Paint, art, rgb};
use oxiview::{
    Point,
    text::GlyphDraw,
    window::{Brush, FillRule, Primitive},
};
use serde_json::Value;

fn headline(p: &mut Paint<'_>, at: Point, copy: &str, size: f64, gradient: bool) {
    let line = unit(size * if p.zh { 1.14 } else { 1.005 });
    let spacing = if p.zh { -0.05 } else { -0.043 };
    let weight = if p.zh { 590 } else { 620 };
    let Some(layout) = p.tracked_layout(
        copy,
        size,
        weight,
        10000.,
        line,
        false,
        p.colors.ink,
        spacing,
    ) else {
        return;
    };
    if !p.visible(Box2::new(at.x(), at.y(), p.wrap, layout.size().height())) {
        return;
    }
    let (from, to) = if p.light {
        (rgb(0x4135ab), rgb(0x8c6eea))
    } else {
        (rgb(0xdfd9ff), rgb(0x9279ff))
    };
    let light = p.light;
    let color = |x: f64| {
        // Sample the CSS ramp at the center of each outline. Its end
        // points extend horizontally past the first and last glyphs.
        let outset = size * if light { 0.16 } else { 0.22 };
        let k = ((x - at.x() + 0.26 * size + outset)
            / (layout.size().width() + 2. * outset).max(1.))
        .clamp(0., 1.) as f32;
        let (a, b, k) = if light {
            (from, to, k)
        } else if k < 0.43 {
            (from, rgb(0xb9a8ff), k / 0.43)
        } else {
            (rgb(0xb9a8ff), to, (k - 0.43) / 0.57)
        };
        let a = a.to_srgb();
        let b = b.to_srgb();
        Ink::from_srgb(std::array::from_fn(|i| a[i] + k * (b[i] - a[i])))
    };
    // Inter line metrics are snapped before the leading is divided
    // across the top and bottom of the line. Keep both scripts on that
    // same baseline, even when a CJK fallback face shapes some glyphs.
    let ascent = (size * 1984. / 2048.).round();
    let descent = (size * 494. / 2048.).round();
    let baseline = (at.y() + ascent + ((line - ascent - descent) / 2.).floor()).round();
    let word_start = copy.split_once(' ').and_then(|(first, _)| {
        p.tracked_layout(
            first,
            size,
            weight,
            10000.,
            line,
            false,
            p.colors.ink,
            spacing,
        )
        .map(|prefix| at.x() + prefix.size().width())
    });
    p.selectable(&layout, at);
    if let Ok(draws) = p.fonts.vector_glyph_draws(&layout, at, p.scale) {
        let count = draws.len();
        for (index, item) in draws.into_iter().enumerate() {
            p.primitive(match item {
                GlyphDraw::Image(im) => Primitive::Image(im.rect, im.image),
                GlyphDraw::Vector(mut g) => {
                    let mut x = g.origin.x();
                    if word_start.is_some_and(|start| x >= start) {
                        x += size * 0.015;
                    }
                    // The site typeface's ideographic stop is larger and
                    // sits higher than the system CJK punctuation.
                    if index + 1 == count && copy.ends_with('。') {
                        g.size *= 0.86;
                        g.origin = Point::new(x + 0.073 * size, baseline + 0.055 * size);
                    } else if p.zh && word_start.is_none_or(|start| x < start) {
                        // Match the optical center of the CJK fallback face.
                        g.origin = Point::new(x, baseline + size * 0.015);
                    } else {
                        g.origin = Point::new(x, baseline);
                    }
                    if gradient {
                        g.color = color(g.origin.x());
                    }
                    Primitive::Glyph(g)
                }
                GlyphDraw::Path(path, c) => {
                    Primitive::FillPath(path, FillRule::NonZero, Brush::Solid(c))
                }
            });
        }
    }
}

// Quantize line heights in the same 1/64 CSS pixel units as the Web layout.
pub(super) fn unit(value: f64) -> f64 {
    (value * 64.).floor() / 64.
}

fn install_size(w: f64) -> f64 {
    if w <= 370. {
        10.
    } else if w <= 680. {
        11.
    } else {
        12.
    }
}

fn hero_anchors(p: &mut Paint<'_>, v: &Value, top: f64) {
    for action in ["release", "install"] {
        p.anchor(v[action]["action"].as_str().unwrap_or_default(), top);
    }
    if let Some(actions) = v["actions"].as_array() {
        for button in actions {
            p.anchor(button["action"].as_str().unwrap_or_default(), top);
        }
    }
}

pub(super) fn hero(p: &mut Paint<'_>, v: &Value) -> f64 {
    let mobile = p.w <= 680.;
    let short = p.h <= 920. && p.w >= 1024.;
    let w = p.w;
    let (size, font, para_w) = type_scale(p, mobile, short);
    let line = unit(size * if p.zh { 1.14 } else { 1.005 });
    let para = p.tracked_layout(
        v["lead"].as_str().unwrap_or_default(),
        font,
        400,
        para_w,
        unit(font * 1.6),
        false,
        p.colors.text,
        -0.015,
    );
    let ph = para.as_ref().map_or(0., |layout| layout.size().height());
    let (badge, above, below, action_gap, install_gap) = if mobile {
        (28.5, 20., 17., 24., 17.)
    } else if short {
        (30., 21., 18., 30., 20.)
    } else {
        (30., 24., 20., 30., 20.)
    };
    let content = badge
        + above
        + 2. * line
        + below
        + ph
        + action_gap
        + if w <= 820. { 43. } else { 47. }
        + install_gap
        + unit(install_size(w) * 1.55);
    let (art_w, art_h) = diagram_size(p.wrap, w, mobile, short);
    let height = if mobile {
        content + art_h + 58.
    } else if short {
        (p.h * 0.62).clamp(488., 550.).max(content + 88.)
    } else {
        (w * 0.412)
            .clamp(520., if w >= 1780. { 655. } else { 620. })
            .max(content + if w <= 1080. { 120. } else { 140. })
    };
    let top = p.header - p.scroll;
    let b = Box2::new(0., top, w, height);
    hero_anchors(p, v, top);
    if p.visible(b) {
        let x = if mobile {
            ((w - art_w) / 2.).round()
        } else {
            p.left + p.wrap * (if short { 1.035 } else { 1.06 }) - art_w
        };
        let y = if mobile {
            top + height - art_h - 4.
        } else {
            top + (height - art_h) / 2.
        };
        p.clip(b, 0.);
        if let Some(field) = p
            .images
            .get(if p.light { "field-light" } else { "field-dark" })
        {
            p.primitive(Primitive::Image(b.rect(), field.clone()));
        }
        let diagram = Box2::new(x, y, art_w, art_h);
        if p.visible(diagram) {
            art::stack(p, diagram);
            p.hit(diagram, "hero-stack");
        }
        let y = top + if mobile { 46. } else { (height - content) / 2. };
        release(p, y, v);
        let title_y = y + badge + above;
        headline(
            p,
            Point::new(p.left, title_y),
            v["line1"].as_str().unwrap_or("Native UI."),
            size,
            false,
        );
        headline(
            p,
            Point::new(p.left, title_y + line),
            v["line2"].as_str().unwrap_or("Pure Rust."),
            size,
            true,
        );
        let y = title_y + line * 2. + below;
        if let Some(layout) = para {
            let adjustment = if p.zh { 1. / p.scale } else { 0. };
            p.glyphs(&layout, Point::new(p.left, y + adjustment));
        }
        actions(p, y + ph + action_gap, v);
        p.pop();
    }
    p.fill(Box2::new(0., top + height, w, 1.), 0., p.colors.line);
    top + height + 1.
}

fn release(p: &mut Paint<'_>, y: f64, v: &Value) {
    let c = p.colors;
    let s = v["release"]["text"].as_str().unwrap_or_default();
    let key = v["release"]["action"].as_str().unwrap_or_default();
    let label = if p.zh { "更新日志" } else { "What’s new" };
    let fs = if p.w <= 680. { 11. } else { 12. };
    let h = fs * 1.5 + 12.;
    let version_width = p.measure(s, 11., 500, 1000., 16.5, true).0;
    let divider = p.left + 28. + version_width + 9.;
    let tw = p.width(label, fs, 400);
    let width = divider - p.left + 10. + tw + 5. + 13. + 11.;
    let b = Box2::new(p.left, y, width, h);
    let center = y + h * 0.5;
    let inner = Box2::new(b.x + 0.5, b.y + 0.5, b.w - 1., b.h - 1.);
    p.fill(
        b,
        h / 2.,
        if p.light {
            rgb(0xf0f0f9)
        } else {
            rgb(0x151420)
        },
    );
    let edge = if p.light {
        rgb(0xcecaef)
    } else {
        rgb(0x37334f)
    };
    p.stroke(
        inner,
        (h - 1.) / 2.,
        1.,
        if p.hot(key) { c.accent } else { edge },
    );
    if !p.light {
        for radius in [9., 6.] {
            p.fill(
                Box2::new(
                    p.left + 16. - radius,
                    center - radius,
                    2. * radius,
                    2. * radius,
                ),
                radius,
                Ink::from_rgba8(130, 112, 198, 5),
            );
        }
    }
    p.fill(Box2::new(p.left + 13., center - 3., 6., 6.), 3., c.accent);
    p.text(
        Box2::new(p.left + 28., center - 8.25, version_width + 2., 16.5),
        s,
        11.,
        500,
        c.accent,
        16.5,
        true,
    );
    p.fill(Box2::new(divider, center - 6., 1., 12.), 0., c.hard);
    let ink = if p.hot(key) { c.ink } else { c.text };
    p.label(Box2::new(divider + 10., y, tw, h), label, fs, 400, ink);
    p.icon(
        Box2::new(b.x + width - 24., center - 6.5, 13., 13.),
        "next",
        ink,
    );
    p.hit(b, key);
}

fn actions(p: &mut Paint<'_>, y: f64, v: &Value) {
    let c = p.colors;
    let mut x = p.left;
    let (fs, h, pad, gap) = if p.w <= 370. {
        (13., 43., 14., 8.)
    } else if p.w <= 680. {
        (14., 43., 19., 8.)
    } else if p.w <= 820. {
        (14., 43., 17., 11.)
    } else {
        (15., 47., 23., 11.)
    };
    for (i, button) in v["actions"].as_array().into_iter().flatten().enumerate() {
        let label = button["text"].as_str().unwrap_or_default();
        let action = button["action"].as_str().unwrap_or_default();
        let primary = i == 0;
        let icon = if primary { 18. } else { 16. };
        let hot = p.hot(action);
        let fg = if primary { c.on_primary } else { c.ink };
        let Some(layout) = p.tracked_layout(label, fs, 550, 1000., unit(fs * 1.3), false, fg, 0.)
        else {
            continue;
        };
        let width = layout.size().width() + 2. * pad + gap + icon;
        let b = Box2::new(x, y - if hot { 1. } else { 0. }, width, h);
        if primary {
            for r in [2., 5., 8.] {
                p.fill(
                    Box2::new(x - r, b.y + 2. - r, width + 2. * r, h + 2. * r),
                    10. + r,
                    Ink::from_rgba8(0, 0, 0, 7),
                );
            }
        }
        p.fill(
            b,
            10.,
            match (primary, hot) {
                (true, true) => {
                    if p.light {
                        rgb(0x7668d7)
                    } else {
                        rgb(0xbfb2ff)
                    }
                }
                (true, false) => c.primary,
                (false, true) => c.raised,
                (false, false) => c.surface,
            },
        );
        let border = if primary {
            Ink::from_rgba8(255, 255, 255, 36)
        } else if hot {
            c.muted
        } else {
            c.hard
        };
        p.stroke(
            Box2::new(b.x + 0.5, b.y + 0.5, width - 1., h - 1.),
            9.5,
            1.,
            border,
        );
        let bx = if primary {
            x + width - pad - icon
        } else {
            x + pad
        };
        p.icon(
            Box2::new(bx, b.y + (h - icon) / 2., icon, icon),
            if primary { "arrow" } else { "play" },
            fg,
        );
        let tx = if primary {
            x + pad
        } else {
            x + pad + icon + gap
        };
        p.glyphs(
            &layout,
            Point::new(tx, b.y + (h - layout.size().height()) / 2.),
        );
        p.hit(b, action);
        x += width + if p.w <= 680. { 10. } else { 13. };
    }
    install(p, y + h + if p.w <= 680. { 17. } else { 20. }, v);
}

fn install(p: &mut Paint<'_>, y: f64, v: &Value) {
    let command = v["install"]["text"].as_str().unwrap_or_default();
    let action = v["install"]["action"].as_str().unwrap_or_default();
    let fs = install_size(p.w);
    let line = unit(fs * 1.55);
    let ink = if p.hot(action) {
        p.colors.ink
    } else {
        p.colors.muted
    };
    let mut x = p.left;
    for (text, color) in [("$", p.colors.accent), (command, ink)] {
        if let Some(layout) = p.tracked_layout(text, fs, 400, 1000., line, true, color, -0.01) {
            p.glyphs(&layout, Point::new(x, y));
            x += layout.size().width() + 10.;
        }
    }
    p.icon(Box2::new(x, y + (line - 15.) / 2., 14., 15.), "copy", ink);
    p.hit(Box2::new(p.left, y, x - p.left + 14., line), action);
}

fn diagram_size(wrap: f64, w: f64, mobile: bool, short: bool) -> (f64, f64) {
    let art_w = if mobile {
        (wrap * 1.16).min(536.)
    } else {
        wrap * if short {
            0.59
        } else if w <= 1080. {
            0.62
        } else {
            0.64
        }
    };
    let art_w = unit(art_w);
    let art_h = unit(art_w * 530. / 720.);
    (art_w, art_h)
}

fn type_scale(p: &Paint<'_>, mobile: bool, short: bool) -> (f64, f64, f64) {
    let w = p.w;
    let size = match (p.zh, mobile, short) {
        (true, true, _) => {
            if w <= 370. {
                45.
            } else {
                51.
            }
        }
        (true, _, true) => (w * 0.0525).clamp(62., 76.),
        (true, ..) => {
            if w <= 820. {
                51.
            } else {
                (w * 0.057).clamp(65., 85.)
            }
        }
        (_, true, _) => {
            if w <= 370. {
                52.
            } else {
                (w * 0.13).clamp(58., 76.)
            }
        }
        (_, _, true) => (w * 0.06).clamp(66., 85.),
        _ if w <= 820. => 56.,
        _ if w <= 1080. => (w * 0.072).clamp(63., 76.),
        _ => (w * 0.064).clamp(72., 96.),
    };
    let font = if mobile || w <= 820. {
        16.
    } else if short {
        (w * 0.0129).clamp(17., 18.5)
    } else {
        (w * 0.0132).clamp(17., 20.)
    };
    let para_w = if mobile {
        p.wrap.min(450.)
    } else {
        (p.wrap * if w <= 820. { 0.50 } else { 0.47 }).min(if w <= 1080. { 390. } else { 478. })
    };
    (size, font, para_w)
}
