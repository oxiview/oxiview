//! CPU specimen of the Workbench content under extended sidebar chrome.

use crate::{
    Result,
    app::{Actions, Attachment, FileSource, Project, ProjectState},
    preview::Preview,
    view::WorkbenchView,
};
use oxiview::{
    Size, UiTree,
    desktop::{
        PhysicalSize, SystemAppearance, SystemPreferences, TitleBarStyle, WindowChrome,
        WindowEvent, WindowMaterial,
    },
    headless::{PixelSize, render_headless_scene},
    style::linear::LinearPalette,
    text::TextSystem,
};
use oxiview_testing::{CompareOptions, RgbaImage, SnapshotHarness};
use std::{cell::RefCell, path::Path, rc::Rc};

fn populated_view() -> Result<(UiTree, WorkbenchView, PhysicalSize, ProjectState)> {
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
    let mut tree =
        UiTree::with_text_system(Rc::new(RefCell::new(TextSystem::without_system_fonts())))?;
    let mut view = WorkbenchView::mount(&mut tree, &state, &Actions::default())?;
    state.chrome = WindowChrome {
        title_bar: TitleBarStyle::Extended,
        material: WindowMaterial::Sidebar,
    };
    view.sync(&mut tree, &state)?;

    let logical_size = project.window_size();
    let size = PhysicalSize {
        width: logical_size.width() as u32,
        height: logical_size.height() as u32,
    };
    Ok((tree, view, size, state))
}

fn capture(tree: &mut UiTree, size: PhysicalSize) -> Result<RgbaImage> {
    let frame = tree.paint(Size::new(f64::from(size.width), f64::from(size.height)), 1.)?;
    let image = render_headless_scene(
        &frame,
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
    let (mut tree, _view, size, _) = populated_view()?;
    let actual = capture(&mut tree, size)?;
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let harness = SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?;
    let snapshot = harness.assert_snapshot(
        "m9-workbench-extended-sidebar",
        &actual,
        &CompareOptions::default(),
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
    let (mut tree, mut view, size, mut state) = populated_view()?;
    let light = capture(&mut tree, size)?;
    view.initialize_preferences(
        &mut tree,
        SystemPreferences {
            appearance: Some(SystemAppearance::Dark),
            ..Default::default()
        },
    )?;
    let dark = capture(&mut tree, size)?;
    assert_sidebar_clear(&dark, size);
    assert_ne!(light, dark);
    if let Some(path) = std::env::var_os("OXIVIEW_EXAMPLE_COMPARISONS") {
        light.write_png(&Path::new(&path).join("workbench-sidebar-light.png"))?;
        dark.write_png(&Path::new(&path).join("workbench-sidebar-dark.png"))?;
    }

    state.chrome.material = WindowMaterial::Opaque;
    view.sync(&mut tree, &state)?;
    assert_eq!(
        &capture(&mut tree, size)?.pixels()[..4],
        &LinearPalette::dark()
            .canvas
            .to_srgb()
            .map(|channel| (channel * 255.).round() as u8)
    );

    let viewport = Size::new(f64::from(size.width), f64::from(size.height));
    view.dispatch(
        &mut tree,
        &WindowEvent::PreferencesChanged {
            preferences: SystemPreferences {
                appearance: Some(SystemAppearance::Light),
                ..Default::default()
            },
        },
        viewport,
    )?;
    assert_eq!(
        &capture(&mut tree, size)?.pixels()[..4],
        &LinearPalette::light()
            .canvas
            .to_srgb()
            .map(|channel| (channel * 255.).round() as u8)
    );
    state.chrome.material = WindowMaterial::Sidebar;
    view.sync(&mut tree, &state)?;
    assert_eq!(capture(&mut tree, size)?, light);
    Ok(())
}
