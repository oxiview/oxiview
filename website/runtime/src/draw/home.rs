//! Landing page layout. Measure all text before placing the layered hero.
use super::{Box2, Ink, Paint, art, library, rgb};
use oxiview::{
    PixelSize, Point, RgbaImage,
    text::GlyphDraw,
    window::{Brush, FillRule, Primitive},
};
use serde_json::Value;

pub(super) fn page(p: &mut Paint<'_>, v: &Value) -> f64 {
    let bottom = hero(p, v);
    let y = showcase(p, v, bottom);
    let y = features(p, &v["features"], y);
    let y = section(p, y + if p.w <= 680. { 35. } else { 78. }, &v["examples"]);
    let y = library::tiles(p, v["tiles"].as_array().map_or(&[], Vec::as_slice), y);
    banner(p, &v["banner"], y + if p.w <= 680. { 45. } else { 78. })
}

fn headline(p: &mut Paint<'_>, at: Point, copy: &str, size: f64, gradient: bool) {
    let Some(layout) = p.layout(
        copy,
        size,
        620,
        10000.,
        size * if p.zh { 1.14 } else { 1.005 },
        false,
        p.colors.ink,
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
    let color = |x: f64| {
        let k = ((x - at.x()) / layout.size().width().max(1.)).clamp(0., 1.) as f32;
        let a = from.to_srgb();
        let b = to.to_srgb();
        Ink::from_srgb(std::array::from_fn(|i| a[i] + k * (b[i] - a[i])))
    };
    if let Ok(draws) = p.fonts.vector_glyph_draws(&layout, at, p.scale) {
        for item in draws {
            p.primitive(match item {
                GlyphDraw::Image(im) => Primitive::Image(im.rect, im.image),
                GlyphDraw::Vector(mut g) => {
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

fn hero(p: &mut Paint<'_>, v: &Value) -> f64 {
    let mobile = p.w <= 680.;
    let short = p.h <= 920. && p.w >= 1024.;
    let w = p.w;
    let (size, font, para_w) = type_scale(p, mobile, short);
    let line = size * if p.zh { 1.14 } else { 1.005 };
    let para = v["lead"].as_str().unwrap_or_default();
    let ph = p.measure(para, font, 400, para_w, font * 1.6, false).1;
    let gap = if mobile {
        37.
    } else if short {
        39.
    } else {
        44.
    };
    let content = 30. + 2. * line + gap + ph + if mobile { 103. } else { 116. };
    let art_w = if mobile {
        (p.wrap * 1.16).min(536.)
    } else {
        p.wrap
            * if short {
                0.59
            } else if w <= 1080. {
                0.62
            } else {
                0.64
            }
    };
    let art_h = art_w * 530. / 720.;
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
            (w - art_w) / 2.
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
        let title_y = y + 30. + (gap - 17.);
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
        let y = title_y + line * 2. + 17.;
        p.text(
            Box2::new(p.left, y, para_w, ph),
            para,
            font,
            400,
            p.colors.text,
            font * 1.6,
            false,
        );
        actions(p, y + ph + if mobile { 24. } else { 30. }, v);
        p.pop();
    }
    p.fill(Box2::new(0., top + height, w, 1.), 0., p.colors.line);
    top + height + 1.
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

fn release(p: &mut Paint<'_>, y: f64, v: &Value) {
    let c = p.colors;
    let s = v["release"]["text"].as_str().unwrap_or_default();
    let width = if p.zh { 206. } else { 231. };
    let b = Box2::new(p.left, y, width, 30.);
    let key = v["release"]["action"].as_str().unwrap_or_default();
    p.fill(
        b,
        15.,
        if p.light {
            rgb(0xf1f0fa)
        } else {
            rgb(0x151420)
        },
    );
    p.stroke(b, 15., 1., if p.hot(key) { c.accent } else { c.hard });
    p.fill(Box2::new(p.left + 12., y + 12., 6., 6.), 3., c.accent);
    p.text(
        Box2::new(p.left + 27., y + 7., 98., 16.),
        s,
        11.,
        500,
        c.accent,
        16.,
        true,
    );
    p.fill(Box2::new(p.left + 129., y + 9., 1., 12.), 0., c.hard);
    p.label(
        Box2::new(p.left + 136., y, width - 161., 30.),
        if p.zh { "更新日志" } else { "What’s new" },
        12.,
        440,
        c.text,
    );
    p.icon(
        Box2::new(b.x + width - 21., y + 9., 12., 12.),
        "next",
        c.text,
    );
    p.hit(b, key);
}

fn actions(p: &mut Paint<'_>, y: f64, v: &Value) {
    let small = p.w <= 820.;
    let c = p.colors;
    let mut x = p.left;
    let h = if small { 43. } else { 47. };
    for (i, button) in v["actions"].as_array().into_iter().flatten().enumerate() {
        let label = button["text"].as_str().unwrap_or_default();
        let action = button["action"].as_str().unwrap_or_default();
        let primary = i == 0;
        let fs = if p.w <= 370. {
            13.
        } else if small {
            14.
        } else {
            15.
        };
        let width = p.width(label, fs, 550)
            + if p.w <= 370. {
                53.
            } else if small {
                61.
            } else {
                74.
            };
        let b = Box2::new(x, y - if p.hot(action) { 1. } else { 0. }, width, h);
        let fg = if primary { c.on_primary } else { c.ink };
        p.fill(
            b,
            10.,
            if primary {
                c.primary
            } else if p.hot(action) {
                c.raised
            } else {
                c.surface
            },
        );
        p.stroke(b, 10., 1., if primary { c.accent } else { c.hard });
        let pad = (width - p.width(label, fs, 550) - 25.) / 2.;
        let bx = if primary {
            x + width - pad - 17.
        } else {
            x + pad
        };
        p.icon(
            Box2::new(bx, b.y + (h - 17.) / 2., 17., 17.),
            if primary { "arrow" } else { "play" },
            fg,
        );
        p.label(
            Box2::new(x + if primary { 0. } else { 25. }, b.y, width - 25., h),
            label,
            fs,
            550,
            fg,
        );
        p.hit(b, action);
        x += width + if small { 10. } else { 13. };
    }
    let command = v["install"]["text"].as_str().unwrap_or_default();
    let fs = if p.w <= 560. { 11. } else { 12. };
    let cw = p.measure(command, fs, 400, 700., 18., true).0;
    let y = y + h + if small { 17. } else { 20. };
    p.label(Box2::new(p.left, y, 9., 18.), "$", fs, 500, c.accent);
    p.text(
        Box2::new(p.left + 17., y, cw + 2., 18.),
        command,
        fs,
        400,
        c.muted,
        18.,
        true,
    );
    p.icon(
        Box2::new(p.left + 26. + cw, y + 2., 14., 14.),
        "copy",
        c.muted,
    );
    p.hit(
        Box2::new(p.left, y, cw + 44., 20.),
        v["install"]["action"].as_str().unwrap_or_default(),
    );
}

fn section(p: &mut Paint<'_>, y: f64, v: &Value) -> f64 {
    let title = v["title"].as_str().unwrap_or_default();
    let text = v["link"]["text"].as_str().unwrap_or_default();
    let size = if p.w < 560. {
        23.
    } else {
        (p.w * 0.023).clamp(25., 33.)
    };
    let w = p.width(text, if p.w <= 560. { 13. } else { 14. }, 550) + 24.;
    let left = p.width(title, size, 600);
    p.text(
        Box2::new(p.left, y, p.wrap, 39.),
        title,
        size,
        600,
        p.colors.ink,
        size * 1.14,
        false,
    );
    let bottom = if left + w + 6. > p.wrap {
        p.link(
            Box2::new(p.left, y + size * 1.14 + 4., w, 22.),
            text,
            v["link"]["action"].as_str().unwrap_or_default(),
        );
        y + size * 1.14 + 26.
    } else {
        p.link(
            Box2::new(p.left + p.wrap - w, y, w, size * 1.14),
            text,
            v["link"]["action"].as_str().unwrap_or_default(),
        );
        y + size * 1.14
    };
    bottom
        + if p.h <= 920. && p.w >= 1024. {
            21.
        } else {
            26.
        }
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
    );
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
    for (index, kind) in ["chart", "scenic", "orbit"].into_iter().enumerate() {
        let wide = cols == 2 && index == 2;
        let x = p.left + (index % cols as usize) as f64 * (cw + gap);
        let top = y + (index / cols as usize) as f64 * (ah + 62. + gap);
        let h = if wide { (p.wrap / 4.).max(154.) } else { ah };
        let b = Box2::new(x, top, if wide { p.wrap } else { cw }, h + 62.);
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
    p.fill(b, 15., c.surface);
    p.clip(b, 15.);
    let picture = Box2::new(b.x, b.y + 61., b.w, b.h - 61.);
    if p.visible(picture) {
        p.clip(picture, 0.);
        art::preview(p, picture, kind);
        p.pop();
    }
    p.pop();
    p.stroke(
        b,
        15.,
        1.,
        if p.hot(a) || p.hot(play) {
            c.accent
        } else {
            c.line
        },
    );
    let fs = if p.w <= 1080. { 15. } else { 16. };
    let tw = p.width(text, fs, 550);
    let title = Box2::new(b.x + 19., b.y, tw + 1., 61.);
    p.label(title, text, fs, 550, c.ink);
    if tw + 92. < b.w {
        p.icon(
            Box2::new(b.x + tw + 26., b.y + 23., 15., 15.),
            "external",
            c.muted,
        );
    }
    let circle = Box2::new(b.x + b.w - 49., b.y + 16., 29., 29.);
    p.stroke(circle, 14.5, 1., c.hard);
    p.icon(
        Box2::new(circle.x + 9., circle.y + 8., 12., 12.),
        "play",
        c.text,
    );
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
    let w = if mobile { p.wrap } else { p.wrap * 0.435 };
    let right = if mobile {
        p.left
    } else {
        p.left + p.wrap * 0.523
    };
    let width = p.wrap + p.left - right;
    let mut at = y + pad;
    let text = |k: &str| v[k].as_str().unwrap_or_default();
    let mut rows = Vec::new();
    let hsize = (p.w * 0.03).clamp(30., 43.);
    let heading = p
        .measure(text("title"), hsize, 600, w, hsize * 1.14, false)
        .1;
    let mut height = 33. + heading;
    for row in v["rows"].as_array().into_iter().flatten() {
        let desc = row["desc"].as_str().unwrap_or_default();
        let h = p.measure(desc, 15., 400, w - 33., 23.25, false).1;
        rows.push((row, h));
        height += h + 52.;
    }
    let code_top = if mobile {
        at + height + 30.
    } else {
        at + (height - 398.).max(0.) / 2.
    };
    let end = (code_top + 404.).max(at + height) + pad;
    p.fill(Box2::new(0., y, p.w, end - y), 0., c.well);
    p.fill(Box2::new(0., y, p.w, 1.), 0., c.line);
    p.fill(Box2::new(0., end - 1., p.w, 1.), 0., c.line);
    p.icon(Box2::new(p.left, at, 18., 18.), "code", c.accent);
    p.text(
        Box2::new(p.left + 27., at, w - 27., 19.),
        text("overline"),
        12.,
        500,
        c.accent,
        18.,
        true,
    );
    at += 33.;
    p.text(
        Box2::new(p.left, at, w, heading),
        text("title"),
        hsize,
        600,
        c.ink,
        hsize * 1.14,
        false,
    );
    at += heading + 26.;
    for (i, (row, h)) in rows.into_iter().enumerate() {
        p.icon(
            Box2::new(p.left, at, 20., 20.),
            ["branches", "cube", "pulse"]
                .get(i)
                .copied()
                .unwrap_or("code"),
            c.accent,
        );
        p.text(
            Box2::new(p.left + 33., at, w - 33., 20.),
            row["title"].as_str().unwrap_or_default(),
            17.,
            600,
            c.ink,
            20.,
            false,
        );
        p.text(
            Box2::new(p.left + 33., at + 27., w - 33., h),
            row["desc"].as_str().unwrap_or_default(),
            15.,
            400,
            c.text,
            23.25,
            false,
        );
        at += h + 52.;
    }
    let after = library::source(p, Box2::new(right, code_top, width, 390.), &v["code"]);
    let title = v["link"]["text"].as_str().unwrap_or_default();
    let tw = p.width(title, 14., 550) + 26.;
    p.link(
        Box2::new(right, after + 18., tw, 22.),
        title,
        v["link"]["action"].as_str().unwrap_or_default(),
    );
    end.max(after + 44. + pad)
}

fn banner(p: &mut Paint<'_>, v: &Value, y: f64) -> f64 {
    let c = p.colors;
    let mobile = p.w <= 820.;
    let pad = if mobile { 32. } else { 48. };
    let w = p.wrap - pad * 2. - if mobile { 0. } else { 210. };
    let fs = (p.w * 0.03).clamp(28., 43.);
    let title = "Linear + Luminous";
    let desc = v["desc"].as_str().unwrap_or_default();
    let heading = p.measure(title, fs, 600, w, fs * 1.18, false).1;
    let block = 46. + heading + p.measure(desc, 15., 400, w, 23.25, false).1;
    let h = block + 2. * pad + if mobile { 68. } else { 0. };
    let b = Box2::new(p.left, y, p.wrap, h);
    let x = p.left + pad;
    p.gradient(b, 16., c.surface, c.tint);
    p.stroke(b, 16., 1., c.line);
    p.text(
        Box2::new(x, y + pad, w, 18.),
        v["label"].as_str().unwrap_or_default(),
        12.,
        500,
        c.accent,
        17.,
        true,
    );
    p.text(
        Box2::new(x, y + pad + 33., w, heading),
        title,
        fs,
        600,
        c.ink,
        fs * 1.18,
        false,
    );
    p.text(
        Box2::new(x, y + pad + 46. + heading, w, block),
        desc,
        15.,
        400,
        c.text,
        23.25,
        false,
    );
    let link = &v["link"];
    let label = link["text"].as_str().unwrap_or_default();
    let width = p.width(label, 14., 550) + 63.;
    let button = if mobile {
        Box2::new(x, y + h - pad - 43., width, 43.)
    } else {
        Box2::new(p.left + p.wrap - pad - width, y + h / 2. - 21., width, 43.)
    };
    p.fill(button, 9., c.surface);
    p.stroke(button, 9., 1., c.hard);
    p.label(
        Box2 {
            w: width - 24.,
            ..button
        },
        label,
        14.,
        550,
        c.ink,
    );
    p.icon(
        Box2::new(button.x + width - 35., button.y + 13., 17., 17.),
        "arrow",
        c.ink,
    );
    p.hit(button, link["action"].as_str().unwrap_or_default());
    y + h + if p.w <= 680. { 45. } else { 72. }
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
