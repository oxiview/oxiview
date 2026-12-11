//! Scale-independent component schematics on a shared drawing grid.
use crate::{
    art::{Drawing, alpha, artwork, centered},
    catalog::Kind,
    ui::*,
};
use oxiview::{
    Signal,
    window::{Brush, StrokeStyle},
};

pub(crate) fn thumbnail(k: Kind, dark: Signal<usize>) -> Ui {
    Ok(centered()
        .h(124.)
        .theme_type("sample")
        .child(artwork(dark, [190., 106.], move |d| draw(d, k))?))
}
fn draw(d: &mut Drawing, k: Kind) -> Ui<()> {
    let p = d.p;
    for x in (9..190).step_by(12) {
        for y in (5..106).step_by(12) {
            d.dot(
                f64::from(x),
                f64::from(y),
                0.75,
                alpha(p.border_strong, 0.38),
            );
        }
    }
    match k {
        Kind::Button => button_sample(d),
        Kind::Icon => icon_sample(d)?,
        Kind::Typography => typography_sample(d)?,
        Kind::Flex => flex_sample(d)?,
        Kind::Split => split_sample(d)?,
        Kind::Scroll => scroll_sample(d),
        Kind::Segments => segments_sample(d),
        Kind::Tabs => tabs_sample(d),
        Kind::Palette => palette_sample(d),
        Kind::Radio => {
            for i in 0..3 {
                let y = 24. + f64::from(i) * 24.;
                d.dot(40., y, 7., p.border_strong);
                d.dot(40., y, 4., if i == 1 { p.accent } else { p.base });
                lines(d, 58., y - 2., 72., 1);
            }
        }
        Kind::Tree => {
            for (i, x) in [22., 42., 62., 42.].into_iter().enumerate() {
                let y = 19. + i as f64 * 21.;
                d.fill([x, y, 11., 9.], 2., p.accent);
                lines(d, x + 18., y + 3., 58., 1);
            }
        }
        Kind::TextArea => {
            d.window([15., 12., 160., 82.]);
            lines(d, 27., 44., 112., 3);
        }
        Kind::NumberInput => {
            d.outline([20., 34., 148., 36.], 5., p.border_strong);
            lines(d, 66., 51., 48., 1);
            d.fill([32., 51., 12., 2.], 1., p.accent);
            d.fill([143., 51., 12., 2.], 1., p.accent);
            d.fill([148., 46., 2., 12.], 1., p.accent);
        }
        Kind::Field => field_sample(d)?,
        Kind::Toggle => toggle_sample(d)?,
        Kind::Select => select_sample(d)?,
        Kind::Slider => slider_sample(d),
        Kind::Chip => chip_sample(d),
        Kind::Image => image_sample(d)?,
        Kind::Virtual => virtual_sample(d),
        Kind::Menu => menu_sample(d),
        Kind::Tooltip => tooltip_sample(d)?,
        Kind::Dialog => dialog_sample(d),
        Kind::Progress => progress_sample(d),
    }
    Ok(())
}

fn button_sample(d: &mut Drawing) {
    let p = d.p;
    for (i, (c, ink, w)) in [
        (p.accent, p.on_accent, 87.),
        (p.elevated, p.accent, 72.),
        (p.error_bg, p.error, 63.),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 32. + i as f64 * 23.;
        let y = 16. + i as f64 * 26.;
        d.fill([x, y, w, 21.], 5., c);
        d.outline([x, y, w, 21.], 5., if i == 1 { p.accent } else { c });
        d.fill([x + 12., y + 9., w - 24., 3.], 1.5, ink);
    }
}

fn icon_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    for (i, svg) in [
        "M48 31a12 12 0 1 0 0.01 0 M56 52l11 11",
        "M82 49l8 8 18-20",
        "M137 34q2 11 13 14-11 2-13 15-2-12-13-15 11-2 13-14z",
    ]
    .iter()
    .enumerate()
    {
        d.fill(
            [21. + i as f64 * 53., 22., 47., 56.],
            7.,
            p.accent_container,
        );
        d.stroke(svg, StrokeStyle::round(2.5), p.accent)?;
    }
    Ok(())
}

fn typography_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.stroke(
        "M24 72h144 M24 30h144",
        StrokeStyle::round(1.).dashed(3., 3.),
        p.border_strong,
    )?;
    d.stroke(
        "M35 70l17-42 17 42 M42 55h20 M88 52q-15-8-16 7 0 16 15 8l1-18v21",
        StrokeStyle::round(4.8),
        p.accent,
    )?;
    lines(d, 106., 38., 51., 3);
    Ok(())
}

