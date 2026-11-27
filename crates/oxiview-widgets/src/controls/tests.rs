use super::*;
use oxiview_base::Size;
#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "toggle"
))]
use oxiview_base::{Point, Rect};
#[cfg(any(feature = "button", feature = "scrollbar"))]
use oxiview_platform::PointerButton;
#[cfg(any(feature = "button", feature = "scrollbar", feature = "segmented"))]
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, WindowEvent};
#[cfg(feature = "text-field")]
use oxiview_platform::{TextCommitKind, TextInputEdit, TextInputEvent, TextInputSession};
#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "text-field",
    feature = "toggle"
))]
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::AppearanceMode;
use oxiview_style::{
    Theme,
    linear::{LinearMetrics, LinearPalette},
};
#[cfg(any(
    feature = "button",
    feature = "scrollbar",
    feature = "segmented",
    feature = "text-field"
))]
use std::time::Duration;

const VIEWPORT: Size = Size::new(320., 160.);

fn system()
-> Result<std::rc::Rc<std::cell::RefCell<oxiview_core::TextSystem>>, Box<dyn std::error::Error>> {
    let mut text = oxiview_core::TextSystem::without_system_fonts();
    text.register_font(include_bytes!("../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    Ok(std::rc::Rc::new(std::cell::RefCell::new(text)))
}

#[cfg(any(
    feature = "button",
    feature = "segmented",
    feature = "text-field",
    feature = "toggle"
))]
fn typography() -> TextStyle {
    TextStyle {
        family: Some("Noto Sans".into()),
        font_size: 12.,
        ..Default::default()
    }
}

#[cfg(any(feature = "button", feature = "scrollbar"))]
fn point(bounds: Rect, offset: Point) -> Point {
    let origin = bounds.origin();
    Point::new(origin.x() + offset.x(), origin.y() + offset.y())
}

#[cfg(any(feature = "button", feature = "scrollbar"))]
fn pointer(position: Point, pressed: bool) -> WindowEvent {
    WindowEvent::PointerButton {
        button: PointerButton::Primary,
        position,
        pressed,
        timestamp: Duration::ZERO,
    }
}

#[cfg(any(feature = "button", feature = "scrollbar", feature = "segmented"))]
fn key(code: KeyCode, pressed: bool) -> WindowEvent {
    WindowEvent::Key {
        code,
        logical: LogicalKey::Named(code),
        modifiers: KeyModifiers::default(),
        pressed,
        repeat: false,
        timestamp: Duration::ZERO,
    }
}

#[cfg(any(feature = "button", feature = "scrollbar", feature = "segmented"))]
fn send(tree: &mut UiTree, event: WindowEvent) -> Result<(), UiError> {
    tree.dispatch(&event, VIEWPORT, |_, _, _| {})?;
    Ok(())
}

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
fn offset_parent(tree: &mut UiTree) -> Result<NodeId, UiError> {
    tree.mount(
        tree.root(),
        node().style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                width: Some(px(244.)),
                height: Some(px(100.)),
                inset: Some(Edges {
                    left: px(36.),
                    top: px(30.),
                    ..Edges::all(Length::Auto)
                }),
                ..Default::default()
            },
            ..Default::default()
        }),
    )
}

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
fn fills(
    tree: &mut UiTree,
    color: oxiview_base::Color,
) -> Result<Vec<(Rect, oxiview_base::Affine)>, Box<dyn std::error::Error>> {
    let painted = tree.paint(VIEWPORT, 1.)?;
    Ok(painted
        .scene
        .encode(painted.root)?
        .nodes
        .into_iter()
        .filter_map(|draw| match draw {
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, _, Brush::Solid(fill)),
                transform,
                ..
            } if fill == color => Some((rect, transform)),
            _ => None,
        })
        .collect())
}

#[cfg(any(feature = "button", feature = "segmented", feature = "toggle"))]
fn assert_contained(container: Rect, rect: Rect, transform: oxiview_base::Affine) {
    let [left, top, right, bottom] = container.edges();
    let [x0, y0, x1, y1] = rect.edges();
    for point in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
        let point = transform.transform_point(Point::new(point.0, point.1));
        let tolerance = 0.0001;
        assert!(
            (left - tolerance..=right + tolerance).contains(&point.x())
                && (top - tolerance..=bottom + tolerance).contains(&point.y()),
            "{point:?} is outside {container:?}"
        );
    }
}

