//! End-to-end pointer, keyboard, spinner, bilingual and glyph coverage against the showcase.
use oxiview_ui_design::{Result, audit_chinese_pages, audit_pages};

#[test]
fn portal_input_replay_reaches_expected_destinations() -> Result<()> {
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_oxiview-ui-design"))
        .arg("--headless")
        .status()?;
    assert!(status.success());
    Ok(())
}

#[test]
fn every_route_in_both_appearances_has_complete_glyphs() -> Result<()> {
    let mut audited = std::collections::BTreeSet::new();
    audit_pages(|page, appearance, frame| {
        oxiview_testing::assert_no_missing_glyphs(&frame.scene, frame.root)
            .map_err(|e| format!("{page}: {e}"))?;
        audited.insert(format!("{page} / {appearance:?}"));
        Ok(())
    })?;
    assert_eq!(audited.len(), 86);
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn chinese_locale_routes_render_complete_cjk_glyphs_and_fit_containers() -> Result<()> {
    let mut visited = 0usize;
    audit_chinese_pages(|page, frame| {
        oxiview_testing::assert_no_missing_glyphs(&frame.scene, frame.root)
            .map_err(|e| format!("zh {page}: {e}"))?;
        visited += 1;
        Ok(())
    })?;
    assert_eq!(visited, 23);
    Ok(())
}
