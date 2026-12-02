//! Tab roles, roving focus, intrinsic sizing, and retained presentation in both appearances.

use super::*;
use crate::{IconName, TabItem, TabOrientation, TabStyleVariant, Tabs};
use oxiview_core::{ReducedMotionPolicy, SemanticRole};
use oxiview_reactive::{Signal, signal};
use std::error::Error;

const GLYPH_SCALE: f64 = 8.;

struct MountedTabs {
    tree: UiTree,
    tabs: Tabs<&'static str>,
    value: Signal<&'static str>,
    group: NodeId,
}

impl MountedTabs {
    fn new(orientation: TabOrientation, variant: TabStyleVariant) -> Result<Self, Box<dyn Error>> {
        let mut tree = UiTree::with_text_system(system()?)?;
        tree.set_state_transitions_enabled(false)?;
        let value = signal("now")?;
        let tabs = Tabs::new(
            value,
            vec![
                TabItem::new("now", "A"),
                TabItem::new("queue", "Queue").disabled(true),
                TabItem::new("recent", "Recent")
                    .icon(IconName::Search)
                    .badge("17"),
                TabItem::new("log", "Log"),
            ],
        )
        .orientation(orientation)
        .variant(variant);
        let group = tree.mount(tree.root(), tabs.view("Activity", typography())?)?;
        tree.layout(VIEWPORT)?;
        Ok(Self {
            tree,
            tabs,
            value,
            group,
        })
    }

    fn item(&self, index: usize) -> Result<NodeId, Box<dyn Error>> {
        self.tabs.node(index).ok_or_else(|| "missing tab".into())
    }
}

#[test]
fn tabs_clicks_and_orientation_keys_select_one_enabled_tab_and_move_focus()
-> Result<(), Box<dyn Error>> {
    use KeyCode::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp};
    for (orientation, variant, previous, next, orthogonal) in [
        (
            TabOrientation::Horizontal,
            TabStyleVariant::Underline,
            ArrowLeft,
            ArrowRight,
            ArrowDown,
        ),
        (
            TabOrientation::Vertical,
            TabStyleVariant::Pill,
            ArrowUp,
            ArrowDown,
            ArrowRight,
        ),
    ] {
        let mut bar = MountedTabs::new(orientation, variant)?;
        let group = bar
            .tree
            .semantics(bar.group)?
            .ok_or("missing tablist semantics")?;
        assert_eq!(
            (&group.role, group.label.as_str()),
            (&SemanticRole::TabList, "Activity")
        );
        let disabled = bar.item(1)?;
        assert!(bar.tree.interaction_state(disabled)?.disabled);
        click_center(&mut bar.tree, disabled)?;
        assert_eq!(bar.value.get()?, "now");
        let recent = bar.item(2)?;
        bar.tree.focus(recent)?;
        send(&mut bar.tree, key(KeyCode::Home, true))?;
        assert_eq!(bar.tree.focused_node(), Some(bar.item(0)?));
        click_center(&mut bar.tree, recent)?;
        assert_eq!(bar.value.get()?, "recent");
        assert_eq!(bar.tree.focused_node(), Some(recent));
        let recent_sem = bar.tree.semantics(recent)?.ok_or("missing tab")?;
        assert_eq!(
            (&recent_sem.role, recent_sem.label.as_str()),
            (&SemanticRole::Tab, "Recent")
        );
        assert_eq!(recent_sem.selected, Some(true));
        assert_eq!(recent_sem.value, "17");
        send(&mut bar.tree, key(KeyCode::Tab, true))?;
        assert_eq!(bar.tree.focused_node(), Some(recent));
        for (code, index, expected) in [
            (orthogonal, 2, "recent"),
            (previous, 0, "now"),
            (previous, 3, "log"),
            (next, 0, "now"),
            (next, 2, "recent"),
            (KeyCode::End, 3, "log"),
            (KeyCode::Home, 0, "now"),
        ] {
            send(&mut bar.tree, key(code, true))?;
            assert_eq!(bar.value.get()?, expected);
            assert_eq!(bar.tree.focused_node(), Some(bar.item(index)?));
            for i in 0..4 {
                let tab = bar
                    .tree
                    .semantics(bar.item(i)?)?
                    .ok_or("missing tab semantics")?;
                assert_eq!(tab.role, SemanticRole::Tab);
                assert_eq!(tab.selected, Some(i == index));
            }
        }
    }
    Ok(())
}

