use super::*;

#[test]
fn editing_a_paragraph_reuses_unchanged_shaping_on_both_sides() {
    let mut system = TextSystem::without_system_fonts();
    system
        .register_font(include_bytes!("../../tests/fonts/NotoSans.ttf").to_vec())
        .unwrap();
    let style = TextStyle {
        family: Some("Noto Sans".into()),
        ..TextStyle::default()
    };
    let old = system
        .layout_editable("first\nsecond\nthird", &style, Some(90.0))
        .unwrap();
    let new = system
        .update_editable_layout(
            &old,
            "first\nnew and longer second\nthird",
            &style,
            Some(90.0),
        )
        .unwrap();
    for index in [0, 2] {
        assert!(Arc::ptr_eq(
            &old.0.paragraphs[index].shape,
            &new.0.paragraphs[index].shape
        ));
    }
    assert!(!Arc::ptr_eq(
        &old.0.paragraphs[1].shape,
        &new.0.paragraphs[1].shape
    ));
    assert!(new.0.paragraphs[2].top > old.0.paragraphs[2].top);
}