#[cfg(feature = "button")]
#[test]
fn button_uses_retained_activation_and_theme_state() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_theme(Theme::from_toml(CONTROL_THEME)?)?;
    let invoked = Rc::new(Cell::new(0));
    let counter = invoked.clone();
    let button = Button::default();
    let id = tree.mount(
        tree.root(),
        button.view("Open", typography(), move || {
            counter.set(counter.get() + 1);
        }),
    )?;
    assert_eq!(button.node(), Some(id));
    let semantics = tree.semantics(id)?.ok_or("missing button semantics")?;
    assert_eq!(
        (semantics.role.as_str(), semantics.label.as_str()),
        ("button", "Open")
    );
    assert_eq!(semantics.actions, [ACTIVATE]);
    tree.layout(VIEWPORT)?;
    let position = point(tree.bounds(id)?, Point::new(6., 6.));
    send(
        &mut tree,
        WindowEvent::PointerMoved {
            position,
            timestamp: Duration::ZERO,
        },
    )?;
    assert!(tree.interaction_state(id)?.hovered);
    assert_eq!(tree.style(id)?.background, LinearPalette::light().container);
    send(&mut tree, pointer(position, true))?;
    assert!(tree.interaction_state(id)?.pressed);
    send(&mut tree, pointer(position, false))?;
    assert_eq!(invoked.get(), 1);

    send(&mut tree, key(KeyCode::Space, true))?;
    send(&mut tree, key(KeyCode::Space, false))?;
    assert_eq!(invoked.get(), 2);
    button.set_enabled(&mut tree, false)?;
    assert!(tree.interaction_state(id)?.disabled);
    assert_eq!(tree.style(id)?.opacity, LinearMetrics::DISABLED_OPACITY);
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    send(&mut tree, pointer(position, true))?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(invoked.get(), 2);

    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.button]
        background = "#123456"
    "##,
    )?)?;
    assert_eq!(
        tree.style(id)?.background,
        oxiview_base::Color::from_rgba8(0x12, 0x34, 0x56, 255)
    );
    Ok(())
}

#[cfg(feature = "toggle")]
#[test]
fn toggle_publishes_current_value() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    tree.set_theme(Theme::from_toml(CONTROL_THEME)?)?;
    tree.set_state_transitions_enabled(false)?;
    let parent = offset_parent(&mut tree)?;
    let switches = Toggle::default();
    let next = Rc::new(Cell::new(false));
    let changed = next.clone();
    let toggle = tree.mount(
        parent,
        switches.view(
            "Follow",
            typography(),
            ToggleKind::Switch,
            false,
            move |value| changed.set(value),
        ),
    )?;
    assert!(tree.invoke_action(toggle, ACTIVATE)?);
    assert!(next.get());
    switches.set_checked(&mut tree, ToggleKind::Switch, true)?;
    assert_eq!(
        tree.semantics(toggle)?.ok_or("missing switch")?.value,
        "true"
    );
    assert!(tree.invoke_action(toggle, ACTIVATE)?);
    assert!(!next.get());

    let mark = tree.children(toggle)?[0];
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(mark)?.size().height(), LinearMetrics::ICON_MD);
    let knob = tree.children(mark)?[0];
    let track = tree.bounds(mark)?;
    assert_contained(track, tree.bounds(knob)?, oxiview_base::Affine::IDENTITY);
    let knobs = fills(&mut tree, LinearPalette::light().on_accent)?;
    assert_eq!(knobs.len(), 1);
    for (rect, transform) in knobs {
        assert_contained(track, rect, transform);
        let origin = transform.transform_point(rect.origin());
        assert!(origin.x() > track.origin().x() + track.size().width() / 2.);
    }
    assert_eq!(tree.style(mark)?.background, LinearPalette::light().accent);
    tree.focus(toggle)?;
    switches.set_checked(&mut tree, ToggleKind::Switch, false)?;
    assert_eq!(tree.focused_node(), Some(toggle));
    assert_eq!(
        tree.style(mark)?.background,
        LinearPalette::light().container_high
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(
        tree.style(mark)?.background,
        LinearPalette::dark().container_high
    );

    let checkbox = Toggle::default();
    let id = tree.mount(
        parent,
        checkbox.view(
            "Match case",
            typography(),
            ToggleKind::Checkbox,
            false,
            |_| {},
        ),
    )?;
    let border = tree.children(id)?[0];
    assert_eq!(
        tree.style(border)?.border_color,
        LinearPalette::dark().border_strong
    );
    checkbox.set_checked(&mut tree, ToggleKind::Checkbox, true)?;
    assert_eq!(tree.style(border)?.background, LinearPalette::dark().accent);
    tree.layout(VIEWPORT)?;
    let box_bounds = tree.bounds(border)?;
    let check = tree.children(border)?[0];
    for &stroke in tree.children(check)? {
        assert_contained(
            box_bounds,
            tree.bounds(stroke)?,
            oxiview_base::Affine::IDENTITY,
        );
    }
    let strokes = fills(&mut tree, LinearPalette::dark().on_accent)?;
    assert_eq!(strokes.len(), 2);
    for (rect, transform) in strokes {
        assert_eq!(rect.size().height(), LinearMetrics::ICON_STROKE);
        assert_contained(box_bounds, rect, transform);
    }
    Ok(())
}

