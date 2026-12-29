//! Shared navigation at responsive desktop and phone sizes.
use super::{Box2, Ink, Paint, rgb};
use serde_json::Value;

fn name(link: &Value) -> &str {
    link["text"].as_str().unwrap_or_default()
}
fn id(link: &Value) -> &str {
    link["action"].as_str().unwrap_or_default()
}

// Border-box dimensions include both halves of the centered stroke.
pub(super) fn border(p: &mut Paint<'_>, b: Box2, radius: f64, color: Ink) {
    let inner = Box2::new(b.x + 0.5, b.y + 0.5, b.w - 1., b.h - 1.);
    p.stroke(inner, radius - 0.5, 1., color);
}

fn brand(p: &mut Paint<'_>, mid: f64, footer: bool) -> f64 {
    let (size, d, gap) = if footer {
        (20., 24., 9.)
    } else if p.w <= 560. {
        (21., if p.w <= 370. { 20. } else { 23. }, 5.)
    } else if p.w <= 850. {
        (22., 26., 9.)
    } else {
        (24., 30., 9.)
    };
    let x = p.left;
    let b = Box2::new(x, mid - d / 2. - 0.5, d, d);
    let paths = [
        (
            "fill:M8 .25 14.75 4.125V11.875L8 15.75 1.25 11.875V4.125ZM8 3.9 4.4 5.95V10.05L8 12.1 11.6 10.05V5.95Z",
            0xaba1ff,
        ),
        (
            "fill:M1.25 4.125L8 .25 14.75 4.125 11.6 5.95 8 3.9 4.4 5.95Z",
            0xe7e3ff,
        ),
        (
            "fill:M8 12.1 11.6 10.05V5.95L14.75 4.125V11.875L8 15.75Z",
            0x8064ff,
        ),
        (
            "fill:M8 12.1 4.4 10.05V5.95L1.25 4.125V11.875L8 15.75Z",
            0xbdb0ff,
        ),
    ];
    for (path, color) in paths {
        p.icon(b, path, rgb(color));
    }
    let word = Box2::new(x + d + gap, mid - size / 2. - 1.5, 120., size);
    p.text(word, "oxiview", size, 660, p.colors.ink, size, false);
    let tw = p.width("oxiview", size, 660);
    let width = d + gap + tw;
    p.hit(
        Box2::new(x, mid - 18., width, 36.),
        if footer { "foot-brand" } else { "brand" },
    );
    width
}

fn tool_gap(w: f64, footer: bool) -> f64 {
    if !footer && (w <= 370. || (851. ..=946.).contains(&w)) {
        0.
    } else if w <= 560. {
        1.
    } else if w <= 1100. {
        3.
    } else {
        7.
    }
}

fn square(p: &mut Paint<'_>, b: Box2, key: &str, icon: &str, d: f64) {
    let ink = if p.hot(key) {
        p.fill(b, 8., p.colors.raised);
        p.colors.ink
    } else {
        p.colors.text
    };
    let glyph = Box2::new(b.x + (b.w - d) * 0.5, b.y + (b.h - d) * 0.5, d, d);
    p.icon(glyph, icon, ink);
    p.hit(b, key);
}

fn social(p: &mut Paint<'_>, right: f64, mid: f64, foot: bool) -> f64 {
    let small = p.w <= 560. && !foot;
    let c = p.colors;
    let n = p.data["stars"].as_str().unwrap_or("0");
    // Inter's tabular numeral advance matches its widest default digit.
    // Stabilize the toolbar even when the cached star count changes.
    let digit = p.width("4", 13., 400);
    let tw = n
        .chars()
        .map(|ch| {
            if ch.is_ascii_digit() {
                digit
            } else {
                p.width(&ch.to_string(), 13., 400)
            }
        })
        .sum::<f64>();
    let (margin, pad, github, icon_gap, star, count_gap, height) = if small {
        (4., 8., 16., 6., 12., 3., 31.)
    } else {
        (0., 12., 18., 11., 14., 5., 35.)
    };
    let width = 2. * pad + github + icon_gap + star + count_gap + tw;
    let b = Box2::new(right - margin - width, mid - height / 2., width, height);
    let git = if foot { "foot-git" } else { "git" };
    p.fill(b, 8., if p.hot(git) { c.raised } else { c.surface });
    border(p, b, 8., c.line);
    p.icon(
        Box2::new(b.x + pad, mid - github / 2., github, github),
        "github",
        c.ink,
    );
    let sx = b.x + pad + github + icon_gap;
    p.icon(Box2::new(sx, mid - star / 2., star, star), "star", c.text);
    p.label(
        Box2::new(sx + star + count_gap, mid - 12., tw, 24.),
        n,
        13.,
        400,
        c.text,
    );
    p.hit(b, git);
    if small {
        return b.x - margin;
    }
    let size = if p.w <= 560. { 31. } else { 33. };
    let x = b.x - tool_gap(p.w, foot) - size;
    square(
        p,
        Box2::new(x, mid - 17.5, size, 35.),
        if foot { "foot-x" } else { "x" },
        "x",
        16.,
    );
    x
}

