//! Website counterpart to oxiview-luminous/src/controls/command_palette.rs.
//! Use the same 580pt glass, 38pt active pill and 4.6s clockwise orbit while
//! keeping the full Luminous application outside the website module.
use super::{Box2, Ink, Paint, Value, border, panel};
use crate::draw::rgb;
use oxiview::{
    Point,
    window::{
        BezierPath, Brush, ColorStop,
        PathCommand::{Close, CubicTo, LineTo, MoveTo},
        Primitive, StrokeStyle,
    },
};

const ROW: f64 = 38.;
const GROUP: f64 = 26.;

pub(super) fn search(p: &mut Paint<'_>, v: &Value) {
    let width = (p.w * 0.94).min(580.);
    let x = (p.w - width) / 2.;
    let y = p.h * 0.12;
    let items = v["results"].as_array().map_or(&[][..], Vec::as_slice);
    let total = if items.is_empty() {
        127.25
    } else {
        let groups = items
            .iter()
            .filter(|item| !heading(item).is_empty())
            .count();
        items.len() as f64 * ROW + groups as f64 * GROUP + 16.
    };
    let max_height = (p.h * 0.55).min(368.).min((p.h * 0.84 - 95.).max(0.));
    let h = total.min(max_height);
    let bounds = Box2::new(x, y, width, h + 95.);
    panel(p, bounds, "escape");
    let field = Box2::new(x + 9., y + 9., width - 58., 42.);
    search_field(p, v, field);
    let area = Box2::new(x + 9., y + 51., width - 18., h);
    let travel = (total - h).max(0.);
    let pan = p.pan("finder").clamp(0., travel);
    p.vertical(area, "finder", travel);
    p.clip(area, 0.);
    let mut top = area.y + 8. - pan;
    if items.is_empty() {
        let msg = v["empty"].as_str().unwrap_or_default();
        let w = (area.w - 28.).max(1.);
        let (tw, th) = p.measure(msg, 15., 400, w, 23.25, false);
        let left = area.x + (area.w - tw.min(w)) * 0.5;
        p.text(
            Box2::new(left, area.y + (h - th) * 0.5, w, th),
            msg,
            15.,
            400,
            p.colors.text,
            23.25,
            false,
        );
    }
    for item in items {
        let text = heading(item);
        if !text.is_empty() {
            let b = Box2::new(area.x + 10., top, area.w - 20., GROUP);
            if p.visible(b) {
                p.tracked_text(b, text, 11., 500, p.colors.muted, GROUP, true, 0.06);
            }
            top += GROUP;
        }
        row(p, item, Box2::new(area.x, top, area.w, ROW));
        top += ROW;
    }
    p.pop();
    footer(p, Box2::new(area.x, area.y + h, area.w, 35.));
}

fn heading(item: &Value) -> &str {
    item["heading"].as_str().unwrap_or_default()
}

fn search_field(p: &mut Paint<'_>, v: &Value, b: Box2) {
    let c = p.colors;
    let focus = p.data["focus"] == "query";
    let halo = if p.light {
        Ink::from_rgba8(117, 106, 221, 64)
    } else {
        Ink::from_rgba8(143, 134, 255, 102)
    };
    if focus {
        p.fill(Box2::new(b.x - 3., b.y - 3., b.w + 6., b.h + 6.), 12., halo);
    }
    p.fill(b, 9., if p.light { c.surface } else { rgb(0x111318) });
    border(p, b, 9., if focus { c.accent } else { c.hard });
    p.icon(
        Box2::new(b.x + 13., b.y + 12., 18., 18.),
        "search",
        c.accent,
    );
    let esc = Box2::new(b.x + b.w + 6., b.y + 4., 34., 34.);
    if p.data["focus"] == "escape" {
        p.fill(esc, 7., c.raised);
    }
    p.text(
        Box2::new(esc.x + 7., esc.y, 26., esc.h),
        "ESC",
        11.,
        500,
        c.muted,
        esc.h,
        true,
    );
    p.hit(esc, "escape");
    let input = Box2::new(b.x + 40., b.y + 9., (b.w - 53.).max(1.), 24.);
    p.hit(b, "query");
    editor(p, v, input);
}

