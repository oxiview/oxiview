//! Scroll metrics, mounted scrollbars, and input routing.

use super::*;

#[test]
fn thumb_capture_maps_fractional_travel_to_viewport_offset()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_theme(Theme::from_toml(CONTROL_THEME)?)?;
    let scrollbar = Scrollbar::default();
    let last = Rc::new(Cell::new(0.));
    let proposed = last.clone();
    let track = tree.mount(
        tree.root(),
        scrollbar.view(ScrollbarAxis::Vertical, "Offset", move |offset| {
            proposed.set(offset);
        })?,
    )?;
    tree.layout(VIEWPORT)?;
    scrollbar.update(
        &mut tree,
        ScrollbarAxis::Vertical,
        ScrollbarMetrics {
            viewport: 160.,
            maximum: 640.,
            offset: 0.,
        },
    )?;
    tree.layout(VIEWPORT)?;
    let bounds = tree.bounds(track)?;
    assert_eq!(bounds.size().width(), LinearMetrics::SPACE_3);
    let length = bounds.size().height();
    let thumb = tree
        .bounds(scrollbar.thumb_node().ok_or("missing thumb")?)?
        .size()
        .height();
    let thumb_paint = tree.children(scrollbar.thumb_node().ok_or("missing thumb")?)?[0];
    assert_eq!(
        tree.style(thumb_paint)?.background,
        LinearPalette::light().border_strong
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(
        tree.style(thumb_paint)?.background,
        LinearPalette::dark().border_strong
    );
    let start = point(bounds, Point::new(6., 4.));
    let middle = point(bounds, Point::new(6., 4. + (length - thumb) * 0.5));
    send(&mut tree, pointer(start, true))?;
    assert_eq!(tree.capture_holder(), Some(track));
    send(
        &mut tree,
        WindowEvent::PointerMoved {
            position: middle,
            timestamp: Duration::ZERO,
        },
    )?;
    assert!((last.get() - 320.).abs() < 0.001, "proposed {}", last.get());
    send(&mut tree, pointer(middle, false))?;
    assert_eq!(tree.capture_holder(), None);
    send(&mut tree, key(KeyCode::End, true))?;
    assert_eq!(last.get(), 640.);
    Ok(())
}

#[test]
fn remounted_scrollbar_uses_unchanged_viewport_metrics() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    let scrollbar = Scrollbar::default();
    let axis = ScrollbarAxis::Vertical;
    let metrics = ScrollbarMetrics {
        viewport: 160.,
        maximum: 640.,
        offset: 320.,
    };
    let track = tree.mount(tree.root(), scrollbar.view(axis, "Offset", |_| {})?)?;
    tree.layout(VIEWPORT)?;
    scrollbar.update(&mut tree, axis, metrics)?;
    tree.remove(track)?;

    let track = tree.mount(tree.root(), scrollbar.view(axis, "Offset", |_| {})?)?;
    tree.layout(VIEWPORT)?;
    scrollbar.update(&mut tree, axis, metrics)?;
    tree.layout(VIEWPORT)?;
    assert!(!tree.interaction_state(track)?.disabled);
    let track_sem = tree.semantics(track)?.ok_or("missing scrollbar")?;
    assert_eq!(track_sem.role, oxiview_core::SemanticRole::Scrollbar);
    assert_eq!(track_sem.value, "50%");
    assert_eq!(
        track_sem.numeric,
        Some(oxiview_core::NumericSemantics::new(320.).range(0., 640.))
    );
    let thumb = scrollbar.thumb_node().ok_or("missing thumb")?;
    assert!(tree.bounds(thumb)?.size().height() > 0.);
    Ok(())
}