#[cfg(feature = "segmented")]
#[test]
fn selected_segments_keep_app_base_state_rules() -> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.segment]
        background = "#112233"
        border_color = "#445566"
        [rules.segment.focused]
        background = "#223344"
        border_color = "#556677"
        focus_ring = { color = "#778899", width = 2, offset = -3 }
        [rules.segment.disabled]
        opacity = 0.65
        "##,
    )?)?;
    let parent = offset_parent(&mut tree)?;
    let choice = Segmented::default();
    tree.mount(
        parent,
        choice.view("Layout", ["List", "Table"], typography(), |_| {})?,
    )?;
    let list = choice.node(0).ok_or("missing List segment")?;
    let table = choice.node(1).ok_or("missing Table segment")?;
    let custom_fill = Color::from_rgba8(0x11, 0x22, 0x33, 255);
    let focused_fill = Color::from_rgba8(0x22, 0x33, 0x44, 255);
    let focused_border = Color::from_rgba8(0x55, 0x66, 0x77, 255);
    let focus_color = Color::from_rgba8(0x77, 0x88, 0x99, 255);
    assert_eq!(tree.style(list)?.background, custom_fill);
    assert_eq!(
        tree.style(list)?.border_color,
        Color::from_rgba8(0x44, 0x55, 0x66, 255)
    );
    assert_eq!(fills(&mut tree, LinearPalette::light().accent)?.len(), 1);
    assert_eq!(ring(&mut tree, focus_color)?, None);

    tree.focus(list)?;
    assert_eq!(tree.style(list)?.background, focused_fill);
    assert_eq!(tree.style(list)?.border_color, focused_border);
    let (stroke, width) = ring(&mut tree, focus_color)?.ok_or("missing custom focus ring")?;
    assert_eq!(
        stroke.edges()[0],
        tree.bounds(list)?.edges()[0] + 3. + width / 2.
    );
    assert_eq!(fills(&mut tree, LinearPalette::light().accent)?.len(), 1);

    choice.set_selected(&mut tree, 1)?;
    choice.set_selected(&mut tree, 1)?;
    assert_eq!(choice.node(0), Some(list));
    assert_eq!(choice.node(1), Some(table));
    assert_eq!(tree.focused_node(), Some(table));
    assert_eq!(tree.style(list)?.background, custom_fill);
    assert_eq!(tree.style(table)?.background, focused_fill);
    assert_eq!(tree.style(table)?.border_color, focused_border);
    choice.set_enabled(&mut tree, false)?;
    assert!(tree.interaction_state(table)?.disabled);
    assert_eq!(tree.style(table)?.opacity, 0.65);
    assert_eq!(ring(&mut tree, focus_color)?, None);

    let combined = CONTROL_THEME.replace(
        "[rules.segment.focused]",
        "[rules.segment.focused]\nbackground = '#223344'\nborder_color = '#556677'",
    );
    tree.set_theme(Theme::from_toml(&combined)?)?;
    choice.set_enabled(&mut tree, true)?;
    tree.focus(table)?;
    assert_eq!(
        tree.style(table)?.background,
        LinearPalette::light().accent_container
    );
    assert_eq!(tree.style(table)?.border_color, focused_border);
    Ok(())
}