fn footer(p: &mut Paint<'_>, b: Box2) {
    let c = p.colors;
    let (pad, gap) = if p.w <= 390. { (6., 10.) } else { (10., 16.) };
    p.fill(Box2::new(b.x, b.y, b.w, 1.), 0., c.line);
    let labels = if p.zh {
        ["↑ ↓  选择", "↵  打开", "Esc  关闭"]
    } else {
        ["↑ ↓  Navigate", "↵  Open", "Esc  Dismiss"]
    };
    let mut left = b.x + pad;
    for (i, label) in labels.iter().enumerate() {
        let w = p.measure(label, 11., 500, 500., 34., true).0;
        if i == 2 {
            left = b.x + b.w - pad - w;
        }
        p.text(
            Box2::new(left, b.y + 1., w + 1., 34.),
            label,
            11.,
            500,
            c.muted,
            34.,
            true,
        );
        left += w + gap;
    }
}

fn row(p: &mut Paint<'_>, item: &Value, b: Box2) {
    let c = p.colors;
    let key = item["action"].as_str().unwrap_or_default();
    p.anchor(key, b.y);
    if !p.visible(b) {
        return;
    }
    let active = item["active"] == true;
    if active {
        p.fill(b, 8., if p.light { c.surface } else { rgb(0x0b0e14) });
        border(p, b, 8., c.hard);
        p.clip(b, 8.);
        comet(p, b);
        p.pop();
        p.text(
            Box2::new(b.x + b.w - 45., b.y, 36., ROW),
            "Enter",
            11.,
            500,
            c.text,
            ROW,
            true,
        );
    }
    let glyph = item["icon"].as_str().unwrap_or("grid");
    p.icon(Box2::new(b.x + 12., b.y + 11., 16., 16.), glyph, c.accent);
    let label = item["text"].as_str().unwrap_or_default();
    let available = (b.w - if active { 91. } else { 49. }).max(1.);
    let area = Box2::new(b.x + 37., b.y, available, ROW);
    p.clip(area, 0.);
    if p.width(label, 14., 400) > available {
        let suffix = p.width("…", 14., 400);
        let cuts: Vec<_> = label.char_indices().map(|(i, _)| i).collect();
        let fit =
            cuts.partition_point(|cut| p.width(&label[..*cut], 14., 400) + suffix <= available);
        let end = cuts[fit.saturating_sub(1)];
        p.text(
            Box2 { w: 10000., ..area },
            &format!("{}…", &label[..end]),
            14.,
            400,
            c.ink,
            ROW,
            false,
        );
    } else {
        p.text(
            Box2 { w: 10000., ..area },
            label,
            14.,
            400,
            c.ink,
            ROW,
            false,
        );
    }
    p.pop();
    p.hit(b, key);
}

fn track(b: Box2) -> Option<BezierPath> {
    let (x, y, w, h) = (b.x + 0.75, b.y + 0.75, b.w - 1.5, b.h - 1.5);
    let r = 7.25;
    let k = r * 0.552_284_749_830_793_6;
    let at = |dx, dy| Point::new(x + dx, y + dy);
    BezierPath::new(vec![
        MoveTo(at(r, 0.)),
        LineTo(at(w - r, 0.)),
        CubicTo(at(w - r + k, 0.), at(w, r - k), at(w, r)),
        LineTo(at(w, h - r)),
        CubicTo(at(w, h - r + k), at(w - r + k, h), at(w - r, h)),
        LineTo(at(r, h)),
        CubicTo(at(r - k, h), at(0., h - r + k), at(0., h - r)),
        LineTo(at(0., r)),
        CubicTo(at(0., r - k), at(r - k, 0.), at(r, 0.)),
        Close,
    ])
    .ok()
}

