//! The design reference uses its published palette, type metrics and vector paths.

use super::{Box2, Column, Fields, Ink, Paint, Value, aligned, border, over, rule, width};

pub(super) fn board(p: &mut Paint<'_>, block: &Value, col: Column, mut y: f64) -> f64 {
    let icons = block.s("kind") == "icons";
    let mobile = p.w <= 610.;
    let gap = if icons || !mobile { 12. } else { 8. };
    let count = if icons {
        ((col.w + gap) / (126. + gap)).floor().max(1.) as usize
    } else if mobile {
        2
    } else if p.w <= 1020. {
        3
    } else {
        4
    };
    let w = (col.w + gap) / count as f64 - gap;
    let pad = if mobile { 9. } else { 12. };
    let size = if mobile { 11. } else { 12. };
    let line = if mobile { 14. } else { 16. };
    for (i, row) in block.list("items").chunks(count).enumerate() {
        if i > 0 {
            y += gap;
        }
        let mut h: f64 = if icons {
            89.
        } else {
            2. * pad + 64. + 12. + 5. + 2. * line + 2.
        };
        if !icons {
            for item in row {
                let (_, name_height) =
                    p.measure(item.s("name"), size, 600, w - 2. * pad, line, true);
                h = h.max(2. * pad + 64. + 12. + 5. + line + name_height + 2.);
            }
        }
        for item in row {
            p.anchor(item.s("action"), y);
        }
        if p.visible(col.rect(y, h)) {
            for (j, item) in row.iter().enumerate() {
                let b = Box2::new(col.x + j as f64 * (w + gap), y, w, h);
                let id = item.s("action");
                let c = p.colors;
                let hot = p.hot(id);
                p.fill(aligned(p, b), 10., if hot { c.raised } else { c.surface });
                border(p, b, 10., if hot { c.accent } else { c.line });
                if icons {
                    icon(p, item, b);
                } else {
                    swatch(p, item, b, pad, size);
                }
                super::glow::card(p, b, 10.);
                p.hit(b, id);
            }
        }
        y += h;
    }
    y
}

fn icon(p: &mut Paint<'_>, item: &Value, b: Box2) {
    let c = p.colors;
    p.icon(
        Box2::new(b.x + (b.w - 23.) / 2., b.y + 20., 23., 23.),
        item.s("path"),
        c.accent,
    );
    let label = item.s("text");
    let w = width(p, label, 11., 400, true).min(b.w - 8.);
    p.text(
        Box2::new(b.x + (b.w - w) / 2., b.y + 55., w + 1., 14.),
        label,
        11.,
        400,
        c.ink,
        14.,
        true,
    );
}

fn swatch(p: &mut Paint<'_>, item: &Value, b: Box2, pad: f64, size: f64) {
    let c = p.colors;
    let hex = item.s(if p.light { "light" } else { "dark" });
    let col = Column { x: b.x, w: b.w }.inset(pad + 1.);
    let y = b.y + pad + 1.;
    let patch = aligned(p, col.rect(y, 64.));
    let line = if size < 12. { 14. } else { 16. };
    if let Some(color) = parse_color(hex) {
        let ink = over(c.surface, color);
        p.fill(patch, 6., ink);
        border(p, patch, 6., over(ink, Ink::from_rgba8(129, 135, 150, 64)));
    }
    p.text(
        col.rect(y + 76., b.h - 76.),
        item.s("name"),
        size,
        600,
        c.ink,
        line,
        true,
    );
    let code_y = b.y + b.h - pad - line - 1.;
    p.text(col.rect(code_y, 21.), hex, size, 400, c.text, line, true);
    p.icon(
        Box2::new(col.x + col.w - 13., code_y + 2., 13., 13.),
        "copy",
        c.muted,
    );
}

fn parse_color(text: &str) -> Option<Ink> {
    let digits = text.strip_prefix('#')?;
    let number = u32::from_str_radix(digits, 16).ok()?;
    let rgba = match digits.len() {
        6 => number << 8 | 255,
        8 => number,
        _ => return None,
    };
    let [r, g, b, a] = rgba.to_be_bytes();
    Some(Ink::from_rgba8(r, g, b, a))
}

pub(super) fn scale(p: &mut Paint<'_>, items: &[Value], col: Column, y: f64) -> f64 {
    let c = p.colors;
    let mobile = p.w <= 610.;
    let row = col.inset(21.);
    let mut top = y + 1.;
    for (i, item) in items.iter().enumerate() {
        let name = item.s("name");
        let specs = item.s("specs");
        let mut values = specs
            .split_whitespace()
            .filter_map(|s| s.parse::<u16>().ok());
        let size = f64::from(values.next().unwrap_or(14));
        let line = f64::from(values.next().unwrap_or(20));
        let weight = values.next().unwrap_or(500);
        let mono = ["Mono", "Code", "Keycap", "Digit"]
            .iter()
            .any(|s| name.contains(s));
        let label_w = width(p, specs, 12., 400, true);
        let stacked = mobile || width(p, name, size, weight, mono) + label_w + 12. > row.w;
        let (w, h) = p.measure(name, size, weight, row.w, line, mono);
        let height =
            (h + 24. + if stacked { 24.59375 } else { 0. } + if i > 0 { 1. } else { 0. }).max(54.);
        if p.visible(col.rect(top, height)) {
            if i > 0 {
                rule(p, col, top);
            }
            let title_y = top + if stacked { 12. } else { (height - h) * 0.5 };
            p.text(
                Box2::new(row.x, title_y, w + 2., h),
                name,
                size,
                weight,
                c.ink,
                line,
                mono,
            );
            let x = if stacked {
                row.x
            } else {
                row.x + row.w - label_w
            };
            let text_y = if stacked {
                title_y + h + 6.
            } else {
                top + (height - 19.) * 0.5
            };
            p.text(
                Box2::new(x, text_y, label_w + 2., 19.),
                specs,
                12.,
                400,
                c.text,
                19.,
                true,
            );
        }
        top += height;
    }
    border(p, col.rect(y, top - y + 1.), 12., c.line);
    super::glow::card(p, col.rect(y, top - y + 1.), 12.);
    top + 1.
}

#[cfg(test)]
mod tests {
    use super::{Ink, parse_color};

    #[test]
    fn swatches_keep_css_trailing_alpha() {
        assert_eq!(
            parse_color("#0123AB"),
            Some(Ink::from_rgba8(1, 35, 171, 255))
        );
        assert_eq!(
            parse_color("#0123AB80"),
            Some(Ink::from_rgba8(1, 35, 171, 128))
        );
        assert_eq!(parse_color("#xyz"), None);
    }
}
