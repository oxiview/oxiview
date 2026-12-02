//! Exercises gradient edit validation and retained group boundaries through the scene port.

use oxiview_base::{Affine, Color, CornerRadii, Point, Rect};
use oxiview_scene::{
    BlendMode, Brush, ColorStop, EncodedOperation, Error, NodeKind, Primitive, Scene,
};

fn stops(positions: &[f64]) -> Vec<ColorStop> {
    positions
        .iter()
        .map(|&position| ColorStop {
            position,
            color: Color::from_rgba8(100, 200, 255, 128),
        })
        .collect()
}

fn fill(brush: Brush) -> NodeKind {
    NodeKind::Draw(Primitive::Fill(
        Rect::default(),
        CornerRadii::default(),
        brush,
    ))
}

fn radial(start: (Point, f64), end: (Point, f64), positions: &[f64]) -> Brush {
    Brush::RadialGradient {
        start_center: start.0,
        start_radius: start.1,
        end_center: end.0,
        end_radius: end.1,
        stops: stops(positions),
    }
}

fn sweep(center: Point, start_angle: f64, end_angle: f64, positions: &[f64]) -> Brush {
    Brush::SweepGradient {
        center,
        start_angle,
        end_angle,
        stops: stops(positions),
    }
}

#[test]
fn gradients_invalid_geometry_or_stops_reject_replacements_atomically() -> Result<(), Error> {
    let mut scene = Scene::new();
    let center = Point::new(2.5, 4.0);
    let start = (center, 0.0);
    let end = (Point::new(5.0, 4.0), 3.0);
    let ordered = &[0.0, 0.5, 0.5, 1.0];
    let id = scene.insert(None, 0, fill(radial(start, (center, 2.0), ordered)))?;
    scene.replace(id, fill(radial(start, end, ordered)))?;
    scene.replace(id, fill(sweep(center, -0.5, 2.0, ordered)))?;
    let previous = scene.clone();
    for invalid in [f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
        for brush in [
            radial((Point::new(invalid, 0.0), 0.0), end, ordered),
            radial(start, (Point::new(0.0, invalid), 1.0), ordered),
            radial((center, invalid), end, ordered),
            radial(start, (center, invalid), ordered),
            sweep(Point::new(invalid, 0.0), 0.0, 1.0, ordered),
            sweep(center, invalid, 1.0, ordered),
            sweep(center, 0.0, invalid, ordered),
        ] {
            assert_eq!(scene.replace(id, fill(brush)), Err(Error::InvalidGradient));
        }
    }
    for brush in [
        radial((center, -0.1), end, ordered),
        radial(start, (center, -1.0), ordered),
        sweep(center, 1.0, 1.0, ordered),
        sweep(center, 2.0, 1.0, ordered),
    ] {
        assert_eq!(scene.replace(id, fill(brush)), Err(Error::InvalidGradient));
    }
    for positions in [
        &[][..],
        &[1.0],
        &[1.0, 0.0],
        &[0.0, f64::NAN],
        &[-0.1, 1.0],
        &[0.0, 1.1],
    ] {
        for brush in [
            radial(start, end, positions),
            sweep(center, 0.0, 1.0, positions),
        ] {
            assert_eq!(
                scene.insert(None, 1, fill(brush)),
                Err(Error::InvalidGradient)
            );
        }
    }
    assert_eq!(scene, previous);
    Ok(())
}

#[test]
fn radial_identical_circles_resolve_to_the_final_stop_at_zero() -> Result<(), Error> {
    let circle = (Point::new(4.0, 8.0), 2.0);
    let expected = Color::from_rgba8(11, 13, 17, 1);
    let mut brush = radial(circle, circle, &[0.0, 0.0, 1.0]);
    if let Brush::RadialGradient { stops, .. } = &mut brush {
        stops[1].color = expected;
    }
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, fill(brush))?;
    let encoded = scene.encode(root)?;
    assert!(
        matches!(encoded.operations().next(), Some(EncodedOperation::Draw {
        primitive: Primitive::Fill(_, _, Brush::Solid(color)), ..
    }) if *color == expected)
    );
    Ok(())
}

#[test]
fn composites_nested_blends_encode_one_balanced_layer_per_non_normal_group() -> Result<(), Error> {
    let composite = |blend_mode, opacity| NodeKind::Composite {
        transform: Affine::IDENTITY,
        opacity,
        blend_mode,
    };
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, composite(BlendMode::default(), 1.0))?;
    assert!(!scene.encode(root)?.has_blend_modes());
    let multiply = scene.insert(Some(root), 0, composite(BlendMode::Multiply, 0.75))?;
    scene.insert(Some(multiply), 0, composite(BlendMode::Screen, 1.0))?;
    scene.insert(Some(root), 1, composite(BlendMode::Normal, 0.5))?;
    let encoded = scene.encode(root)?;
    assert!(encoded.has_blend_modes());
    assert_eq!(
        encoded.operations().nth(1),
        Some(EncodedOperation::BeginLayer {
            opacity: 1.0,
            blend_mode: BlendMode::Screen,
        })
    );
    assert_eq!(
        encoded.operations().collect::<Vec<_>>(),
        [
            EncodedOperation::BeginLayer {
                blend_mode: BlendMode::Multiply,
                opacity: 0.75
            },
            EncodedOperation::BeginLayer {
                blend_mode: BlendMode::Screen,
                opacity: 1.0
            },
            EncodedOperation::EndLayer,
            EncodedOperation::EndLayer,
            EncodedOperation::BeginLayer {
                opacity: 0.5,
                blend_mode: BlendMode::Normal
            },
            EncodedOperation::EndLayer,
        ]
    );
    Ok(())
}
