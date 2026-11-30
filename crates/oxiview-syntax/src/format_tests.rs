use super::*;
use crate::{analyze, oxi, view};
use syn::parse::Parser;

fn formatted(source: &str, kind: Source) -> String {
    let output = format_oxi(source, kind).unwrap_or_else(|err| panic!("{err:?}: {source}"));
    assert_eq!(format_oxi(&output, kind).as_ref(), Ok(&output), "{source}");
    assert!(analyze(&output, Some(kind)).problems.is_empty(), "{output}");
    output
}

#[test]
fn module_sections_reorder_and_keep_item_comments_attached() {
    let source = concat!(
        "// File header\n",
        "/// Private style doc\n",
        "style panel() { opacity: 1.0 }\n",
        "use crate::z;\n",
        "// Why the helper is local\n",
        "view helper() { <Node/> }\n",
        "struct Raw;\n",
        "#[cfg(test)]\n",
        "fn raw() {\n\tlet _ = 1;  \n}\n",
        "// Why the view is exported\n",
        "/// Public view doc\n",
        "pub(crate) view screen( p : Ui ) { <node></node> }\n",
        "/// Public style doc\n",
        "pub style overlay() { }\n",
        "pub(super) view other() { <Node/> }\n",
    );
    let expected = concat!(
        "// File header\n\n",
        "use crate::z;\n\n",
        "struct Raw;\n\n",
        "#[cfg(test)]\nfn raw() {\n    let _ = 1;\n}\n\n",
        "// Why the view is exported\n/// Public view doc\n",
        "pub(crate) view screen(p: Ui) {\n    <Node/>\n}\n\n",
        "pub(super) view other() {\n    <Node/>\n}\n\n",
        "// Why the helper is local\nview helper() {\n    <Node/>\n}\n\n",
        "/// Public style doc\npub style overlay() {}\n\n",
        "/// Private style doc\nstyle panel() {\n    opacity: 1.0,\n}\n",
    );
    assert_eq!(formatted(source, Source::Module), expected);
}

#[test]
fn imports_merge_shared_prefixes_and_wrap_wide_groups() {
    let source = concat!(
        "// Header\ncrate=::oxiview;\n",
        "pub(crate) use a::Z; pub(crate) use a::X;\n",
        "#[cfg(unix)] use a::{Y, X};\n",
        "use a::B; use a::{self, x as y, A, B}; use a; use a::nested::c; use a::nested::b;\n",
        "use ::a::Q; use ::a::P;\n",
        "use long_prefix::VeryLongPathComponentWithAMeaningfulPublicName;\n",
        "use long_prefix::AnotherLongPathComponentWithAnEvenLongerDescriptiveName;\n",
    );
    let expected = concat!(
        "// Header\n\ncrate = ::oxiview;\n\n",
        "use ::a::{P, Q};\n",
        "use a::{self, A, B, nested::{b, c}, x as y};\n",
        "use long_prefix::{\n",
        "    AnotherLongPathComponentWithAnEvenLongerDescriptiveName,\n",
        "    VeryLongPathComponentWithAMeaningfulPublicName,\n",
        "};\n",
        "#[cfg(unix)] use a::{Y, X};\n",
        "pub(crate) use a::{X, Z};\n",
    );
    assert_eq!(formatted(source, Source::Module), expected);
}

#[test]
fn imports_preserve_comments_aliases_and_empty_groups() {
    let source = concat!(
        "view region() { <Node/> }\n",
        "// Before the first import\n",
        "use lib::b as B; // Suffix note\n",
        "// Within the same prefix\n",
        "use lib::{self as lib_alias, a, z::*};\n",
        "use lib::{ /* keep qualifier */ c, d };\n",
        "use unused::{};\n",
    );
    let output = formatted(source, Source::Module);
    assert!(
        output.starts_with(
            "// Before the first import\n// Suffix note\n// Within the same prefix\n/* keep qualifier */\n\n"
        )
    );
    assert!(output.contains("use lib::{self as lib_alias, a, b as B, c, d, z::*};"));
    assert!(output.contains("use unused::{};"));
}