fn flex_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    for i in 0..4 {
        let x = 22. + f64::from(i) * 37.;
        d.fill([x, 17., 31., 72.], 3., p.accent_container);
        d.fill(
            [x, 28. + f64::from(i) * 5., 31., 30.],
            3.,
            if i == 1 {
                p.accent
            } else {
                alpha(p.accent, 0.48)
            },
        );
    }
    d.stroke(
        "M14 26h163 M14 72h163",
        StrokeStyle::round(1.).dashed(3., 3.),
        p.accent,
    )?;
    Ok(())
}

fn split_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.fill([20., 20., 150., 67.], 6., p.elevated);
    d.outline([20., 20., 150., 67.], 6., p.border_subtle);
    d.fill([24., 24., 54., 59.], 4., p.accent_container);
    lines(d, 91., 34., 64., 3);
    d.fill([78., 18., 2., 71.], 1., p.accent);
    d.stroke(
        "M62 52h34 M67 47l-5 5 5 5 M91 47l5 5-5 5",
        StrokeStyle::round(2.),
        p.accent,
    )?;
    Ok(())
}

fn scroll_sample(d: &mut Drawing) {
    let p = d.p;
    d.window([29., 7., 132., 93.]);
    lines(d, 42., 35., 89., 5);
    d.fill([149., 31., 4., 56.], 2., p.container);
    d.fill([149., 41., 4., 22.], 2., p.accent);
}

fn segments_sample(d: &mut Drawing) {
    let p = d.p;
    d.fill([15., 34., 160., 37.], 9., p.container);
    d.fill([19., 38., 73., 29.], 6., p.elevated);
    d.fill([35., 50., 41., 4.], 2., p.accent);
    d.fill([109., 50., 44., 4.], 2., p.text_muted);
}

fn tabs_sample(d: &mut Drawing) {
    let p = d.p;
    d.window([17., 14., 156., 78.]);
    for i in 0..3 {
        d.fill(
            [29. + f64::from(i) * 45., 41., 32., 5.],
            2.,
            if i == 0 { p.accent } else { p.border_strong },
        );
    }
    d.fill([24., 53., 44., 2.], 1., p.accent);
    lines(d, 30., 65., 99., 2);
}

fn palette_sample(d: &mut Drawing) {
    let p = d.p;
    d.fill([21., 12., 148., 84.], 8., p.elevated);
    d.outline([21., 12., 148., 84.], 8., p.border_strong);
    d.outline([30., 21., 130., 19.], 4., p.accent);
    d.dot(39., 30., 3., p.accent);
    d.fill([47., 29., 46., 3.], 1., p.border_strong);
    menu_rows(d, 31., 43., 127.);
}

fn field_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.fill([18., 17., 154., 31.], 6., p.elevated);
    d.outline([18., 17., 154., 31.], 6., p.accent);
    d.fill([30., 31., 54., 4.], 2., p.text_secondary);
    d.fill([88., 24., 1.5, 17.], 0., p.accent);
    d.fill([18., 58., 154., 31.], 6., p.elevated);
    d.outline([18., 58., 154., 31.], 6., p.border_strong);
    for i in 0..6 {
        d.dot(33. + f64::from(i) * 11., 73.5, 2.5, p.text_primary);
    }
    d.stroke(
        "M143 73.5q7-6 14 0q-7 6-14 0z",
        StrokeStyle::round(1.4),
        p.accent,
    )?;
    d.dot(150., 73.5, 1.8, p.accent);
    Ok(())
}

fn toggle_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.fill([35., 27., 56., 28.], 14., p.accent);
    d.dot(76., 41., 10., p.on_accent);
    d.fill([103., 31., 20., 20.], 4., p.accent);
    d.stroke("M107 40l4 5 8-9", StrokeStyle::round(2.), p.on_accent)?;
    lines(d, 35., 67., 116., 2);
    Ok(())
}

fn select_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.fill([36., 9., 120., 24.], 4., p.elevated);
    d.outline([36., 9., 120., 24.], 4., p.accent);
    lines(d, 45., 20., 54., 1);
    d.stroke("M140 19l4 4 4-4", StrokeStyle::round(1.5), p.accent)?;
    d.fill([36., 36., 120., 62.], 5., p.elevated);
    menu_rows(d, 40., 40., 112.);
    Ok(())
}

