//! Responsive document and catalog layout. Positions are in viewport CSS pixels.
//! Only content and current control state arrive from the semantic document.

mod article;
mod catalog;
mod code;
mod design;
mod inline;

use super::{Box2, Ink, Paint};
use serde_json::Value;

#[derive(Clone, Copy)]
struct Column {
    x: f64,
    w: f64,
}

impl Column {
    fn rect(self, y: f64, height: f64) -> Box2 {
        Box2::new(self.x, y, self.w, height)
    }

    fn inset(self, pad: f64) -> Self {
        Self {
            x: self.x + pad,
            w: (self.w - 2. * pad).max(1.),
        }
    }
}

trait Fields {
    fn s(&self, key: &str) -> &str;
    fn yes(&self, key: &str) -> bool;
    fn list(&self, key: &str) -> &[Value];
    fn ratio(&self) -> f64;
}

impl Fields for Value {
    fn s(&self, key: &str) -> &str {
        self[key].as_str().unwrap_or_default()
    }

    fn yes(&self, key: &str) -> bool {
        self[key].as_bool().unwrap_or(false)
    }

    fn list(&self, key: &str) -> &[Value] {
        self[key].as_array().map_or(&[], Vec::as_slice)
    }

    fn ratio(&self) -> f64 {
        self["ratio"].as_f64().filter(|r| *r > 0.).unwrap_or(1.74)
    }
}

pub(super) fn page(p: &mut Paint<'_>, data: &Value) -> f64 {
    let col = Column {
        x: p.left,
        w: p.wrap,
    };
    let y = p.header - p.scroll;
    match data.s("kind") {
        "catalog" => catalog::page(p, data, col, y),
        "reading" | "detail" => article::page(p, data, col, y),
        _ => y,
    }
}

pub(super) fn tiles(p: &mut Paint<'_>, items: &[Value], y: f64) -> f64 {
    let col = Column {
        x: p.left,
        w: p.wrap,
    };
    catalog::grid(p, items, col, y, false)
}

pub(super) fn source(p: &mut Paint<'_>, b: Box2, data: &Value) -> f64 {
    code::draw(p, Column { x: b.x, w: b.w }, b.y, data)
}

fn width(p: &mut Paint<'_>, text: &str, size: f64, weight: u16, mono: bool) -> f64 {
    p.measure(text, size, weight, 100_000., size * 1.4, mono).0
}

fn rule(p: &mut Paint<'_>, col: Column, y: f64) {
    p.fill(col.rect(y, 1.), 0., p.colors.line);
}

fn clipped_hit(p: &mut Paint<'_>, region: Box2, item: Box2, action: &str) {
    let (x, y) = (region.x.max(item.x), region.y.max(item.y));
    let w = (region.x + region.w).min(item.x + item.w) - x;
    let h = (region.y + region.h).min(item.y + item.h) - y;
    if w > 0. && h > 0. && !action.is_empty() {
        p.hit(Box2::new(x, y, w, h), action);
    }
}

fn intro(p: &mut Paint<'_>, data: &Value, col: Column, mut y: f64) -> f64 {
    let c = p.colors;
    let catalog = data.s("kind") == "catalog";
    let inset = if data.s("kind") == "detail" {
        0.
    } else {
        p.icon(Box2::new(col.x, y, 17., 17.), data.s("icon"), c.accent);
        25.
    };
    p.text(
        Box2::new(col.x + inset, y, col.w - inset, 18.),
        data.s("heading"),
        11.5,
        500,
        c.accent,
        16.1,
        true,
    );
    y += 30.;
    let size = if catalog {
        (p.w * 0.043).clamp(40., 65.)
    } else {
        (p.w * 0.035).clamp(35., 53.)
    };
    let title = data.s("title");
    let count = data.s("count");
    let mut available = (col.w - if count.is_empty() { 0. } else { 36. }).max(1.);
    let natural = width(p, title, size, 600, false);
    let size = if natural > available && natural <= available * 1.07 {
        size * (available - 1.) / natural
    } else {
        size
    };
    let line = size * 1.1;
    let mut measured = p.measure(title, size, 600, available, line, false);
    if measured.1 > line + 1. && title.contains(' ') {
        // Balance short headings without increasing their line count.
        let mut low = width(p, title, size, 600, false) / (measured.1 / line).round();
        for _ in 0..6 {
            if available - low < 1. {
                break;
            }
            let candidate = (low + available) / 2.;
            let test = p.measure(title, size, 600, candidate, line, false);
            if test.1 <= measured.1 + 0.5 {
                available = candidate;
                measured = test;
            } else {
                low = candidate;
            }
        }
    }
    p.text(
        Box2::new(col.x, y, available, measured.1),
        title,
        size,
        600,
        c.ink,
        size * 1.1,
        false,
    );
    if !count.is_empty() {
        p.text(
            Box2::new(col.x + measured.0.min(available) + 12., y + 3., 30., 20.),
            count,
            13.,
            500,
            c.accent,
            18.,
            true,
        );
    }
    y += measured.1 + 17.;
    let lead = if p.w <= 610. { 16. } else { 18. };
    let limit = col.w.min(lead * 42.);
    let natural = width(p, data.s("lead"), lead, 400, false);
    let lead = if p.zh && natural > limit && natural <= limit * 1.035 {
        lead * (limit - 1.) / natural
    } else {
        lead
    };
    let line = lead * 1.62;
    y + p.text(
        Box2::new(col.x, y, limit, 500.),
        data.s("lead"),
        lead,
        400,
        c.text,
        line,
        false,
    )
}

