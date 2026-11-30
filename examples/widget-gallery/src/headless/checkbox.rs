use super::*;
use oxiview::desktop::PhysicalSize;
use oxiview::headless::{PixelSize, render_headless_scene};
use oxiview::style::linear::{LinearMetrics, TypeRole};
use oxiview::{Color, Rect};

fn center_y(rect: Rect) -> f64 {
    rect.origin().y() + rect.size().height() / 2.
}

#[test]
fn checkbox_indicator_aligns_with_label_ink() -> Result {
    checkbox_indicator_alignment(true)
}

#[cfg(target_os = "macos")]
#[test]
fn checkbox_indicator_aligns_with_native_label_ink() -> Result {
    checkbox_indicator_alignment(false)
}

fn checkbox_indicator_alignment(deterministic: bool) -> Result {
    let mut window = crate::open(deterministic)?;
    let face = window
        .host()
        .controls
        .numbers
        .node()
        .ok_or("Missing checkbox")?;
    let &[mark, label] = window.tree().children(face)? else {
        return Err("Missing checkbox indicator and label".into());
    };
    let labels = [
        "Show row numbers",
        "SHOW ROW NUMBERS",
        "Apply glyph grouping",
    ];
    for appearance in 0..2 {
        crate::select_appearance(&mut window, appearance)?;
        for (scale, source) in [1, 2]
            .into_iter()
            .flat_map(|scale| labels.map(|s| (scale, s)))
        {
            window.tree_mut().set_text(label, source)?;
            let size = PhysicalSize {
                width: view::WIDTH * scale,
                height: view::HEIGHT * scale,
            };
            let scale = f64::from(scale);
            let frame = oxiview::window::Application::paint(
                &mut window,
                timing(Duration::ZERO),
                size,
                scale,
            )?;
            let tree = window.tree();
            let face_box = tree.bounds(face)?;
            let mark = tree.bounds(mark)?;
            let label_box = tree.bounds(label)?;
            assert_eq!(face_box.size().height(), LinearMetrics::COMPACT_ROW_MIN);
            assert_eq!(tree.text_source(label)?, source);
            assert!(
                (tree.text_size(label)?.height() - TypeRole::LabelLg.metrics().line_height).abs()
                    < 0.01
            );
            assert!((center_y(label_box) - center_y(face_box)).abs() < 0.01);
            assert!((center_y(mark) - center_y(face_box)).abs() < 0.01);
            assert_eq!(mark.size().width(), LinearMetrics::ICON_SM);
            assert_eq!(mark.size().height(), LinearMetrics::ICON_SM);
            assert_eq!(
                mark.edges()[0] - face_box.edges()[0],
                LinearMetrics::SPACE_2
            );
            assert_eq!(
                label_box.edges()[0] - mark.edges()[2],
                LinearMetrics::SPACE_1
            );

            let pixels = render_headless_scene(
                &frame,
                PixelSize {
                    width: size.width,
                    height: size.height,
                },
            )?;
            let pixel = |x, y| {
                let i = (y * size.width as usize + x) * 4;
                &pixels.pixels()[i..i + 4]
            };
            let linear_red = |x, y| {
                let rgba = pixel(x, y);
                Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]).to_linear()[0]
            };
            let [_, top, _, bottom] = face_box.edges();
            let pixel_rows = (top * scale).floor() as usize..(bottom * scale).ceil() as usize;
            let mark_x = ((mark.origin().x() + mark.size().width() / 2.) * scale) as usize;
            let palette = tree.linear_palette();
            let accent = palette
                .accent
                .to_srgb()
                .map(|channel| (channel * 255.).round() as u8);
            let mut mark_rows = pixel_rows.clone().filter(|&y| pixel(mark_x, y) == accent);
            let first = mark_rows.next().ok_or("Missing rasterized indicator")?;
            let last = mark_rows
                .next_back()
                .ok_or("Incomplete rasterized indicator")?;
            let background = palette.elevated.to_linear()[0];
            let edge_coverage = |y| {
                let fill = palette.accent.to_linear()[0];
                f64::from(
                    ((linear_red(mark_x, y) - background) / (fill - background)).clamp(0., 1.),
                )
            };
            // The middle column has straight top and bottom edges. Include the
            // partial pixels beside the solid span to recover subpixel placement.
            let mark_center = ((first + last + 1) as f64 - edge_coverage(first - 1)
                + edge_coverage(last + 1))
                / (2. * scale);

            // Weight each raster row by glyph coverage, including descenders.
            let foreground = palette.text_primary.to_linear()[0];
            let x0 = (label_box.origin().x() * scale).floor() as usize;
            let x1 = (label_box.edges()[2] * scale).ceil() as usize;
            let mut ink = 0.;
            let mut moment = 0.;
            for y in pixel_rows {
                for x in x0..x1 {
                    let red = linear_red(x, y);
                    let coverage =
                        f64::from(((red - background) / (foreground - background)).max(0.));
                    ink += coverage;
                    moment += (y as f64 + 0.5) / scale * coverage;
                }
            }
            let mode = tree.appearance_mode();
            assert!(ink > 0., "{mode:?} {scale}x {source:?} has no label ink");
            let ink_center = moment / ink;
            let offset = ink_center - mark_center;
            let mark_offset = mark_center - center_y(face_box);
            assert!(
                mark_offset.abs() <= 0.01,
                "{mode:?} {scale}x {source:?} indicator moved {mark_offset:+.3} pt from the row center"
            );
            assert!(
                offset.abs() * scale <= 0.51,
                "{mode:?} {scale}x {source:?} ink {ink_center:.3}, indicator {mark_center:.3}, offset {offset:+.3} pt"
            );
        }
    }
    Ok(())
}

