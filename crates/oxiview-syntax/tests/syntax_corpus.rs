//! Replay the syntax fuzzer's inputs under stable workspace verification.

#[path = "../../../fuzz/syntax_scenarios.rs"]
mod syntax_scenarios;

use proptest::prelude::*;
use syntax_scenarios::{check_source, oxi_syntax};

#[test]
fn replay_syntax_seeds() {
    for seed in [
        include_bytes!("../../../fuzz/seeds/oxi_syntax/module.oxi").as_slice(),
        include_bytes!("../../../fuzz/seeds/oxi_syntax/fragment.oxi").as_slice(),
        include_bytes!("../../../fuzz/seeds/oxi_syntax/facade.rs").as_slice(),
        include_bytes!("../../../fuzz/seeds/oxi_syntax/incomplete.oxi").as_slice(),
        include_bytes!("../../../fuzz/seeds/oxi_syntax/deep.oxi").as_slice(),
    ] {
        oxi_syntax(seed);
    }
}

#[test]
fn replay_deterministic_byte_sequences() {
    for seed in 1..=96u32 {
        let mut state = seed;
        let bytes: Vec<_> = (0..160)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect();
        oxi_syntax(&bytes);
    }
}

fn structured_source() -> impl Strategy<Value = String> {
    (
        prop::sample::select(vec!["demo", "中文", "مرحبا", "e\u{301}", "r#type"]),
        prop::sample::select(vec!["中文", "مرحبا", "e\u{301}", "👩‍💻"]),
        prop::collection::vec(any::<u8>(), 0..8),
        0..3,
        any::<bool>(),
    )
        .prop_map(|(name, label, values, mode, facade)| {
            let mut children = String::new();
            for value in values {
                children.push_str(&format!("<Btn props={{p.field.method({value})}}/>"));
            }
            let root = format!("<Node id={{{label:?}}}>{children}</Node>");
            let prefix = if facade { "crate = ::oxiview; " } else { "" };
            match mode {
                0 => format!("fn {name}(p: Props) {{ view!({prefix}{root}); }}"),
                1 => format!(
                    "{prefix}use crate::{{Btn, Props}};\nstyle base() {{}}\npub view {name}(p: Props) {{ {root} }}"
                ),
                _ => format!("{prefix}{root}"),
            }
        })
}

proptest! {
    #[test]
    fn structured_unicode_sources_preserve_ranges(source in structured_source()) {
        check_source(&source);
    }

    #[test]
    fn mutated_sources_preserve_ranges(
        mut source in structured_source(),
        (a, b) in any::<(usize, usize)>(),
        replacement in prop_oneof![
            prop::sample::select(vec!["<", "}", "r#", "👩‍💻", "e\u{301}", "\u{feff}", "مرحبا"])
                .prop_map(str::to_owned),
            prop::collection::vec(any::<char>(), 0..8).prop_map(|chars| chars.into_iter().collect()),
        ],
    ) {
        let boundaries: Vec<_> = source.char_indices().map(|(i, _)| i)
            .chain([source.len()]).collect();
        let (a, b) = (boundaries[a % boundaries.len()], boundaries[b % boundaries.len()]);
        source.replace_range(a.min(b)..a.max(b), &replacement);
        check_source(&source);
    }

    #[test]
    fn arbitrary_bytes_preserve_ranges(bytes in prop::collection::vec(any::<u8>(), 0..=512)) {
        oxi_syntax(&bytes);
    }
}
