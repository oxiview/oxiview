//! Fixed-line-height source panes. Preserve indentation and use the document's
//! syntax tokens so the active copy action and displayed sample always agree.

use super::{Box2, Column, Fields, Ink, Paint, Value, aligned, border, width};
use oxiview::Point;

pub(super) struct Metrics {
    size: f64,
    pad: f64,
    line: f64,
    rows: usize,
}

impl Metrics {
    pub(super) fn height(&self) -> f64 {
        // Two borders, 49-point code header and the padded source.
        51. + 2. * self.pad + self.line * self.rows as f64
    }
}

pub(super) fn metrics(width: f64, data: &Value) -> Metrics {
    let (size, pad): (f64, f64) = if width <= 610. {
        (12., 15.)
    } else {
        (13., 22.)
    };
    let line = (size * 1.8 * 64.).floor() / 64.;
    let tokens = data.list("tokens");
    let rows = 1 + tokens
        .iter()
        .map(|t| t.s("text").matches('\n').count())
        .sum::<usize>();
    Metrics {
        size,
        pad,
        line,
        rows,
    }
}

pub(super) fn draw(p: &mut Paint<'_>, col: Column, y: f64, data: &Value) -> f64 {
    let metrics = metrics(p.w, data);
    let b = col.rect(y, metrics.height());
    let Metrics {
        size,
        pad,
        line,
        rows,
    } = metrics;
    if !p.visible(b) {
        p.anchor(data["copy"].s("action"), y + 10.);
        for tab in data.list("tabs") {
            p.anchor(tab.s("action"), y + 10.);
        }
        return y + b.h;
    }
    let c = p.colors;
    p.fill(aligned(p, b), 13., c.surface);
    p.clip(b, 13.);
    header(p, data, col.inset(1.).rect(y + 1., 49.));
    let source = col.inset(pad + 1.).rect(y + 50. + pad, line * rows as f64);
    render_lines(p, data, source, size, line);
    p.pop();
    border(p, b, 13., c.line);
    super::glow::card(p, b, 13.);
    y + b.h
}

fn header(p: &mut Paint<'_>, data: &Value, b: Box2) {
    let c = p.colors;
    p.fill(b, 0., c.raised);
    p.fill(Box2::new(b.x, b.y + b.h - 1., b.w, 1.), 0., c.line);
    let copy = &data["copy"];
    let id = copy.s("action");
    let hot = p.hot(id);
    let ink = if hot { c.accent } else { c.text };
    let cw = width(p, copy.s("text"), 12., 500, false) + 39.;
    let box_copy = Box2::new(b.x + b.w - cw - 12., b.y + 10., cw, 29.);
    if hot {
        p.fill(box_copy, 6., c.surface);
    }
    p.icon(Box2::new(box_copy.x + 9., b.y + 17., 15., 15.), "copy", ink);
    p.text(
        Box2::new(box_copy.x + 30., b.y + 15., cw - 30., 19.),
        copy.s("text"),
        12.,
        500,
        ink,
        19.,
        false,
    );
    p.hit(box_copy, id);
    let mut x = b.x + 12.;
    if !data.s("title").is_empty() {
        p.text(
            Box2::new(x + 8., b.y + 15., box_copy.x - x - 8., 19.),
            data.s("title"),
            13.,
            500,
            c.text,
            19.,
            true,
        );
    }
    for tab in data.list("tabs") {
        let w = width(p, tab.s("text"), 13., 500, true) + 18.;
        let rect = Box2::new(x, b.y + 10., w, 29.);
        let id = tab.s("action");
        if tab.yes("active") || p.hot(id) {
            p.fill(rect, 6., c.surface);
        }
        let ink = if tab.yes("active") { c.accent } else { c.text };
        p.text(
            Box2::new(x + 9., b.y + 15., w - 14., 19.),
            tab.s("text"),
            13.,
            500,
            ink,
            19.,
            true,
        );
        p.hit(rect, id);
        x += w + 5.;
    }
}

fn syntax(p: &Paint<'_>, name: &str) -> Ink {
    let rgb = |r, g, b| Ink::from_rgba8(r, g, b, 255);
    match (name, p.light) {
        ("comment", _) => p.colors.muted,
        ("keyword", false) => rgb(184, 156, 255),
        ("keyword", true) => rgb(98, 65, 173),
        ("type", false) => rgb(125, 206, 255),
        ("type", true) => rgb(16, 105, 144),
        ("string", false) => rgb(112, 210, 188),
        ("string", true) => rgb(8, 104, 86),
        _ => p.colors.ink,
    }
}

fn render_lines(p: &mut Paint<'_>, data: &Value, b: Box2, size: f64, line: f64) {
    let cell = width(p, "MMMMMMMM", size, 400, true) / 8.;
    let mut lines = Vec::new();
    let mut source = String::new();
    let mut advance = 0.0_f64;
    let mut max = 0.0_f64;
    let mut y = b.y;
    for token in data.list("tokens") {
        for (index, part) in token.s("text").split('\n').enumerate() {
            if index > 0 {
                source.push('\n');
                advance = 0.;
                y += line;
            }
            if part.is_empty() {
                continue;
            }
            let code = part.replace('\t', "    ");
            source.push_str(&code);
            let w = if code.is_ascii() {
                code.len() as f64 * cell
            } else {
                width(p, &code, size, 400, true)
            };
            if y + line >= 0. && y <= p.h && !code.trim().is_empty() {
                lines.push((advance, y, w, code, syntax(p, token.s("style"))));
            }
            advance += w;
            max = max.max(advance);
        }
    }
    let key = format!("code-{}", data["copy"].s("action"));
    let travel = (max - b.w).max(0.);
    p.horizontal(b, &key, travel);
    let left = b.x - p.pan(&key).clamp(0., travel);
    p.clip(b, 0.);
    p.code_selection(&source, Point::new(left, b.y), size, line);
    for (x, y, w, s, ink) in lines {
        if left + x + w >= b.x && left + x < b.x + b.w {
            p.text(
                Box2::new(left + x, y, w + 4., line),
                &s,
                size,
                400,
                ink,
                line,
                true,
            );
        }
    }
    p.end_code_selection();
    p.pop();
    if travel > 0. && left < b.x {
        let w = b.w * b.w / max;
        let x = b.x + (b.w - w) * (b.x - left) / travel;
        p.fill(Box2::new(x, b.y + b.h + 5., w, 3.), 1.5, p.colors.hard);
    }
}

#[cfg(test)]
mod tests {
    use super::metrics;
    use serde_json::json;

    #[test]
    fn token_boundaries_keep_empty_lines_and_responsive_padding() {
        let block = json!({"tokens": [{"text":"one\n"}, {"text":"\ntwo"}, {"text":"\n"}]});
        let mobile = metrics(610., &block);
        let desktop = metrics(611., &block);
        assert_eq!(mobile.rows, 4);
        assert_eq!(desktop.rows, 4);
        assert_eq!(mobile.height(), 51. + 30. + 4. * 21.59375);
        assert_eq!(desktop.height(), 51. + 44. + 4. * 23.390625);
    }
}