#[test]
fn checkbox_face_activates_from_indicator_label_gap_and_padding() -> Result {
    let mut replay = Replay::new()?;
    let face = replay
        .window
        .host()
        .controls
        .numbers
        .node()
        .ok_or("Missing checkbox")?;
    let &[mark, label] = replay.window.tree().children(face)? else {
        return Err("Missing checkbox indicator and label".into());
    };
    let row = replay
        .window
        .tree()
        .parent(face)?
        .ok_or("Missing Choice row")?;
    let [left, top, right, bottom] = replay.window.tree().bounds(face)?.edges();
    let [row_left, _, row_right, _] = replay.window.tree().bounds(row)?.edges();
    assert!((left - row_left).abs() < 0.01 && (right - row_right).abs() < 0.01);
    let mark_right = replay.window.tree().bounds(mark)?.edges()[2];
    let [label_left, _, label_right, _] = replay.window.tree().bounds(label)?.edges();
    let mid_y = (top + bottom) / 2.;
    let mid_x = (left + right) / 2.;
    let far_right = Point::new(right - 1., mid_y);
    let outside = Point::new(right + 0.25, mid_y);
    assert!(far_right.x() > label_right + LinearMetrics::SPACE_2);
    for position in [
        replay.center(mark)?,
        replay.center(label)?,
        Point::new((mark_right + label_left) / 2., mid_y),
        Point::new(left + 1., mid_y),
        far_right,
        Point::new(mid_x, top + 1.),
        Point::new(mid_x, bottom - 1.),
        outside,
    ] {
        let inside = position != outside;
        assert_eq!(
            replay.window.tree().hit_test(position)? == Some(face),
            inside,
            "{position:?}"
        );
        let next = replay.window.host().numbered() ^ inside;
        for pressed in [true, false] {
            replay.send(|timestamp| WindowEvent::PointerButton {
                position,
                button: PointerButton::Primary,
                pressed,
                timestamp,
            })?;
        }
        assert_eq!(replay.window.host().numbered(), next);
        assert_eq!(replay.checked(face)?, Some(CheckedState::from(next)));
        let row = replay
            .window
            .host()
            .records
            .row_node(1)
            .ok_or("Missing first record")?;
        assert_eq!(
            replay.window.tree().children(row)?.len(),
            1 + usize::from(next)
        );
    }
    Ok(())
}