fn slider_sample(d: &mut Drawing) {
    let p = d.p;
    d.fill([20., 50., 149., 6.], 3., p.container_high);
    d.fill([20., 50., 93., 6.], 3., p.accent);
    d.dot(113., 53., 10., p.accent);
    d.dot(113., 53., 7., p.elevated);
    for i in 0..9 {
        d.dot(22. + f64::from(i) * 18., 70., 1.2, p.border_strong);
    }
}

fn chip_sample(d: &mut Drawing) {
    let p = d.p;
    for (i, w) in [65., 71., 80.].into_iter().enumerate() {
        let (x, y) = if i == 2 {
            (55., 61.)
        } else {
            (20. + i as f64 * 74., 28.)
        };
        d.fill(
            [x, y, w, 21.],
            10.,
            if i == 0 {
                p.accent_container
            } else {
                p.container
            },
        );
        d.dot(
            x + 12.,
            y + 10.,
            3.,
            [p.accent, p.warning_border, p.diff_add_accent][i],
        );
        d.fill([x + 22., y + 9., w - 33., 3.], 1.5, p.text_secondary);
    }
}

fn image_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.fill([29., 14., 131., 80.], 7., p.accent_container);
    d.dot(125., 36., 9., p.elevated);
    d.shape("M31 84l38-40 31 29 14-15 43 31H31Z", Brush::Solid(p.accent))?;
    Ok(())
}

fn virtual_sample(d: &mut Drawing) {
    let p = d.p;
    d.window([23., 9., 144., 88.]);
    for i in 0..5 {
        let y = 36. + f64::from(i) * 11.;
        d.fill(
            [29., y - 3., 132., 9.],
            1.,
            if i == 2 { p.accent_container } else { p.base },
        );
        for (x, w) in [(33., 17.), (61., 48.), (123., 28.)] {
            d.fill([x, y, w, 3.], 1., p.border_strong);
        }
    }
}

fn menu_sample(d: &mut Drawing) {
    let p = d.p;
    d.fill([25., 18., 73., 24.], 5., p.accent_container);
    lines(d, 34., 28., 49., 1);
    d.fill([72., 34., 91., 62.], 5., p.elevated);
    d.outline([72., 34., 91., 62.], 5., p.border_subtle);
    menu_rows(d, 76., 40., 81.);
}

fn tooltip_sample(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.fill([39., 16., 112., 29.], 6., p.text_primary);
    d.shape("M89 44h12l-6 7z", Brush::Solid(p.text_primary))?;
    d.fill([53., 29., 82., 3.], 1., p.elevated);
    d.fill([63., 60., 64., 23.], 5., p.accent_container);
    lines(d, 73., 70., 44., 1);
    Ok(())
}

fn dialog_sample(d: &mut Drawing) {
    let p = d.p;
    d.window([13., 8., 164., 90.]);
    d.fill([13., 8., 164., 90.], 6., alpha(p.text_secondary, 0.24));
    d.fill([42., 23., 106., 62.], 6., p.elevated);
    lines(d, 51., 34., 72., 2);
    d.fill([98., 63., 39., 13.], 3., p.accent);
}

fn progress_sample(d: &mut Drawing) {
    let p = d.p;
    d.fill([23., 28., 143., 7.], 3.5, p.container_high);
    d.fill([23., 28., 96., 7.], 3.5, p.accent);
    d.fill([42., 49., 126., 34.], 6., p.elevated);
    d.outline([42., 49., 126., 34.], 6., p.border_subtle);
    d.dot(55., 66., 4., p.diff_add_accent);
    lines(d, 66., 64., 84., 1);
}

fn lines(d: &mut Drawing, x: f64, y: f64, w: f64, n: usize) {
    for i in 0..n {
        d.fill(
            [x, y + i as f64 * 11., w * [1., 0.71, 0.85][i % 3], 3.],
            1.5,
            d.p.border_strong,
        );
    }
}
fn menu_rows(d: &mut Drawing, x: f64, y: f64, w: f64) {
    for i in 0..3 {
        let top = y + f64::from(i) * 16.;
        if i == 0 {
            d.fill([x, top, w, 15.], 3., d.p.accent_container);
        }
        d.dot(x + 9., top + 7., 2.5, d.p.accent);
        lines(d, x + 17., top + 6., w * 0.57, 1);
    }
}