#[test]
fn scroll_area_vertical_settles_on_frame_one_and_syncs_wheel_drag_keys_and_focus_reveal()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::{NumericSemantics, SemanticRole};

    let mut tree = UiTree::with_text_system(system()?)?;
    let VerticalScrollFixture {
        area,
        viewport: vp_id,
        bottom_target,
    } = mount_vertical_scroll_fixture(&mut tree)?;
    let area_id = area.node().ok_or("missing area node")?;

    let track = area
        .vertical_scrollbar()
        .node()
        .ok_or("missing scrollbar track")?;
    let thumb = area
        .vertical_scrollbar()
        .thumb_node()
        .ok_or("missing scrollbar thumb")?;

    // Single layout call settles both child extent AND scrollbar thumb on Frame 1!
    tree.layout(VIEWPORT)?;
    assert_eq!(
        tree.semantics(area_id)?
            .ok_or("missing area semantics")?
            .role,
        SemanticRole::ScrollArea
    );
    assert!(!tree.interaction_state(track)?.disabled);
    let thumb_h = tree.bounds(thumb)?.size().height();
    // Viewport height is 160, content height is 600 => max_offset = 440, thumb = 160 * 160 / 600 = 42.666...
    assert!((thumb_h - (160. * 160. / 600.)).abs() < 0.01);
    assert_eq!(
        tree.semantics(track)?
            .ok_or("missing track semantics")?
            .numeric,
        Some(NumericSemantics::new(0.).range(0., 440.))
    );

    // Wheel scroll updates viewport offset and syncs scrollbar thumb + numeric semantics.
    send(
        &mut tree,
        WindowEvent::Wheel {
            position: Point::new(40., 40.),
            delta_x: 0.,
            delta_y: 110.,
            timestamp: Duration::from_millis(10),
        },
    )?;
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.scroll_offset(vp_id)?, Point::new(0., 110.));
    assert_eq!(
        tree.semantics(track)?
            .ok_or("missing track semantics")?
            .value,
        "25%"
    );
    assert_eq!(
        tree.semantics(track)?
            .ok_or("missing track semantics")?
            .numeric,
        Some(NumericSemantics::new(110.).range(0., 440.))
    );
    let expected_top = (160. - thumb_h) * 0.25;
    assert!((tree.bounds(thumb)?.origin().y() - expected_top).abs() < 0.01);

    drag_to_half_offset(&mut tree, track, vp_id, expected_top, thumb_h)?;

    // Keyboard End & Home on focused scrollbar track drive viewport offset.
    tree.focus(track)?;
    send(&mut tree, key(KeyCode::End, true))?;
    send(&mut tree, key(KeyCode::End, false))?;
    assert_eq!(tree.scroll_offset(vp_id)?, Point::new(0., 440.));
    assert_eq!(tree.semantics(track)?.ok_or("missing track")?.value, "100%");
    send(&mut tree, key(KeyCode::Home, true))?;
    send(&mut tree, key(KeyCode::Home, false))?;
    assert_eq!(tree.scroll_offset(vp_id)?, Point::new(0., 0.));

    // Tab traversal reveals offscreen target AND updates scrollbar automatically!
    let target_id = bottom_target.get().ok_or("missing bottom target")?;
    tree.clear_focus()?;
    send(&mut tree, key(KeyCode::Tab, true))?;
    send(&mut tree, key(KeyCode::Tab, false))?;
    assert_eq!(tree.focused_node(), Some(target_id));
    assert_eq!(tree.scroll_offset(vp_id)?, Point::new(0., 440.));
    assert_eq!(
        tree.semantics(track)?.ok_or("missing track")?.numeric,
        Some(NumericSemantics::new(440.).range(0., 440.))
    );

    Ok(())
}

struct VerticalScrollFixture {
    area: ScrollArea,
    viewport: NodeId,
    bottom_target: Rc<Cell<Option<NodeId>>>,
}

