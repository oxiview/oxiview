//! Read the article in document order and pin the navigation to its own column.

use super::{
    Box2, Column, Fields, Ink, Paint, Value, aligned, border, catalog, clipped_hit, code, design,
    diagonal, intro, over, pills, rule, width,
};

pub(super) fn page(p: &mut Paint<'_>, data: &Value, col: Column, mut y: f64) -> f64 {
    let detail = data.s("kind") == "detail";
    let compact = p.w <= 820.;
    let links = data.list("links");
    if detail {
        y += if compact { 22. } else { 32. };
        y = back(p, &data["back"], col, y) + if compact { 12. } else { 32. };
    } else {
        y += if compact { 46. } else { 78. };
    }
    let start = y;
    let (side, gap) = if p.w <= 1020. {
        (185., 28.)
    } else {
        (218., (p.w * 0.05).clamp(28., 85.))
    };
    let body = if compact {
        mobile_links(p, links, col.rect(y, 49.3));
        y += 77.3;
        col
    } else {
        Column {
            x: col.x + side + gap,
            w: col.w - side - gap,
        }
    };
    let mut focus = data.s("id");
    if !focus.is_empty() {
        p.anchor(focus, y);
    }
    y = intro(p, data, body, y);
    let mut previous = 18.;
    for block in data.list("blocks") {
        let (before, after) = if block.yes("bullet") {
            (8., 8.)
        } else {
            spacing(block.s("kind"))
        };
        y += before.max(previous);
        let anchor = block.s("id");
        if !anchor.is_empty() {
            p.anchor(anchor, y);
            if y <= p.header + 48. {
                focus = anchor;
            }
        }
        y = draw(p, block, body, y);
        previous = after;
    }
    if !compact {
        let sidebar = Box2::new(col.x, start, side, y - start);
        desktop_links(p, data, sidebar, focus);
    }
    y + if detail {
        82.
    } else if compact {
        46.
    } else {
        92.
    }
}

fn back(p: &mut Paint<'_>, data: &Value, col: Column, y: f64) -> f64 {
    let id = data.s("action");
    let w = width(p, data.s("text"), 14., 550, false) + 22.;
    let ink = if p.hot(id) {
        p.colors.ink
    } else {
        p.colors.text
    };
    p.icon(Box2::new(col.x, y + 3., 16., 16.), "back", ink);
    p.text(
        Box2::new(col.x + 22., y, w, 22.),
        data.s("text"),
        14.,
        550,
        ink,
        22.390625,
        false,
    );
    p.hit(Box2::new(col.x, y, w, 22.), id);
    y + 22.390625
}

fn spacing(kind: &str) -> (f64, f64) {
    match kind {
        "heading" => (45., 16.),
        "actions" => (24., 24.),
        "pills" => (30., 18.),
        "code" => (18., 22.),
        "neighbors" => (48., 0.),
        "paragraph" => (14., 18.),
        _ => (0., 0.),
    }
}

fn draw(p: &mut Paint<'_>, b: &Value, col: Column, y: f64) -> f64 {
    let items = b.list("items");
    match b.s("kind") {
        "heading" => heading(p, b, col, y),
        "pills" => {
            let full = items
                .iter()
                .map(|v| super::pill_width(p, v) + 5.)
                .sum::<f64>()
                + 5.;
            let bar = Column {
                x: col.x,
                w: full.min(col.w),
            };
            let h = if p.w <= 820. { 46. } else { 48. };
            p.fill(bar.rect(y, h), 11., p.colors.surface);
            let (_, end) = pills(p, items, bar.inset(5.), y + 5., "design-switch");
            border(p, bar.rect(y, end - y + 5.), 11., p.colors.line);
            end + 5.
        }
        "swatches" | "icons" => design::board(p, b, col, y),
        "scale" => design::scale(p, items, col, y),
        "actions" => actions(p, items, col, y),
        "tiles" => catalog::grid(p, items, col, y, true),
        "image" => detail_image(p, b, col, y),
        "neighbors" => neighbors(p, items, col, y),
        "code" => code::draw(p, col, y, b),
        "paragraph" => super::inline::paragraph(p, b, col, y),
        _ => y,
    }
}

fn heading(p: &mut Paint<'_>, data: &Value, col: Column, y: f64) -> f64 {
    let size = (p.w * 0.0225).clamp(24., 31.);
    let count = data.s("count");
    let mut body = col;
    if !count.is_empty() {
        body.w -= 34.;
    }
    let (w, h) = p.measure(data.s("text"), size, 600, body.w, size * 1.14, false);
    p.text(
        body.rect(y, h),
        data.s("text"),
        size,
        600,
        p.colors.ink,
        size * 1.14,
        false,
    );
    if !count.is_empty() {
        p.text(
            Box2::new(col.x + w + 12. + size * 0.24, y, 26., 18.),
            count,
            13.,
            500,
            p.colors.accent,
            18.,
            true,
        );
    }
    y + h
}

