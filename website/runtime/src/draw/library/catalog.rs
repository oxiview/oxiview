//! Catalog filters and row-aligned responsive cards, also shared by the home and design pages.

use super::{Box2, Column, Fields, Ink, Paint, Value, intro, pills, rule, width};

const BODY_LINE: f64 = 22.68;
const TITLE_LINE: f64 = 25.2;

pub(super) fn page(p: &mut Paint<'_>, data: &Value, col: Column, y: f64) -> f64 {
    let compact = p.w <= 820.;
    let head = Column {
        x: col.x,
        w: col.w.min(750.),
    };
    let top = y + if compact { 46. } else { 76. };
    let limit = intro(p, data, head, top) + if p.w <= 610. { 25. } else { 42. };
    rule(p, col, limit);
    let row = limit + 19.;
    let (span, end) = pills(p, data.list("filters"), col, row, "catalog-filters");
    let separate = compact || span + 260. > col.w || end - row > 40.;
    let field = if separate {
        col.rect(end + 12., 42.)
    } else {
        Box2::new(col.x + col.w - 241., row, 241., 42.)
    };
    filter(p, &data["input"], field);
    let top = (field.y + field.h).max(end) + 24.;
    let items = data.list("items");
    let bottom = if items.is_empty() {
        let c = p.colors;
        let text = data.s("empty");
        let h = p.measure(text, 15., 400, col.w, 24., false).1;
        p.label(col.rect(top + 40., h), text, 15., 400, c.text);
        let b = col.rect(top + 44. + h, 34.);
        p.label(b, data["clear"].s("text"), 14., 500, c.accent);
        p.hit(b, data["clear"].s("action"));
        b.y + b.h + 36.
    } else {
        grid(p, items, col, top, false)
    };
    bottom + if compact { 46. } else { 90. }
}

fn filter(p: &mut Paint<'_>, input: &Value, b: Box2) {
    let c = p.colors;
    let id = input.s("action");
    let focused = input.yes("focused") || p.hot(id);
    p.fill(b, 9., c.surface);
    p.stroke(b, 9., 1., if focused { c.accent } else { c.line });
    p.icon(Box2::new(b.x + 13., b.y + 13., 16., 16.), "search", c.muted);
    let value = input.s("value");
    let area = Box2::new(b.x + 38., b.y + 10., b.w - 50., 22.);
    p.clip(area, 0.);
    let active = input.yes("focused");
    if value.is_empty() {
        p.text(area, input.s("hint"), 14., 400, c.muted, 22., false);
        if active {
            p.fill(Box2::new(area.x, area.y + 2., 1., 18.), 0., c.accent);
        }
    } else {
        let w = width(p, value, 14., 400, false);
        let before = width(p, input.s("before"), 14., 400, false);
        let through = width(p, input.s("through"), 14., 400, false);
        let x = area.x - (through - area.w + 2.).max(0.);
        if active && through > before {
            p.fill(
                Box2::new(x + before, area.y, through - before, 22.),
                2.,
                c.tint,
            );
        }
        p.text(
            Box2::new(x, area.y, w + 3., 22.),
            value,
            14.,
            400,
            c.ink,
            22.,
            false,
        );
        if active && through == before {
            p.fill(Box2::new(x + through, area.y + 2., 1., 18.), 0., c.accent);
        }
    }
    p.pop();
    p.hit(b, id);
}

fn columns(width: f64, embedded: bool) -> usize {
    if width <= 610. {
        1
    } else if width <= 1020. || embedded {
        2
    } else {
        3
    }
}

pub(super) fn grid(
    p: &mut Paint<'_>,
    items: &[Value],
    col: Column,
    mut y: f64,
    embedded: bool,
) -> f64 {
    let gap = if p.w <= 1020. { 16. } else { 22. };
    let n = columns(p.w, embedded);
    let w = (col.w + gap) / n as f64 - gap;
    let art = (w - 2.) / 1.74;
    for (index, row) in items.chunks(n).enumerate() {
        if index > 0 {
            y += gap;
        }
        let mut heights = [0.; 3];
        let mut truncate = [false; 3];
        let mut h = 0.0_f64;
        for (i, item) in row.iter().enumerate() {
            p.anchor(item.s("action"), y);
            heights[i] = p
                .measure(item.s("title"), 20., 600, w - 75., TITLE_LINE, false)
                .1;
            let body = p
                .measure(item.s("description"), 14., 400, w - 46., BODY_LINE, false)
                .1;
            truncate[i] = body > 3. * BODY_LINE + 0.5;
            h = h.max(art + 81. + heights[i] + body.min(BODY_LINE * 3.));
        }
        if p.visible(col.rect(y - 3., h + 3.)) {
            for (i, item) in row.iter().enumerate() {
                let x = col.x + i as f64 * (w + gap);
                let top = y - if p.hot(item.s("action")) { 3. } else { 0. };
                card(
                    p,
                    item,
                    Box2::new(x, top, w, h),
                    art,
                    heights[i],
                    truncate[i],
                );
            }
        }
        y += h;
    }
    y
}

