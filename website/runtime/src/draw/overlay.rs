//! Search, keyboard selection and transient feedback above the site.
use super::{Box2, Ink, Paint};
use serde_json::Value;

pub(super) fn draw(p: &mut Paint<'_>) {
    let v = &p.data["search"];
    if v.is_object() {
        search(p, v);
    }
    if let Some(note) = p.data["notice"].as_str().filter(|s| !s.is_empty()) {
        let w = (p.width(note, 14., 550) + 42.).min(p.w - 20.);
        let b = Box2::new((p.w - w) / 2., p.h - 76., w, 42.);
        p.fill(b, 10., p.colors.ink);
        p.label(b, note, 14., 550, p.colors.bg);
    }
}

fn search(p: &mut Paint<'_>, v: &Value) {
    let c = p.colors;
    let scrim = Box2::new(0., 0., p.w, p.h);
    p.blur(scrim, 0., 8.);
    p.fill(scrim, 0., Ink::from_rgba8(3, 4, 10, 205));
    p.out.hits.clear();
    p.out.scrollers.clear();
    p.hit(scrim, "escape");
    let width = (p.w * 0.92).min(610.);
    let x = (p.w - width) / 2.;
    let y = (p.h * 0.12).min(115.);
    let list = v["results"].as_array().map_or(&[][..], Vec::as_slice);
    let row = 44.;
    let max = (p.h * 0.55).min(440.);
    let total = list.len().max(2) as f64 * row + 16.;
    let height = total.min(max);
    let b = Box2::new(x, y, width, height + 110.);
    p.fill(b, 16., c.surface);
    p.stroke(b, 16., 1., c.hard);
    p.hit(b, "bar");
    p.icon(Box2::new(x + 18., y + 22., 20., 20.), "search", c.text);
    let input = Box2::new(x + 48., y + 16., width - 118., 30.);
    editor(p, v, input);
    p.hit(input, "query");
    let esc = Box2::new(x + width - 58., y + 19., 39., 24.);
    p.fill(esc, 5., c.raised);
    p.label(esc, "Esc", 12., 500, c.text);
    p.hit(esc, "escape");
    let area = Box2::new(x, y + 63., width, height);
    p.fill(Box2::new(x, y + 62., width, 1.), 0., c.line);
    p.clip(area, 0.);
    let key = "finder";
    p.vertical(area, key, (total - height).max(0.));
    let pan = p.pan(key).min((total - height).max(0.));
    if list.is_empty() {
        p.label(
            area,
            v["empty"].as_str().unwrap_or_default(),
            13.,
            400,
            c.text,
        );
    }
    for (i, r) in list.iter().enumerate() {
        let b = Box2::new(x + 8., area.y + 8. + i as f64 * row - pan, width - 16., row);
        if !p.visible(b) {
            continue;
        }
        let key = r["action"].as_str().unwrap_or_default();
        if r["active"] == true || p.hot(key) {
            p.fill(b, 8., c.tint);
        }
        p.clip(Box2::new(b.x, b.y, b.w - 98., row), 0.);
        p.text(
            Box2::new(b.x + 12., b.y, 1000., row),
            r["text"].as_str().unwrap_or_default(),
            14.,
            500,
            c.ink,
            row,
            false,
        );
        p.pop();
        p.label(
            Box2::new(b.x + b.w - 100., b.y, 98., row),
            r["group"].as_str().unwrap_or_default(),
            10.,
            400,
            c.text,
        );
        p.hit(b, key);
    }
    p.pop();
    p.fill(Box2::new(x, area.y + height, width, 1.), 0., c.line);
    p.label(
        Box2::new(x + 8., area.y + height, 183., 44.),
        if p.zh {
            "↑ ↓  选择     ↵  打开"
        } else {
            "↑ ↓  Navigate      ↵  Open"
        },
        12.,
        460,
        c.muted,
    );
}

fn editor(p: &mut Paint<'_>, v: &Value, input: Box2) {
    let c = p.colors;
    let query = v["value"].as_str().unwrap_or_default();
    let label = if query.is_empty() {
        v["hint"].as_str().unwrap_or_default()
    } else {
        query
    };
    p.clip(input, 0.);
    let cw = p.width(query, 16., 400);
    let dx = (cw - input.w + 3.).max(0.);
    p.text(
        Box2::new(input.x - dx, input.y, 10000., 30.),
        label,
        16.,
        400,
        if query.is_empty() { c.muted } else { c.ink },
        30.,
        false,
    );
    p.fill(
        Box2::new(input.x + cw - dx, input.y + 4., 1., 22.),
        0.,
        c.accent,
    );
    p.pop();
}
