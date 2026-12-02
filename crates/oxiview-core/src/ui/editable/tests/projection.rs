//! Checks native editing queries against the caret transform actually emitted by the Scene.

use super::*;
use oxiview_base::Affine;
use oxiview_style::TransformOrigin;

#[test]
fn native_ime_tracks_the_rendered_caret_and_ranges_under_nested_center_scales() {
    let (fonts, style) = fixture();
    let mut tree = UiTree::with_text_system(fonts).unwrap();
    let parent_style = field(14.0, 20.0, 230.0, 100.0);
    let parent = tree.append(tree.root(), parent_style.clone()).unwrap();
    let editor_style = field(22.0, 10.0, 160.0, 40.0);
    let field = tree
        .mount(
            parent,
            editable_text(Editable::new("abc", EditMode::SingleLine), style.clone())
                .style(editor_style.clone()),
        )
        .unwrap();
    tree.focus(field).unwrap();
    let before = snapshot(&mut tree);
    let mark = native(
        &before,
        1,
        TextInputEdit::SetMarked {
            range: 0..0,
            text: "me".into(),
            selection: 2..2,
        },
    );
    assert!(tree.apply_text_input_event(mark, viewport()).unwrap());
    let before = snapshot(&mut tree);
    let before_platform = before.clone().into_platform();
    let (range, fragment) = before.first_rect(0..2).unwrap();
    tree.set_style(
        parent,
        Style {
            transform_origin: TransformOrigin::CENTER,
            scale: 0.75,
            ..parent_style
        },
    )
    .unwrap();
    tree.set_style(
        field,
        Style {
            transform_origin: TransformOrigin::CENTER,
            scale: 0.5,
            ..editor_style
        },
    )
    .unwrap();
    let painted = tree.paint(viewport(), 1.0).unwrap();
    let transform = painted
        .scene
        .encode(painted.root)
        .unwrap()
        .nodes
        .into_iter()
        .find_map(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
                transform,
                ..
            } if rect == before.caret && color == style.color => Some(transform),
            _ => None,
        })
        .unwrap();
    assert_ne!(transform, Affine::IDENTITY);
    let project = |rect: Rect| {
        let [x0, y0, x1, y1] = rect.edges();
        let start = transform.transform_point(Point::new(x0, y0));
        let end = transform.transform_point(Point::new(x1, y1));
        Rect::new(start.x(), start.y(), end.x(), end.y())
    };
    let after = snapshot(&mut tree);
    assert_eq!(after.caret, project(before.caret));
    assert_eq!(after.viewport, project(before.viewport));
    assert_eq!(after.first_rect(0..2), Some((range, project(fragment))));
    let point = fragment.origin();
    assert_eq!(
        after.character_index_at_point(transform.transform_point(point)),
        before.character_index_at_point(point)
    );
    assert_eq!(after.marked, before.marked);
    let platform = after.into_platform();
    assert!(platform.is_valid());
    assert_eq!(platform.caret, project(before.caret));
    assert_eq!(platform.geometry.len(), before_platform.geometry.len());
    for (actual, original) in platform.geometry.iter().zip(before_platform.geometry) {
        assert_eq!(actual.range, original.range);
        assert_eq!(actual.rect, project(original.rect));
    }
}