#[cfg(feature = "segmented")]
#[test]
fn segment_selection_combines_with_focus() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let parent = offset_parent(&mut tree)?;
    let choice = Segmented::default();
    let selection = Rc::new(Cell::new(0));
    let selected = selection.clone();
    tree.mount(
        parent,
        choice.view(
            "Presentation",
            ["List", "Table"],
            typography(),
            move |value| selected.set(value),
        )?,
    )?;
    let list = choice.node(0).ok_or("missing List segment")?;
    let table = choice.node(1).ok_or("missing Table segment")?;
    let indicator = tree.children(list)?[1];
    tree.layout(VIEWPORT)?;
    assert_eq!(
        tree.style(list)?.background,
        LinearPalette::light().accent_container
    );
    assert_eq!(
        tree.style(indicator)?.background,
        LinearPalette::light().accent
    );
    assert_eq!(
        tree.bounds(indicator)?.size().width(),
        LinearMetrics::SELECTION_INDICATOR_WIDTH
    );
    assert!(!tree.interaction_state(list)?.focused);
    let selected_bounds = tree.bounds(list)?;
    let indicator_bounds = tree.bounds(indicator)?;
    assert_eq!(
        indicator_bounds.origin().x(),
        selected_bounds.origin().x() + LinearMetrics::SPACE_1
    );
    let bars = fills(&mut tree, LinearPalette::light().accent)?;
    assert_eq!(bars.len(), 1);
    for (rect, transform) in bars {
        assert_eq!(rect, indicator_bounds);
        assert_contained(selected_bounds, rect, transform);
    }

    tree.focus(table)?;
    assert!(tree.interaction_state(table)?.focused);
    assert_eq!(
        tree.style(list)?.background,
        LinearPalette::light().accent_container
    );
    assert_ne!(
        tree.style(table)?.background,
        LinearPalette::light().accent_container
    );
    assert_eq!(
        ring_width(&mut tree, LinearPalette::light().focus_ring)?,
        Some(LinearMetrics::FOCUS_WIDTH)
    );

    tree.focus(list)?;
    send(&mut tree, key(KeyCode::ArrowRight, true))?;
    assert_eq!(selection.get(), 1);
    choice.set_selected(&mut tree, 1)?;
    assert_eq!(tree.focused_node(), Some(table));
    assert_eq!(
        tree.semantics(table)?.ok_or("missing segment")?.value,
        "true"
    );

    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(
        tree.style(table)?.background,
        LinearPalette::dark().accent_container
    );
    assert!(tree.interaction_state(table)?.focused);
    assert_eq!(
        ring_width(&mut tree, LinearPalette::dark().focus_ring)?,
        Some(LinearMetrics::FOCUS_WIDTH)
    );
    Ok(())
}

#[cfg(feature = "text-field")]
#[test]
fn field_publishes_current_value() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    let search = TextField::new("before");
    let id = tree.mount(tree.root(), search.view("Search", typography()))?;
    search
        .editor()
        .borrow_mut()
        .replace(0..6, "after", Duration::ZERO)?;
    search.sync_value(&mut tree)?;
    let semantics = tree.semantics(id)?.ok_or("missing search semantics")?;
    assert_eq!(
        (semantics.role.as_str(), semantics.value.as_str()),
        ("textbox", "after")
    );
    assert!(!semantics.actions.is_empty());
    Ok(())
}

#[cfg(feature = "scrollbar")]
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
            proposed.set(offset)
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

#[cfg(feature = "scrollbar")]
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
    assert_eq!(
        tree.semantics(track)?.ok_or("missing scrollbar")?.value,
        "50%"
    );
    let thumb = scrollbar.thumb_node().ok_or("missing thumb")?;
    assert!(tree.bounds(thumb)?.size().height() > 0.);
    Ok(())
}

#[test]
fn legacy_theme_document_only_contains_enabled_control_rules()
-> Result<(), Box<dyn std::error::Error>> {
    for (enabled, rule) in [
        (cfg!(feature = "button"), "[rules.button]"),
        (cfg!(feature = "toggle"), "[rules.checkbox]"),
        (cfg!(feature = "segmented"), "[rules.segments]"),
        (cfg!(feature = "text-field"), "[rules.text-field]"),
        (cfg!(feature = "scrollbar"), "[rules.scrollbar]"),
    ] {
        assert_eq!(CONTROL_THEME.contains(rule), enabled, "{rule}");
    }
    Theme::from_toml(CONTROL_THEME)?;
    Ok(())
}

#[cfg(any(feature = "button", feature = "segmented", feature = "text-field"))]
fn ring(
    tree: &mut UiTree,
    color: oxiview_base::Color,
) -> Result<Option<(oxiview_base::Rect, f64)>, Box<dyn std::error::Error>> {
    let painted = tree.paint(VIEWPORT, 1.)?;
    Ok(painted
        .scene
        .encode(painted.root)?
        .nodes
        .iter()
        .find_map(|draw| {
            if let EncodedNode::Draw {
                primitive: Primitive::Stroke(rect, _, width, Brush::Solid(candidate)),
                ..
            } = draw
                && *candidate == color
                && *width == LinearMetrics::FOCUS_WIDTH
            {
                Some((*rect, *width))
            } else {
                None
            }
        }))
}

