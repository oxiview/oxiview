use super::*;

#[test]
fn ast_distinguishes_builtin_and_component_tags_and_keeps_closing_span() -> Result<()> {
    let source = "<Node><node/><widgets::Node/><CustomTag props={p}/></Node>";
    let parsed = syn::parse_str::<ViewInput>(source)?;
    let Node::Element {
        tag,
        closing: Some(closing),
        children,
        ..
    } = parsed.root
    else {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "expected a paired tag",
        ));
    };
    assert!(builtin(&tag));
    assert_eq!(source.get(closing.byte_range()), Some("Node"));
    let child_tags: Vec<_> = children
        .iter()
        .filter_map(|child| match child {
            Node::Element {
                tag,
                closing: None,
                attributes,
                ..
            } => Some((
                tag.to_token_stream().to_string(),
                builtin(tag),
                attributes.len(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        child_tags,
        [
            ("node".into(), true, 0),
            ("widgets :: Node".into(), false, 0),
            ("CustomTag".into(), false, 1)
        ]
    );
    Ok(())
}

#[test]
fn expands_builder_attributes_and_components_with_and_without_props() -> Result<()> {
    let parsed = syn::parse_str::<ViewInput>(
        "crate = ::oxiview; <Node id={1}><node></node><CustomTag props={p}/><widgets::icon/></Node>",
    )?;
    let expected = quote!(
        ::oxiview::node()
            .id(1)
            .child(::oxiview::node())
            .child(::oxiview::component(move || ::core::result::Result::Ok(
                CustomTag(p)
            )))
            .child(::oxiview::component(move || ::core::result::Result::Ok(
                widgets::icon()
            )))
    );
    assert_eq!(expand(parsed)?.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn preserves_multistatement_blocks_and_unwraps_single_expressions() -> Result<()> {
    for (source, expected) in [
        ("{child}", quote!(child)),
        (
            "{ let x = 1; child(x) }",
            quote!({
                let x = 1;
                child(x)
            }),
        ),
        (
            "<Node><node>{child}{ let x = 1; child(x) }</node></Node>",
            quote!(
                ::oxiview_core::node().child(::oxiview_core::node().child(child).child({
                    let x = 1;
                    child(x)
                }))
            ),
        ),
    ] {
        assert_eq!(
            expand(syn::parse_str(source)?)?.to_string(),
            expected.to_string()
        );
    }
    Ok(())
}

#[test]
fn reports_specific_grammar_errors() {
    for (source, expected) in [
        ("", "expected a view tag or a Rust {expression} child"),
        (
            "<Node/><Node/>",
            "view! expects one root; wrap siblings in a Node",
        ),
        ("<Node></Other>", "closing tag does not match Node"),
        ("<Node>", "missing closing tag for Node"),
        ("<Node a={1} a={2}/>", "duplicate view property"),
        (
            "<Node a=1/>",
            "view property values must be Rust expressions in braces",
        ),
    ] {
        let diagnostic = syn::parse_str::<ViewInput>(source)
            .err()
            .map(|error| error.to_string());
        assert!(
            diagnostic
                .as_ref()
                .is_some_and(|message| message.contains(expected)),
            "for {source:?}, expected {expected:?}, got {diagnostic:?}"
        );
    }
}

#[test]
fn component_props_are_explicit() -> Result<()> {
    let parsed = syn::parse_str::<ViewInput>("<CustomTag color={1}/>")?;
    assert!(
        matches!(expand(parsed), Err(error) if error.to_string().contains("component tags accept props"))
    );
    Ok(())
}

#[test]
fn nesting_limit_accepts_64_levels_and_rejects_65() -> Result<()> {
    let nested = |depth: usize| {
        format!(
            "{}<node/>{}",
            "<Node>".repeat(depth - 1),
            "</Node>".repeat(depth - 1)
        )
    };
    expand(syn::parse_str(&nested(64))?)?;
    let problem = syn::parse_str::<ViewInput>(&nested(65)).err();
    assert_eq!(
        problem.map(|error| error.to_string()).as_deref(),
        Some("view! nesting exceeds 64 levels")
    );
    Ok(())
}