// Normalized arc-length intervals mirror the Web SVG. The profile follows
// luminous/comet/optics.rs, tapering indigo into a cyan wake and a narrow tip.
fn comet(p: &mut Paint<'_>, b: Box2) {
    let Some(path) = track(b) else {
        return;
    };
    let reduced = p.data["reduced"] == true;
    p.animate |= !reduced;
    let phase = if reduced {
        0.08
    } else {
        (p.time / 4.6 + 0.08).rem_euclid(1.)
    };
    let (tail, wake, peak) = if p.light {
        (0x6958dc_u32, 0x1676ba_u32, 0x4332c2_u32)
    } else {
        (0x7668ff, 0x56dcff, 0xffffff)
    };
    let mut band = |start, end, width, color: u32, gain: f64| {
        let [_, r, g, b] = color.to_be_bytes();
        let style = StrokeStyle::new(width)
            .with_trim(0., (end - start) / 1000.)
            .with_trim_offset(phase + start / 1000.);
        p.primitive(Primitive::StrokePath(
            path.clone(),
            style,
            Brush::Solid(Ink::from_rgba8(r, g, b, (gain * 255.).round() as u8)),
        ));
    };
    for (width, alpha) in [(10., 0.025), (6., 0.05), (3., 0.10)] {
        band(-32., 6., width, wake, alpha);
    }
    for i in 0..16 {
        let u = f64::from(i) / 16.;
        let v = f64::from(i + 1) / 16.;
        let start = -175. * (1. - u).powi(2);
        let end = -175. * (1. - v).powi(2);
        let color = if start < -70. {
            tail
        } else if start < -4. {
            wake
        } else {
            peak
        };
        band(start, end + 0.5, 1.45, color, v * v);
    }
    band(0., 2.5, 1.45, peak, 1.);
    band(2.5, 5.5, 1.45, wake, 0.38);
}

// Match the system search cancel mark inside the larger pointer target.
fn clear_icon(p: &mut Paint<'_>, area: Box2) {
    let x = area.x + 10.;
    let y = (area.y + 9.).round();
    let at = |dx, dy| Point::new(x + dx, y + dy);
    let Ok(path) = BezierPath::new(vec![
        MoveTo(at(-3.5, -3.5)),
        LineTo(at(3.5, 3.5)),
        MoveTo(at(3.5, -3.5)),
        LineTo(at(-3.5, 3.5)),
    ]) else {
        return;
    };
    let ink = if p.light {
        Brush::LinearGradient(
            at(0., -5.),
            at(0., 5.),
            vec![
                ColorStop {
                    position: 0.,
                    color: rgb(0x497bbd),
                },
                ColorStop {
                    position: 1.,
                    color: rgb(0x214073),
                },
            ],
        )
    } else {
        Brush::Solid(rgb(0xffffff))
    };
    p.primitive(Primitive::StrokePath(path, StrokeStyle::round(2.45), ink));
}

fn editor(p: &mut Paint<'_>, v: &Value, input: Box2) {
    let c = p.colors;
    let query = v["value"].as_str().unwrap_or_default();
    let label = if query.is_empty() {
        v["hint"].as_str().unwrap_or_default()
    } else {
        query
    };
    let input = if query.is_empty() {
        input
    } else {
        let clear = Box2::new(input.x + input.w - 18., input.y + 3., 18., 18.);
        clear_icon(p, clear);
        p.hit(clear, "query-clear");
        Box2 {
            w: (input.w - 22.).max(1.),
            ..input
        }
    };
    p.clip(input, 0.);
    let before = p.width(v["before"].as_str().unwrap_or(query), 15., 400);
    let cw = p.width(v["through"].as_str().unwrap_or(query), 15., 400);
    let dx = (cw - input.w + 3.).max(0.);
    if cw > before {
        p.fill(
            Box2::new(input.x + before - dx, input.y + 1., cw - before, 22.),
            2.,
            c.tint,
        );
    }
    p.text(
        Box2::new(input.x - dx, input.y, 10000., 24.),
        label,
        15.,
        400,
        if query.is_empty() { c.muted } else { c.ink },
        24.,
        false,
    );
    if cw == before && p.data["focus"] == "query" {
        p.fill(
            Box2::new(input.x + cw - dx, input.y + 2., 1., 20.),
            0.,
            c.ink,
        );
    }
    p.pop();
}