#[test]
fn markup_sorts_attributes_and_compacts_empty_tags() {
    let source = concat!(
        "<node on_pointer={handler} style={outer} bind_z={signal} theme_type={CANVAS}",
        " semantics={sem} key={key} alpha={x} bind_content={other} on_action={action}>",
        "<node ></node> <Node /> <ui::card props={props}></ui::card>",
        "</node>",
    );
    let expected = concat!(
        "<Node\n",
        "    key={key}\n    theme_type={CANVAS}\n",
        "    alpha={x}\n    style={outer}\n",
        "    bind_content={other}\n    bind_z={signal}\n",
        "    semantics={sem}\n    on_action={action}\n    on_pointer={handler}\n",
        ">\n    <Node/>\n    <Node/>\n    <ui::card props={props}/>\n</Node>\n",
    );
    assert_eq!(formatted(source, Source::Fragment), expected);
}

#[test]
fn markup_width_limits_use_characters_and_account_for_indentation() {
    let child = format!("{{\"{}\"}}", "🐍".repeat(63));
    let line = format!("<Node>{child}</Node>");
    assert_eq!(line.chars().count(), 80);
    assert_eq!(formatted(&line, Source::Fragment), format!("{line}\n"));
    let longer = line.replace("🐍", "e\u{301}");
    assert!(formatted(&longer, Source::Fragment).starts_with("<Node>\n    {"));
    assert_eq!(
        formatted("<Node>{title}{subtitle}</Node>", Source::Fragment),
        "<Node>\n    {title}\n    {subtitle}\n</Node>\n"
    );

    let label = "中".repeat(85);
    let at_limit = format!("<Node id={{\"{label}\"}}/>");
    assert_eq!(at_limit.chars().count(), 100);
    assert_eq!(
        formatted(&at_limit, Source::Fragment),
        format!("{at_limit}\n")
    );
    let nested = format!("<Node>{at_limit}</Node>");
    let output = formatted(&nested, Source::Fragment);
    assert!(output.starts_with("<Node>\n    <Node\n        id="));
    assert!(output.ends_with("\n    />\n</Node>\n"));
}

#[test]
fn markup_preserves_moved_and_trailing_comments() {
    let source = concat!(
        "< /* open */ node\n",
        "    // Action comment\n",
        "    on_action={action} /* after action */\n",
        "    // Identity comment\n",
        "    id /* before = */ = {id}\n",
        ">\n",
        "    // Child comment\n",
        "    { child }\n",
        "    <node> /* inside otherwise-empty element */ </node>\n",
        "    // Parent trailer\n",
        "</ /* close */ node>",
    );
    let expected = concat!(
        "<Node\n",
        "    /* open */\n",
        "    // Identity comment\n",
        "    /* before = */\n",
        "    id={id}\n",
        "    // Action comment\n",
        "    on_action={action} /* after action */\n",
        ">\n",
        "    // Child comment\n",
        "    {child}\n",
        "    <Node>\n        /* inside otherwise-empty element */\n    </Node>\n",
        "    // Parent trailer\n",
        "    /* close */\n",
        "</Node>\n",
    );
    assert_eq!(formatted(source, Source::Fragment), expected);
}

#[test]
fn styles_order_fields_and_preserve_explicit_nondefault_bases() {
    let source = concat!(
        "style panel(){ custom_z: 1, cursor: c, opacity: 1., custom_a: 2,\n",
        "  // Why this layout is local\n",
        "  layout: LayoutStyle { ..Default::default() },\n",
        "  transform: t, hit_test: false, background: b, ..Default::default() }\n",
        "style explicit() { hit_test: false, .. base }",
    );
    let expected = concat!(
        "style panel() {\n",
        "    // Why this layout is local\n",
        "    layout: LayoutStyle { ..Default::default() },\n",
        "    background: b,\n    transform: t,\n    opacity: 1.,\n",
        "    hit_test: false,\n    cursor: c,\n    custom_a: 2,\n    custom_z: 1,\n",
        "}\n\nstyle explicit() {\n    hit_test: false,\n    ..base\n}\n",
    );
    assert_eq!(formatted(source, Source::Module), expected);
    for path in [
        "Default",
        "::core::default::Default",
        "core::default::Default",
        "::std::default::Default",
        "std::default::Default",
    ] {
        let input = format!("style empty() {{ ..{path}::default() }}");
        assert_eq!(formatted(&input, Source::Module), "style empty() {}\n");
    }
    assert_eq!(
        formatted(
            "style empty() { ..Default::default(/*keep*/) }",
            Source::Module
        ),
        "style empty() {\n    /*keep*/\n}\n"
    );
}

