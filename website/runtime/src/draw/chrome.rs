//! Shared navigation at responsive desktop and phone sizes.
use super::{Box2, Paint, rgb};
use serde_json::Value;

fn name(link: &Value) -> &str {
    link["text"].as_str().unwrap_or_default()
}
fn id(link: &Value) -> &str {
    link["action"].as_str().unwrap_or_default()
}

fn brand(p: &mut Paint<'_>, y: f64, footer: bool) {
    let small = p.w <= 560. || footer;
    let size = if small { 20. } else { 24. };
    let d = if small { 23. } else { 30. };
    let x = p.left;
    let b = Box2::new(x, y - d / 2., d, d);
    let paths = [
        (
            "fill:M1.25 4.12L8 .25 14.75 4.12 11.6 5.95 8 3.9 4.4 5.95Z",
            0xe7e3ff,
        ),
        (
            "fill:M8 12.1 11.6 10.05V5.95L14.75 4.12V11.87L8 15.75Z",
            0x8064ff,
        ),
        (
            "fill:M8 12.1 4.4 10.05V5.95L1.25 4.12V11.87L8 15.75Z",
            0xbdb0ff,
        ),
    ];
    for (path, color) in paths {
        p.icon(b, path, rgb(color));
    }
    let tw = p.width("oxiview", size, 660);
    p.label(
        Box2::new(x + d + if small { 5. } else { 9. }, y - 16., tw, 32.),
        "oxiview",
        size,
        660,
        p.colors.ink,
    );
    p.hit(
        Box2::new(x, y - 18., tw + d + 9., 36.),
        if footer { "foot-brand" } else { "brand" },
    );
}

fn social(p: &mut Paint<'_>, right: f64, mid: f64, foot: bool) -> f64 {
    let small = p.w <= 560. && !foot;
    let c = p.colors;
    let n = p.data["stars"].as_str().unwrap_or("0");
    let tw = p.width(n, 13., 500);
    let width = if small {
        if p.w <= 370. { 38. } else { 54. }
    } else {
        70.
    } + tw;
    let b = Box2::new(right - width, mid - 17., width, 34.);
    let git = if foot { "foot-git" } else { "git" };
    p.fill(b, 8., if p.hot(git) { c.raised } else { c.surface });
    p.stroke(b, 8., 1., c.line);
    p.icon(
        Box2::new(b.x + if small { 6. } else { 11. }, mid - 9., 18., 18.),
        "github",
        c.ink,
    );
    let nx = right - tw - if small { 6. } else { 11. };
    if p.w > 370. || foot {
        p.icon(Box2::new(nx - 18., mid - 7., 14., 14.), "star", c.text);
    }
    p.label(Box2::new(nx, mid - 12., tw, 24.), n, 13., 500, c.ink);
    p.hit(b, git);
    if small {
        return b.x - 3.;
    }
    p.icon(Box2::new(b.x - 31., mid - 8., 16., 16.), "x", c.text);
    p.hit(
        Box2::new(b.x - 40., mid - 17., 33., 34.),
        if foot { "foot-x" } else { "x" },
    );
    b.x - 46.
}

fn controls(p: &mut Paint<'_>, mid: f64) {
    let phone = p.w <= 560.;
    let compact = p.w <= 1100.;
    let c = p.colors;
    let size = if p.w <= 370. {
        27.
    } else if phone {
        30.
    } else if compact {
        36.
    } else {
        40.
    };
    let mut right = p.left + p.wrap;
    if p.w <= 850. {
        right -= size;
        p.icon(
            Box2::new(right + (size - 19.) / 2., mid - 9.5, 19., 19.),
            "menu",
            c.ink,
        );
        p.hit(Box2::new(right, mid - 17., size, 34.), "menu");
    }
    if p.w >= 375. {
        right = social(p, right, mid, false);
    }
    if !phone {
        p.fill(Box2::new(right - 6., mid - 9., 1., 18.), 0., c.hard);
        right -= 16.;
    }
    for (key, icon) in [
        ("theme", if p.light { "moon" } else { "sun" }),
        ("lang", "lang"),
        ("search", "search"),
    ] {
        let wide = key == "search" && p.w >= 1190.;
        let width = if wide {
            (p.w * 0.104).clamp(124., 161.)
        } else {
            size
        };
        right -= width;
        let b = Box2::new(right, mid - 17., width, 34.);
        if wide || p.hot(key) {
            p.fill(b, 8., if p.hot(key) { c.raised } else { c.surface });
        }
        if wide {
            p.stroke(b, 8., 1., c.line);
            p.label(
                Box2::new(right + 30., b.y, width - 73., 34.),
                if p.zh { "搜索…" } else { "Search…" },
                13.,
                450,
                c.muted,
            );
            p.label(
                Box2::new(right + width - 46., b.y, 42., 34.),
                p.data["shortcut"].as_str().unwrap_or("⌘ K"),
                11.,
                500,
                c.text,
            );
        }
        p.icon(
            Box2::new(
                right + if wide { 9. } else { (size - 18.) / 2. },
                mid - 9.,
                18.,
                18.,
            ),
            icon,
            c.text,
        );
        p.hit(b, key);
    }
    let w = if phone {
        if p.w <= 370. { 42. } else { 49. }
    } else {
        117.
    };
    let b = Box2::new(
        right - w - if compact { 3. } else { 10. },
        mid - 16.,
        w,
        32.,
    );
    p.fill(b, 8., c.well);
    p.stroke(b, 8., 1., c.hard);
    if phone {
        p.label(b, "Web", 12., 550, c.accent);
    } else {
        p.label(Box2 { w: 47., ..b }, "Web", 12., 500, c.text);
        let segment = Box2::new(b.x + 47., b.y + 3., w - 50., 26.);
        p.fill(segment, 6., c.tint);
        p.label(segment, "WebGPU", 12., 580, c.accent);
    }
    p.hit(b, "mode");
}