fn actions(p: &mut Paint<'_>, items: &[Value], col: Column, mut y: f64) -> f64 {
    let c = p.colors;
    let size = if p.w <= 820. { 13. } else { 14. };
    let height = if p.w <= 820. { 42. } else { 42.1875 };
    let mut x = col.x;
    for v in items {
        let label = v.s("text");
        let id = v.s("action");
        let hot = p.hot(id);
        let padding = if p.w <= 820. { 55. } else { 61. };
        let w = (width(p, label, size, 550, false) + padding).min(col.w);
        if x > col.x && x + w > col.x + col.w {
            x = col.x;
            y += 10. + height;
        }
        let b = Box2::new(x, y, w, height);
        let (fill, ink) = if v.yes("primary") {
            let fill = if hot {
                over(c.primary, Ink::from_rgba8(255, 255, 255, 31))
            } else {
                c.primary
            };
            (fill, c.on_primary)
        } else if hot {
            (c.raised, c.ink)
        } else {
            (c.surface, c.ink)
        };
        let b = aligned(p, b);
        p.fill(b, 9., fill);
        let outline = if v.yes("primary") {
            over(fill, Ink::from_rgba8(255, 255, 255, 36))
        } else if hot {
            c.muted
        } else {
            c.hard
        };
        border(p, b, 9., outline);
        if v.s("icon") == "arrow" {
            p.label(Box2::new(x + 3., y, w - 27., 42.), label, size, 550, ink);
            p.icon(Box2::new(x + w - 33., y + 13., 16., 16.), "arrow", ink);
        } else {
            p.icon(
                Box2::new(x + (padding - 26.) / 2., y + 13., 16., 16.),
                v.s("icon"),
                ink,
            );
            p.label(Box2::new(x + 24., y, w - 27., 42.), label, size, 550, ink);
        }
        p.hit(b, id);
        x += w + 10.;
    }
    y + height
}

fn detail_image(p: &mut Paint<'_>, data: &Value, col: Column, y: f64) -> f64 {
    let c = p.colors;
    let pad = (col.w * if p.w <= 610. { 0.01 } else { 0.03 }) + 1.;
    let available = col.w - 2. * pad;
    let h = (available / data.ratio()).min(0.78 * p.h);
    let w = h * data.ratio();
    let b = col.rect(y, h + 2. * pad);
    let id = data.s("action");
    p.anchor(id, y);
    if p.visible(b) {
        let b = aligned(p, b);
        diagonal(
            p,
            b,
            15.,
            over(c.surface, Ink::from_rgba8(136, 141, 255, 34)),
            c.surface,
        );
        border(p, b, 15., if p.hot(id) { c.accent } else { c.line });
        let image = aligned(p, Box2::new(col.x + (col.w - w) / 2., y + pad, w, h));
        p.clip(image, 9.);
        p.image(image, data.s("key"));
        p.pop();
        let x = col.x + col.w - 49.;
        let expand = aligned(p, Box2::new(x, y + 15., 34., 34.));
        let fill = Ink::from_rgba8(17, 19, 28, 253);
        p.fill(expand, 7., fill);
        border(
            p,
            expand,
            7.,
            over(fill, Ink::from_rgba8(255, 255, 255, 56)),
        );
        p.icon(
            Box2::new(x + 9., y + 24., 16., 16.),
            "expand",
            Ink::from_rgba8(255, 255, 255, 255),
        );
        super::glow::card(p, b, 15.);
        p.hit(b, id);
    }
    y + b.h
}

fn neighbors(p: &mut Paint<'_>, links: &[Value], col: Column, y: f64) -> f64 {
    rule(p, col, y);
    let size = if p.w <= 610. { 13. } else { 14. };
    let w = (col.w - 16.) / 2.;
    let mut height = 0.0_f64;
    for (i, link) in links.iter().enumerate() {
        let id = link.s("action");
        let label = link.s("text");
        let ink = if p.hot(id) {
            p.colors.accent
        } else {
            p.colors.text
        };
        let (used, h) = p.measure(label, size, 400, w - 25., 22., false);
        let x = if i == 0 { col.x } else { col.x + col.w - w };
        let text_x = if i == 0 {
            x + 25.
        } else {
            x + w - 25. - used.min(w - 25.)
        };
        p.text(
            Box2::new(text_x, y + 27., w - 25., h),
            label,
            size,
            400,
            ink,
            22.,
            false,
        );
        let icon = if i == 0 { "back" } else { "arrow" };
        p.icon(
            Box2::new(if i == 0 { x } else { x + w - 16. }, y + 30., 16., 16.),
            icon,
            ink,
        );
        p.hit(Box2::new(x, y + 27., w, h), id);
        height = height.max(h);
    }
    y + 27. + height
}

