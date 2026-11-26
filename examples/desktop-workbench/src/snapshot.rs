//! CPU specimen of the Workbench content under extended sidebar chrome.

use crate::{
    Result,
    app::{Actions, Attachment, FileSource, Project, ProjectState},
    preview::Preview,
    view::WorkbenchView,
};
use oxiview_core::TextSystem;
use oxiview_platform::{
    PhysicalSize, SystemAppearance, SystemPreferences, TitleBarStyle, WindowChrome, WindowEvent,
    WindowMaterial,
};
use oxiview_render_cpu::{CpuRenderer, PixelSize, Renderer};
use oxiview_testing::{CompareConfig, RgbaImage, SnapshotHarness};
use std::path::Path;

fn populated_view() -> Result<(WorkbenchView, PhysicalSize, ProjectState)> {
    let project = Project(1);
    let mut state = ProjectState {
        project,
        folder: Some("/Projects/Cedar Atlas".into()),
        attachments: vec![
            Attachment {
                path: "/Projects/Cedar Atlas/Crête du Cèdre.png".into(),
                source: FileSource::Attached,
            },
            Attachment {
                path: "/Projects/Cedar Atlas/trail-notes.txt".into(),
                source: FileSource::Dropped,
            },
        ],
        pasted_text: Some(project.note()),
        dropped_text: Some("Trail marker: Crête du Cèdre, 1 240 m.".into()),
        sample: Preview::sample(project.palette())?,
        pasted_png: Some(Preview::sample(Project(2).palette())?),
        chrome: WindowChrome::default(),
        status: "Received dropped text".into(),
    };
    let fonts = TextSystem::without_system_fonts();
    let mut view = WorkbenchView::with_text(&state, &Actions::default(), fonts)?;
    state.chrome = WindowChrome {
        title_bar: TitleBarStyle::Extended,
        material: WindowMaterial::Sidebar,
    };
    view.sync(&state)?;

    let logical_size = project.window_size();
    let size = PhysicalSize {
        width: logical_size.width() as u32,
        height: logical_size.height() as u32,
    };
    Ok((view, size, state))
}

fn capture(view: &mut WorkbenchView, size: PhysicalSize) -> Result<RgbaImage> {
    let frame = view.paint(size, 1.)?;
    let image = CpuRenderer.render(
        &frame.scene,
        frame.root,
        PixelSize {
            width: size.width,
            height: size.height,
        },
    )?;
    Ok(RgbaImage::new(
        image.width(),
        image.height(),
        image.pixels().to_vec(),
    )?)
}

#[test]
fn populated_workbench_with_extended_sidebar() -> Result<()> {
    let (mut view, size, _) = populated_view()?;
    let actual = capture(&mut view, size)?;
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let harness = SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?;
    let snapshot = harness.assert_snapshot(
        "m9-workbench-extended-sidebar",
        &actual,
        &CompareConfig::default(),
    );

    assert_sidebar_clear(&actual, size);
    snapshot?;
    Ok(())
}

fn assert_sidebar_clear(image: &RgbaImage, size: PhysicalSize) {
    let row_stride = size.width as usize * 4;
    for row in image.pixels().chunks_exact(row_stride).take(28) {
        assert!(
            row[..80 * 4].chunks_exact(4).all(|pixel| pixel[3] == 0),
            "Workbench content covers the traffic-light area"
        );
    }
    for row in image.pixels().chunks_exact(row_stride).skip(34) {
        assert!(
            row[..12 * 4].chunks_exact(4).all(|pixel| pixel[3] == 0),
            "The rail margin should expose the sidebar material"
        );
    }
}

#[test]
fn workbench_updates_sidebar_content_and_opaque_fallback_on_appearance_change() -> Result<()> {
    use oxiview_style::linear::LinearPalette;

    let (mut view, size, mut state) = populated_view()?;
    let light = capture(&mut view, size)?;
    view.initialize_preferences(SystemPreferences {
        appearance: Some(SystemAppearance::Dark),
        ..Default::default()
    })?;
    let dark = capture(&mut view, size)?;
    assert_sidebar_clear(&dark, size);
    assert_ne!(light, dark);
    if let Some(path) = std::env::var_os("OXIVIEW_EXAMPLE_COMPARISONS") {
        light.write_png(&Path::new(&path).join("workbench-sidebar-light.png"))?;
        dark.write_png(&Path::new(&path).join("workbench-sidebar-dark.png"))?;
    }

    state.chrome.material = WindowMaterial::Opaque;
    view.sync(&state)?;
    assert_eq!(
        &capture(&mut view, size)?.pixels()[..4],
        &LinearPalette::dark()
            .canvas
            .to_srgb()
            .map(|channel| (channel * 255.).round() as u8)
    );

    view.dispatch(&WindowEvent::PreferencesChanged {
        preferences: SystemPreferences {
            appearance: Some(SystemAppearance::Light),
            ..Default::default()
        },
    })?;
    assert_eq!(
        &capture(&mut view, size)?.pixels()[..4],
        &LinearPalette::light()
            .canvas
            .to_srgb()
            .map(|channel| (channel * 255.).round() as u8)
    );
    state.chrome.material = WindowMaterial::Sidebar;
    view.sync(&state)?;
    assert_eq!(capture(&mut view, size)?, light);
    Ok(())
}
