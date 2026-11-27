use super::*;
use oxiview::Point;
use oxiview::desktop::WindowEvent;

struct HoverSample {
    pixel: [u8; 4],
    animating: bool,
}

fn hover_sample(
    replay: &mut Replay,
    pixel: Point,
    at: u64,
    pointer: Option<Point>,
) -> Result<HoverSample> {
    let timestamp = Duration::from_millis(at);
    let event = if let Some(position) = pointer {
        WindowEvent::PointerMoved {
            position,
            timestamp,
        }
    } else {
        WindowEvent::Frame {
            predicted_presentation_timestamp: timestamp,
            refresh_interval: TICK,
        }
    };
    replay.dispatch(&event)?;
    let size = replay.window.physical_size();
    let frame = replay.paint_at(timestamp, size, 1.)?;
    // Keep the Gallery viewport and scene intact. Rasterize only through the sample pixel.
    let pixels = render_headless_scene(
        &frame,
        PixelSize {
            width: pixel.x() as u32 + 1,
            height: pixel.y() as u32 + 1,
        },
    )?;
    let pixel = pixels
        .pixels()
        .last_chunk::<4>()
        .copied()
        .ok_or("Missing hover pixel")?;
    let tree = &replay.window.tree();
    if let Some(pointer) = pointer {
        assert_eq!(tree.hover_target(), tree.hit_test(pointer)?);
    }
    Ok(HoverSample {
        pixel,
        animating: tree.frame_demand().style_animation,
    })
}

fn assert_color_between(pixel: [u8; 4], from: [u8; 4], to: [u8; 4]) {
    for (value, (start, end)) in pixel.into_iter().zip(from.into_iter().zip(to)) {
        assert!(
            (start.min(end)..=start.max(end)).contains(&value),
            "{pixel:02x?} outside {from:02x?} to {to:02x?}"
        );
    }
}

fn assert_color_ramp(samples: &[HoverSample], from: [u8; 4], to: [u8; 4]) {
    let mut previous = from;
    for sample in samples {
        assert_color_between(sample.pixel, previous, to);
        previous = sample.pixel;
    }
    assert_eq!(previous, to);
}

#[test]
fn hover_backgrounds_follow_one_continuous_ramp() -> Result {
    enum Control {
        InactiveSegment,
        Checkbox,
        ResetButton,
    }

    for (appearance, reduced) in [(0, false), (1, false), (0, true), (1, true)] {
        for control in [
            Control::InactiveSegment,
            Control::Checkbox,
            Control::ResetButton,
        ] {
            let mut replay = Replay::new()?;
            replay.set_appearance(appearance)?;
            replay.dispatch(&WindowEvent::PreferencesChanged {
                preferences: oxiview::desktop::SystemPreferences {
                    reduced_motion: Some(reduced),
                    ..Default::default()
                },
            })?;
            let controls = &replay.window.host().controls;
            let (node, label_index) = match control {
                Control::InactiveSegment => (
                    controls
                        .appearance
                        .node(1 - appearance)
                        .ok_or("Missing inactive segment")?,
                    0,
                ),
                Control::Checkbox => (controls.numbers.node().ok_or("Missing checkbox")?, 1),
                Control::ResetButton => (controls.reset.node().ok_or("Missing Reset button")?, 0),
            };
            replay.assert_visible(node)?;
            let tree = &replay.window.tree();
            let [left, top, _, bottom] = tree.bounds(node)?.edges();
            let label = *tree
                .children(node)?
                .get(label_index)
                .ok_or("Missing control label")?;
            let inside_child = replay.center(label)?;
            let pixel = Point::new(left.floor() + 4., ((top + bottom) / 2.).floor());
            let face = Point::new(pixel.x() + 0.5, pixel.y() + 0.5);
            let outside = Point::new(1., 1.);
            assert_eq!(tree.hit_test(face)?, Some(node));
            assert_eq!(tree.hit_test(inside_child)?, Some(node));
            assert_ne!(tree.hit_test(outside)?, Some(node));

            let mut sample = |at, pointer| hover_sample(&mut replay, pixel, at, pointer);
            let rest = sample(0, None)?.pixel;
            let enter = [
                sample(16, Some(face))?,
                sample(24, None)?,
                sample(32, None)?,
                sample(40, None)?,
                sample(40, Some(inside_child))?,
                sample(56, None)?,
                sample(16 + 79, None)?,
                sample(16 + 80, None)?,
                sample(112, None)?,
            ];
            let hover = enter[8].pixel;
            assert_ne!(rest, hover);
            assert_eq!(enter[3].pixel, enter[4].pixel, "Moving within the face");
            assert_eq!(enter[7].pixel, hover);
            assert!(!enter[7].animating, "Enter should settle at 80 ms");

            let exit = [
                sample(128, Some(outside))?,
                sample(136, None)?,
                sample(168, None)?,
                sample(128 + 79, None)?,
                sample(128 + 80, None)?,
                sample(224, None)?,
            ];
            assert_eq!(exit[4].pixel, rest);
            assert!(!exit[4].animating, "Exit should settle at 80 ms");

            let rapid = [
                sample(240, Some(face))?,
                sample(256, None)?,
                sample(256, Some(outside))?,
                sample(264, None)?,
                sample(272, None)?,
                sample(272, Some(inside_child))?,
                sample(280, None)?,
                sample(272 + 80, None)?,
            ];
            assert_eq!(rapid[7].pixel, hover);
            assert!(!rapid[7].animating, "Re-entry should settle at 80 ms");

            if reduced {
                for (samples, expected) in [
                    (&enter[..], hover),
                    (&exit[..], rest),
                    (&rapid[..2], hover),
                    (&rapid[2..5], rest),
                    (&rapid[5..], hover),
                ] {
                    for sample in samples {
                        assert_eq!(sample.pixel, expected);
                        assert!(!sample.animating);
                    }
                }
            } else {
                assert!(enter[6].animating && exit[3].animating);
                assert_eq!(enter[0].pixel, rest, "Enter before the first frame");
                assert_eq!(exit[0].pixel, hover, "Exit before the first frame");
                for first_frame in [&enter[1], &exit[1]] {
                    assert_ne!(first_frame.pixel, rest);
                    assert_ne!(first_frame.pixel, hover);
                }
                assert_color_ramp(&enter, rest, hover);
                assert_color_ramp(&exit, hover, rest);
                assert_eq!(rapid[1].pixel, rapid[2].pixel, "Rapid exit continuity");
                assert_eq!(rapid[4].pixel, rapid[5].pixel, "Rapid re-entry continuity");
                for sample in rapid {
                    assert_color_between(sample.pixel, rest, hover);
                }
            }
        }
    }
    Ok(())
}
