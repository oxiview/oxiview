//! Exercises intrinsic sizing, content-box fitting, and mask tinting in a mounted scene.

use oxiview_base::{Affine, Color, CornerRadii, PixelSize, Point, Rect, RgbaImage, Size};
use oxiview_core::{ImageFit, UiError, UiTree, image, image_mask};
use oxiview_reactive::{Scope, signal};
use oxiview_scene::{Clip, EncodedNode, Primitive, ResolvedClip};
use oxiview_style::{Alignment, AppearanceMode, Edges, Length, Style, Theme};
use oxiview_window::PaintedScene;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const VIEWPORT: Size = Size::new(240.0, 160.0);

fn source(width: u32, height: u32) -> TestResult<RgbaImage> {
    let size = PixelSize { width, height };
    Ok(RgbaImage::new(
        size,
        [11, 33, 55, 255].repeat((width * height) as usize),
    )?)
}

fn frame(width: f64, height: f64) -> Style {
    let mut style = Style::default();
    style.layout.width = Length::Points(width);
    style.layout.height = Length::Points(height);
    style
}

fn in_scene(rect: Rect, transform: Affine) -> Rect {
    let [left, top, right, bottom] = rect.edges();
    let start = transform.transform_point(Point::new(left, top));
    let end = transform.transform_point(Point::new(right, bottom));
    Rect::new(start.x(), start.y(), end.x(), end.y())
}

struct ImageDraw {
    bounds: Rect,
    pixels: RgbaImage,
    clips: Vec<ResolvedClip>,
}

fn image_draw(painted: &PaintedScene) -> TestResult<ImageDraw> {
    let mut images = painted
        .scene
        .encode(painted.root)?
        .nodes
        .into_iter()
        .filter_map(|node| {
            let EncodedNode::Draw {
                primitive: Primitive::Image(rect, pixels),
                transform,
                clips,
            } = node
            else {
                return None;
            };
            Some(ImageDraw {
                bounds: in_scene(rect, transform),
                pixels,
                clips,
            })
        });
    let image = images.next().ok_or("expected a painted image")?;
    assert!(images.next().is_none(), "expected exactly one image");
    Ok(image)
}

impl ImageDraw {
    fn has_clip(&self, bounds: Rect, radii: CornerRadii) -> bool {
        self.clips.iter().any(|clip| {
            let (rect, corners) = match clip.shape {
                Clip::RoundedRect(rect, corners) => (rect, corners),
                Clip::Rect(rect) => (rect, CornerRadii::default()),
            };
            corners == radii && in_scene(rect, clip.transform) == bounds
        })
    }
}

#[test]
fn image_fit_centers_and_scales_in_wide_tall_small_and_large_boxes() -> TestResult {
    use ImageFit::{Contain, Cover, Fill, ScaleDown};
    assert_eq!(ImageFit::default(), Contain);
    let cases = [
        (
            (100.0, 20.0),
            [
                [0., 0., 100., 20.],
                [30., 0., 70., 20.],
                [0., -15., 100., 35.],
                [30., 0., 70., 20.],
            ],
        ),
        (
            (20.0, 60.0),
            [
                [0., 0., 20., 60.],
                [0., 25., 20., 35.],
                [-50., 0., 70., 60.],
                [0., 25., 20., 35.],
            ],
        ),
        (
            (10.0, 8.0),
            [
                [0., 0., 10., 8.],
                [0., 1.5, 10., 6.5],
                [-3., 0., 13., 8.],
                [0., 1.5, 10., 6.5],
            ],
        ),
        (
            (120.0, 80.0),
            [
                [0., 0., 120., 80.],
                [0., 10., 120., 70.],
                [-20., 0., 140., 80.],
                [40., 30., 80., 50.],
            ],
        ),
    ];
    let source = source(40, 20)?;
    for ((width, height), destinations) in cases {
        for (fit, expected) in [Fill, Contain, Cover, ScaleDown]
            .into_iter()
            .zip(destinations)
        {
            let mut tree = UiTree::new()?;
            let view = image(source.clone())
                .fit(fit)
                .build()
                .style(frame(width, height));
            tree.mount(tree.root(), view)?;
            let draw = image_draw(&tree.paint(VIEWPORT, 1.0)?)?;
            assert_eq!(
                draw.bounds.edges(),
                expected,
                "{fit:?} in {width} × {height}"
            );
            if fit == Cover {
                assert!(draw.has_clip(Rect::new(0.0, 0.0, width, height), CornerRadii::default()));
            }
        }
    }
    Ok(())
}