fn assert_near(actual: Rect, expected: Rect) {
    for (actual, expected) in actual.edges().into_iter().zip(expected.edges()) {
        assert!(
            (actual - expected).abs() < 0.001,
            "expected {expected}, got {actual}"
        );
    }
}

fn underline_at(tab: Rect) -> Rect {
    let [left, _, right, bottom] = tab.edges();
    Rect::new(left, bottom - 2., right, bottom)
}

#[test]
fn tabs_underline_translates_and_resizes_for_180ms_and_settles_with_reduce_motion()
-> Result<(), Box<dyn Error>> {
    let mut bar = MountedTabs::new(TabOrientation::Horizontal, TabStyleVariant::Underline)?;
    let current = bar.tree.bounds(bar.item(0)?)?;
    let destination = bar.tree.bounds(bar.item(2)?)?;
    assert_eq!(current.origin().y(), destination.origin().y());
    assert!(destination.size().width() > current.size().width());
    assert_eq!(bar.tree.bounds(bar.group)?.size().height(), 36.);
    let palette = bar.tree.linear_palette();
    let accent = palette.accent;
    let [left, _, right, bottom] = bar.tree.bounds(bar.group)?.edges();
    assert_near(
        visible_fill(&mut bar.tree, palette.border_subtle)?,
        Rect::new(left, bottom - LinearMetrics::BORDER_WIDTH, right, bottom),
    );
    assert_near(visible_fill(&mut bar.tree, accent)?, underline_at(current));
    bar.value.set("recent")?;
    bar.tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    bar.tree.advance_style_transitions(Duration::ZERO)?;
    assert_near(visible_fill(&mut bar.tree, accent)?, underline_at(current));
    bar.tree
        .advance_style_transitions(Duration::from_millis(90))?;
    let middle = visible_fill(&mut bar.tree, accent)?;
    assert!(middle.origin().x() > current.origin().x().midpoint(destination.origin().x()));
    assert!(middle.origin().x() < destination.origin().x());
    assert!(middle.size().width() > current.size().width());
    assert!(middle.size().width() < destination.size().width());
    bar.tree
        .advance_style_transitions(Duration::from_millis(180))?;
    assert_near(
        visible_fill(&mut bar.tree, accent)?,
        underline_at(destination),
    );
    assert!(!bar.tree.frame_demand().style_animation);
    bar.tree
        .set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    bar.value.set("now")?;
    bar.tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_near(visible_fill(&mut bar.tree, accent)?, underline_at(current));
    assert!(!bar.tree.frame_demand().style_animation);
    Ok(())
}

fn text_bounds(tree: &UiTree, root: NodeId, needle: &str) -> Result<Rect, Box<dyn Error>> {
    let mut nodes = vec![root];
    while let Some(id) = nodes.pop() {
        if tree.text_source(id).is_ok_and(|text| text == needle) {
            return Ok(tree.bounds(id)?);
        }
        nodes.extend(tree.children(id)?);
    }
    Err(format!("missing {needle:?} text").into())
}

fn contains_glyph(rect: Rect, device_origin: Point) -> bool {
    let point = Point::new(
        device_origin.x() / GLYPH_SCALE,
        device_origin.y() / GLYPH_SCALE,
    );
    let [left, top, right, bottom] = rect.edges();
    (left - 0.001..=right + 0.001).contains(&point.x())
        && (top - 0.001..=bottom + 0.001).contains(&point.y())
}

