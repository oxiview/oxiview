//! Mounted icon geometry, appearance, and semantics on a tree without fonts.

use super::{Icon, IconName, IconTone, icon};
use oxiview_base::{Affine, BezierPath, Color, PathCommand, Point, Size};
use oxiview_core::{NodeSemantics, SemanticRole, TextSystem, UiError, UiTree, node};
use oxiview_scene::{Brush, Clip, EncodedNode, Primitive, ResolvedClip, StrokeStyle};
use oxiview_style::{AppearanceMode, linear::LinearPalette};
use std::{cell::RefCell, error::Error, rc::Rc};

const VIEWPORT: Size = Size::new(64., 64.);
type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn tree() -> Result<UiTree, UiError> {
    UiTree::with_text_system(Rc::new(RefCell::new(TextSystem::without_system_fonts())))
}

struct Stroke {
    path: BezierPath,
    style: StrokeStyle,
    color: Color,
    transform: Affine,
    clips: Vec<ResolvedClip>,
}

fn visible_stroke(tree: &mut UiTree) -> TestResult<Stroke> {
    let frame = tree.paint(VIEWPORT, 1.)?;
    let mut strokes = frame
        .scene
        .encode(frame.root)?
        .nodes
        .into_iter()
        .filter_map(|draw| {
            let EncodedNode::Draw {
                primitive: Primitive::StrokePath(path, style, Brush::Solid(color)),
                transform,
                clips,
            } = draw
            else {
                return None;
            };
            let visible = clips.iter().all(|clip| {
                let (Clip::Rect(rect) | Clip::RoundedRect(rect, _)) = clip.shape;
                rect.size().width() > 0. && rect.size().height() > 0.
            });
            visible.then_some(Stroke {
                path,
                style,
                color,
                transform,
                clips,
            })
        });
    let stroke = strokes.next().ok_or("expected a visible vector stroke")?;
    assert!(strokes.next().is_none(), "multiple visible icon strokes");
    Ok(stroke)
}

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-6,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn icon_custom_view_box_scales_centerline_and_clips_while_preserving_stroke_width() -> TestResult {
    let icon = Icon::from_svg_path(32., "M2 2L30 30")?;
    for size in [14., 16., 20.] {
        let mut tree = tree()?;
        let id = tree.mount(tree.root(), icon.clone().size(size).view())?;
        let stroke = visible_stroke(&mut tree)?;
        let bounds = tree.bounds(id)?;
        assert_eq!(bounds.size(), Size::new(size, size));
        let [PathCommand::MoveTo(from), PathCommand::LineTo(to)] = stroke.path.commands() else {
            return Err("expected a line in the icon scene".into());
        };
        let from = stroke.transform.transform_point(*from);
        let to = stroke.transform.transform_point(*to);
        for (actual, fraction) in [(from, 2. / 32.), (to, 30. / 32.)] {
            near(actual.x(), bounds.origin().x() + size * fraction);
            near(actual.y(), bounds.origin().y() + size * fraction);
        }
        let [a, b, c, d, _, _] = stroke.transform.coefficients();
        near(a.hypot(b) * stroke.style.width, 1.5);
        near(c.hypot(d) * stroke.style.width, 1.5);
        assert_eq!(stroke.style, StrokeStyle::round(stroke.style.width));
        // Check the outer edges of the round caps against every enclosing scene clip.
        for clip in stroke.clips {
            let (Clip::Rect(rect) | Clip::RoundedRect(rect, _)) = clip.shape;
            let inverse = clip.transform.inverse()?;
            let [left, top, right, bottom] = rect.edges();
            for end in [from, to] {
                for (dx, dy) in [(-0.75, 0.), (0.75, 0.), (0., -0.75), (0., 0.75)] {
                    let point = inverse.transform_point(Point::new(end.x() + dx, end.y() + dy));
                    assert!(
                        (left..=right).contains(&point.x()) && (top..=bottom).contains(&point.y()),
                        "size {size}: cap at {point:?} clipped by {rect:?}"
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn icon_palette_roles_and_explicit_overrides_follow_mounted_appearance_changes() -> TestResult {
    let light = LinearPalette::light();
    let dark = LinearPalette::dark();
    let explicit = Color::from_rgba8(33, 66, 99, 255);
    let search = || Icon::new(IconName::Search);
    for (icon, light_ink, dark_ink) in [
        (search(), light.text_secondary, dark.text_secondary),
        (
            search().tone(IconTone::Secondary),
            light.text_secondary,
            dark.text_secondary,
        ),
        (
            search().tone(IconTone::Primary),
            light.text_primary,
            dark.text_primary,
        ),
        (
            search().tone(IconTone::Muted),
            light.text_muted,
            dark.text_muted,
        ),
        (
            search().color(explicit).tone(IconTone::Accent),
            light.accent,
            dark.accent,
        ),
        (search().tone(IconTone::Error), light.error, dark.error),
        (
            search().tone(IconTone::Warning),
            light.warning_border,
            dark.warning_border,
        ),
        (
            search().tone(IconTone::OnAccent),
            light.on_accent,
            dark.on_accent,
        ),
        (
            search().tone(IconTone::Accent).color(explicit),
            explicit,
            explicit,
        ),
    ] {
        let mut tree = tree()?;
        tree.mount(tree.root(), icon.view())?;
        for (mode, expected) in [
            (AppearanceMode::Light, light_ink),
            (AppearanceMode::Dark, dark_ink),
            (AppearanceMode::Light, light_ink),
        ] {
            tree.set_appearance_mode(mode)?;
            assert_eq!(visible_stroke(&mut tree)?.color, expected, "{mode:?}");
        }
    }
    Ok(())
}

#[test]
fn icon_label_exposes_image_semantics_and_leaves_pointer_hits_to_its_button() -> TestResult {
    for (view, expected_label) in [
        (icon(IconName::Search), None),
        (Icon::new(IconName::Search).label("   ").view(), None),
        (
            Icon::new(IconName::Search).label("Magnifier").view(),
            Some("Magnifier"),
        ),
    ] {
        let mut tree = tree()?;
        let semantics = NodeSemantics::new(SemanticRole::Button, "Find");
        let button = tree.mount(tree.root(), node().semantics(semantics.clone()))?;
        let id = tree.mount(button, view)?;
        tree.layout(VIEWPORT)?;
        let origin = tree.bounds(id)?.origin();
        assert_eq!(
            tree.hit_test(Point::new(origin.x() + 8., origin.y() + 8.))?,
            Some(button)
        );
        assert_eq!(tree.semantics(button)?, Some(&semantics));
        assert_eq!(
            tree.semantics(id)?
                .map(|s| (s.role.clone(), s.label.as_str())),
            expected_label.map(|label| (SemanticRole::Image, label)),
        );
    }
    Ok(())
}

#[test]
fn icon_invalid_view_boxes_and_path_data_return_errors() {
    for size in [0., -1., f64::INFINITY, f64::NAN] {
        assert!(Icon::from_svg_path(size, "M0 0").is_err());
    }
    assert!(Icon::from_svg_path(16., "M0 0 L1").is_err());
    assert!(Icon::from_svg_path(1e-308, "M1e308 0").is_err());
}

#[test]
fn icon_invalid_lengths_preserve_the_previous_valid_dimensions() -> TestResult {
    let mut tree = tree()?;
    let mut icon = Icon::new(IconName::Search).size(20.).stroke_width(2.);
    for invalid in [f64::NAN, f64::INFINITY, f64::MAX, -1.] {
        icon = icon.size(invalid).stroke_width(invalid);
    }
    let id = tree.mount(tree.root(), icon.view())?;
    let stroke = visible_stroke(&mut tree)?;
    assert_eq!(tree.bounds(id)?.size(), Size::new(20., 20.));
    near(stroke.transform.coefficients()[0] * stroke.style.width, 2.);
    Ok(())
}
