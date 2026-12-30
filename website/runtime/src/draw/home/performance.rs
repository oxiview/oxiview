//! The home page reads timings and report links from the same projection as Web.
use super::{Box2, Paint, Value};

pub(super) fn strip(p: &mut Paint<'_>, v: &Value, top: f64) -> f64 {
    let narrow = p.w <= 820.;
    let height = if narrow { 194. } else { 118. };
    let colors = p.colors;
    let end = top + height;
    let link = &v["link"];
    let action = link["action"].as_str().unwrap_or_default();
    p.anchor(action, top);
    let strip = Box2::new(0., top, p.w, height);
    if !p.visible(strip) {
        return end;
    }
    p.fill(strip, 0., colors.well);
    p.fill(Box2::new(0., end - 1., p.w, 1.), 0., colors.line);
    let meta = if narrow { p.wrap } else { p.wrap * 0.34 };
    let y = top + 24.;
    p.tracked_text(
        Box2::new(p.left, y, meta, 22.),
        v["title"].as_str().unwrap_or_default(),
        17.,
        600,
        colors.ink,
        22.,
        false,
        -0.02,
    );
    p.text(
        Box2::new(p.left, y + 26., meta, 20.),
        v["device"].as_str().unwrap_or_default(),
        13.,
        400,
        colors.text,
        20.,
        false,
    );
    let title = link["text"].as_str().unwrap_or_default();
    let width = p.width(title, 13., 550);
    let ink = if p.hot(action) {
        colors.ink
    } else {
        colors.accent
    };
    p.text(
        Box2::new(p.left, y + 50., width + 2., 20.),
        title,
        13.,
        550,
        ink,
        20.,
        false,
    );
    p.icon(
        Box2::new(p.left + width + 6., y + 53., 14., 14.),
        "external",
        ink,
    );
    p.hit(Box2::new(p.left, y + 50., width + 20., 20.), action);
    let offset = if narrow { 0. } else { meta };
    let cell = (p.wrap - offset) / 3.;
    let y = if narrow { y + 88. } else { y + 2.5 };
    let (font, line) = if narrow {
        ((p.w * 0.046).clamp(15., 26.), 32.)
    } else {
        ((p.w * 0.024).clamp(24., 34.), 40.)
    };
    for (i, item) in v["results"].as_array().into_iter().flatten().enumerate() {
        let x = p.left + offset + i as f64 * cell;
        let pad = if narrow && i == 0 {
            0.
        } else if narrow {
            13.
        } else {
            1. + (p.w * 0.036).clamp(20., 52.)
        };
        if pad > 0. {
            p.fill(Box2::new(x, y, 1., 25. + line), 0., colors.line);
        }
        p.text(
            Box2::new(x + pad, y, cell - pad, 20.),
            item["label"].as_str().unwrap_or_default(),
            13.,
            400,
            colors.text,
            20.,
            false,
        );
        p.tracked_text(
            Box2::new(x + pad, y + 25., cell - pad, line),
            item["value"].as_str().unwrap_or_default(),
            font,
            600,
            colors.accent,
            line,
            false,
            -0.035,
        );
    }
    end
}
