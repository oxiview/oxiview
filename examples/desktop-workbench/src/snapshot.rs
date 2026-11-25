//! CPU specimen of the Workbench content under extended sidebar chrome.

use crate::{
    Result,
    app::{Actions, Attachment, FileSource, Project, ProjectState},
    preview::Preview,
    view::WorkbenchView,
};
use oxiview_core::TextSystem;
use oxiview_platform::{PhysicalSize, TitleBarStyle, WindowChrome, WindowMaterial};
use oxiview_render_cpu::{CpuRenderer, PixelSize, Renderer};
use oxiview_testing::{CompareConfig, RgbaImage, SnapshotHarness};
use std::path::Path;

#[test]
fn populated_workbench_with_extended_sidebar() -> Result<()> {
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
    let frame = view.paint(size, 1.)?;
    let image = CpuRenderer.render(
        &frame.scene,
        frame.root,
        PixelSize {
            width: size.width,
            height: size.height,
        },
    )?;
    let actual = RgbaImage::new(image.width(), image.height(), image.pixels().to_vec())?;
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

    let row_stride = size.width as usize * 4;
    for row in actual.pixels().chunks_exact(row_stride).take(28) {
        assert!(
            row[..80 * 4].chunks_exact(4).all(|pixel| pixel[3] == 0),
            "Workbench content covers the traffic-light area"
        );
    }
    for row in actual.pixels().chunks_exact(row_stride).skip(34) {
        assert!(
            row[..12 * 4].chunks_exact(4).all(|pixel| pixel[3] == 0),
            "The rail margin should expose the sidebar material"
        );
    }
    snapshot?;
    Ok(())
}