pub(super) fn keycap(p: &mut Paint<'_>, right: f64, mid: f64, label: &str) -> Box2 {
    let w = (p.width(label, 11., 500) + 12.).max(30.);
    let b = Box2::new(right - w, mid - 10., w, 20.);
    p.fill(b, 4., p.colors.raised);
    border(p, b, 4., p.colors.hard);
    p.label(b, label, 11., 500, p.colors.text);
    b
}

fn search_trigger(p: &mut Paint<'_>, b: Box2) {
    let c = p.colors;
    let hot = p.hot("search");
    p.fill(b, 8., if hot { c.raised } else { c.surface });
    border(p, b, 8., c.line);
    let mid = b.y + b.h * 0.5;
    let fg = if hot { c.ink } else { c.muted };
    p.icon(Box2::new(b.x + 11., mid - 8., 16., 16.), "search", fg);
    let label = if p.zh { "搜索…" } else { "Search…" };
    p.tracked_text(
        Box2::new(b.x + 36., mid - 10., b.w - 83., 20.),
        label,
        13.,
        400,
        fg,
        20.,
        false,
        0.,
    );
    keycap(
        p,
        b.x + b.w - 8.,
        mid,
        p.data["shortcut"].as_str().unwrap_or("⌘ K"),
    );
    p.hit(b, "search");
}

fn mode_switch(p: &mut Paint<'_>, right: f64, mid: f64) -> f64 {
    let phone = p.w <= 560.;
    let c = p.colors;
    let size = if phone { 10. } else { 12. };
    // Keep the selector's outer width stable when the active mode changes.
    let gpu = p.width("WebGPU", size, 550);
    let web = if phone {
        0.
    } else {
        p.width("Web", size, 550) + 18.
    };
    let w = web + gpu + if phone { 14. } else { 24. };
    let b = Box2::new(right - w, mid - 16., w, 32.);
    p.fill(b, 8., c.well);
    border(p, b, 8., c.hard);
    if phone {
        p.label(b, "Web", size, 550, c.accent);
    } else {
        let segment = Box2::new(b.x + 3. + web, mid - 13.3, w - web - 6., 26.6);
        p.fill(segment, 6., c.tint);
        for (word, x, ink) in [
            ("Web", b.x + 12., if p.hot("mode") { c.ink } else { c.text }),
            ("WebGPU", segment.x + 9., c.accent),
        ] {
            p.tracked_text(
                Box2::new(x, mid - 10., 90., 20.),
                word,
                size,
                550,
                ink,
                20.,
                false,
                0.,
            );
        }
    }
    p.hit(b, "mode");
    b.x
}

fn controls(p: &mut Paint<'_>, mid: f64) -> f64 {
    let phone = p.w <= 560.;
    let gap = tool_gap(p.w, false);
    let size = if phone { 28. } else { 33. };
    let mut right = p.left + p.wrap;
    if p.w <= 850. {
        let menu = Box2::new(right - size, mid - 17.5, size, 35.);
        square(p, menu, "menu", "menu", 19.);
        right = menu.x - gap;
    }
    if p.w >= 390. {
        right = social(p, right, mid, false) - gap;
    }
    if !phone && !(851. ..=946.).contains(&p.w) {
        p.fill(Box2::new(right - 6., mid - 9., 1., 18.), 0., p.colors.line);
        right -= 11. + gap;
    }
    for (key, icon, d) in [
        (
            "theme",
            if p.light { "moon" } else { "sun" },
            if p.light { 18. } else { 19. },
        ),
        ("lang", "lang", 19.),
    ] {
        let b = Box2::new(right - size, mid - 17.5, size, 35.);
        square(p, b, key, icon, d);
        right = b.x - gap;
    }
    if p.w > 1190. {
        let width = (p.w * 0.12).clamp(146., 185.);
        let b = Box2::new(right - 7. - width, mid - 17.5, width, 35.);
        search_trigger(p, b);
        right = b.x;
    } else {
        let b = Box2::new(right - size, mid - 17.5, size, 35.);
        square(
            p,
            b,
            "search",
            "search",
            if p.w <= 970. { 18. } else { 16. },
        );
        right = b.x;
    }
    mode_switch(p, right - gap - if phone { 0. } else { 4. }, mid)
}

