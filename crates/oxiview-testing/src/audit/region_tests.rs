use super::*;
use crate::RgbaImage;
use oxiview_base::PixelSize;

const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: [u8; 4] = [255; 4];
const GRAY: [u8; 4] = [127, 127, 127, 255];

#[test]
fn region_two_luminance_extremes_reports_maximum_against_modal_background() {
    let image = RgbaImage::new(5, 1, [WHITE, GRAY, BLACK, GRAY, GRAY].concat()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 5.0, 1.0);
    let sample = sample_region_contrast(&image, bounds).unwrap();
    assert_eq!(sample.background, Color::from_rgba8(127, 127, 127, 255));
    assert_eq!(sample.foreground, Color::from_rgba8(0, 0, 0, 255));
    assert!((sample.max_ratio - 5.2446).abs() < 0.001);
    assert_eq!(
        sample.apca_lc,
        apca_contrast_lc(sample.foreground, sample.background)
    );
    assert_region_min_contrast(&image, bounds, sample.max_ratio).unwrap();
}

#[test]
fn region_fractional_crop_detects_low_contrast_inside_renderer_image() {
    let muted = [211, 211, 211, 255];
    let size = PixelSize {
        width: 4,
        height: 3,
    };
    let pixels = [
        BLACK, BLACK, BLACK, BLACK, BLACK, WHITE, WHITE, BLACK, BLACK, muted, WHITE, BLACK,
    ];
    let image = oxiview_base::RgbaImage::new(size, pixels.concat()).unwrap();
    let bounds = Rect::new(1.5, 1.1, 2.5, 3.0);
    let sample = sample_region_contrast(&image, bounds).unwrap();
    assert!((sample.max_ratio - 1.49699).abs() < 0.0001);
    assert!(matches!(
        assert_region_min_contrast(&image, bounds, 4.5),
        Err(AuditError::InsufficientContrast { min_ratio: 4.5, max_ratio })
            if max_ratio == sample.max_ratio
    ));
    assert_region_min_contrast(&image, Rect::new(0.0, 0.0, 4.0, 3.0), 21.0).unwrap();
}

#[test]
fn region_uniform_or_transparent_pixels_cannot_create_contrast() {
    let pixels = [[0, 0, 0, 0], [255, 0, 255, 0], WHITE];
    let image = RgbaImage::new(3, 1, pixels.concat()).unwrap();
    let bounds = Rect::new(0.0, 0.0, 3.0, 1.0);
    let sample = sample_region_contrast(&image, bounds).unwrap();
    assert_eq!(sample.max_ratio, 1.0);
    assert_eq!(sample.apca_lc, 0.0);
    assert_eq!(sample.background, Color::from_rgba8(255, 255, 255, 255));
    assert_region_min_contrast(&image, bounds, 1.0).unwrap();
}

#[test]
fn region_translucent_pixel_is_displayed_on_its_own_canvas() {
    let pixels = [BLACK, [0, 0, 0, 128], BLACK];
    let image = RgbaImage::new(3, 1, pixels.concat()).unwrap();
    let sample = sample_region_contrast(&image, Rect::new(0.0, 0.0, 3.0, 1.0)).unwrap();
    assert_eq!(sample.foreground, Color::from_rgba8(187, 187, 187, 255));
    assert!(sample.apca_lc < 0.0);
}

#[test]
fn region_modal_tie_selects_the_first_background_in_drawn_pixels() {
    let image = RgbaImage::new(4, 1, [BLACK, WHITE, WHITE, BLACK].concat()).unwrap();
    let sample = sample_region_contrast(&image, Rect::new(0.0, 0.0, 4.0, 1.0)).unwrap();
    assert_eq!(sample.background, Color::from_rgba8(0, 0, 0, 255));
    assert_eq!(sample.max_ratio, 21.0);
    assert!(sample.apca_lc < 0.0);
}

#[test]
fn region_invalid_selection_or_threshold_returns_a_structured_error() {
    let image = RgbaImage::new(1, 1, WHITE.to_vec()).unwrap();
    for bounds in [
        Rect::new(-0.1, 0.0, 1.0, 1.0),
        Rect::new(0.0, 0.0, 1.1, 1.0),
        Rect::new(0.0, 0.0, 1.0, f64::NAN),
        Rect::new(0.0, f64::NEG_INFINITY, 1.0, 1.0),
        Rect::new(0.2, 0.0, 0.2, 1.0),
        Rect::new(0.0, 0.5, 1.0, 0.1),
    ] {
        assert!(matches!(
            sample_region_contrast(&image, bounds),
            Err(AuditError::InvalidBounds { .. })
        ));
    }
    for threshold in [0.99, 21.01, f64::NAN, f64::INFINITY] {
        assert!(matches!(
            assert_region_min_contrast(&image, Rect::new(0.0, 0.0, 1.0, 1.0), threshold),
            Err(AuditError::InvalidMinRatio { .. })
        ));
    }
}