#[cfg(feature = "segmented")]
fn ring_width(
    tree: &mut UiTree,
    color: oxiview_base::Color,
) -> Result<Option<f64>, Box<dyn std::error::Error>> {
    Ok(ring(tree, color)?.map(|(_, width)| width))
}

#[cfg(feature = "button")]
#[test]
fn mounting_and_installing_defaults_preserve_application_theme()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    let custom = Color::from_rgba8(0x12, 0x34, 0x56, 255);
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.button]\nbackground = '#123456'",
    )?)?;
    let button = Button::default();
    let id = tree.mount(tree.root(), button.view("Continue", typography(), || {}))?;
    assert_eq!(tree.style(id)?.background, custom);
    install_theme(&mut tree)?;
    assert_eq!(tree.style(id)?.background, custom);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::light().border_subtle
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(tree.style(id)?.background, custom);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().border_subtle
    );
    tree.layout(VIEWPORT)?;
    tree.focus(id)?;
    let bounds = tree.bounds(id)?;
    let (stroke, width) =
        ring(&mut tree, LinearPalette::dark().focus_ring)?.ok_or("missing ring")?;
    assert_eq!(width, LinearMetrics::FOCUS_WIDTH);
    let [left, top, right, bottom] = bounds.edges();
    let center_offset = LinearMetrics::FOCUS_OUTSET + width / 2.;
    assert_eq!(
        stroke.edges(),
        [
            left - center_offset,
            top - center_offset,
            right + center_offset,
            bottom + center_offset
        ]
    );
    Ok(())
}

#[cfg(feature = "button")]
#[test]
fn controls_apply_default_theme_automatically_on_mount() -> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    assert!(!tree.has_theme_fallback());
    let button = Button::default();
    let id = tree.mount(tree.root(), button.view("Continue", typography(), || {}))?;
    assert!(tree.has_theme_fallback());
    assert!(!install_theme(&mut tree)?);
    assert_eq!(tree.style(id)?.background, LinearPalette::light().elevated);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::light().border_subtle
    );
    tree.layout(VIEWPORT)?;
    tree.focus(id)?;
    let bounds = tree.bounds(id)?;
    let (stroke, width) =
        ring(&mut tree, LinearPalette::light().focus_ring)?.ok_or("missing ring")?;
    assert_eq!(width, LinearMetrics::FOCUS_WIDTH);
    let [left, top, right, bottom] = bounds.edges();
    let center_offset = LinearMetrics::FOCUS_OUTSET + width / 2.;
    assert_eq!(
        stroke.edges(),
        [
            left - center_offset,
            top - center_offset,
            right + center_offset,
            bottom + center_offset
        ]
    );

    let custom = Color::from_rgba8(0x12, 0x34, 0x56, 255);
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.button]\nbackground = '#123456'",
    )?)?;
    assert_eq!(tree.style(id)?.background, custom);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::light().border_subtle
    );
    let (stroke, _) = ring(&mut tree, LinearPalette::light().focus_ring)?.ok_or("missing ring")?;
    assert_eq!(stroke.edges()[0], left - center_offset);

    let mut preset = UiTree::with_text_system(system()?)?;
    preset.set_theme(Theme::from_toml(
        "version = 1\n[rules.button]\nbackground = '#123456'",
    )?)?;
    let preset_button = Button::default();
    let preset_id = preset.mount(
        preset.root(),
        preset_button.view("Continue", typography(), || {}),
    )?;
    assert!(preset.has_theme_fallback());
    assert_eq!(preset.style(preset_id)?.background, custom);
    assert_eq!(
        preset.style(preset_id)?.border_color,
        LinearPalette::light().border_subtle
    );
    Ok(())
}

