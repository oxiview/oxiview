//! Stable syntax corpus oracle. Mirrors the range and formatting checks in fuzz/syntax_scenarios.rs.

use oxiview_syntax::{
    Analysis, Binding, BoundUse, Declaration, Import, Inclusion, Problem, Source, ValueSource,
    analyze, format_oxi, lint_oxi, release_span_cache,
};
use std::ops::Range;

pub(super) fn oxi_syntax(input: &[u8]) {
    check_source(&String::from_utf8_lossy(input));

    // A byte cut can split UTF-8 even when the whole input decodes losslessly.
    let cut = |hi: usize, lo: usize| {
        let byte = |i| input.get(i).copied().unwrap_or_default();
        usize::from(u16::from_be_bytes([byte(hi), byte(lo)])) % (input.len() + 1)
    };
    let (a, b) = (cut(0, 1), cut(2, 3));
    check_source(&String::from_utf8_lossy(&input[a.min(b)..a.max(b)]));
    check_source(&mix_fragments(input));
}

fn mix_fragments(input: &[u8]) -> String {
    const FRAGMENTS: &[&str] = &[
        "crate = ::oxiview;\n",
        "pub view demo(p: Props) {\n",
        "style card() { layout: Layout { width: 1 } }\n",
        "<Node style={s} id={1}>",
        "</Node>",
        "<Btn props={p}/>",
        "{ child }",
        "{ let x = 1; child(x) }",
        "oxi_view!(crate = ::oxiview; \"a.oxi\");\n",
        "use a::{b as c, *};\n",
        "fn f() {}\n",
        "// e\u{301} 👩‍💻 中文 مرحبا\n",
        "\"👩‍💻\"",
        "e\u{301}",
        "中文",
        "مرحبا",
        "<",
        ">",
        "{",
        "}",
        "\n",
        "r#type",
    ];
    let mut bytes = input.iter().copied();
    let (prefix, suffix) = match bytes.next().unwrap_or_default() % 4 {
        0 => ("", ""),
        1 => ("pub view panel(p: Props) { <Node>", "</Node> }"),
        2 => ("crate = ::oxiview; <Node>", "</Node>"),
        _ => ("fn panel() {", "}"),
    };
    let mut source = String::from(prefix);
    for byte in bytes.take(24) {
        source.push_str(FRAGMENTS[usize::from(byte) % FRAGMENTS.len()]);
    }
    source.push_str(suffix);
    source
}

pub(super) fn check_source(source: &str) {
    check_analysis_ranges(source);
    check_formatting(source);
    release_span_cache();
}

fn check_analysis_ranges(source: &str) {
    for mode in [None, Some(Source::Module), Some(Source::Fragment)] {
        let Analysis {
            declarations,
            imports,
            inclusions,
            problems,
            identifiers,
            bindings,
        } = analyze(source, mode);
        let range = |field: &str, range: &Range<usize>| {
            assert!(
                range.start <= range.end && source.get(range.clone()).is_some(),
                "{field}: invalid range {range:?} in {mode:?} for {source:?}"
            );
        };
        let offset = |field: &str, at| {
            assert!(
                source.is_char_boundary(at),
                "{field}: invalid offset {at} in {mode:?} for {source:?}"
            );
        };
        let value_source = |value: &ValueSource| match value {
            ValueSource::Type(path) | ValueSource::Call(path) | ValueSource::Name(path) => {
                offset("value source path", path.at);
            }
            ValueSource::Member(at) => offset("value source member", *at),
        };

        for Declaration {
            selection,
            extent,
            scope,
            input,
            owner,
            value,
            ..
        } in &declarations
        {
            range("declaration selection", selection);
            range("declaration extent", extent);
            range("declaration scope", scope);
            if let Some(input) = input {
                range("declaration input", input);
            }
            if let Some(owner) = owner {
                offset("declaration owner", owner.at);
            }
            if let Some(value) = value {
                value_source(value);
            }
        }
        for Import { scope, .. } in &imports {
            range("import scope", scope);
        }
        for Inclusion { range: literal, .. } in &inclusions {
            range("inclusion", literal);
        }
        for Problem { range: problem, .. } in &problems {
            range("problem", problem);
        }
        for identifier in identifiers.values().flatten() {
            range("identifier", identifier);
        }
        for (
            at,
            BoundUse {
                range: token,
                binding,
            },
        ) in &bindings
        {
            offset("binding key", *at);
            assert_eq!(*at, token.start);
            range("binding token", token);
            match binding {
                Binding::Item(path) | Binding::Props(path) => offset("binding path", path.at),
                Binding::Member { receiver, .. } => value_source(receiver),
            }
        }
    }
}

fn check_formatting(source: &str) {
    for kind in [Source::Module, Source::Fragment] {
        let check = |text: &str, problem: &Problem| {
            assert!(
                problem.range.start <= problem.range.end
                    && text.get(problem.range.clone()).is_some(),
                "invalid tooling range {problem:?} in {kind:?} for {text:?}"
            );
        };
        for problem in lint_oxi(source, kind) {
            check(source, &problem);
        }
        match format_oxi(source, kind) {
            Ok(formatted) => {
                assert_eq!(
                    format_oxi(&formatted, kind).as_ref(),
                    Ok(&formatted),
                    "{source:?}"
                );
                for problem in lint_oxi(&formatted, kind) {
                    check(&formatted, &problem);
                }
            }
            Err(problem) => check(source, &problem),
        }
    }
}