fn card(p: &mut Paint<'_>, v: &Value, b: Box2, art: f64, title_h: f64, abbreviated: bool) {
    let c = p.colors;
    let id = v.s("action");
    let hot = p.hot(id);
    p.fill(b, 14., c.surface);
    let cover = Box2::new(b.x + 1., b.y + 1., b.w - 2., art);
    if p.visible(cover) {
        p.clip(b, 14.);
        artwork(p, v, cover, hot);
        p.pop();
    }
    p.stroke(b, 14., 1., if hot { c.accent } else { c.line });
    let body = Column {
        x: b.x + 23.,
        w: b.w - 46.,
    };
    let y = b.y + art + 22.;
    p.text(
        body.rect(y, 16.),
        v.s("group"),
        10.5,
        500,
        c.accent,
        15.,
        true,
    );
    let y = y + 24.;
    p.text(
        Box2::new(body.x, y, b.w - 75., title_h),
        v.s("title"),
        20.,
        600,
        c.ink,
        TITLE_LINE,
        false,
    );
    let x = body.x + body.w - if hot { 14. } else { 17. };
    p.icon(
        Box2::new(x, y + (title_h - 17.) / 2., 17., 17.),
        "arrow",
        if hot { c.accent } else { c.muted },
    );
    let desc = body.rect(y + title_h + 9., 3. * BODY_LINE);
    p.clip(desc, 0.);
    let description = v.s("description");
    if abbreviated && p.visible(desc) {
        let edges: Vec<_> = description.char_indices().map(|(i, _)| i).collect();
        let fit = edges.partition_point(|&end| {
            let label = format!("{}…", &description[..end]);
            p.measure(&label, 14., 400, desc.w, BODY_LINE, false).1 <= desc.h + 0.5
        });
        let end = edges.get(fit.saturating_sub(1)).copied().unwrap_or(0);
        let label = format!("{}…", description[..end].trim_end());
        p.text(desc, &label, 14., 400, c.text, BODY_LINE, false);
    } else if p.visible(desc) {
        p.text(desc, description, 14., 400, c.text, BODY_LINE, false);
    }
    p.pop();
    p.hit(b, id);
}

fn artwork(p: &mut Paint<'_>, v: &Value, b: Box2, hot: bool) {
    let c = p.colors;
    let ratio = v.ratio();
    let zoom = if hot { 1.028 } else { 1. };
    let cover = v.yes("cover");
    let w = if cover {
        b.w.max(b.h * ratio)
    } else {
        b.w * 0.86
    };
    let h = w / ratio;
    let x = b.x + (b.w - w * zoom) * 0.5;
    let y = if cover {
        b.y + (b.h - h * zoom) * 0.5
    } else {
        b.y + b.w * 0.07 - h * (zoom - 1.) * 0.5
    };
    let image = Box2::new(x, y, w * zoom, h * zoom);
    p.fill(b, 0., c.well);
    p.gradient(
        b,
        0.,
        Ink::from_rgba8(144, 150, 235, 32),
        Ink::from_rgba8(132, 97, 223, 8),
    );
    p.clip(b, 0.);
    p.clip(image, if cover { 0. } else { 7. });
    p.image(image, v.s("key"));
    p.pop();
    if !v.s("live").is_empty() {
        let tag = Box2::new(b.x + b.w - 83., b.y + b.h - 36., 71., 23.);
        let bright = Ink::from_rgba8(221, 217, 255, 255);
        p.fill(tag, 6., Ink::from_rgba8(9, 10, 13, 230));
        p.stroke(tag, 6., 1., Ink::from_rgba8(255, 255, 255, 36));
        p.icon(Box2::new(tag.x + 8., tag.y + 6., 11., 11.), "play", bright);
        p.text(
            Box2::new(tag.x + 25., tag.y + 4., 44., 15.),
            v.s("live"),
            10.,
            500,
            bright,
            15.,
            true,
        );
    }
    p.pop();
    p.fill(Box2::new(b.x, b.y + b.h - 1., b.w, 1.), 0., c.line);
}

#[cfg(test)]
mod tests {
    #[test]
    fn card_breakpoints_match_the_library_and_embedded_grid() {
        use super::columns;
        assert_eq!(
            [320., 390., 610., 768., 1024., 1440.].map(|w| columns(w, false)),
            [1, 1, 1, 2, 3, 3]
        );
        assert_eq!(columns(1440., true), 2);
    }
}