#[cfg(feature = "button")]
#[test]
fn loading_buttons_inherit_app_disabled_rules_and_honor_variant_overrides()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.button]
        background = "#112233"
        [rules.button.disabled]
        background = "#223344"
        border_color = "#445566"
        opacity = 0.67
        [rules.button-primary.disabled]
        background = "#223344"
        border_color = "#445566"
        opacity = 0.67
        [rules.button-primary-loading]
        background = "#778899"
        "##,
    )?)?;
    let standard = Button::default();
    let primary = Button::default();
    let standard_id = tree.mount(tree.root(), standard.view("Save", typography(), || {}))?;
    let primary_id = tree.mount(
        tree.root(),
        primary.primary_view("Publish", typography(), || {}),
    )?;
    let custom_border = Color::from_rgba8(0x44, 0x55, 0x66, 255);
    let disabled_fill = Color::from_rgba8(0x22, 0x33, 0x44, 255);
    let primary_loading_fill = Color::from_rgba8(0x77, 0x88, 0x99, 255);
    for (button, id, fill) in [
        (standard, standard_id, disabled_fill),
        (primary, primary_id, primary_loading_fill),
    ] {
        button.set_loading(&mut tree, true)?;
        let indicator = tree.children(id)?[1];
        button.set_loading(&mut tree, true)?;
        assert_eq!(tree.children(id)?.get(1), Some(&indicator));
        assert_eq!(button.node(), Some(id));
        assert!(tree.interaction_state(id)?.disabled);
        assert_eq!(tree.style(id)?.background, fill);
        assert_eq!(tree.style(id)?.border_color, custom_border);
        assert_eq!(tree.style(id)?.opacity, 0.67);
        button.set_enabled(&mut tree, false)?;
        button.set_loading(&mut tree, false)?;
        assert!(tree.interaction_state(id)?.disabled);
        assert_eq!(tree.style(id)?.background, disabled_fill);
        assert!(!tree.contains(indicator));
        button.set_enabled(&mut tree, true)?;
        assert!(!tree.interaction_state(id)?.disabled);
        assert_eq!(tree.style(id)?.opacity, 1.);
    }
    assert_eq!(
        tree.style(standard_id)?.background,
        Color::from_rgba8(0x11, 0x22, 0x33, 255)
    );
    assert_eq!(
        tree.style(primary_id)?.background,
        LinearPalette::light().accent
    );
    Ok(())
}

#[cfg(feature = "button")]
#[test]
fn loading_buttons_stay_opaque_in_the_legacy_and_fallback_installations()
-> Result<(), Box<dyn std::error::Error>> {
    for legacy in [true, false] {
        let mut tree = UiTree::with_text_system(system()?)?;
        if legacy {
            tree.set_theme(Theme::from_toml(CONTROL_THEME)?)?;
        } else {
            install_theme(&mut tree)?;
        }
        let standard = Button::default();
        let primary = Button::default();
        let standard_id = tree.mount(tree.root(), standard.view("Save", typography(), || {}))?;
        let primary_id = tree.mount(
            tree.root(),
            primary.primary_view("Publish", typography(), || {}),
        )?;
        for (button, id) in [(standard, standard_id), (primary, primary_id)] {
            button.set_loading(&mut tree, true)?;
            assert_eq!(tree.style(id)?.opacity, 1.);
        }
    }
    Ok(())
}

#[cfg(feature = "button")]
#[test]
fn primary_button_uses_readable_hover_and_preserves_loading_geometry()
-> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let parent = offset_parent(&mut tree)?;
    let button = Button::default();
    let presses = Rc::new(Cell::new(0));
    let record = presses.clone();
    let id = tree.mount(
        parent,
        button.primary_view("Publish report", typography(), move || {
            record.set(record.get() + 1)
        }),
    )?;
    tree.layout(VIEWPORT)?;
    let button_bounds = tree.bounds(id)?;
    assert_eq!(
        button_bounds.size().height(),
        LinearMetrics::COMFORTABLE_CONTROL_MIN
    );
    assert_eq!(tree.style(id)?.background, LinearPalette::light().accent);
    let position = point(button_bounds, Point::new(6., 6.));
    send(
        &mut tree,
        WindowEvent::PointerMoved {
            position,
            timestamp: Duration::ZERO,
        },
    )?;
    assert_eq!(
        tree.style(id)?.background,
        LinearPalette::light().accent_hover
    );
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    assert_eq!(tree.style(id)?.background, LinearPalette::dark().accent);
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().accent_hover
    );
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert_eq!(presses.get(), 1);

    send(&mut tree, pointer(position, true))?;
    assert!(tree.interaction_state(id)?.pressed);
    button.set_loading(&mut tree, true)?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(presses.get(), 1);
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(id)?, button_bounds);
    assert_eq!(
        tree.semantics(id)?.ok_or("missing button semantics")?.value,
        "loading"
    );
    let indicator = tree.children(id)?[1];
    assert_eq!(
        tree.bounds(indicator)?.size(),
        Size::new(LinearMetrics::ICON_SM, LinearMetrics::ICON_SM)
    );
    assert_eq!(
        tree.style(tree.children(indicator)?[0])?.background,
        LinearPalette::dark().on_accent
    );
    let spinner_bounds = tree.bounds(indicator)?;
    assert_contained(
        button_bounds,
        spinner_bounds,
        oxiview_base::Affine::IDENTITY,
    );
    let dots = fills(&mut tree, LinearPalette::dark().on_accent)?;
    assert_eq!(dots.len(), 8);
    for (rect, transform) in dots {
        assert_contained(spinner_bounds, rect, transform);
    }
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    send(&mut tree, pointer(position, true))?;
    send(&mut tree, pointer(position, false))?;
    assert_eq!(presses.get(), 1);

    button.set_enabled(&mut tree, false)?;
    button.set_loading(&mut tree, false)?;
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(id)?, button_bounds);
    assert_eq!(tree.children(id)?.len(), 1);
    assert!(!tree.invoke_action(id, ACTIVATE)?);
    button.set_enabled(&mut tree, true)?;
    assert!(tree.invoke_action(id, ACTIVATE)?);
    assert_eq!(presses.get(), 2);
    Ok(())
}

