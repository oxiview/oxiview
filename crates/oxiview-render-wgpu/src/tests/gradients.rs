//! Check dark fades against linear-light compositing on the vector path.
use super::*;

fn ink(alpha: f32) -> Color {
    let [r, g, b, _] = Color::from_rgba8(17, 27, 35, 255).to_srgb();
    Color::from_srgb([r, g, b, alpha])
}

fn stop(position: f64, alpha: f32) -> ColorStop {
    ColorStop {
        position,
        color: ink(alpha),
    }
}

#[test]
fn dark_linear_fades_over_an_image_preserve_color_across_ramp_steps() -> TestResult {
    let mut scene = Scene::new();
    let rect = Rect::new(0., 0., 1440., 628.);
    // A constant patch of sky forces the same vector route as a full photograph.
    let sky = RgbaImage::new(
        PixelSize {
            width: 1,
            height: 1,
        },
        vec![8, 20, 30, 255],
    )?;
    let root = scene.insert(None, 0, NodeKind::Draw(Primitive::Image(rect, sky)))?;
    let vertical = Brush::LinearGradient(
        Point::new(0., 0.),
        Point::new(0., 628.),
        vec![stop(0., 1.), stop(0.27, 0.), stop(0.83, 0.), stop(1., 1.)],
    );
    let horizontal = Brush::LinearGradient(
        Point::new(0., 0.),
        Point::new(1440., 0.),
        vec![stop(0.17, 1.), stop(0.43, 0.48), stop(0.58, 0.)],
    );
    for (index, brush) in [vertical, horizontal].into_iter().enumerate() {
        scene.insert(
            Some(root),
            index,
            NodeKind::Draw(Primitive::Fill(rect, CornerRadii::default(), brush)),
        )?;
    }
    let image = RenderContext::new()?.render(
        &scene,
        root,
        PixelSize {
            width: 1440,
            height: 129,
        },
    )?;
    let base = Color::from_rgba8(8, 20, 30, 255).to_linear();
    let tint = ink(1.).to_linear();
    // Sample between the last two horizontal stops, including the red/blue
    // rounding transition at x=677/678 in the old premultiplied ramp.
    for x in 620..835 {
        let alpha_x = 0.48 * (0.58 - (x as f32 + 0.5) / 1440.) / 0.15;
        let transmission = (1. - alpha_x) * (128.5 / (628. * 0.27));
        let expected = Color::from_linear(std::array::from_fn(|i| {
            tint[i] + (base[i] - tint[i]) * transmission
        }))
        .to_srgb()
        .map(|c| (255. * c).round() as u8);
        let actual = pixel(&image, x, 128);
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
            "x={x}: {actual:?} vs {expected:?}"
        );
    }
    Ok(())
}

#[test]
fn dark_radial_fade_over_its_own_color_is_uniform() -> TestResult {
    let mut scene = Scene::new();
    let rect = Rect::new(0., 0., 65., 64.);
    let root = scene.insert(None, 0, fill(rect, ink(1.)))?;
    let center = Point::new(32.5, 32.5);
    let brush = Brush::RadialGradient {
        start_center: center,
        start_radius: 0.,
        end_center: center,
        end_radius: 32.,
        stops: vec![stop(0., 1.), stop(1., 0.)],
    };
    scene.insert(
        Some(root),
        0,
        NodeKind::Draw(Primitive::Fill(rect, CornerRadii::default(), brush)),
    )?;
    let image = RenderContext::new()?.render(&scene, root, SIZE)?;
    for rgba in image.pixels().as_chunks::<4>().0 {
        assert!(
            rgba.iter()
                .zip([17, 27, 35, 255])
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "{rgba:?}"
        );
    }
    Ok(())
}

#[test]
fn clipped_sweep_stroke_preserves_color_in_a_translated_layer() -> TestResult {
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Transform(Affine::new([1., 0., 0., 1., 11., 9.])),
    )?;
    let clip = scene.insert(
        Some(root),
        0,
        NodeKind::Clip(Clip::Rect(Rect::new(0., 0., 38., 44.))),
    )?;
    let layer = scene.insert(
        Some(clip),
        0,
        NodeKind::Layer(oxiview_scene::LayerId::allocate()),
    )?;
    let brush = Brush::SweepGradient {
        center: Point::new(22., 22.),
        start_angle: 0.,
        end_angle: std::f64::consts::TAU,
        stops: vec![stop(0., 1.), stop(1., 0.)],
    };
    scene.insert(
        Some(layer),
        0,
        NodeKind::Draw(Primitive::Stroke(
            Rect::new(4., 4., 40., 40.),
            CornerRadii::default(),
            4.,
            brush,
        )),
    )?;
    let context = RenderContext::new()?;
    for _ in 0..2 {
        let image = context.render(&scene, root, SIZE)?;
        let rgba = pixel(&image, 15, 31);
        assert!(
            rgba[..3]
                .iter()
                .zip([17, 27, 35])
                .all(|(a, b)| a.abs_diff(b) <= 1),
            "{rgba:?}"
        );
        assert!(rgba[3].abs_diff(128) <= 3, "{rgba:?}");
        assert_eq!(pixel(&image, 51, 31), [0; 4]);
        assert_eq!(pixel(&image, 33, 31), [0; 4]);
    }
    Ok(())
}
