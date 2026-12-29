//! Responsive document and catalog layout. Positions are in viewport CSS pixels.
//! Only content and current control state arrive from the semantic document.

mod article;
mod catalog;
mod code;
mod design;
mod inline;
mod material;

use super::glow;

use material::{aligned, border, diagonal, over};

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

pub(super) fn source_height(width: f64, data: &Value) -> f64 {
    code::metrics(width, data).height()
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
    let icon = match (data.s("kind"), data.s("icon")) {
        ("detail", _) => 0.,
        ("reading", "layers") => 18.,
        _ => 17.,
    };
    let inset = if icon == 0. {
        0.
    } else {
        p.icon(Box2::new(col.x, y, icon, icon), data.s("icon"), c.accent);
        icon + 8.
    };
    let overline = 16.09375;
    p.text(
        Box2::new(
            col.x + inset,
            y + (icon - overline).max(0.) * 0.5 + 0.5 / p.scale,
            col.w - inset,
            overline,
        ),
        data.s("heading"),
        11.5,
        500,
        c.accent,
        16.1,
        true,
    );
    y += icon.max(overline) + 13.;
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
    let line = (size * 1.1 * 64.).floor() / 64.;
    available = title_width(p, title, size, line, available);
    let measured = p.measure(title, size, 600, available, line, false);
    p.text(
        Box2::new(col.x, y, available, measured.1),
        title,
        size,
        600,
        c.ink,
        line,
        false,
    );
    if !count.is_empty() {
        p.text(
            Box2::new(
                col.x + measured.0.min(available) + 12.,
                y + size * 0.21,
                30.,
                20.,
            ),
            count,
            13.,
            500,
            c.accent,
            18.,
            true,
        );
    }
    y += measured.1 + 17.;
    y + lead_text(p, data.s("lead"), col, y)
}

fn title_width(p: &mut Paint<'_>, title: &str, size: f64, line: f64, mut available: f64) -> f64 {
    let height = p.measure(title, size, 600, available, line, false).1;
    if height <= line + 1. || !title.chars().any(|ch| ch.is_whitespace() || !ch.is_ascii()) {
        return available;
    }
    // Keep a mixed-language label together at a word boundary when that
    // would give the first line at least half of the heading.
    let total = width(p, title, size, 600, false);
    if p.zh
        && height < line * 2. + 1.
        && let Some((name, phrase)) = title.rsplit_once(' ')
        && name.is_ascii()
        && !phrase.is_ascii()
    {
        let split = if width(p, name, size, 600, false) >= total / 2. {
            name.len()
        } else {
            title
                .char_indices()
                .skip_while(|(i, _)| *i <= name.len())
                .map(|(i, ch)| i + ch.len_utf8())
                .find(|i| width(p, &title[..*i], size, 600, false) >= total / 2.)
                .unwrap_or(title.len())
        };
        let candidate = width(p, &title[..split], size, 600, false) + 1.;
        if candidate <= available
            && p.measure(title, size, 600, candidate, line, false).1 <= height + 0.5
        {
            return candidate;
        }
    }
    let mut low = total / (height / line).round();
    for _ in 0..6 {
        if available - low < 1. {
            break;
        }
        let candidate = (low + available) / 2.;
        if p.measure(title, size, 600, candidate, line, false).1 <= height + 0.5 {
            available = candidate;
        } else {
            low = candidate;
        }
    }
    available
}

fn lead_text(p: &mut Paint<'_>, text: &str, col: Column, y: f64) -> f64 {
    let lead = if p.w <= 610. { 16. } else { 18. };
    // The lead is limited to 70ch, measured with the loaded sans face.
    let limit = col.w.min(70. * width(p, "0", lead, 400, false));
    let line = (lead * 1.62 * 64.).floor() / 64.;
    let Some(mut layout) =
        p.tracked_layout(text, lead, 400, limit, line, false, p.colors.text, -0.01)
    else {
        return 0.;
    };
    // Avoid leaving a single ideograph and punctuation on a line by
    // themselves. Preserve the original number of lines and source bytes.
    if p.zh && layout.line_count() >= 3 {
        let last =
            layout.hit_test_point(oxiview::Point::new(0., layout.size().height() - line / 2.));
        if text.get(last..).is_some_and(|s| s.chars().count() <= 2)
            && let Some(candidate) = p.tracked_layout(
                text,
                lead,
                400,
                limit - lead / 2.,
                line,
                false,
                p.colors.text,
                -0.01,
            )
            && candidate.line_count() == layout.line_count()
        {
            layout = candidate;
        }
    }
    let h = layout.size().height();
    if p.visible(col.rect(y, h)) {
        p.glyphs(&layout, oxiview::Point::new(col.x, y));
    }
    h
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
            6. + width(p, " ", if small { 13. } else { 14. }, 520, false).max(3.5)
                + width(p, count, 11., 520, true)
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
    let h = if small { 36. } else { 38. }
        + if data.iter().any(|v| !v.s("count").is_empty()) {
            1.
        } else {
            0.
        };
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
        p.fill(aligned(p, b), 8., c.tint);
        border(p, b, 8., over(c.tint, Ink::from_rgba8(139, 121, 243, 74)));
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
        Box2::new(x, b.y + (b.h - 20.) * 0.5 + 0.5 / p.scale, b.w, 20.),
        v.s("text"),
        size,
        520,
        ink,
        20.,
        false,
    );
    let count = v.s("count");
    if !count.is_empty() {
        let left = b.x + b.w - (x - b.x) - width(p, count, 11., 520, true);
        let ink = if active { c.accent } else { c.muted };
        p.text(
            Box2::new(left, b.y + (b.h - 16.) * 0.5 + 0.5 / p.scale, 40., 16.),
            count,
            11.,
            520,
            ink,
            16.,
            true,
        );
    }
}