pub(super) fn header(p: &mut Paint<'_>) {
    let c = p.colors;
    let mid = p.header / 2.;
    let mobile = p.w <= 850.;
    let items = p.data["nav"].as_array().map_or(&[][..], Vec::as_slice);
    let nav_h = if mobile && p.data["menu"] == true {
        items.len() as f64 * 45. + 32.
    } else {
        0.
    };
    let bar = Box2::new(0., 0., p.w, p.header + nav_h);
    p.fill(bar, 0., c.bg);
    p.fill(Box2::new(0., bar.h - 1., p.w, 1.), 0., c.line);
    p.hit(bar, "bar");
    brand(p, mid, false);
    if nav_h > 0. || !mobile {
        let compact = p.w <= 1100.;
        let mut x = p.left
            + if compact {
                137.
            } else {
                116. + (p.w * 0.044).clamp(30., 72.)
            };
        for (i, link) in items.iter().enumerate() {
            let active = link["current"] == true;
            let text = name(link);
            let tw = p.width(text, 14., 490);
            let bx = if mobile {
                Box2::new(p.left + 8., p.header + 12. + i as f64 * 45., tw, 45.)
            } else {
                Box2::new(x, 0., tw, p.header)
            };
            let ink = if active || p.hot(id(link)) {
                c.ink
            } else {
                c.text
            };
            p.label(
                bx,
                text,
                14.,
                490,
                if mobile && active { c.accent } else { ink },
            );
            if active && !mobile {
                p.fill(Box2::new(x, p.header - 2., tw, 2.), 0., c.accent);
            }
            p.hit(
                if mobile {
                    Box2 {
                        w: p.wrap - 16.,
                        ..bx
                    }
                } else {
                    bx
                },
                id(link),
            );
            x += tw
                + if compact {
                    16.
                } else {
                    (p.w * 0.0225).clamp(20., 34.)
                };
        }
    }
    controls(p, mid);
}

pub(super) fn footer(p: &mut Paint<'_>, y: f64) -> f64 {
    let c = p.colors;
    p.fill(Box2::new(0., y, p.w, 1.), 0., c.line);
    let small = p.w <= 970.;
    let mid = y + if small { 45. } else { 57. };
    brand(p, mid, true);
    let right = social(p, p.left + p.wrap, mid, true);
    let mut x = if small { p.left } else { right - 452. };
    let mut at = mid + if small { 46. } else { 0. };
    for link in p.data["footer"].as_array().into_iter().flatten() {
        let width = p.width(name(link), 13., 500);
        if x + width > p.left + p.wrap {
            x = p.left;
            at += 28.;
        }
        let b = Box2::new(x, at - 12., width, 24.);
        p.label(b, name(link), 13., 500, c.text);
        p.hit(b, id(link));
        x += width + if small { 14. } else { 26. };
    }
    let mut x = if small { p.left } else { p.left + 130. };
    for (id, label) in [("mit", "MIT"), ("apache", "Apache-2.0")] {
        let width = p.width(label, 12., 400);
        let b = Box2::new(x, at + if small { 16. } else { -12. }, width, 24.);
        p.label(b, label, 12., 400, c.muted);
        p.hit(b, id);
        x += width + 14.;
    }
    at + if small { 65. } else { 58. }
}
