//! The same button, label, position and backdrop in independent interaction states.
use super::canvas::{Canvas, Result, different_pixels, pixel};
use oxiview::{
    Button, Point, Rect, RgbaImage,
    desktop::{KeyCode, PointerButton},
    image,
    style::AppearanceMode,
};
use oxiview_testing::{assert_region_min_contrast, sample_region_contrast, wcag_contrast_ratio};

#[derive(Clone, Copy, Debug)]
enum State {
    Default,
    Hovered,
    Pressed,
    Focused,
    Disabled,
    Accent,
    Loading,
}

pub(super) fn mount(sheet: &mut Canvas) -> Result {
    let mut frames = Vec::new();
    let states = [
        State::Default,
        State::Hovered,
        State::Pressed,
        State::Focused,
        State::Disabled,
        State::Accent,
        State::Loading,
    ];
    for (i, state) in states.into_iter().enumerate() {
        let frame = render(sheet.mode, state)?;
        for (other, prior) in &frames {
            let changes = different_pixels(prior, &frame, 8..144, 6..46);
            assert!(
                changes >= 12,
                "{:?} {state:?} vs {other:?}: only {changes} changed button pixels",
                sheet.mode
            );
        }
        let x = 20 + 174 * u32::try_from(i)?;
        sheet.caption(x + 8, 42, 156, &format!("{state:?}"))?;
        sheet.place(x, 63, 152, 52, image(frame.clone()).build())?;
        frames.push((state, frame));
    }
    Ok(())
}

fn render(mode: AppearanceMode, state: State) -> Result<RgbaImage> {
    let mut c = Canvas::new(mode, 152, 52)?;
    let button = Button::default();
    let view = match state {
        State::Accent => button.primary_view("Apply", Default::default(), || {}),
        _ => button.view("Apply", Default::default(), || {}),
    };
    let id = c.place(8, 10, 136, 32, view)?;
    c.flush()?;
    assert_eq!(c.tree.bounds(id)?, Rect::new(8., 10., 144., 42.));
    let center = Point::new(76., 26.);
    match state {
        State::Hovered => c.hover(center)?,
        State::Pressed => {
            c.hover(center)?;
            c.press(center, PointerButton::Primary)?;
        }
        State::Focused => {
            c.key(KeyCode::Tab)?;
            assert_eq!(c.tree.focused_node(), Some(id));
        }
        State::Disabled => button.set_enabled(&mut c.tree, false)?,
        State::Loading => button.set_loading(&mut c.tree, true)?,
        _ => {}
    }
    let frame = c.render()?;
    match state {
        State::Accent | State::Default => {
            let accent = matches!(state, State::Accent);
            // The interior contains only the glyphs and their backdrop, away from chrome.
            text_contrast(
                &frame,
                Rect::new(46., 14., 106., 38.),
                if accent { 4.5 } else { 12. },
                accent || mode == AppearanceMode::Dark,
            )?;
            let palette = c.tree.linear_palette();
            assert_eq!(
                pixel(&frame, 22, 25),
                if accent {
                    palette.accent
                } else {
                    palette.elevated
                }
            );
        }
        State::Hovered => assert_eq!(pixel(&frame, 22, 25), c.tree.linear_palette().container),
        State::Pressed => assert_eq!(
            pixel(&frame, 22, 25),
            c.tree.linear_palette().container_high
        ),
        State::Focused => assert_eq!(pixel(&frame, 76, 7), c.tree.linear_palette().focus_ring),
        State::Loading => {
            // Isolate the arc from the adjacent label; a shifted label alone cannot pass.
            assert_region_min_contrast(&frame, Rect::new(48., 19., 63., 33.), 1.7)?;
        }
        State::Disabled => {
            // The center of the straight top border remains discernible after group opacity.
            let ratio = wcag_contrast_ratio(pixel(&frame, 76, 10), pixel(&frame, 76, 7));
            assert!(ratio >= 1.08, "{mode:?} disabled outline: {ratio}");
        }
    }
    assert_eq!(c.tree.bounds(id)?, Rect::new(8., 10., 144., 42.));
    Ok(frame)
}

pub(super) fn text_contrast(frame: &RgbaImage, rect: Rect, wcag: f64, light_ink: bool) -> Result {
    assert_region_min_contrast(frame, rect, wcag)?;
    let pair = sample_region_contrast(frame, rect)?;
    let lc = if light_ink {
        -pair.apca_lc
    } else {
        pair.apca_lc
    };
    assert!(
        lc >= 60.,
        "expected signed text contrast of at least Lc 60 in {rect:?}: {pair:?}"
    );
    Ok(())
}
