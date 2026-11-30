use super::*;

#[test]
fn type_sources_unwrap_references_and_parentheses() -> syn::Result<()> {
    let source = "&(crate::r#type::中文<u8>)";
    let ty = syn::parse_str(source)?;
    assert!(matches!(type_source(&ty), Some(ValueSource::Type(path))
            if path.segments == ["crate", "type", "中文"] && path.at == 2));
    for source in ["(A, B)", "<T as Trait>::Output", "_"] {
        assert!(type_source(&syn::parse_str(source)?).is_none(), "{source}");
    }
    Ok(())
}

#[test]
fn expression_sources_distinguish_calls_names_literals_and_members() -> syn::Result<()> {
    let call = syn::parse_str("{ let 中文 = 1; crate::make(中文) }")?;
    assert!(
        matches!(expression_source(&call), Some(ValueSource::Call(path))
        if path.segments == ["crate", "make"] && path.at == "{ let 中文 = 1; ".len())
    );
    let name = syn::parse_str("&(r#type)")?;
    assert!(
        matches!(expression_source(&name), Some(ValueSource::Name(path))
        if path.segments == ["type"] && path.at == 2)
    );
    let literal = syn::parse_str("crate::Props { label: \"👩‍💻\" }")?;
    assert!(
        matches!(expression_source(&literal), Some(ValueSource::Type(path))
        if path.segments == ["crate", "Props"] && path.at == 0)
    );
    for (source, member) in [("中文.method()", "method"), ("中文.字段", "字段")] {
        assert!(matches!(
            expression_source(&syn::parse_str(source)?),
            Some(ValueSource::Member(at)) if source.get(at..) == source.find(member).and_then(|i| source.get(i..))
        ));
    }
    for source in ["{ make(); }", "(|| make())()", "unknown!(<Node />)"] {
        assert!(
            expression_source(&syn::parse_str(source)?).is_none(),
            "{source}"
        );
    }
    Ok(())
}

#[test]
fn view_values_follow_the_root_and_facade_override() -> syn::Result<()> {
    for (source, expected) in [
        ("view!(<Node/>)", ["oxiview_core", "node"]),
        ("view!(crate = ::ui; <Btn/>)", ["ui", "component"]),
    ] {
        let tag = source.find('<').map(|at| at + 1);
        assert!(matches!(expression_source(&syn::parse_str(source)?),
            Some(ValueSource::Call(path)) if path.segments == expected && Some(path.at) == tag));
    }
    assert!(matches!(
        expression_source(&syn::parse_str("view!({r#type})")?),
        Some(ValueSource::Name(path)) if path.segments == ["type"] && path.at == 7
    ));
    Ok(())
}

#[test]
fn recording_rejects_invalid_spans_and_keeps_the_first_binding() {
    let text = "中文";
    let item = |at| {
        Binding::Item(SourcePath {
            segments: vec!["node".into()],
            at,
        })
    };
    let props = |at| {
        Binding::Props(SourcePath {
            segments: vec!["Button".into()],
            at,
        })
    };
    let member = |at| Binding::Member {
        receiver: ValueSource::Member(at),
        name: "method".into(),
        usage: MemberUse::Method,
    };
    let mut uses = BTreeMap::new();
    for (range, binding) in [
        (0..0, item(0)),
        (1..3, item(0)),
        (3..5, item(3)),
        (3..7, item(0)),
        (Range { start: 3, end: 0 }, item(0)),
        (0..3, item(1)),
        (0..3, props(7)),
        (3..6, member(2)),
    ] {
        record(&mut uses, text, range, binding);
    }
    assert!(uses.is_empty());

    record(&mut uses, text, 0..3, item(0));
    record(&mut uses, text, 0..6, member(3));
    record(&mut uses, text, 3..6, props(text.len()));
    assert_eq!(uses.len(), 2);
    assert!(matches!(uses.get(&0), Some(bound)
        if bound.range == (0..3) && matches!(&bound.binding, Binding::Item(path) if path.at == 0)));
    assert!(matches!(uses.get(&3), Some(bound)
        if matches!(&bound.binding, Binding::Props(path) if path.at == text.len())));
}

#[test]
fn member_uses_select_the_expected_declaration_kind() {
    assert_eq!(MemberUse::Attribute.declaration(), Kind::Method);
    assert_eq!(MemberUse::Method.declaration(), Kind::Method);
    assert_eq!(MemberUse::Field.declaration(), Kind::Field);
}