#[test]
fn signatures_wrap_long_parameters_and_preserve_generic_bounds() {
    let input = concat!(
        "pub(in crate::panel) view panel<T>( first: VeryLongFirstParameterType,",
        " long_second_parameter: VeryLongSecondParameterType<T>) where T: Copy{",
        "<Node/> }",
    );
    let expected = concat!(
        "pub(in crate::panel) view panel<T>(\n",
        "    first: VeryLongFirstParameterType,\n",
        "    long_second_parameter: VeryLongSecondParameterType<T>,\n",
        ") where T: Copy {\n    <Node/>\n}\n",
    );
    assert_eq!(formatted(input, Source::Module), expected);
}

#[test]
fn normalization_preserves_all_multiline_literal_bytes() {
    let literal = "r#\"🐍\t \r\n\t👩‍💻 e\u{301} 中文 مرحبا\r\n  \"#";
    let bytes = "br#\"ascii\t \r\n\tx\"#";
    let c_string = "cr#\"utf8\t \r\n\t中文\"#";
    let source = format!(
        "\u{feff}\tview panel() {{\r\n\t// Setup comment \t\r\n\tlet a = {literal};\r\n\tlet b = {bytes};\r\n\tlet c = {c_string};\r\n\t<Node id={{  a  }} on_mount={{ move || {{\r\n\t\tcall(b, c);  \r\n\t}} }}>\r\n\t\t{{'\t'}}\r\n\t</Node>\r\n}}   \r\n\r\n"
    );
    let output = formatted(&source, Source::Module);
    assert!(output.starts_with("view panel() {\n    // Setup comment\n"));
    for original in [literal, bytes, c_string, "'\t'"] {
        assert!(output.contains(original), "{output}");
    }
    assert!(output.contains("    <Node\n        id={a}\n        on_mount={move || {\n            call(b, c);\n        }}\n    >"));
    assert!(output.ends_with("\n}\n"));
}

#[test]
fn formatter_syntax_diagnostics_slice_original_bytes() {
    for (input, kind) in [
        ("\u{feff}// 🐍\r\n/* e\u{301} 👩‍💻", Source::Module),
        ("// 中文\r\n<Node id={x}/ 👩‍💻>", Source::Fragment),
        ("<Node>{\"مرحبا\"}</Other>", Source::Fragment),
        ("view f() { <Node/>", Source::Module),
        ("<sample unsupported={1}/>", Source::Fragment),
        ("<Node id={1} id={2}/>", Source::Fragment),
        ("<Node>{\"🐍\"", Source::Fragment),
        ("style empty() { .. }", Source::Module),
    ] {
        let error = format_oxi(input, kind).unwrap_err();
        assert!(input.get(error.range).is_some());
    }
    assert_eq!(formatted("", Source::Module), "");
    assert_eq!(formatted(" \r\n\t  ", Source::Module), "\n");
    assert_eq!(
        formatted("// One\r\n\r\n/* two */  ", Source::Module),
        "// One\n/* two */\n"
    );
}

#[test]
fn formatting_preserves_module_and_fragment_expansion() -> syn::Result<()> {
    let source = concat!(
        "crate=::oxiview;\n",
        "use tools::{Scope, async_task};\n",
        "fn compute(x: u32) -> u32 { x + 1 }\n",
        "/// Main panel.\n",
        "pub view panel<T>(value : T) where T: Copy {\n",
        "    let title = r#\"🐍\t中文\"#;\n",
        "    \n",
        "    crate = ::facade;\n",
        "    <node id={title} style={panel_layout()} on_mount={ move || compute(1) }>\n",
        "        <components::slot props={ value }/>\n",
        "        { let result=compute(2); child(result) }\n",
        "    </node>\n",
        "}\n",
        "style panel_layout() { layout: LayoutStyle { ..Default::default() },\n",
        "    hit_test: false, ..::core::default::Default::default() }\n",
    );
    let output = formatted(source, Source::Module);
    assert_eq!(
        oxi::module.parse_str(source)?.to_string(),
        oxi::module.parse_str(&output)?.to_string()
    );
    let source =
        "crate = ::facade; <node id={\"🐍\"}><slot props={ value }/><node></node>{value}</node>";
    let output = formatted(source, Source::Fragment);
    let expand = |text: &str| syn::parse_str::<view::ViewInput>(text).and_then(view::expand);
    assert_eq!(expand(source)?.to_string(), expand(&output)?.to_string());
    Ok(())
}
