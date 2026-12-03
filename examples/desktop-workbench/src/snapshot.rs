//! CPU specimen of the Workbench content under extended sidebar chrome.

use crate::{
    Result,
    app::{Actions, Attachment, FileSource, Project, ProjectState},
    preview::Preview,
    view::{Backdrop, WorkbenchView},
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

fn populated_view(
    backdrop: Backdrop,
    actions: &Actions,
) -> Result<(UiTree, WorkbenchView, PhysicalSize, ProjectState)> {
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
    let mut view = WorkbenchView::mount(&mut tree, &state, actions, backdrop)?;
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
    let (mut tree, _view, size, _) = populated_view(Backdrop::Headless, &Actions::default())?;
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

    assert_workspace(&actual, size, LinearPalette::light());
    assert_gradient(&actual, size, [236, 238, 244, 255], [231, 233, 241, 255]);
    snapshot?;
    Ok(())
}

fn assert_workspace(image: &RgbaImage, size: PhysicalSize, palette: LinearPalette) {
    let row_stride = size.width as usize * 4;
    for row in image.pixels().chunks_exact(row_stride).take(26) {
        for (x, surface) in [(195, palette.border_subtle), (196, palette.base)] {
            assert_eq!(
                &row[x * 4..(x + 1) * 4],
                &surface
                    .to_srgb()
                    .map(|channel| (channel * 255.).round() as u8),
                "Extended workspace surfaces must reach the top of the window"
            );
        }
    }
}

fn assert_native_sidebar(image: &RgbaImage, size: PhysicalSize) {
    let stride = size.width as usize * 4;
    for (y, row) in image.pixels().chunks_exact(stride).enumerate() {
        let width = if y < 28 { 80 } else { 10 };
        assert!(
            row[..width * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 0),
            "The rail must expose the native sidebar material and traffic-light area"
        );
    }
}

fn assert_gradient(image: &RgbaImage, size: PhysicalSize, start: [u8; 4], end: [u8; 4]) {
    let stride = size.width as usize * 4;
    assert_eq!(&image.pixels()[..4], &start);
    let last = (size.height as usize - 1) * stride;
    assert_eq!(&image.pixels()[last..last + 4], &end);
}

#[test]
fn workbench_updates_sidebar_content_and_opaque_fallback_on_appearance_change() -> Result<()> {
    let (mut tree, mut view, size, mut state) =
        populated_view(Backdrop::Native, &Actions::default())?;
    let light = capture(&mut tree, size)?;
    assert_workspace(&light, size, LinearPalette::light());
    assert_native_sidebar(&light, size);
    view.initialize_preferences(
        &mut tree,
        SystemPreferences {
            appearance: Some(SystemAppearance::Dark),
            ..Default::default()
        },
    )?;
    let dark = capture(&mut tree, size)?;
    assert_workspace(&dark, size, LinearPalette::dark());
    assert_native_sidebar(&dark, size);
    assert_ne!(light, dark);
    if let Some(path) = std::env::var_os("OXIVIEW_EXAMPLE_COMPARISONS") {
        light.write_png(&Path::new(&path).join("workbench-sidebar-light.png"))?;
        dark.write_png(&Path::new(&path).join("workbench-sidebar-dark.png"))?;
    }

    state.chrome.material = WindowMaterial::Opaque;
    view.sync(&mut tree, &state)?;
    assert_gradient(
        &capture(&mut tree, size)?,
        size,
        [13, 15, 20, 255],
        [10, 11, 15, 255],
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
    assert_gradient(
        &capture(&mut tree, size)?,
        size,
        [236, 238, 244, 255],
        [231, 233, 241, 255],
    );
    state.chrome.material = WindowMaterial::Sidebar;
    view.sync(&mut tree, &state)?;
    assert_eq!(capture(&mut tree, size)?, light);
    Ok(())
}

#[test]
fn rail_new_window_click_and_shortcut_enqueue_the_same_action() -> Result<()> {
    use oxiview::{
        Point,
        desktop::{KeyCode, KeyModifiers, LogicalKey, PointerButton, ShortcutPlatform},
    };
    use std::time::Duration;

    let actions = Actions::default();
    let (mut tree, mut view, _, state) = populated_view(Backdrop::Headless, &actions)?;
    let size = state.project.window_size();
    tree.paint(size, 1.)?;
    let stroke = |code, logical, modifiers| WindowEvent::Key {
        code,
        logical,
        modifiers,
        pressed: true,
        repeat: false,
        timestamp: Duration::ZERO,
    };
    view.dispatch(
        &mut tree,
        &stroke(
            KeyCode::KeyN,
            LogicalKey::Character("n".into()),
            ShortcutPlatform::current().primary_modifier(),
        ),
        size,
    )?;
    assert!(matches!(
        actions.borrow_mut().pop_front(),
        Some(crate::app::Action::NewWindow)
    ));

    view.dispatch(
        &mut tree,
        &stroke(
            KeyCode::Tab,
            LogicalKey::Named(KeyCode::Tab),
            KeyModifiers::default(),
        ),
        size,
    )?;
    let target = tree.focused_node().ok_or("Missing New Window focus")?;
    assert_eq!(
        tree.semantics(target)?.map(|node| node.label.as_str()),
        Some("New Window")
    );
    let [left, top, right, bottom] = tree.bounds(target)?.edges();
    for pressed in [true, false] {
        view.dispatch(
            &mut tree,
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position: Point::new(left.midpoint(right), top.midpoint(bottom)),
                timestamp: Duration::ZERO,
            },
            size,
        )?;
    }
    assert!(matches!(
        actions.borrow_mut().pop_front(),
        Some(crate::app::Action::NewWindow)
    ));
    assert!(actions.borrow().is_empty());
    Ok(())
}

#[test]
fn project_window_widths_keep_clipboard_actions_on_line_and_stack_cards_when_narrow() -> Result<()>
{
    let (mut tree, _, _, _) = populated_view(Backdrop::Headless, &Actions::default())?;
    let files = find_label(&tree, "Project files")?;
    let count = find_label(&tree, "2 files")?;
    let clipboard = find_label(&tree, "Clipboard & drops")?;
    let paste = find_label(&tree, "Paste")?;
    for width in [900., 846., 640.] {
        tree.paint(Size::new(width, 600.), 1.)?;
        let [files_left, files_top, files_right, _] = tree.bounds(files)?.edges();
        let [clip_left, clip_top, clip_right, clip_bottom] = tree.bounds(clipboard)?.edges();
        let [paste_left, paste_top, paste_right, _] = tree.bounds(paste)?.edges();
        assert!(clip_right < paste_left && paste_right < width);
        assert!((clip_top..clip_bottom).contains(&paste_top));
        let [count_left, _, count_right, _] = tree.bounds(count)?.edges();
        assert!(files_right < count_left && count_right < width);
        if width == 640. {
            assert_eq!(files_left, clip_left);
            assert!(clip_top > files_top);
        } else {
            assert!(count_right < clip_left);
        }
    }

    tree.paint(Size::new(580., 300.), 1.)?;
    let mut ancestor = tree.parent(clipboard)?;
    while let Some(id) = ancestor {
        if tree
            .scroll_max_offset(id)
            .is_ok_and(|offset| offset.y() > 0.)
        {
            return Ok(());
        }
        ancestor = tree.parent(id)?;
    }
    Err("The compact workspace must scroll to reveal the clipboard".into())
}

fn find_label(tree: &UiTree, text: &str) -> Result<oxiview::NodeId> {
    let mut nodes = vec![tree.root()];
    while let Some(id) = nodes.pop() {
        if tree.text_source(id).is_ok_and(|source| source == text) {
            return Ok(id);
        }
        nodes.extend(tree.children(id)?);
    }
    Err(format!("Missing workbench label {text}").into())
}
