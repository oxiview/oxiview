use super::*;
use crate::Source;

#[test]
fn includes_plain_and_facade_paths_in_inline_modules() {
    let text = r#"
// 中文 👩‍💻 مرحبا
mod screen {
    oxi_module!(crate = ::oxiview; "mod.oxi", "theme.toml");
    oxi_module!("plain-mod.oxi");
    fn panel() {
        oxi_view!("plain.oxi");
        oxiview::oxi_view!(crate = ::oxiview; r"界面/facade.oxi");
        oxi_view!(crate = ::oxiview "missing-semicolon.oxi");
        oxi_module!("trailing.oxi" extra);
    }
}
"#;
    let result = analyze(text, None);
    assert!(result.problems.is_empty());
    let inclusions: Vec<_> = result
        .inclusions
        .iter()
        .map(|i| (i.path.as_str(), i.mode, text.get(i.range.clone())))
        .collect();
    assert_eq!(
        inclusions,
        [
            ("mod.oxi", Source::Module, Some("\"mod.oxi\"")),
            ("plain-mod.oxi", Source::Module, Some("\"plain-mod.oxi\"")),
            ("plain.oxi", Source::Fragment, Some("\"plain.oxi\"")),
            (
                "界面/facade.oxi",
                Source::Fragment,
                Some("r\"界面/facade.oxi\"")
            ),
        ]
    );
    assert!(result.inclusions.iter().all(|i| i.module == ["screen"]));
    assert_eq!(
        result
            .inclusions
            .iter()
            .map(|i| i.theme.as_deref())
            .collect::<Vec<_>>(),
        [Some("theme.toml"), None, None, None]
    );
}

fn declaration<'a>(
    analysis: &'a Analysis,
    name: &str,
    kind: Kind,
) -> Result<&'a Declaration, String> {
    analysis
        .declarations
        .iter()
        .find(|decl| decl.name == name && decl.kind == kind)
        .ok_or_else(|| format!("missing {kind:?} declaration for {name}"))
}

#[test]
fn rust_names_keep_lexical_scopes_and_receiver_evidence() -> Result<(), Box<dyn std::error::Error>>
{
    let text = r#"
mod ui {
    use crate::api::{self, panel::{make as build, *}, Props};
    extern crate self as widgets;
    struct Model { 字段: Props }
    impl Model {
        fn next(&self, 参数: Props) -> Model {}
    }
    fn scene(args: Props) {
        use crate::inner::Local;
        let 中文: Model = build(args);
        let handler = |item: Props| { 中文.next(item).字段 };
        view!(<Node style={args}/>);
    }
}
"#;
    let result = analyze(text, None);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let imports: Vec<_> = result
        .imports
        .iter()
        .map(|i| (i.name.as_str(), i.path.join("::"), i.extern_crate))
        .collect();
    assert_eq!(
        imports,
        [
            ("api", "crate::api".into(), false),
            ("build", "crate::api::panel::make".into(), false),
            ("*", "crate::api::panel".into(), false),
            ("Props", "crate::api::Props".into(), false),
            ("widgets", "crate".into(), true),
            ("Local", "crate::inner::Local".into(), false),
        ]
    );
    assert!(result.imports.iter().all(|i| i.module == ["ui"]));
    assert!(
        result
            .imports
            .last()
            .and_then(|i| text.get(i.scope.clone()))
            .is_some_and(|s| {
                s.starts_with('{') && s.contains("use crate::inner::Local;") && s.ends_with('}')
            })
    );

    check_scoped_declarations(text, &result)?;
    check_receiver_bindings(text, &result)
}

fn check_scoped_declarations(
    text: &str,
    result: &Analysis,
) -> Result<(), Box<dyn std::error::Error>> {
    let field = declaration(result, "字段", Kind::Field)?;
    assert!(matches!(&field.owner, Some(path)
        if path.segments == ["Model"] && text.get(path.at..).is_some_and(|s| s.starts_with("Model {"))));
    assert_eq!(text.get(field.selection.clone()), Some("字段"));
    assert_eq!(text.get(field.extent.clone()), Some("字段: Props"));
    let method = declaration(result, "next", Kind::Method)?;
    assert_eq!(method.detail, "fn next(&self, 参数: Props) -> Model");
    assert_eq!(method.input.clone().and_then(|r| text.get(r)), Some("参数"));
    assert!(matches!(&method.value, Some(ValueSource::Type(path)) if path.segments == ["Model"]));
    assert!(matches!(&method.owner, Some(path)
        if path.segments == ["Model"] && text.get(path.at..).is_some_and(|s| s.starts_with("Model {"))));
    let parameter = declaration(result, "参数", Kind::Local)?;
    assert_eq!(text.get(parameter.scope.clone()), Some(""));

    let local = declaration(result, "中文", Kind::Local)?;
    assert!(matches!(&local.value, Some(ValueSource::Type(p))
        if p.segments == ["Model"] && text.get(p.at..).is_some_and(|s| s.starts_with("Model ="))));
    assert!(
        text.get(local.scope.clone())
            .is_some_and(|s| s.trim_start().starts_with("let handler"))
    );
    let closure_arg = declaration(result, "item", Kind::Local)?;
    assert_eq!(
        text.get(closure_arg.scope.clone()),
        Some("{ 中文.next(item).字段 }")
    );

    Ok(())
}