fn pill_width(p: &mut Paint<'_>, item: &Value) -> f64 {
    let small = p.w <= 820.;
    let count = item.s("count");
    let label = width(p, item.s("text"), if small { 13. } else { 14. }, 520, false);
    label
        + if small { 22. } else { 26. }
        + if count.is_empty() {
            0.
        } else {
            6. + width(p, count, 11., 400, true)
        }
}

// Focus can move into a clipped strip through the semantic document.
// Publish the smallest scroll adjustment that exposes the new control.
fn reveal(p: &mut Paint<'_>, id: &str, strip: &str, start: f64, size: f64, extent: f64) {
    if !id.is_empty() && p.data["focus"] == id {
        let delta = if start < 0. {
            start
        } else {
            (start + size - extent).max(0.)
        };
        if delta.abs() > 0.5 {
            p.out.reveal = Some((strip.to_owned(), (p.pan(strip) + delta).max(0.)));
        }
    }
}

fn pills(p: &mut Paint<'_>, data: &[Value], col: Column, y: f64, key: &str) -> (f64, f64) {
    let small = p.w <= 820.;
    let h = if small { 36. } else { 38. };
    let widths: Vec<_> = data.iter().map(|item| pill_width(p, item)).collect();
    let full = (widths.iter().sum::<f64>() + 5. * data.len() as f64 - 5.).max(0.);
    let mobile = p.w <= 610.;
    let region = col.rect(y, h);
    if mobile {
        p.horizontal(region, key, (full - col.w).max(0.));
        p.clip(region, 0.);
    }
    let mut x = col.x
        - if mobile {
            p.pan(key).clamp(0., (full - col.w).max(0.))
        } else {
            0.
        };
    let mut top = y;
    let mut used = 0.0_f64;
    for (v, w) in data.iter().zip(widths) {
        if !mobile && x > col.x && x + w > col.x + col.w {
            x = col.x;
            top += h + 5.;
        }
        let b = Box2::new(x, top, w, h);
        p.anchor(v.s("action"), top);
        if mobile {
            reveal(p, v.s("action"), key, x - col.x, w, col.w);
        }
        draw_pill(p, v, b);
        clipped_hit(p, if mobile { region } else { b }, b, v.s("action"));
        x += w + 5.;
        used = used.max(x - col.x - 5.);
    }
    if mobile {
        p.pop();
    }
    (used.min(col.w), top + h)
}

fn draw_pill(p: &mut Paint<'_>, v: &Value, b: Box2) {
    let c = p.colors;
    let active = v.yes("active");
    let hot = p.hot(v.s("action"));
    let size = if p.w <= 820. { 13. } else { 14. };
    if active {
        p.fill(b, 8., c.tint);
        p.stroke(b, 8., 1., Ink::from_rgba8(139, 121, 243, 74));
    } else if hot {
        p.fill(b, 8., c.raised);
    }
    let ink = if active {
        c.accent
    } else if hot {
        c.ink
    } else {
        c.text
    };
    let x = b.x + if p.w <= 820. { 11. } else { 13. };
    p.text(
        Box2::new(x, b.y + (b.h - 20.) * 0.5, b.w, 20.),
        v.s("text"),
        size,
        520,
        ink,
        20.,
        false,
    );
    let count = v.s("count");
    if !count.is_empty() {
        let left = x + width(p, v.s("text"), size, 520, false) + 6.;
        let ink = if active { c.accent } else { c.muted };
        p.text(
            Box2::new(left, b.y + (b.h - 16.) * 0.5, 40., 16.),
            count,
            11.,
            400,
            ink,
            16.,
            true,
        );
    }
}