fn mount_vertical_scroll_fixture(
    tree: &mut UiTree,
) -> Result<VerticalScrollFixture, Box<dyn std::error::Error>> {
    use oxiview_core::{FocusPolicy, node};
    use oxiview_style::{FlexDirection, LayoutPatch, StylePatch};

    let bottom_target: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));
    let bottom_capture = Rc::clone(&bottom_target);

    let content = node()
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(node().style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(px(560.)),
                flex_shrink: Some(0.),
                ..Default::default()
            },
            ..Default::default()
        }))
        .child(
            node()
                .focusable(FocusPolicy::Tab)
                .style_patch(StylePatch {
                    layout: LayoutPatch {
                        height: Some(px(40.)),
                        flex_shrink: Some(0.),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_mount(move |id| bottom_capture.set(Some(id))),
        );

    let area = ScrollArea::default();
    let area_id = tree.mount(tree.root(), area.vertical("Document", content)?)?;
    assert_eq!(area.node(), Some(area_id));
    let vp_id = area.viewport_node().ok_or("missing viewport node")?;
    Ok(VerticalScrollFixture {
        area,
        viewport: vp_id,
        bottom_target,
    })
}

#[test]
fn scrollbar_mounted_before_viewport_sets_thumb_on_first_layout()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::{ScrollAxes, node};
    use oxiview_style::{LayoutPatch, StylePatch};

    // Also verify reverse mount order: Scrollbar mounted BEFORE ScrollViewport!
    let mut rev_tree = UiTree::with_text_system(system()?)?;
    let rev_vp = ScrollViewport::default();
    let rev_bar = Scrollbar::default();
    let bar_first = rev_bar.bound_view(ScrollbarAxis::Vertical, "Reverse", &rev_vp)?;
    let vp_second = rev_vp.mount_auto(
        ScrollAxes::VERTICAL,
        node()
            .style_patch(StylePatch {
                overflow: Some(oxiview_style::Overflow::Clip),
                layout: LayoutPatch {
                    display: Some(oxiview_style::Display::Block),
                    flex_grow: Some(1.),
                    min_height: Some(px(0.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(node().style_patch(StylePatch {
                layout: LayoutPatch {
                    height: Some(px(400.)),
                    ..Default::default()
                },
                ..Default::default()
            })),
    );
    rev_tree.mount(
        rev_tree.root(),
        node()
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(Length::Percent(1.)),
                    height: Some(Length::Percent(1.)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(bar_first)
            .child(vp_second),
    )?;
    rev_tree.layout(VIEWPORT)?;
    let rev_thumb = rev_bar.thumb_node().ok_or("missing reverse thumb")?;
    assert!(rev_tree.bounds(rev_thumb)?.size().height() > 0.);

    Ok(())
}

#[test]
fn horizontal_and_two_axis_scroll_areas_set_thumbs_on_first_layout()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::node;
    use oxiview_style::{LayoutPatch, StylePatch};

    // Also verify ScrollArea::horizontal and ScrollArea::both settle both thumbs on Frame 1.
    let mut both_tree = UiTree::with_text_system(system()?)?;
    let both_area = ScrollArea::default();
    both_tree.mount(
        both_tree.root(),
        both_area.both(
            "Canvas",
            node().style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(px(800.)),
                    height: Some(px(500.)),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )?,
    )?;
    both_tree.layout(VIEWPORT)?;
    let v_thumb = both_area
        .vertical_scrollbar()
        .thumb_node()
        .ok_or("missing v thumb")?;
    let h_thumb = both_area
        .horizontal_scrollbar()
        .thumb_node()
        .ok_or("missing h thumb")?;
    assert!(both_tree.bounds(v_thumb)?.size().height() > 0.);
    assert!(both_tree.bounds(h_thumb)?.size().width() > 0.);

    let mut horiz_tree = UiTree::with_text_system(system()?)?;
    let horiz_area = ScrollArea::default();
    horiz_tree.mount(
        horiz_tree.root(),
        horiz_area.horizontal(
            "Strip",
            node().style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(px(700.)),
                    height: Some(px(60.)),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )?,
    )?;
    horiz_tree.layout(VIEWPORT)?;
    let strip_thumb = horiz_area
        .horizontal_scrollbar()
        .thumb_node()
        .ok_or("missing strip thumb")?;
    assert!(horiz_tree.bounds(strip_thumb)?.size().width() > 0.);
    Ok(())
}

#[cfg(feature = "collection")]
#[test]
fn scroll_area_virtual_vertical_drives_virtual_list_without_manual_scrollbar_plumbing()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::collection::VirtualList;
    use oxiview_core::{NumericSemantics, node};

    let mut tree = UiTree::with_text_system(system()?)?;
    let area = ScrollArea::default();
    let mut list = VirtualList::new(32., 1)?;
    list.set_rows(0..50)?;

    tree.mount(tree.root(), area.virtual_vertical("Records", node())?)?;
    let vp_id = area.viewport_node().ok_or("missing virtual viewport")?;
    let track = area
        .vertical_scrollbar()
        .node()
        .ok_or("missing scrollbar track")?;
    tree.set_scroll_content_extent(vp_id, Size::new(0., list.total_height()))?;
    tree.layout(VIEWPORT)?;

    let vp_size = tree.scroll_viewport_bounds(vp_id)?.size();
    list.reconcile(&mut tree, vp_id, 0., vp_size, |_| node())?;
    assert!(list.row_node(0).is_some());
    assert!(list.row_node(49).is_none());
    assert_eq!(
        tree.semantics(track)?.ok_or("missing track")?.numeric,
        Some(NumericSemantics::new(0.).range(0., 1600. - 160.))
    );

    // End key on scrollbar jumps viewport to bottom; VirtualList reconciles bottom window.
    tree.focus(track)?;
    send(&mut tree, key(KeyCode::End, true))?;
    send(&mut tree, key(KeyCode::End, false))?;
    let bottom_offset = tree.scroll_offset(vp_id)?.y();
    assert_eq!(bottom_offset, 1440.);
    list.reconcile(&mut tree, vp_id, bottom_offset, vp_size, |_| node())?;
    assert!(list.row_node(0).is_none());
    assert!(list.row_node(49).is_some());
    assert_eq!(tree.semantics(track)?.ok_or("missing track")?.value, "100%");
    Ok(())
}

fn drag_to_half_offset(
    tree: &mut UiTree,
    track: NodeId,
    vp_id: NodeId,
    expected_top: f64,
    thumb_h: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    // Dragging the scrollbar thumb moves the viewport offset proportionally.
    let track_bounds = tree.bounds(track)?;
    let grab = point(track_bounds, Point::new(6., expected_top + 4.));
    let drag_to = point(track_bounds, Point::new(6., (160. - thumb_h) * 0.5 + 4.));
    send(tree, pointer(grab, true))?;
    send(
        tree,
        WindowEvent::PointerMoved {
            position: drag_to,
            timestamp: Duration::from_millis(20),
        },
    )?;
    send(tree, pointer(drag_to, false))?;
    assert!((tree.scroll_offset(vp_id)?.y() - 220.).abs() < 0.01);

    Ok(())
}