fn check_receiver_bindings(
    text: &str,
    result: &Analysis,
) -> Result<(), Box<dyn std::error::Error>> {
    let method_at = text.find("next(item)").ok_or("missing call")?;
    let field_at = text.find("字段 }").ok_or("missing field access")?;
    assert!(matches!(result.bindings.get(&method_at), Some(bound)
        if text.get(bound.range.clone()) == Some("next") &&
            matches!(&bound.binding, Binding::Member { receiver: ValueSource::Name(path), usage: MemberUse::Method, .. }
                if path.segments == ["中文"] && text.get(path.at..).is_some_and(|s| s.starts_with("中文.next")))));
    assert!(matches!(result.bindings.get(&field_at), Some(bound)
        if text.get(bound.range.clone()) == Some("字段") &&
            matches!(&bound.binding, Binding::Member { receiver: ValueSource::Member(at), usage: MemberUse::Field, .. }
                if *at == method_at)));
    assert!(
        result
            .bindings
            .values()
            .any(|bound| text.get(bound.range.clone()) == Some("style")
                && matches!(
                    &bound.binding,
                    Binding::Member {
                        usage: MemberUse::Attribute,
                        ..
                    }
                ))
    );
    Ok(())
}

#[test]
fn module_analysis_recovers_complete_items_before_an_unclosed_tag()
-> Result<(), Box<dyn std::error::Error>> {
    let prefix = r#"crate = ::oxiview;
use crate::api::Props;
pub view 中文(p: Props) { <Node id={"👩‍💻"}><Btn props={p}/></Node> }
pub style palette() { layout: LayoutStyle { width: 1 }, ..base }
fn مرحبا() {}
"#;
    let incomplete = format!("{prefix}view editing(p: Props) {{ <Node");
    for (text, valid) in [(prefix, true), (incomplete.as_str(), false)] {
        let result = analyze(text, Some(Source::Module));
        assert_eq!(result.problems.is_empty(), valid, "{:?}", result.problems);
        assert!(
            result
                .problems
                .iter()
                .all(|p| text.get(p.range.clone()).is_some())
        );
        assert_eq!(result.imports.len(), 1);
        assert!(
            result
                .imports
                .iter()
                .any(|i| i.name == "Props" && i.path == ["crate", "api", "Props"])
        );
        for (name, kind) in [
            ("中文", Kind::View),
            ("palette", Kind::Style),
            ("مرحبا", Kind::Function),
        ] {
            let decl = declaration(&result, name, kind)?;
            assert_eq!(text.get(decl.selection.clone()), Some(name));
            assert!(
                text.get(decl.extent.clone())
                    .is_some_and(|s| s.ends_with('}'))
            );
        }
        let view = declaration(&result, "中文", Kind::View)?;
        assert_eq!(view.input.clone().and_then(|r| text.get(r)), Some("p"));
        assert!(
            result
                .declarations
                .iter()
                .all(|decl| decl.name != "editing")
        );
        let props_at = text.find("props={p}").ok_or("missing props attribute")?;
        assert!(matches!(result.bindings.get(&props_at), Some(bound)
            if text.get(bound.range.clone()) == Some("props")
                && matches!(&bound.binding, Binding::Props(path) if path.segments == ["Btn"])));
    }
    Ok(())
}

