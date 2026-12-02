use super::*;

fn slices(source: &str, kind: Source) -> Vec<(&str, String)> {
    let problems = lint_oxi(source, kind);
    assert!(problems.windows(2).all(|pair| {
        (pair[0].range.start, pair[0].range.end, &pair[0].message)
            <= (pair[1].range.start, pair[1].range.end, &pair[1].message)
    }));
    problems
        .into_iter()
        .map(|problem| (source.get(problem.range).unwrap(), problem.message))
        .collect()
}

#[test]
fn comment_lint_recovers_from_invalid_unicode_source() {
    let source = "\u{feff}//! 🐍\r\n/*! 👩‍💻 /* nested */ */\r\n<!-- 中文 -->\r\n<";
    let problems = slices(source, Source::Fragment);
    assert_eq!(
        problems.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
        ["//! 🐍", "/*! 👩‍💻 /* nested */ */", "<!--",]
    );
    assert!(problems[0].1.contains("inner doc"));
    assert!(problems[2].1.contains("HTML"));
    let source = "/*! unclosed مرحبا";
    assert_eq!(slices(source, Source::Module)[0].0, source);
}

#[test]
fn comment_lint_ignores_literals_lifetime_syntax_and_comment_contents() {
    let source = concat!(
        "// a note containing //! <!-- and /*!\n",
        "/** Outer doc. */\n",
        "pub view panel<'a>(a: &'a str) {\n",
        "    let b = b\"//! <!--\";\n",
        "    let c = cr#\"/*! <!--\"#;\n",
        "    <Node id={r#\"<!-- /*! //! \u{200e}\"#}>{(\"\\\"//!<!--/*!\", '\\u{1f40d}', '\\'', b'/', a)}</Node>\n",
        "}",
    );
    assert!(
        crate::analyze(source, Some(Source::Module))
            .problems
            .is_empty()
    );
    assert!(lint_oxi(source, Source::Module).is_empty());
    for input in ["<Node/>", "<Node>{\"🐍\"}</Node>", "<ui::r#match/>"] {
        assert!(lint_oxi(input, Source::Fragment).is_empty(), "{input}");
    }
}

#[test]
fn file_length_lint_points_to_the_start_of_line_181() {
    let allowed = "// 👩‍💻\r\n".repeat(180);
    assert!(lint_oxi(&allowed, Source::Module).is_empty());
    let source = format!("{allowed} e\u{301} <");
    for kind in [Source::Module, Source::Fragment] {
        let [only] = lint_oxi(&source, kind)
            .try_into()
            .unwrap_or_else(|problems: Vec<_>| {
                panic!("expected one file length diagnostic: {problems:?}")
            });
        assert_eq!(only.range, allowed.len()..allowed.len());
    }
}

#[test]
fn module_lint_flags_raw_rust_items_and_allows_uses_and_directives() {
    let raw = [
        "struct A;",
        "enum E {}",
        "trait T {}",
        "impl T for A {}",
        "fn foo() {}",
        "const C: u8 = 1;",
        "static S: u8 = 1;",
        "type Alias = A;",
        "mod sub {}",
        "union U { a: u8 }",
        "macro_rules! foo { () => {} }",
        "extern crate foo;",
        "extern \"C\" { fn foreign(); }",
    ];
    let source = format!("crate = ::oxiview;\nuse crate::Thing;\n{}", raw.join("\n"));
    let problems = slices(&source, Source::Module);
    assert_eq!(
        problems.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
        raw
    );
    assert!(problems.iter().all(|(_, message)| message.contains(".rs")));
}

#[test]
fn exported_documentation_lint_uses_only_public_and_crate_visibility() {
    let source = concat!(
        "pub view public() { <Node/> }\n",
        "pub(crate) style crate_visible() {}\n",
        "/// By convention.\npub style documented() {}\n",
        "#[doc = \"Documented by an attribute.\"]\npub(crate) view explicit() { <Node/> }\n",
        "pub(super) view parent_only() { <Node/> }\n",
        "pub(in crate::scope) style restricted() {}\n",
        "view private() { <Node/> }\n",
    );
    let problems = slices(source, Source::Module);
    assert_eq!(
        problems.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
        ["public", "crate_visible",]
    );
    assert!(
        problems
            .iter()
            .all(|(_, message)| message.contains("Rustdoc"))
    );
}

#[test]
fn naming_lint_selects_the_offending_identifiers() {
    let source = concat!(
        "view render_shell() { <Node/> }\n",
        "view build_shell() { <Node/> }\n",
        "view make_shell() { <Node/> }\n",
        "view create_shell() { <Node/> }\n",
        "view draw_shell() { <Node/> }\n",
        "view 中文() { <Node/> }\n",
        "view r#Type() { <Node/> }\n",
        "view r#type() { <Node/> }\n",
        "style base_style() {}\n",
        "style Layout() {}\n",
        "style style() {}\n",
    );
    let problems = slices(source, Source::Module);
    assert_eq!(
        problems.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
        [
            "render_shell",
            "build_shell",
            "make_shell",
            "create_shell",
            "draw_shell",
            "中文",
            "r#Type",
            "base_style",
            "Layout",
            "style",
        ]
    );
}

