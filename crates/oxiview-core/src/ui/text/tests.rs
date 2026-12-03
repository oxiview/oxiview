use super::super::{UiError, UiTree, component, editable_text, node};
use super::{rich_text, text};
use crate::{EditMode, Editable, TextStyle};
use oxiview_base::Size;
use oxiview_text::{RichText, TextSystem};
use std::{cell::RefCell, rc::Rc};

fn registered_fonts() -> Rc<RefCell<TextSystem>> {
    let mut system = TextSystem::without_system_fonts();
    system
        .register_font(include_bytes!("../../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())
        .unwrap();
    Rc::new(RefCell::new(system))
}

fn noto(size: f64) -> TextStyle {
    TextStyle {
        font_size: size,
        family: Some("Noto Sans".into()),
        ..TextStyle::default()
    }
}

#[test]
fn selected_label_weight_remeasures_and_restores_its_original_paragraph() {
    let fonts = registered_fonts();
    let mut tree = UiTree::with_text_system(Rc::clone(&fonts)).unwrap();
    let base = TextStyle {
        weight: 325,
        ..noto(18.0)
    };
    let source = "Segment";
    let theme = oxiview_style::Theme::from_toml(
        "version = 1\n[rules.segment-label-selected]\ntext_weight = 600",
    )
    .unwrap();
    tree.set_theme(theme).unwrap();
    let id = tree
        .mount(
            tree.root(),
            text(source, base.clone()).theme_type("segment-label"),
        )
        .unwrap();
    let size = |tree: &mut UiTree| {
        tree.layout(Size::new(400.0, 80.0)).unwrap();
        tree.text_size(id).unwrap()
    };
    let original = size(&mut tree);
    let revision = tree.node(id).unwrap().content_revision;
    assert!(tree.set_theme_type(id, "segment-label-selected").unwrap());
    let bold = size(&mut tree);
    assert_ne!(original.width(), bold.width());
    let expected = fonts
        .borrow_mut()
        .layout(
            source,
            &TextStyle {
                weight: 600,
                ..base
            },
            None,
        )
        .unwrap()
        .size();
    assert_eq!(bold.width(), expected.width());
    assert!(tree.set_theme_type(id, "segment-label").unwrap());
    assert_eq!(size(&mut tree), original);
    assert_eq!(tree.node(id).unwrap().content_revision, revision + 2);
}

fn system_of(tree: &UiTree, id: crate::NodeId) -> Rc<RefCell<TextSystem>> {
    Rc::clone(&tree.arena.texts.get(id.slot).unwrap().system)
}

#[test]
fn new_tree_defers_text_system_until_use_or_mount() {
    let tree = UiTree::new().unwrap();
    assert!(tree.visual.text_system.get().is_none());
    assert!(tree.visual.mounting_text_system.is_none());
    let created = tree.text_system();
    assert!(Rc::ptr_eq(tree.visual.text_system.get().unwrap(), &created));

    let mut tree = UiTree::new().unwrap();
    assert!(tree.visual.text_system.get().is_none());
    tree.mount(tree.root(), text("Hi", TextStyle::default()))
        .unwrap();
    assert!(tree.visual.text_system.get().is_some());

    let mut tree = UiTree::new().unwrap();
    assert!(tree.visual.text_system.get().is_none());
    let editor = Editable::new("Hi", EditMode::SingleLine);
    tree.mount(tree.root(), editable_text(editor, TextStyle::default()))
        .unwrap();
    assert!(tree.visual.text_system.get().is_some());
}

#[test]
fn with_text_system_supplies_deterministic_fonts_to_text_and_editors() {
    let fonts = registered_fonts();
    let style = noto(18.0);
    let mut tree = UiTree::with_text_system(Rc::clone(&fonts)).unwrap();
    let label = tree.mount(tree.root(), text("Ag", style.clone())).unwrap();
    let editor = Editable::new("Ag", EditMode::SingleLine);
    tree.mount(tree.root(), editable_text(editor, style.clone()))
        .unwrap();
    tree.layout(Size::new(200.0, 80.0)).unwrap();
    let measured = tree.text_size(label).unwrap();
    let expected = fonts
        .borrow_mut()
        .layout("Ag", &style, Some(measured.width()))
        .unwrap()
        .size();
    assert_eq!(measured.width(), expected.width());
    assert!(Rc::ptr_eq(&system_of(&tree, label), &fonts));
    assert!(Rc::ptr_eq(&tree.text_system(), &fonts));

    let options = oxiview_window::WindowRunOptions::active();
    let mut configured = UiTree::with_options_and_text_system(options, Rc::clone(&fonts)).unwrap();
    assert!(Rc::ptr_eq(&configured.text_system(), &fonts));
    let rich = configured
        .mount(configured.root(), rich_text(RichText::plain("Ag"), style))
        .unwrap();
    assert!(Rc::ptr_eq(&system_of(&configured, rich), &fonts));
}

#[test]
fn view_text_system_overrides_a_subtree_without_replacing_the_tree_system() {
    let tree_fonts = registered_fonts();
    let override_fonts = registered_fonts();
    let nested_fonts = registered_fonts();
    let style = noto(16.0);
    let mut tree = UiTree::with_text_system(Rc::clone(&tree_fonts)).unwrap();
    let installed = tree.text_system();

    let parent = tree
        .mount(
            tree.root(),
            node()
                .text_system(Rc::clone(&override_fonts))
                .child(text("child", style.clone()))
                .child(
                    node()
                        .text_system(Rc::clone(&nested_fonts))
                        .child(text("nested", style.clone())),
                )
                .child(text("kept", style.clone())),
        )
        .unwrap();
    let children = tree.children(parent).unwrap();
    let nested = tree.children(children[1]).unwrap()[0];
    assert!(Rc::ptr_eq(&system_of(&tree, children[0]), &override_fonts));
    assert!(Rc::ptr_eq(&system_of(&tree, nested), &nested_fonts));
    assert!(Rc::ptr_eq(&system_of(&tree, children[2]), &override_fonts));

    let outside = tree
        .mount(tree.root(), text("outside", style.clone()))
        .unwrap();
    assert!(Rc::ptr_eq(&system_of(&tree, outside), &tree_fonts));
    assert!(Rc::ptr_eq(&tree.text_system(), &installed));
    assert!(tree.visual.mounting_text_system.is_none());

    let from_component = tree
        .mount(
            tree.root(),
            component({
                let style = style.clone();
                let inner = Rc::clone(&nested_fonts);
                move || Ok(text("from-component", style).text_system(inner))
            })
            .text_system(Rc::clone(&override_fonts)),
        )
        .unwrap();
    assert!(Rc::ptr_eq(
        &system_of(&tree, from_component),
        &override_fonts
    ));

    let inner_only = tree
        .mount(
            tree.root(),
            component({
                let style = style.clone();
                let inner = Rc::clone(&nested_fonts);
                move || Ok(text("inner-only", style).text_system(inner))
            }),
        )
        .unwrap();
    assert!(Rc::ptr_eq(&system_of(&tree, inner_only), &nested_fonts));
    assert!(Rc::ptr_eq(&tree.text_system(), &tree_fonts));

    let mut broken = node();
    broken
        .setup
        .push(Box::new(|_, _, _| Err(UiError::View("fail".into()))));
    assert!(
        tree.mount(
            tree.root(),
            node().text_system(Rc::clone(&override_fonts)).child(broken),
        )
        .is_err()
    );
    assert!(tree.visual.mounting_text_system.is_none());
    assert!(Rc::ptr_eq(&tree.text_system(), &tree_fonts));
    let after_failure = tree.mount(tree.root(), text("after", style)).unwrap();
    assert!(Rc::ptr_eq(&system_of(&tree, after_failure), &tree_fonts));
}

#[test]
fn span_box_text_scaling_preserves_reservations_and_scales_border_geometry() {
    use oxiview_base::{Color, CornerRadii};
    use oxiview_platform::SystemPreferences;
    use oxiview_scene::{Brush, NodeKind, Primitive};
    use oxiview_text::{InlineBoxSpec, TextSpan, TextSpanStyle};

    let fill = Color::from_rgba8(120, 40, 180, 255);
    let content = RichText::new(
        "xrun",
        vec![TextSpan {
            range: 1..4,
            style: TextSpanStyle {
                background: Some(fill),
                border_color: Some(fill),
                border_width: 1.0,
                corner_radii: CornerRadii::uniform(3.0),
                horizontal_padding: 2.0,
                ..Default::default()
            },
        }],
    )
    .unwrap()
    .with_inline_boxes([InlineBoxSpec {
        id: 9,
        index: 0,
        width: 12.0,
        height: 8.0,
        baseline: None,
    }])
    .unwrap();
    let mut tree = UiTree::with_text_system(registered_fonts()).unwrap();
    let id = tree
        .mount(tree.root(), rich_text(content, noto(16.0)))
        .unwrap();
    let viewport = Size::new(400.0, 100.0);
    for text_scale in [1.0, 1.5] {
        tree.set_system_preferences(SystemPreferences {
            text_scale: Some(text_scale),
            ..Default::default()
        })
        .unwrap();
        let painted = tree.paint(viewport, 1.0).unwrap();
        let root = tree.painted_content_node(id).unwrap();
        let children = painted.scene.children(Some(root)).unwrap();
        let NodeKind::Draw(Primitive::Fill(rect, radii, Brush::Solid(color))) =
            painted.scene.content(children[0]).unwrap()
        else {
            panic!("missing capsule fill")
        };
        assert_eq!(*color, fill);
        assert_eq!(*radii, CornerRadii::uniform(3.0 * text_scale));
        assert!(
            rect.origin().x() > 12.0,
            "leading reservation survives text scaling"
        );
        assert!(matches!(
            painted.scene.content(children[1]).unwrap(),
            NodeKind::Draw(Primitive::Stroke(_, _, width, _)) if *width == text_scale
        ));
    }
}