#[test]
fn fragment_bindings_slice_exact_tokens_after_unicode() -> Result<(), Box<dyn std::error::Error>> {
    let text = r#"crate = ::oxiview;
<Node id={"中文 👩‍💻 مرحبا"}><ui::Btn props={p.next().字段}/></Node>"#;
    let result = analyze(text, Some(Source::Fragment));
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let expected = ["Node", "id", "props", "next", "字段", "Node"];
    assert_eq!(
        result
            .bindings
            .values()
            .map(|b| text.get(b.range.clone()))
            .collect::<Vec<_>>(),
        expected.map(Some)
    );
    assert!(result.bindings.iter().all(|(at, b)| *at == b.range.start));
    let open = text.find("Node").ok_or("missing opening tag")?;
    let close = text.rfind("Node").ok_or("missing closing tag")?;
    for at in [open, close] {
        assert!(
            matches!(result.bindings.get(&at).map(|b| &b.binding), Some(Binding::Item(path))
            if path.at == open && path.segments == ["oxiview", "node"])
        );
    }
    let props_at = text.find("props").ok_or("missing props token")?;
    assert!(
        matches!(result.bindings.get(&props_at).map(|b| &b.binding), Some(Binding::Props(path))
        if path.segments == ["ui", "Btn"] && text.get(path.at..).is_some_and(|s| s.starts_with("ui::Btn")))
    );
    for (token, expected_usage) in [
        ("id=", MemberUse::Attribute),
        ("next", MemberUse::Method),
        ("字段", MemberUse::Field),
    ] {
        let at = text.find(token).ok_or("missing member token")?;
        assert!(matches!(result.bindings.get(&at).map(|b| &b.binding),
            Some(Binding::Member { usage, .. }) if *usage == expected_usage));
    }
    Ok(())
}

#[test]
fn fragment_diagnostics_keep_the_offending_token_or_document_end() {
    let text = r#"<Node id={"👩‍💻"}><Btn unexpected={1}/></Node>"#;
    let result = analyze(text, Some(Source::Fragment));
    assert!(matches!(result.problems.as_slice(), [problem]
        if text.get(problem.range.clone()) == Some("unexpected")
            && problem.message.contains("component tags accept props")));
    assert_eq!(
        result
            .bindings
            .values()
            .map(|b| text.get(b.range.clone()))
            .collect::<Vec<_>>(),
        [Some("Node"), Some("id"), Some("Node")]
    );

    let text = "/* 中文 👩‍💻 */ <Node";
    let result = analyze(text, Some(Source::Fragment));
    assert!(matches!(result.problems.as_slice(), [problem]
        if problem.range == (text.len()..text.len()) && problem.message.contains("end of input")));
    assert!(result.bindings.is_empty());
}

#[test]
fn synthetic_spans_keep_valid_extents_and_local_scopes() -> syn::Result<()> {
    let text = "中文";
    let name: syn::Ident = syn::parse_str(text)?;
    let mut index = Index {
        text,
        result: Analysis::default(),
        module: Vec::new(),
        scope: 0..text.len(),
        owner: None,
    };
    let decl = index.declare(&name, Kind::Local, 1..(text.len() + 1), text.len() + 1);
    assert!(matches!(decl, Some(d) if d.extent == d.selection && d.detail == text));

    let pat = Pat::parse_single.parse_str(text)?;
    let reversed = Range { start: 3, end: 0 };
    index.bind(&pat, reversed, 0..text.len());
    index.bind(&pat, 1..text.len(), 0..text.len());
    assert_eq!(index.result.declarations.len(), 1);

    let function = syn::parse2::<syn::ItemFn>(quote::quote!(fn lowered(#pat: Props) {}))?;
    index.function_body(&function.sig, &function.block);
    assert_eq!(index.result.declarations.len(), 2);
    assert!(matches!(index.result.declarations.last(), Some(local)
        if local.selection == (0..text.len()) && local.scope == (0..0)));
    Ok(())
}

#[test]
fn releasing_span_cache_repeatedly_preserves_new_document_offsets() {
    let thread = std::thread::spawn(|| {
        for comment in ["中文", "👩‍💻", "مرحبا", "e\u{301}"] {
            crate::release_span_cache();
            crate::release_span_cache();
            let text = format!("// {comment}\nfn 中文() {{ let r#type = 1; }}");
            let result = analyze(&text, None);
            assert!(result.problems.is_empty());
            for (name, spelling) in [("中文", "中文"), ("type", "r#type")] {
                let offset = text.rfind(spelling);
                assert!(
                    matches!(result.identifiers.get(name).map(Vec::as_slice), Some([r])
                    if Some(r.start) == offset && text.get(r.clone()) == Some(spelling))
                );
            }
        }
        crate::release_span_cache();
    });
    assert!(thread.join().is_ok());
}
