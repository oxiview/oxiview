use super::*;

#[test]
fn inline_fragment_and_named_views_emit_the_handwritten_builder_calls() -> Result<()> {
    let source = "<Node style={value}><Node/></Node>";
    let builder = quote!(
        ::oxiview_core::node()
            .style(value)
            .child(::oxiview_core::node())
    );
    let root = view::expand(syn::parse_str::<ViewInput>(source)?)?;
    assert_eq!(root.to_string(), builder.to_string());
    let named = module.parse_str(&format!("pub view sample(value: u32) {{ {source} }}"))?;
    let expected = quote!(pub fn sample(value: u32) -> ::oxiview_core::View { #builder });
    assert_eq!(named.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn typed_styles_forward_baseline_alignment() -> Result<()> {
    let style = module.parse_str(
        "pub style label() {
            layout: LayoutStyle {
                align_items: Alignment::Baseline,
                align_self: Some(Alignment::Baseline),
                ..Default::default()
            }
        }",
    )?;
    let expected = quote! {
        pub fn label() -> ::oxiview_style::Style {
            ::oxiview_style::Style {
                layout: LayoutStyle {
                    align_items: Alignment::Baseline,
                    align_self: Some(Alignment::Baseline),
                    ..Default::default()
                },
                ..::core::default::Default::default()
            }
        }
    };
    assert_eq!(style.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn setup_blocks_and_qualified_calls_precede_the_root() -> Result<()> {
    let view = module.parse_str(
        "view panel(mut n: u32) {
        { n += 1; }
        <u32 as Default>::default();
        <Node style={n}/>
    }",
    )?;
    let expected = quote! {
        fn panel(mut n: u32) -> ::oxiview_core::View {
            { n += 1; }
            <u32 as Default>::default();
            ::oxiview_core::node().style(n)
        }
    };
    assert_eq!(view.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn facade_paths_rewrite_view_and_style_items() -> Result<()> {
    let source = "
        pub view sample(value: u32) { <Node style={value}/> }
        pub style label() {
            layout: LayoutStyle {
                align_items: Alignment::Baseline,
                ..Default::default()
            }
        }
    ";
    let core: Path = syn::parse_str("::oxiview")?;
    let style: Path = syn::parse_str("::oxiview::style")?;
    let from_paths =
        (|input: ParseStream<'_>| module_with_paths(input, &core, &style, None, &mut |_| {}))
            .parse_str(source)?;
    let from_directive = module.parse_str(&format!("crate = ::oxiview; {source}"))?;
    let expected = quote! {
        pub fn sample(value: u32) -> ::oxiview::View {
            ::oxiview::node().style(value)
        }
        pub fn label() -> ::oxiview::style::Style {
            ::oxiview::style::Style {
                layout: LayoutStyle {
                    align_items: Alignment::Baseline,
                    ..Default::default()
                },
                ..::core::default::Default::default()
            }
        }
    };
    assert_eq!(from_paths.to_string(), expected.to_string());
    assert_eq!(from_directive.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn explicit_inner_crate_overrides_the_facade_default() -> Result<()> {
    let core: Path = syn::parse_str("::oxiview")?;
    let style: Path = syn::parse_str("::oxiview::style")?;
    let named =
        (|input: ParseStream<'_>| module_with_paths(input, &core, &style, None, &mut |_| {}))
            .parse_str("pub view sample() { crate = ::custom; <Node/> }")?;
    let expected = quote!(
        pub fn sample() -> ::custom::View {
            ::custom::node()
        }
    );
    assert_eq!(named.to_string(), expected.to_string());

    let fragment = (|input: ParseStream<'_>| ViewInput::parse_with_default_core(input, &core))
        .parse_str("crate = ::custom; <Node/>")
        .and_then(view::expand)?;
    assert_eq!(fragment.to_string(), quote!(::custom::node()).to_string());

    let inherited = (|input: ParseStream<'_>| ViewInput::parse_with_default_core(input, &core))
        .parse_str("<Node/>")
        .and_then(view::expand)?;
    assert_eq!(inherited.to_string(), quote!(::oxiview::node()).to_string());
    Ok(())
}

#[test]
fn include_accepts_a_file_literal_or_a_facade_prefix() -> Result<()> {
    let plain: IncludeInput = syn::parse_str(r#""sample.oxi""#)?;
    assert_eq!(plain.name.value(), "sample.oxi");
    assert_eq!(
        plain.core.to_token_stream().to_string(),
        quote!(::oxiview_core).to_string()
    );
    assert_eq!(
        plain.style.to_token_stream().to_string(),
        quote!(::oxiview_style).to_string()
    );

    let facade: IncludeInput = syn::parse_str(r#"crate = ::oxiview; "sample.oxi""#)?;
    assert_eq!(facade.name.value(), "sample.oxi");
    assert_eq!(
        facade.core.to_token_stream().to_string(),
        quote!(::oxiview).to_string()
    );
    assert_eq!(
        facade.style.to_token_stream().to_string(),
        quote!(::oxiview::style).to_string()
    );

    let missing_eq = syn::parse_str::<IncludeInput>(r#"crate ::oxiview; "sample.oxi""#);
    assert!(matches!(missing_eq, Err(error) if error.to_string().contains("crate = path")));
    assert!(syn::parse_str::<IncludeInput>(r#"crate = ::oxiview "sample.oxi""#).is_err());
    assert!(syn::parse_str::<IncludeInput>("crate = ::oxiview;").is_err());
    assert!(syn::parse_str::<IncludeInput>(r#""sample.oxi" extra"#).is_err());
    Ok(())
}

#[test]
fn mixed_module_preserves_rust_items_attributes_and_generic_view_signature() -> Result<()> {
    let generated = module.parse_str(
        r#"
        use crate::model::Props;
        struct Model<T>(T);
        fn helper<T>(value: T) -> T { value }
        /// Renders a panel.
        #[expect(non_snake_case, reason = "fixture preserves outer attributes")]
        pub view Panel<T>(value: T) where T: Into<Props> {
            let p = helper(value).into();
            <Control props={p}/>
        }
        "#,
    )?;
    let expected = quote! {
        use crate::model::Props;
        struct Model<T>(T);
        fn helper<T>(value: T) -> T { value }
        #[doc = " Renders a panel."]
        #[expect(non_snake_case, reason = "fixture preserves outer attributes")]
        pub fn Panel<T>(value: T) -> ::oxiview_core::View where T: Into<Props> {
            let p = helper(value).into();
            ::oxiview_core::component(move || ::core::result::Result::Ok(Control(p)))
        }
    };
    assert_eq!(generated.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn styles_preserve_explicit_spread_and_default_only_when_omitted() -> Result<()> {
    let generated = module.parse_str(
        r#"
        crate = ::oxiview;
        #[expect(unused, reason = "fixture preserves outer attributes")]
        pub style card(base: Style) { layout: LayoutStyle { width: 1 }, ..base }
        pub style default_card() { layout: LayoutStyle { width: 2 } }
        pub style empty() {}
        "#,
    )?;
    let expected = quote! {
        #[expect(unused, reason = "fixture preserves outer attributes")]
        pub fn card(base: Style) -> ::oxiview::style::Style {
            ::oxiview::style::Style { layout: LayoutStyle { width: 1 }, ..base }
        }
        pub fn default_card() -> ::oxiview::style::Style {
            ::oxiview::style::Style {
                layout: LayoutStyle { width: 2 },
                ..::core::default::Default::default()
            }
        }
        pub fn empty() -> ::oxiview::style::Style {
            ::oxiview::style::Style { ..::core::default::Default::default() }
        }
    };
    assert_eq!(generated.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn inner_crate_override_does_not_change_sibling_items() -> Result<()> {
    let generated = module.parse_str(
        r#"
        crate = ::oxiview;
        view first() { crate = crate::ui; <Node/> }
        view second() { <node/> }
        style third() { ..base }
        "#,
    )?;
    let expected = quote! {
        fn first() -> crate::ui::View { crate::ui::node() }
        fn second() -> ::oxiview::View { ::oxiview::node() }
        fn third() -> ::oxiview::style::Style { ::oxiview::style::Style { ..base } }
    };
    assert_eq!(generated.to_string(), expected.to_string());
    Ok(())
}

#[test]
fn rejects_non_field_style_bodies_trailing_tokens_and_bad_directives() {
    for source in [
        "style card() { make_style() }",
        "style card() { width: 1; extra }",
        "style card() { .. }",
        "view demo() { <Node/>; trailing }",
        "crate = ::oxiview view demo() { <Node/> }",
        "view demo() { crate = ; <Node/> }",
    ] {
        assert!(module.parse_str(source).is_err(), "accepted {source:?}");
    }
    let trailing = module.parse_str("view demo() { <Node/> <Node/> }");
    assert!(matches!(trailing, Err(error) if error.to_string().contains("expects one root")));
}

#[test]
fn explicit_theme_associations_validate_both_file_grammars() -> Result<()> {
    let directive: IncludeInput =
        syn::parse_str(r#"crate = ::oxiview; "src/main.oxi", r"theme.toml""#)?;
    assert_eq!(
        directive.theme.as_ref().map(LitStr::value).as_deref(),
        Some("theme.toml")
    );

    let fragment = r#"<Node theme_variant={("button", "misspelled")}/>"#;
    let module = format!("view panel() {{ {fragment} }}");
    let roles = BTreeSet::from(["button".into()]);
    let error = view::expand_with_roles(syn::parse_str(fragment)?, Some(&roles)).unwrap_err();
    assert_eq!(&fragment[error.span().byte_range()], r#""misspelled""#);
    let error = (|input: ParseStream<'_>| {
        module_with_paths(
            input,
            &directive.core,
            &directive.style,
            Some(&roles),
            &mut |_| {},
        )
    })
    .parse_str(&module)
    .unwrap_err();
    assert_eq!(&module[error.span().byte_range()], r#""misspelled""#);
    Ok(())
}

#[test]
fn external_role_errors_locate_repeated_spelling_after_unicode_and_comments() -> Result<()> {
    let fragment = "// \"Bad!\"\r\n<Node>\r\n    {\"🐍\"} {r#\"Bad!\"#}\r\n    <Node theme_type={r#\"Bad!\"#}/>\r\n    <Node theme_variant={(\"Bad!\", role())}/>\r\n</Node>";
    let error = view::expand(syn::parse_str(fragment)?).unwrap_err();
    let report = diagnostics::file_error(
        fragment,
        Source::Fragment,
        None,
        "card.oxi",
        Span::call_site(),
        error,
    )
    .to_string();
    assert!(
        report.contains("card.oxi:4:23: invalid theme_type"),
        "{report}"
    );
    assert!(
        report.contains("card.oxi:5:27: invalid theme_variant"),
        "{report}"
    );
    Ok(())
}
