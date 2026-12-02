//! Exercises retained hints against native editing, palette changes and accessibility.

use super::*;
use crate::{NodeSemantics, SemanticRole};

fn glyph_colors(tree: &mut UiTree) -> Vec<Color> {
    let painted = tree.paint(viewport(), 5.0).unwrap();
    painted
        .scene
        .encode(painted.root)
        .unwrap()
        .nodes
        .into_iter()
        .filter_map(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::Glyph(glyph),
                ..
            } => Some(glyph.color),
            _ => None,
        })
        .collect()
}

#[test]
fn empty_editors_paint_only_the_first_hint_line_and_follow_the_window_palette() {
    for mode in [EditMode::SingleLine, EditMode::MultiLine] {
        let (fonts, style) = fixture();
        let mut tree = UiTree::with_text_system(fonts).unwrap();
        let editor = Editable::new("", mode);
        let id = tree
            .mount(
                tree.root(),
                editable_text(editor.clone(), style.clone())
                    .style(field(10.0, 10.0, 132.0, 60.0))
                    .semantics(NodeSemantics::new(SemanticRole::TextBox, "Find"))
                    .editor_placeholder("Ab\nsecond line"),
            )
            .unwrap();
        tree.focus(id).unwrap();
        assert_eq!(
            glyph_colors(&mut tree),
            vec![LinearPalette::light().text_muted; 2]
        );
        let empty = snapshot(&mut tree);
        assert_eq!(empty.text, "");
        assert_eq!(empty.selection, Selection::caret(0));
        assert_eq!(tree.semantics(id).unwrap().unwrap().value, "");
        assert!(tree.set_appearance_mode(AppearanceMode::Dark).unwrap());
        assert_eq!(
            glyph_colors(&mut tree),
            vec![LinearPalette::dark().text_muted; 2]
        );
        assert_eq!(snapshot(&mut tree).caret, empty.caret);

        let mark = native(
            &empty,
            1,
            TextInputEdit::SetMarked {
                range: 0..0,
                text: "pre".into(),
                selection: 3..3,
            },
        );
        assert!(tree.apply_text_input_event(mark, viewport()).unwrap());
        assert_eq!(glyph_colors(&mut tree), vec![style.color; 3]);
        assert_eq!(editor.editor().borrow().source(), "");
        assert_eq!(tree.semantics(id).unwrap().unwrap().value, "");
        let marked = snapshot(&mut tree);
        let cancel = native(&marked, 2, TextInputEdit::Cancel);
        assert!(tree.apply_text_input_event(cancel, viewport()).unwrap());
        assert_eq!(
            glyph_colors(&mut tree),
            vec![LinearPalette::dark().text_muted; 2]
        );

        assert!(tree.set_editor_source(id, "X").unwrap());
        assert_eq!(glyph_colors(&mut tree), vec![style.color]);
        assert_eq!(tree.semantics(id).unwrap().unwrap().value, "X");
        assert!(tree.set_editor_source(id, "").unwrap());
        assert!(tree.set_editor_placeholder(id, "Y").unwrap());
        assert_eq!(
            glyph_colors(&mut tree),
            vec![LinearPalette::dark().text_muted]
        );
        assert!(tree.set_editor_placeholder(id, "").unwrap());
        assert!(glyph_colors(&mut tree).is_empty());
    }
}

#[test]
fn editor_weight_rebuilds_shaped_geometry_and_restores_the_original_weight() {
    let (fonts, mut style) = fixture();
    style.weight = 325;
    let editor = Editable::new("Variable typography", EditMode::SingleLine);
    let mut tree = UiTree::with_text_system(fonts).unwrap();
    tree.set_theme(Theme::from_toml("version = 1\n[rules.selected]\ntext_weight = 600").unwrap())
        .unwrap();
    let id = tree
        .mount(
            tree.root(),
            editable_text(editor, style)
                .theme_type("plain")
                .style(field(10.0, 10.0, 230.0, 36.0)),
        )
        .unwrap();
    tree.focus(id).unwrap();
    let width = |tree: &mut UiTree| snapshot(tree).layout.bounds().size().width();
    let original = width(&mut tree);
    assert!(tree.set_theme_type(id, "selected").unwrap());
    assert_ne!(width(&mut tree), original);
    assert!(tree.set_theme_type(id, "plain").unwrap());
    assert_eq!(width(&mut tree), original);
}