#[cfg(feature = "button")]
#[test]
fn loading_rotation_respects_reduce_motion_and_releases_frame_demand()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_core::ReducedMotionPolicy;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let button = Button::default();
    tree.mount(tree.root(), button.view("Save", typography(), || {}))?;

    button.set_loading(&mut tree, true)?;
    assert!(tree.frame_demand().style_animation);
    tree.advance_style_transitions(Duration::from_millis(100))?;
    let first = spinner_transform(&mut tree)?;
    tree.advance_style_transitions(Duration::from_millis(325))?;
    assert_ne!(spinner_transform(&mut tree)?, first);
    button.set_loading(&mut tree, false)?;
    assert!(!tree.frame_demand().style_animation);

    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    button.set_loading(&mut tree, true)?;
    assert!(!tree.frame_demand().style_animation);
    let still = spinner_transform(&mut tree)?;
    tree.advance_style_transitions(Duration::from_millis(550))?;
    assert_eq!(spinner_transform(&mut tree)?, still);
    button.set_loading(&mut tree, false)?;
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[cfg(feature = "button")]
fn spinner_transform(
    tree: &mut UiTree,
) -> Result<oxiview_base::Affine, Box<dyn std::error::Error>> {
    let color = tree.linear_palette().text_secondary;
    fills(tree, color)?
        .into_iter()
        .find_map(|(rect, transform)| {
            (rect.size().width() == LinearMetrics::ICON_STROKE).then_some(transform)
        })
        .ok_or_else(|| "missing loading indicator".into())
}

#[cfg(feature = "text-field")]
#[test]
fn validation_field_inherits_app_base_styles_and_preserves_local_geometry()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::Color;

    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    tree.set_theme(Theme::from_toml(
        r##"
        version = 1
        [rules.text-field]
        background = "#112233"
        text_color = "#aabbcc"
        padding = 1
        [rules.text-field.focused]
        border_color = "#445566"
        focus_ring = { color = "#667788", width = 2, offset = 4 }
        [rules.text-field-error]
        border_color = "#aa5544"
        "##,
    )?)?;
    let field = TextField::new("Invalid");
    let host = tree.mount(
        tree.root(),
        field.view_with_validation("Name", typography()),
    )?;
    let id = field.node().ok_or("missing editor")?;
    tree.focus(id)?;
    tree.layout(VIEWPORT)?;
    let bounds = tree.bounds(id)?;
    let padding = tree.style(id)?.layout.padding;
    assert_eq!(padding.left, Length::Points(LinearMetrics::SPACE_3));
    field.set_error(&mut tree, Some("Enter a valid name"))?;
    let explanation = tree.children(host)?[1];
    field.set_error(&mut tree, Some("Enter a valid name"))?;
    assert_eq!(tree.children(host)?, &[id, explanation]);
    assert_eq!(field.node(), Some(id));
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(
        tree.style(id)?.background,
        Color::from_rgba8(0x11, 0x22, 0x33, 255)
    );
    assert_eq!(
        tree.style(id)?.border_color,
        Color::from_rgba8(0xaa, 0x55, 0x44, 255)
    );
    assert_eq!(tree.style(id)?.layout.padding, padding);
    let (stroke, width) = ring(&mut tree, Color::from_rgba8(0x66, 0x77, 0x88, 255))?
        .ok_or("missing custom focus ring")?;
    assert_eq!(stroke.edges()[0], bounds.edges()[0] - 4. - width / 2.);
    // Use vector glyphs so the scene exposes the inherited foreground color.
    let painted = tree.paint(VIEWPORT, 8.)?;
    assert!(
        painted
            .scene
            .encode(painted.root)?
            .nodes
            .iter()
            .any(|draw| matches!(
                draw, EncodedNode::Draw { primitive: Primitive::Glyph(glyph), .. }
                if glyph.color == Color::from_rgba8(0xaa, 0xbb, 0xcc, 255)
            ))
    );
    field.set_error(&mut tree, None)?;
    assert_eq!(tree.children(host)?, &[id]);
    assert_eq!(
        tree.style(id)?.border_color,
        Color::from_rgba8(0x44, 0x55, 0x66, 255)
    );
    Ok(())
}