#[test]
fn tabs_vertical_pill_and_mixed_labels_paint_in_both_appearances() -> Result<(), Box<dyn Error>> {
    for (orientation, variant) in [
        (TabOrientation::Vertical, TabStyleVariant::Pill),
        (TabOrientation::Horizontal, TabStyleVariant::Underline),
    ] {
        let mut bar = MountedTabs::new(orientation, variant)?;
        bar.tree
            .set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
        bar.value.set("recent")?;
        bar.tree.flush_updates(VIEWPORT, |_, _, _| {})?;
        bar.tree.layout(VIEWPORT)?;
        let recent = bar.item(2)?;
        let title = text_bounds(&bar.tree, recent, "Recent")?;
        let badge = text_bounds(&bar.tree, recent, "17")?;
        let inactive = text_bounds(&bar.tree, bar.item(0)?, "A")?;
        assert!(badge.origin().x() >= title.edges()[2]);
        if orientation == TabOrientation::Vertical {
            assert!(
                bar.tree.bounds(recent)?.origin().y() >= bar.tree.bounds(bar.item(0)?)?.edges()[3]
            );
        }
        for (mode, palette) in [
            (AppearanceMode::Light, LinearPalette::light()),
            (AppearanceMode::Dark, LinearPalette::dark()),
        ] {
            bar.tree.set_appearance_mode(mode)?;
            if variant == TabStyleVariant::Pill {
                assert_near(
                    visible_fill(&mut bar.tree, palette.accent_container)?,
                    bar.tree.bounds(recent)?,
                );
            }
            let frame = bar.tree.paint(VIEWPORT, GLYPH_SCALE)?;
            let nodes = frame.scene.encode(frame.root)?.nodes;
            let mut glyphs = Vec::new();
            let mut icon = false;
            for draw in nodes {
                if let EncodedNode::Draw {
                    primitive,
                    transform,
                    ..
                } = draw
                {
                    match primitive {
                        Primitive::Glyph(g) => {
                            glyphs.push((transform.transform_point(g.origin), g.color));
                        }
                        Primitive::StrokePath(..) => icon = true,
                        _ => {}
                    }
                }
            }
            assert!(icon, "missing leading vector icon");
            for (bounds, ink) in [
                (title, palette.text_primary),
                (inactive, palette.text_secondary),
            ] {
                assert!(
                    glyphs
                        .iter()
                        .any(|&(origin, color)| contains_glyph(bounds, origin) && color == ink),
                    "expected {ink:?} in {bounds:?}"
                );
            }
            assert!(
                glyphs
                    .iter()
                    .any(|&(origin, _)| contains_glyph(badge, origin)),
                "missing badge glyphs"
            );
        }
    }
    Ok(())
}

#[test]
fn tabs_unmatched_value_hides_indicator_and_keeps_an_enabled_keyboard_entry()
-> Result<(), Box<dyn Error>> {
    let mut bar = MountedTabs::new(TabOrientation::Horizontal, TabStyleVariant::Underline)?;
    let first = bar.item(0)?;
    let disabled = bar.item(1)?;
    bar.value.set("unavailable")?;
    bar.tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    let accent = bar.tree.linear_palette().accent;
    assert!(fills(&mut bar.tree, accent)?.is_empty());
    send(&mut bar.tree, key(KeyCode::Tab, true))?;
    assert_eq!(bar.tree.focused_node(), Some(first));
    assert_eq!(
        bar.tree.semantics(first)?.ok_or("missing tab")?.selected,
        Some(false)
    );

    bar.value.set("queue")?;
    bar.tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert_eq!(
        bar.tree.semantics(disabled)?.ok_or("missing tab")?.selected,
        Some(true)
    );
    assert_eq!(bar.tree.focused_node(), Some(first));
    send(&mut bar.tree, key(KeyCode::ArrowRight, true))?;
    assert_eq!(bar.value.get()?, "recent");
    assert_eq!(bar.tree.focused_node(), Some(bar.item(2)?));
    Ok(())
}

#[test]
fn tabs_hover_brightens_only_the_inactive_title_without_selecting_it() -> Result<(), Box<dyn Error>>
{
    let mut bar = MountedTabs::new(TabOrientation::Horizontal, TabStyleVariant::Underline)?;
    let log = bar.item(3)?;
    let title = text_bounds(&bar.tree, log, "Log")?;
    let active_title = text_bounds(&bar.tree, bar.item(0)?, "A")?;
    let expected = bar
        .tree
        .text_system()
        .borrow_mut()
        .layout(
            "A",
            &TextStyle {
                weight: 500,
                font_size: 13.,
                ..typography()
            },
            None,
        )?
        .size()
        .width();
    assert_eq!(active_title.size().width(), expected);

    let palette = bar.tree.linear_palette();
    for (point, expected) in [
        (title.origin(), palette.text_primary),
        (Point::new(0., 100.), palette.text_secondary),
    ] {
        send(
            &mut bar.tree,
            WindowEvent::PointerMoved {
                position: point,
                timestamp: Duration::ZERO,
            },
        )?;
        let frame = bar.tree.paint(VIEWPORT, GLYPH_SCALE)?;
        assert!(
            frame
                .scene
                .encode(frame.root)?
                .nodes
                .iter()
                .any(|draw| matches!(
                    draw, EncodedNode::Draw {primitive: Primitive::Glyph(g), transform, ..}
                    if g.color == expected && contains_glyph(title, transform.transform_point(g.origin))
                ))
        );
        assert_eq!(bar.value.get()?, "now");
    }
    Ok(())
}