fn mobile_links(p: &mut Paint<'_>, links: &[Value], b: Box2) {
    let range = links
        .iter()
        .filter(|v| v.yes("current"))
        .chain(links.iter().filter(|v| !v.yes("current")));
    let labels: Vec<_> = range
        .map(|v| (v, sidebar_label(p, v.s("text"), 100_000.).0 + 20.))
        .collect();
    let total = labels.iter().map(|v| v.1 + 3.).sum::<f64>() + 3.;
    let travel = (total - b.w).max(0.);
    p.horizontal(b, "article-tabs", travel);
    let mut x = b.x + 3. - p.pan("article-tabs").clamp(0., travel);
    p.clip(b, 0.);
    for (link, w) in labels {
        p.anchor(link.s("action"), b.y);
        super::reveal(p, link.s("action"), "article-tabs", x - b.x, w, b.w);
        if x + w > b.x && x < b.x + b.w {
            nav_item(p, link, b, Box2::new(x, b.y + 6., w, 36.3), false);
        }
        x += w + 3.;
    }
    p.pop();
    p.fill(Box2::new(b.x, b.y + b.h - 1., b.w, 1.), 0., p.colors.line);
}

fn sidebar_label(p: &mut Paint<'_>, text: &str, width: f64) -> (f64, f64) {
    p.tracked_layout(text, 14., 470, width, 20.296875, false, p.colors.text, 0.)
        .map_or((0., 0.), |layout| {
            (layout.size().width(), layout.size().height())
        })
}

fn desktop_links(p: &mut Paint<'_>, data: &Value, col: Box2, focus: &str) {
    let links = data.list("links");
    let heights: Vec<_> = links
        .iter()
        .map(|v| sidebar_label(p, v.s("text"), col.w - 34.).1 + 16.)
        .collect();
    let full = heights.iter().sum::<f64>() + 3. * links.len() as f64 + 34.15;
    let h = full.min((p.h - p.header - 55.).max(40.)).min(col.h);
    let top = col.y.max(p.header + 31.).min(col.y + col.h - h);
    let region = Box2::new(col.x, top, col.w, h);
    if !p.visible(region) {
        for link in links {
            p.anchor(link.s("action"), col.y);
        }

        return;
    }
    let travel = (full - h).max(0.);
    p.vertical(region, "article-navigation", travel);
    let offset = p.pan("article-navigation").clamp(0., travel);
    let mut y = top - offset;
    p.clip(region, 0.);
    p.text(
        Box2::new(col.x + 11., y + 5., col.w - 22., 20.),
        data.s("category"),
        13.,
        600,
        p.colors.ink,
        20.,
        false,
    );
    y += 37.15;
    for (v, height) in links.iter().zip(heights) {
        let b = Box2::new(col.x, y, col.w - 12., height);
        p.anchor(v.s("action"), top);
        super::reveal(p, v.s("action"), "article-navigation", y - top, height, h);
        if b.y + b.h > top && b.y < top + h {
            nav_item(p, v, region, b, !focus.is_empty() && v.s("anchor") == focus);
        }
        y += height + 3.;
    }
    if travel > 0. && offset > 0. {
        let thumb = h * h / full;
        let pos = top + (h - thumb) * offset / travel;
        p.fill(
            Box2::new(col.x + col.w - 5., pos, 4., thumb),
            2.,
            p.colors.hard,
        );
    }
    p.pop();
}

fn nav_item(p: &mut Paint<'_>, link: &Value, region: Box2, b: Box2, highlight: bool) {
    let c = p.colors;
    let id = link.s("action");
    let ink = if link.yes("active") || highlight {
        p.fill(b, 7., c.tint);
        c.accent
    } else if p.hot(id) {
        p.fill(b, 7., c.raised);
        c.ink
    } else {
        c.text
    };
    let inset = if p.w <= 820. { 10. } else { 11. };
    p.tracked_text(
        Box2::new(b.x + inset, b.y + 8., b.w - 2. * inset + 0.01, b.h - 16.),
        link.s("text"),
        14.,
        470,
        ink,
        20.296875,
        false,
        0.,
    );
    clipped_hit(p, region, b, id);
}