#[test]
fn tag_lint_checks_lowercase_builtin_and_final_component_segment() {
    let source = "<Node>{\"🐍\"}<node/><UPPER::utf8_name/><components::مرحبا/><ui::Fancy/></Node>";
    let problems = slices(source, Source::Fragment);
    assert_eq!(
        problems.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
        ["node", "مرحبا", "Fancy",]
    );
    let module = format!("\u{feff}view primary() {{ {source} }}");
    assert_eq!(slices(&module, Source::Module), problems);
}

#[test]
fn parameter_lint_distinguishes_bare_bool_and_reports_the_parameter_extent() {
    let source = concat!(
        "view many(a: T, b: T, c: T, d: T) { <Node/> }\n",
        "style boolean(a: bool, b: bool, c: bool) {}\n",
        "view qualified(a: bool, b: ::core::primitive::bool, c: &bool) { <Node/> }\n",
        "style many_style_types(a: A, b: B, c: C, d: D) {}\n",
    );
    let problems = lint_oxi(source, Source::Module);
    assert_eq!(problems.len(), 3);
    assert_eq!(
        source.get(problems[0].range.clone()),
        Some("(a: T, b: T, c: T, d: T)")
    );
    assert_eq!(
        problems[1].range.start,
        source.find("b: bool").unwrap() + "b: ".len()
    );
    assert_eq!(source.get(problems[1].range.clone()), Some("bool"));
    assert_eq!(
        source.get(problems[2].range.clone()),
        Some("(a: A, b: B, c: C, d: D)")
    );
}

#[test]
fn setup_lint_reports_only_the_let_crossing_the_limit() {
    let setup = "let _ = 1;\n".repeat(12);
    let allowed = format!("view panel() {{\n{setup}log(); <Node/>\n}}");
    assert!(lint_oxi(&allowed, Source::Module).is_empty());
    let invalid = format!("view panel() {{\n{setup}log(); let _ = \"👩‍💻\"; <Node/>\n}}");
    let problems = lint_oxi(&invalid, Source::Module);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].range.start, invalid.rfind("let ").unwrap());
    assert_eq!(invalid.get(problems[0].range.clone()), Some("let"));
}

#[test]
fn nesting_lint_starts_at_the_seventh_tag() {
    for (ancestors, count) in [(5, 0), (6, 1), (7, 2)] {
        let fragment = format!(
            "{}<slot/>{}",
            "<Node>".repeat(ancestors),
            "</Node>".repeat(ancestors)
        );
        assert_eq!(lint_oxi(&fragment, Source::Fragment).len(), count);
        let module = format!("view panel() {{ {fragment} }}");
        let problems = slices(&module, Source::Module);
        assert_eq!(problems.len(), count);
        if let Some((tag, message)) = problems.last() {
            assert_eq!(*tag, "slot");
            assert!(message.contains("nesting"));
        }
    }
}

#[test]
fn attribute_lint_checks_unwrapped_statements_and_original_line_numbers() {
    let source = concat!(
        "<Node id={value; other} focusable={value;}\r\n",
        "    style={\r\n        call(\r\n            \"e\u{301}\")\r\n    }\r\n",
        "    style_patch={\n        call()\n    }\n",
        "    on_mount={move || { a(); b() }}\n",
        "    on_action={{ a(); b() }}\n",
        ">\n    {a(); b()}\n</Node>",
    );
    let problems = slices(source, Source::Fragment);
    assert_eq!(
        problems.iter().map(|(text, _)| *text).collect::<Vec<_>>(),
        [
            "{value; other}",
            "{value;}",
            "{\r\n        call(\r\n            \"e\u{301}\")\r\n    }",
        ]
    );
    assert!(problems[0].1.contains("single expression"));
    assert!(problems[2].1.contains("3 lines"));
}

#[test]
fn malformed_markup_does_not_repeat_parser_diagnostics() {
    for (source, kind) in [
        ("view 中文() { <node>", Source::Module),
        ("<node invalid=", Source::Fragment),
        ("<UI id={1}/>", Source::Fragment),
    ] {
        assert!(lint_oxi(source, kind).is_empty());
        assert!(!crate::analyze(source, Some(kind)).problems.is_empty());
    }
}

#[test]
fn explicit_role_sets_check_each_literal_including_mixed_dynamic_pairs() {
    let fragment = r##"<Node theme_type={"toolbar"}>
    <Node theme_variant={(r#"absent"#, known())}/>
    <Node theme_variant={(BASE, "typo")}/>
    <Node theme_variant={roles()}/>
    <Node theme_type={"Bad!"}/>
</Node>"##;
    let roles = BTreeSet::from(["toolbar".to_owned()]);
    let module = format!("// 🐍\r\nview panel() {{ {fragment} }}");
    for (src, kind) in [
        (fragment, Source::Fragment),
        (module.as_str(), Source::Module),
    ] {
        let unknown = unknown_theme_roles(src, kind, &roles);
        assert_eq!(
            unknown
                .iter()
                .map(|p| &src[p.range.clone()])
                .collect::<Vec<_>>(),
            [r##"r#"absent"#"##, r#""typo""#],
        );
        let all = lint_oxi_with_roles(src, kind, &roles);
        assert_eq!(all.len(), 3);
        assert!(unknown.iter().all(|p| all.contains(p)));
        assert_eq!(lint_oxi(src, kind), all[2..]);
    }
}
