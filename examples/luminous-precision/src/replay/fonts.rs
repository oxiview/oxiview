//! Check the shipped font stacks against the showcase and component labels without host fonts.

use oxiview::luminous::{MONO_FONT_STACK, SANS_FONT_STACK};
use oxiview::text::{TextStyle, TextSystem};
use std::{collections::BTreeSet, fs, path::Path};

fn collect_labels(dir: &Path, chars: &mut BTreeSet<char>) -> crate::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.file_stem().is_some_and(|name| name == "replay") {
            continue;
        }
        if entry.file_type()?.is_dir() {
            collect_labels(&path, chars)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            for line in fs::read_to_string(path)?.lines() {
                if !line.trim_start().starts_with("//") {
                    chars.extend(line.chars().filter(|c| !c.is_ascii()));
                }
            }
        }
    }
    Ok(())
}

#[test]
fn bundled_fonts_cover_both_languages_and_interface_symbols() -> crate::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut system = TextSystem::without_system_fonts();
    for name in ["Inter.ttf", "JetBrainsMono.ttf", "LuminousCJK.ttf"] {
        system.register_font(fs::read(root.join("fonts").join(name))?)?;
    }
    let mut chars = BTreeSet::new();
    collect_labels(&root.join("src"), &mut chars)?;
    collect_labels(&root.join("../../crates/oxiview-luminous/src"), &mut chars)?;
    let mut sample = String::from("中文 English · ⌘K ⇧⌘L ✓ ⚡ → 120Hz 412µs ");
    sample.extend(chars);
    for stack in [SANS_FONT_STACK, MONO_FONT_STACK] {
        for weight in [400, 500, 600, 700] {
            let style = TextStyle {
                family: Some(stack.to_owned()),
                weight,
                ..Default::default()
            };
            let layout = system.layout(&sample, &style, None)?;
            assert!(layout.glyph_count() > 0);
            assert_eq!(
                layout.missing_glyph_count(),
                0,
                "{stack} at weight {weight}"
            );
        }
    }
    Ok(())
}