#[cfg(feature = "text-field")]
#[test]
fn field_error_and_palette_updates_preserve_preedit() -> Result<(), Box<dyn std::error::Error>> {
    let mut tree = UiTree::with_text_system(system()?)?;
    install_theme(&mut tree)?;
    tree.set_state_transitions_enabled(false)?;
    let search = TextField::new("Search");
    let container = tree.mount(
        tree.root(),
        search.view_with_validation("Query", typography()),
    )?;
    let id = search.node().ok_or("missing editor")?;
    tree.focus(id)?;
    let initial = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("missing input session")?;
    let session = TextInputSession(initial.session);
    let event = TextInputEvent {
        session,
        revision: initial.input_revision,
        sequence: 1,
        edit: TextInputEdit::SetMarked {
            range: 0..0,
            text: "shi".into(),
            selection: 3..3,
        },
        timestamp: Duration::ZERO,
    };
    assert!(tree.apply_text_input_event(event, VIEWPORT)?);
    let bounds = tree.bounds(id)?;
    assert_eq!(
        bounds.size().height(),
        LinearMetrics::COMFORTABLE_CONTROL_MAX
    );
    search.set_error(&mut tree, Some("Enter a valid query"))?;
    let explanation = tree.children(container)?[1];
    tree.set_appearance_mode(AppearanceMode::Dark)?;
    tree.layout(VIEWPORT)?;
    assert_eq!(search.node(), Some(id));
    assert_eq!(tree.focused_node(), Some(id));
    assert_eq!(tree.bounds(id)?, bounds);
    assert_eq!(
        tree.style(id)?.layout.border_width,
        LinearMetrics::BORDER_WIDTH
    );
    assert_eq!(tree.style(id)?.border_color, LinearPalette::dark().error);
    assert_eq!(tree.style(id)?.background, LinearPalette::dark().elevated);
    assert!(tree.bounds(explanation)?.origin().y() > bounds.edges()[3]);
    let alert = tree
        .semantics(explanation)?
        .ok_or("missing validation semantics")?;
    assert_eq!(alert.role, "alert");
    assert_eq!(alert.label, "Enter a valid query");
    let (stroke, width) =
        ring(&mut tree, LinearPalette::dark().error)?.ok_or("missing error ring")?;
    assert_eq!(
        stroke.edges()[0],
        bounds.edges()[0] - LinearMetrics::FOCUS_OUTSET - width / 2.
    );
    let painted = tree.paint(VIEWPORT, 1.)?;
    assert!(
        painted
            .scene
            .encode(painted.root)?
            .nodes
            .iter()
            .any(|draw| matches!(
                draw,
                EncodedNode::Draw {
                    primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
                    ..
                } if *color == LinearPalette::dark().accent
                    && rect.size().height() == LinearMetrics::IME_UNDERLINE_WIDTH
            ))
    );
    let marked = tree
        .focused_editor_state(VIEWPORT)?
        .ok_or("input session ended")?;
    assert_eq!(marked.session, initial.session);
    assert_eq!(marked.marked, Some(0..3));
    assert_eq!(&marked.text, "shiSearch");
    assert_eq!(
        tree.semantics(id)?.ok_or("missing semantics")?.value,
        "Search"
    );

    assert!(tree.apply_text_input_event(
        TextInputEvent {
            session,
            revision: marked.input_revision,
            sequence: 2,
            edit: TextInputEdit::Commit {
                range: 0..3,
                text: "是".into(),
                kind: TextCommitKind::Composition,
            },
            timestamp: Duration::from_millis(1),
        },
        VIEWPORT,
    )?);
    search.sync_value(&mut tree)?;
    assert_eq!(
        tree.semantics(id)?.ok_or("missing semantics")?.value,
        "是Search"
    );
    search.set_error(&mut tree, None)?;
    assert!(!tree.contains(explanation));
    assert_eq!(
        tree.style(id)?.border_color,
        LinearPalette::dark().focus_ring
    );
    Ok(())
}