#[test]
fn image_fit_resizes_with_parent_and_clips_rounded_content_inside_border_and_padding() -> TestResult
{
    let mut style = frame(100.0, 60.0);
    style.layout.width = Length::Percent(0.5);
    style.layout.margin.left = Length::Points(11.0);
    style.layout.margin.top = Length::Points(7.0);
    style.layout.padding = Edges::all(Length::Points(4.0));
    style.layout.border_width = Edges::all(2.0);
    style.border_radii = CornerRadii::new(10.0, 12.0, 14.0, 16.0);
    let corners = CornerRadii::new(4.0, 6.0, 8.0, 10.0);
    for fit in [ImageFit::Fill, ImageFit::Cover] {
        let mut tree = UiTree::new()?;
        tree.mount(
            tree.root(),
            image(source(40, 20)?).fit(fit).build().style(style.clone()),
        )?;
        for width in [200.0, 240.0] {
            let draw = image_draw(&tree.paint(Size::new(width, 160.0), 1.0)?)?;
            let content = Rect::new(17.0, 13.0, width * 0.5 + 5.0, 61.0);
            let covered = if width == 200.0 {
                Rect::new(13.0, 13.0, 109.0, 61.0)
            } else {
                Rect::new(17.0, 10.0, 125.0, 64.0)
            };
            assert_eq!(
                draw.bounds,
                if fit == ImageFit::Fill {
                    content
                } else {
                    covered
                }
            );
            assert!(draw.has_clip(content, corners));
        }
    }
    Ok(())
}

#[test]
fn image_cover_swapped_padding_moves_the_draw_and_changes_individual_clip_radii() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut style = frame(100.0, 60.0);
    style.border_radii = CornerRadii::new(20.0, 16.0, 14.0, 12.0);
    style.layout.padding = Edges {
        top: Length::Points(1.0),
        right: Length::Points(8.0),
        bottom: Length::Points(3.0),
        left: Length::Points(2.0),
    };
    let id = tree.mount(
        tree.root(),
        image(source(4, 2)?)
            .fit(ImageFit::Cover)
            .build()
            .style(style.clone()),
    )?;
    let first = image_draw(&tree.paint(VIEWPORT, 1.0)?)?;
    assert_eq!(first.bounds, Rect::new(-9.0, 1.0, 103.0, 57.0));
    assert!(first.has_clip(
        Rect::new(2.0, 1.0, 92.0, 57.0),
        CornerRadii::new(18.0, 8.0, 6.0, 9.0)
    ));

    std::mem::swap(
        &mut style.layout.padding.left,
        &mut style.layout.padding.right,
    );
    tree.set_style(id, style)?;
    let moved = image_draw(&tree.paint(VIEWPORT, 1.0)?)?;
    assert_eq!(moved.bounds, Rect::new(-3.0, 1.0, 109.0, 57.0));
    assert!(moved.has_clip(
        Rect::new(8.0, 1.0, 98.0, 57.0),
        CornerRadii::new(12.0, 14.0, 11.0, 4.0)
    ));
    Ok(())
}

#[test]
fn image_empty_sources_clear_the_previous_draw_and_replacement_paints_again() -> TestResult {
    let mut tree = UiTree::new()?;
    let id = tree.mount(
        tree.root(),
        image(source(4, 2)?).build().style(frame(40.0, 20.0)),
    )?;
    assert_eq!(
        image_draw(&tree.paint(VIEWPORT, 1.0)?)?.bounds,
        Rect::new(0.0, 0.0, 40.0, 20.0)
    );
    for size in [(0, 4), (3, 0), (0, 0)] {
        tree.set_image(id, source(size.0, size.1)?)?;
        let painted = tree.paint(VIEWPORT, 1.0)?;
        let encoded = painted.scene.encode(painted.root)?;
        assert!(!encoded.nodes.iter().any(|node| matches!(
            node,
            EncodedNode::Draw {
                primitive: Primitive::Image(..),
                ..
            }
        )));
    }
    let replacement = source(1, 1)?;
    tree.set_image(id, replacement.clone())?;
    let restored = image_draw(&tree.paint(VIEWPORT, 1.0)?)?;
    assert_eq!(restored.pixels, replacement);
    assert_eq!(restored.bounds, Rect::new(10.0, 0.0, 30.0, 20.0));
    Ok(())
}

#[test]
fn image_invalid_intrinsic_scales_roll_back_the_mount() -> TestResult {
    let mut tree = UiTree::new()?;
    let root = tree.root();
    for scale in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::MIN_POSITIVE] {
        let view = image(source(4, 2)?).intrinsic_scale(scale).build();
        assert!(tree.mount(root, view).is_err(), "scale {scale}");
        assert!(tree.children(root)?.is_empty());
        assert_eq!(tree.len(), 1);
    }
    Ok(())
}

#[test]
fn image_removal_disposes_source_binding_before_slot_reuse() -> TestResult {
    let scope = Scope::new()?;
    let first = source(4, 2)?;
    let signal = scope.run(|| signal(first.clone()))?;
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let old = tree.mount(root, image(first).bind_image(signal).build())?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    tree.remove(old)?;
    let replacement = source(2, 3)?;
    tree.mount(root, image(replacement.clone()).build())?;
    let changed = source(12, 7)?;
    signal.set(changed.clone())?;
    assert_eq!(tree.set_image(old, changed), Err(UiError::StaleNode));
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(image_draw(&tree.paint(VIEWPORT, 1.0)?)?.pixels, replacement);
    Ok(())
}

