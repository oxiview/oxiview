//! Generated grammar-valid layouts must converge without losing source meaning.

use oxiview_syntax::{Source, analyze, format_oxi, release_span_cache};
use proptest::prelude::*;

fn snippet_pair() -> impl Strategy<Value = (String, String)> {
    (
        prop::sample::select(vec!["🐍", "👩‍💻", "e\u{301}", "中文", "مرحبا", "//! /* <!--"]),
        prop::sample::select(vec!["", " ", "  ", "\t", "\n    "]),
        any::<bool>(),
        any::<bool>(),
        0..8usize,
    )
        .prop_map(|(text, padding, reverse, raw, children)| {
            let label = if raw {
                format!("r##\"{text}\t \n\tRaw \"# delimiter\"##")
            } else {
                format!("{text:?}")
            };
            let attrs = [
                format!("id={{{label}}}"),
                "style={surface()}".into(),
                "on_mount={move || setup()}".into(),
            ];
            let mut variant =
                attrs.map(|attr| attr.replace("={", &format!(" {padding} = {{ {padding}")));
            if reverse {
                variant.reverse();
            }
            let nodes = (0..children)
                .map(|_| "<widgets::icon props={item}/>")
                .collect::<Vec<_>>();
            let canonical = format!(
                "// Leaf subtree\n<node {}>{}</node>",
                [
                    format!("id={{{label}}}"),
                    "style={surface()}".into(),
                    "on_mount={move || setup()}".into()
                ]
                .join(" "),
                nodes.join(" "),
            );
            let variant = format!(
                "// Leaf subtree\n< Node {}>{}</Node>",
                variant.join(" "),
                nodes.join(padding),
            );
            (canonical, variant)
        })
}

fn check_equivalent(source: &str, equivalent: &str, kind: Source) -> Result<(), TestCaseError> {
    let output = format_oxi(source, kind)
        .map_err(|error| TestCaseError::fail(format!("{error:?} in {source:?}")))?;
    let comparable = format_oxi(equivalent, kind);
    prop_assert_eq!(
        Ok(&output),
        comparable.as_ref(),
        "equivalent input {:?}",
        equivalent
    );
    let again = format_oxi(&output, kind);
    prop_assert_eq!(again.as_ref(), Ok(&output), "source {:?}", source);
    let analysis = analyze(&output, Some(kind));
    prop_assert!(
        analysis.problems.is_empty(),
        "{:?}: {:?}",
        output,
        analysis.problems
    );
    release_span_cache();
    Ok(())
}

proptest! {
    #[test]
    fn generated_fragments_format_equivalently(
        (baseline, variant) in snippet_pair(),
        facade in any::<bool>(),
        bom in any::<bool>(),
    ) {
        let prefix = if facade { "crate = ::oxiview;\n" } else { "" };
        let bom = if bom { "\u{feff}" } else { "" };
        let source = format!("{bom}{prefix}{variant}\n");
        let baseline = format!("{prefix}{baseline}\n");
        check_equivalent(&source, &baseline, Source::Fragment)?;
    }

    #[test]
    fn generated_modules_format_equivalently(
        (baseline, variant) in snippet_pair(),
        names in prop::collection::vec("[A-Z][a-z]{1,20}", 1..9),
        explicit_default in any::<bool>(),
        crlf in any::<bool>(),
    ) {
        let spread = if explicit_default { ", ..std::default::Default::default()" } else { "" };
        let eol = if crlf { "\r\n" } else { "\n" };
        let imports = names.iter().map(|name| format!("use tools::{name};")).collect::<Vec<_>>();
        let joined = imports.join(eol);
        let grouped = names.join(", ");
        let source = format!(
            "// Panel shell{eol}{eol}style surface() {{ hit_test: false, layout: LayoutStyle {{ ..Default::default() }}{spread} }}{eol}{joined}{eol}/// Mounts once.{eol}pub view panel( item : Props ) {{{eol}{variant}{eol}}}",
        );
        let baseline = format!(
            "// Panel shell\n\nuse tools::{{{grouped}}};\n/// Mounts once.\npub view panel(item: Props) {{\n{baseline}\n}}\nstyle surface() {{ layout: LayoutStyle {{ ..Default::default() }}, hit_test: false, }}",
        );
        check_equivalent(&source, &baseline, Source::Module)?;
    }
}

#[test]
fn repository_oxi_examples_format_and_reparse() {
    for (kind, source) in [
        (
            Source::Module,
            include_str!("../../../examples/log-viewer-oxi/src/screen.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/markdown-editor-oxi/src/screen.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/snake-oxi/src/sidebar.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/snake-oxi/src/screen.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/snake-oxi/src/board.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/snake-oxi/src/styles.oxi"),
        ),
        (
            Source::Fragment,
            include_str!("../../../examples/snake-oxi/src/button_face.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/snake-m5-oxi/src/sidebar.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/snake-m5-oxi/src/screen.oxi"),
        ),
        (
            Source::Module,
            include_str!("../../../examples/snake-m5-oxi/src/board.oxi"),
        ),
        (
            Source::Fragment,
            include_str!("../../../examples/snake-m5-oxi/src/button_face.oxi"),
        ),
        (
            Source::Fragment,
            include_str!("../../../examples/snake-m5-oxi/src/settings/panel.oxi"),
        ),
    ] {
        check_equivalent(source, source, kind).unwrap();
    }
}

proptest! {
    #[test]
    fn generated_comment_positions_preserve_every_comment(gaps in any::<[u8; 10]>()) {
        let gaps = gaps.map(|code| code % 4);
        let mut trivia = gaps.iter().enumerate().map(|(index, gap)| match gap {
            1 => format!(" /* <note_{index}> */ "),
            2 => format!(" // <note_{index}>\r\n    "),
            3 => format!(" /* <note_{index}>\n  another line */ "),
            _ => " \t".into(),
        });
        let source = format!(
            "<{0}node{1}on_mount={2}{{move || {{}}}}{3}id={{\"🐍\"{4}}}{5}>{6}{{value}}{7}<{8}/node{9}>",
            trivia.next().unwrap(), trivia.next().unwrap(),
            trivia.next().unwrap(), trivia.next().unwrap(),
            trivia.next().unwrap(), trivia.next().unwrap(),
            trivia.next().unwrap(), trivia.next().unwrap(),
            trivia.next().unwrap(), trivia.next().unwrap(),
        );
        check_equivalent(&source, &source, Source::Fragment)?;
        let formatted = format_oxi(&source, Source::Fragment).unwrap();
        for (index, gap) in gaps.iter().enumerate() {
            if *gap != 0 {
                let marker = format!("<note_{index}>");
                prop_assert_eq!(formatted.matches(&marker).count(), 1, "source {:?}, output {:?}", source, formatted);
            }
        }
    }
}
