//! Search, keyboard selection and transient feedback above the site.
use super::{Box2, Ink, Paint, chrome::border};
use oxiview::window::NodeKind;
use serde_json::Value;
mod finder;

pub(super) fn draw(p: &mut Paint<'_>) {
    if p.data["focus"] == "skip" {
        let text = p.data["skip"].as_str().unwrap_or_default();
        let area = Box2::new(10., 15., p.width(text, 15., 400) + 16., 39.25);
        p.fill(area, 5., p.colors.surface);
        p.label(area, text, 15., 400, p.colors.ink);
        p.hit(area, "skip");
    }
    if p.data["viewer"].is_object() {
        viewer(p, &p.data["viewer"]);
        return;
    }
    let v = &p.data["search"];
    if v.is_object() {
        finder::search(p, v);
    }
    if let Some(note) = p.data["notice"].as_str().filter(|s| !s.is_empty()) {
        let w = (p.width(note, 14., 550) + 42.).min(p.w - 20.);
        let h = p.measure(note, 14., 550, w - 40., 21.7, false).1 + 20.;
        let b = Box2::new((p.w - w) / 2., p.h - h - 32., w, h);
        p.fill(b, 10., p.colors.ink);
        p.text(
            Box2::new(b.x + 20., b.y + 10., w - 40., h - 20.),
            note,
            14.,
            550,
            p.colors.bg,
            21.7,
            false,
        );
    }
}

fn panel(p: &mut Paint<'_>, bounds: Box2, dismiss: &str) {
    let c = p.colors;
    let scrim = Box2::new(0., 0., p.w, p.h);
    p.blur(scrim, 0., 8.);
    let finder = dismiss == "escape";
    // CSS mixes the dimmer in sRGB. Map the two appearance endpoints to
    // linear-light transmittance so the glass stays dark over porcelain.
    let dimmer = match (finder, p.light) {
        (true, false) => Ink::from_rgba8(5, 6, 11, 238),
        (true, true) => Ink::from_rgba8(3, 8, 24, 238),
        (false, false) => Ink::from_rgba8(4, 5, 10, 248),
        (false, true) => Ink::from_rgba8(5, 8, 21, 248),
    };
    p.fill(scrim, 0., dimmer);
    p.out.hits.clear();
    p.out.scrollers.clear();
    p.hit(scrim, dismiss);
    let (dy, sigma, shadow) = if p.light {
        (16., 30., Ink::from_rgba8(32, 35, 64, 34))
    } else {
        (18., 32.5, Ink::from_rgba8(0, 0, 0, 85))
    };
    let scope = p.scope();
    let layer = p.add(NodeKind::LayerBlur(sigma));
    p.stack.push((layer, scope.1));
    p.fill(
        Box2 {
            y: bounds.y + dy,
            ..bounds
        },
        16.,
        shadow,
    );
    p.pop();
    if finder {
        p.blur(bounds, 16., 24.);
        let glass = if p.light {
            Ink::from_rgba8(250, 250, 255, 235)
        } else {
            Ink::from_rgba8(23, 25, 32, 242)
        };
        p.fill(bounds, 16., glass);
        p.fill(
            Box2::new(bounds.x + 13., bounds.y + 1., bounds.w - 26., 1.),
            0.,
            Ink::from_rgba8(255, 255, 255, 24),
        );
    } else {
        p.fill(bounds, 16., c.surface);
    }
    border(p, bounds, 16., c.hard);
    p.hit(bounds, "bar");
}

fn viewer(p: &mut Paint<'_>, v: &Value) {
    let c = p.colors;
    let phone = p.w <= 560.;
    let w = (p.w * if phone { 0.99 } else { 0.96 }).min(1536.);
    let h = (52. + (p.h * 0.85).min(990.)).min(p.h * 0.96);
    let bounds = Box2::new((p.w - w) / 2., (p.h - h) / 2., w, h);
    panel(p, bounds, "viewer-close");
    let gap = if phone { 6. } else { 12. };
    let cy = bounds.y + 25.5;
    let x = bounds.x + if phone { 11. } else { 20. };
    let d = if phone { 31. } else { 33. };
    let mut right = bounds.x + w - d - if phone { 11. } else { 15. };
    let close = Box2::new(right, cy - 17.5, d, 35.);
    if p.hot("viewer-close") {
        p.fill(close, 8., c.raised);
    }
    p.icon(
        Box2::new(right + (d - 18.) / 2., cy - 9., 18., 18.),
        "close",
        c.ink,
    );
    p.hit(close, "viewer-close");
    let label = v["pop"].as_str().unwrap_or_default();
    let width = p.width(label, 13., 550) + 21.;
    right -= width + gap;
    let ink = if p.hot("pop") { c.ink } else { c.accent };
    p.label(
        Box2::new(right, cy - 15., width - 21., 30.),
        label,
        13.,
        550,
        ink,
    );
    p.icon(
        Box2::new(right + width - 15., cy - 7.5, 15., 15.),
        "external",
        ink,
    );
    p.hit(Box2::new(right, cy - 17., width, 34.), "pop");
    if let Some(zoom) = v["zoom"].as_str() {
        let zw = p.width(zoom, 12., 400) + 16.;
        right -= zw + gap;
        let b = Box2::new(right, cy - 14.3, zw, 28.6);
        border(p, b, 6., c.hard);
        p.label(b, zoom, 12., 400, c.text);
        p.hit(b, "zoom");
    }
    let area = Box2::new(x, cy - 15., (right - x - gap).max(1.), 30.);
    p.clip(area, 0.);
    p.text(
        Box2 { w: 1000., ..area },
        v["title"].as_str().unwrap_or_default(),
        14.,
        600,
        c.ink,
        30.,
        false,
    );
    p.pop();
    p.fill(Box2::new(bounds.x, bounds.y + 50., w, 1.), 0., c.line);
}