#[test]
fn image_defaults_to_contain_and_scale_down_caps_at_logical_asset_size() -> TestResult {
    let source = source(8, 4)?;
    for (view, expected) in [
        (image(source.clone()), Rect::new(0.0, 10.0, 40.0, 30.0)),
        (
            image(source).intrinsic_scale(2.0).fit(ImageFit::ScaleDown),
            Rect::new(18.0, 19.0, 22.0, 21.0),
        ),
    ] {
        let mut tree = UiTree::new()?;
        tree.mount(tree.root(), view.build().style(frame(40.0, 40.0)))?;
        assert_eq!(image_draw(&tree.paint(VIEWPORT, 1.0)?)?.bounds, expected);
    }
    Ok(())
}

#[test]
fn image_intrinsic_scale_and_signal_updates_remeasure_and_replace_pixels() -> TestResult {
    let scope = Scope::new()?;
    let initial = source(40, 20)?;
    let signal = scope.run(|| signal(initial.clone()))?;
    let mut tree = UiTree::new()?;
    let root = tree.root();
    let mut host = tree.style(root)?.clone();
    host.layout.align_items = Alignment::Start;
    tree.set_style(root, host)?;
    let id = tree.mount(
        root,
        image(initial)
            .intrinsic_scale(2.0)
            .bind_image(signal)
            .build(),
    )?;
    let original = image_draw(&tree.paint(VIEWPORT, 2.0)?)?;
    assert_eq!(tree.bounds(id)?.size(), Size::new(20.0, 10.0));
    assert_eq!(original.bounds, Rect::new(0.0, 0.0, 40.0, 20.0));
    let updated = source(6, 12)?;
    signal.set(updated.clone())?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    let changed = image_draw(&tree.paint(VIEWPORT, 1.0)?)?;
    assert_eq!(tree.bounds(id)?.size(), Size::new(3.0, 6.0));
    assert_eq!(changed.bounds, Rect::new(0.0, 0.0, 3.0, 6.0));
    assert_eq!(changed.pixels, updated);
    let recolored = RgbaImage::new(
        PixelSize {
            width: 6,
            height: 12,
        },
        [255, 0, 0, 128].repeat(72),
    )?;
    tree.set_image(id, recolored.clone())?;
    assert_eq!(image_draw(&tree.paint(VIEWPORT, 1.0)?)?.pixels, recolored);
    Ok(())
}

#[test]
fn image_mask_follows_resolved_theme_and_reuses_pixels_until_mask_or_tint_changes() -> TestResult {
    let mask = RgbaImage::new(
        PixelSize {
            width: 3,
            height: 1,
        },
        vec![225, 50, 20, 0, 12, 200, 0, 128, 14, 25, 70, 255],
    )?;
    let mut tree = UiTree::new()?;
    let id = tree.mount(
        tree.root(),
        image_mask(mask, Color::from_rgba8(12, 34, 56, 128))
            .build()
            .theme_type("icon"),
    )?;
    let fallback = image_draw(&tree.paint(VIEWPORT, 1.0)?)?.pixels;
    assert_eq!(
        fallback.pixels(),
        &[0, 0, 0, 0, 12, 34, 56, 64, 12, 34, 56, 128]
    );
    tree.set_theme(Theme::from_toml(
        "version = 1\n[tokens.colors]\nink = '#1a2b3c'\n[dark.colors]\nink = '#e0d0c0'\n[rules.icon]\ntext_color = '@ink'",
    )?)?;
    tree.set_appearance_mode(AppearanceMode::Light)?;
    let light = image_draw(&tree.paint(VIEWPORT, 1.0)?)?.pixels;
    assert_eq!(
        light.pixels(),
        &[0, 0, 0, 0, 26, 43, 60, 128, 26, 43, 60, 255]
    );
    let high_dpi = image_draw(&tree.paint(VIEWPORT, 2.0)?)?.pixels;
    assert!(std::ptr::eq(light.pixels(), high_dpi.pixels()));
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    let dark = image_draw(&tree.paint(VIEWPORT, 1.0)?)?.pixels;
    assert_eq!(
        dark.pixels(),
        &[0, 0, 0, 0, 224, 208, 192, 128, 224, 208, 192, 255]
    );
    let replacement = RgbaImage::new(
        PixelSize {
            width: 3,
            height: 1,
        },
        [1, 2, 3, 64].repeat(3),
    )?;
    tree.set_image(id, replacement)?;
    let changed = image_draw(&tree.paint(VIEWPORT, 1.0)?)?.pixels;
    assert_eq!(changed.pixels(), [224, 208, 192, 64].repeat(3));
    Ok(())
}

#[test]
fn image_mask_draws_with_the_application_font_system_borrowed() -> TestResult {
    let mut tree = UiTree::new()?;
    let fonts = tree.text_system();
    let _borrow = fonts.borrow_mut();
    let source = source(1, 1)?;
    let tint = Color::from_rgba8(10, 20, 30, 255);
    let mask = oxiview_core::View::image_mask(source, tint).cover().build();
    tree.mount(tree.root(), mask)?;
    assert_eq!(
        image_draw(&tree.paint(VIEWPORT, 1.0)?)?.pixels.pixels(),
        &[10, 20, 30, 255]
    );
    Ok(())
}