fn navigation(p: &mut Paint<'_>, items: &[Value], brand_end: f64, tools: f64, mobile: bool) {
    let narrow = (851. ..=946.).contains(&p.w);
    let size = if narrow { 13. } else { 14. };
    let (before, gap) = if narrow {
        (12., 12.)
    } else if p.w <= 970. {
        (20., 16.)
    } else if p.w <= 1100. {
        (26., 19.)
    } else {
        (
            (p.w * 0.044).clamp(30., 72.),
            (p.w * 0.0225).clamp(20., 34.),
        )
    };
    let widths: Vec<_> = items
        .iter()
        .map(|link| p.width(name(link), size, 490))
        .collect();
    let labels = widths.iter().sum::<f64>();
    let spacing = 2. * before + items.len().saturating_sub(1) as f64 * gap;
    let factor = ((tools - brand_end - labels) / spacing).clamp(0., 1.);
    let mut x = brand_end + before * factor;
    let line = 14. * 1.55 + 24.;
    for (i, (link, tw)) in items.iter().zip(widths).enumerate() {
        let active = link["current"] == true;
        let ink = if mobile && active {
            p.colors.accent
        } else if active || p.hot(id(link)) {
            p.colors.ink
        } else {
            p.colors.text
        };
        let area = if mobile {
            Box2::new(p.w * 0.04 + 8., p.header + 12. + i as f64 * line, tw, line)
        } else {
            Box2::new(x, 0., tw, p.header - 1.)
        };
        p.label(area, name(link), size, 490, ink);
        if active && !mobile {
            p.fill(Box2::new(x, p.header - 2., tw, 2.), 0., p.colors.accent);
        }
        p.hit(
            if mobile {
                Box2 {
                    x: p.w * 0.04,
                    w: p.w * 0.92,
                    ..area
                }
            } else {
                area
            },
            id(link),
        );
        x += tw + gap * factor;
    }
}

pub(super) fn header(p: &mut Paint<'_>) {
    let c = p.colors;
    let top = Box2::new(0., 0., p.w, p.header);
    if p.scroll > 0. {
        p.blur(top, 0., 18.);
        let bg = if p.light {
            Ink::from_rgba8(249, 250, 253, 224)
        } else {
            Ink::from_rgba8(9, 10, 14, 219)
        };
        p.fill(top, 0., bg);
    } else {
        p.fill(top, 0., if p.light { rgb(0xf9fafd) } else { c.bg });
    }
    p.fill(Box2::new(0., p.header - 1., p.w, 1.), 0., c.line);
    p.hit(top, "bar");
    let mid = (p.header - 1.) / 2.;
    let brand_end = p.left + brand(p, mid, false);
    let tools = controls(p, mid);
    let mobile = p.w <= 850.;
    let items = p.data["nav"].as_array().map_or(&[][..], Vec::as_slice);
    if mobile {
        if p.data["menu"] != true {
            return;
        }
        let h = items.len() as f64 * (14. * 1.55 + 24.) + 33.;
        let b = Box2::new(0., p.header, p.w, h);
        p.fill(b, 0., c.bg);
        p.fill(Box2::new(0., b.y + h - 1., p.w, 1.), 0., c.line);
        p.hit(b, "bar");
    }
    navigation(p, items, brand_end, tools, mobile);
}

fn license(p: &mut Paint<'_>, mut x: f64, mid: f64) {
    for (id, label) in [("mit", "MIT"), ("", " / "), ("apache", "Apache-2.0")] {
        let w = p.width(label, 12., 400);
        let b = Box2::new(x, mid - 10., w, 20.);
        p.label(
            b,
            label,
            12.,
            400,
            if p.hot(id) {
                p.colors.ink
            } else {
                p.colors.muted
            },
        );
        p.hit(b, id);
        x += w;
    }
}

pub(super) fn footer(p: &mut Paint<'_>, y: f64) -> f64 {
    let c = p.colors;
    p.fill(Box2::new(0., y, p.w, 1.), 0., c.line);
    let small = p.w <= 970.;
    let phone = p.w <= 560.;
    let pad = if phone { 28. } else { 40. };
    let mid = y + 1. + pad + 17.5;
    let end = p.left + brand(p, mid, true);
    let right = social(p, p.left + p.wrap, mid, true);
    if !phone {
        license(p, end + if small { 12. } else { 22. }, mid);
    }
    let gap = if p.w <= 1100. {
        15.
    } else {
        (p.w * 0.0225).clamp(20., 34.)
    };
    let size = if phone { 13. } else { 14. };
    let items = p.data["footer"].as_array().map_or(&[][..], Vec::as_slice);
    let widths: Vec<_> = items.iter().map(|v| p.width(name(v), size, 490)).collect();
    let total = widths.iter().sum::<f64>() + gap * items.len().saturating_sub(1) as f64;
    let mut x = if small { p.left } else { right - 34. - total };
    let line = size * 1.55;
    let mut at = if small {
        mid + 17.5 + 20. + line * 0.5
    } else {
        mid
    };
    for (link, width) in items.iter().zip(widths) {
        if x + width > p.left + p.wrap {
            x = p.left;
            at += line + gap;
        }
        let b = Box2::new(x, at - line * 0.5, width, line);
        p.label(
            b,
            name(link),
            size,
            490,
            if p.hot(id(link)) { c.ink } else { c.text },
        );
        p.hit(b, id(link));
        x += width + gap;
    }
    let bottom = if small { at + line * 0.5 } else { mid + 17.5 };
    if phone {
        license(p, p.left, bottom + 12. + 9.3);
        return bottom + 12. + 18.6 + pad;
    }
    bottom + pad
}
