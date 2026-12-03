//! Linear-light mask compensation against the raw hinted outline of a pinned font.

use oxiview_base::{Affine, Color, Point};
use oxiview_text::{GlyphDraw, TextStyle, TextSystem};
use swash::{
    FontRef,
    scale::{Render, ScaleContext, Source},
    zeno::{Format, Vector},
};

const FONT: &[u8] = include_bytes!("fonts/NotoSans.ttf");
type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

fn swash_mask(ppem: f32) -> TestResult<Vec<u8>> {
    let font = FontRef::from_index(FONT, 0).ok_or("invalid Noto Sans fixture")?;
    let glyph = font.charmap().map('e');
    let mut scales = ScaleContext::new();
    let mut scaler = scales.builder(font).size(ppem).hint(true).build();
    let image = Render::new(&[Source::Outline])
        .format(Format::Alpha)
        .offset(Vector::new(0.5, 0.0))
        .render(&mut scaler, glyph)
        .ok_or("fixture has no e outline")?;
    Ok(image.data)
}

fn text_mask(system: &mut TextSystem, ppem: f64, color: Color) -> TestResult<(Vec<u8>, f64)> {
    let style = TextStyle {
        font_size: ppem,
        family: Some("Noto Sans".into()),
        color,
        ..Default::default()
    };
    let layout = system.layout("e", &style, None)?;
    let origin = Point::new(0.5, -layout.first_baseline().ok_or("missing baseline")?);
    let draws = system.glyph_draws(&layout, origin, Affine::IDENTITY)?;
    let [GlyphDraw::Image(glyph)] = draws.as_slice() else {
        return Err("expected a single hinted image".into());
    };
    let alpha = glyph
        .image
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[3])
        .collect();
    Ok((alpha, layout.size().width()))
}

#[test]
fn outline_mask_small_dark_text_gains_partial_coverage_only() -> TestResult<()> {
    let mut system = TextSystem::without_system_fonts();
    system.register_font(FONT.to_vec())?;
    let raw = swash_mask(13.0)?;
    let dark = Color::from_rgba8(0x12, 0x13, 0x16, 255);
    let light = Color::from_rgba8(0xf2, 0xf3, 0xf5, 255);
    let (small_dark, dark_width) = text_mask(&mut system, 13.0, dark)?;
    let (small_light, light_width) = text_mask(&mut system, 13.0, light)?;
    assert_eq!(dark_width, light_width);
    assert_eq!(small_light, raw);
    assert_eq!(small_dark.len(), raw.len());
    let samples = raw.iter().copied().zip(small_dark.iter().copied());
    assert!(
        samples
            .clone()
            .any(|(a, b)| (96..=160).contains(&a) && b >= a + 16)
    );
    for (a, b) in samples {
        if a == 0 || a == 255 {
            assert_eq!(a, b);
        } else {
            assert!(a <= b);
        }
    }
    let (large_dark, _) = text_mask(&mut system, 36.0, dark)?;
    assert_eq!(large_dark, swash_mask(36.0)?);
    Ok(())
}

#[test]
fn outline_mask_translucent_ink_reduces_compensation_before_compositing() -> TestResult<()> {
    let mut system = TextSystem::without_system_fonts();
    system.register_font(FONT.to_vec())?;
    let raw = swash_mask(13.0)?;
    let ink = |opacity| Color::from_rgba8(0x12, 0x13, 0x16, opacity);
    let (opaque, _) = text_mask(&mut system, 13.0, ink(255))?;
    let (translucent, _) = text_mask(&mut system, 13.0, ink(128))?;
    let half_alpha = |a: u8| ((u16::from(a) * 128 + 127) / 255) as u8;
    let samples = raw.iter().zip(&opaque).zip(&translucent);
    assert!(
        samples.clone().any(|((&low, &high), &actual)| {
            half_alpha(low) < actual && actual < half_alpha(high)
        })
    );
    for ((low, high), actual) in samples {
        assert!((half_alpha(*low)..=half_alpha(*high)).contains(actual));
    }
    Ok(())
}
