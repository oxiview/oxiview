//! CPU specimens produced by the same retained application and input handlers as the desktop.

use crate::{
    app::ViewerApp,
    model::{Batch, Column, Record},
};
use oxiview_base::Point;
use oxiview_core::{NodeId, TextSystem};
use oxiview_platform::{
    KeyCode, KeyModifiers, LogicalKey, PhysicalSize, PointerButton, SystemAppearance,
    SystemPreferences, WindowEvent, WindowWake, WindowWaker,
};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_scene::PixelSize;
use oxiview_style::linear::LinearPalette;
use oxiview_testing::{CompareOptions, SnapshotHarness};
use oxiview_widgets::collection::CellKey;
use oxiview_window::{Application, FrameKind, FrameTiming, Scheduler};
use std::{path::Path, sync::Arc, time::Duration};

const REFRESH_INTERVAL: Duration = Duration::from_millis(16);

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
struct Wake;
impl WindowWake for Wake {
    fn wake(&self) -> std::result::Result<(), oxiview_platform::Error> {
        Ok(())
    }
}
struct Fixture {
    app: ViewerApp,
    scheduler: Scheduler,
    waker: WindowWaker,
    now: Duration,
    size: PhysicalSize,
    scale: f64,
}
impl Fixture {
    fn new(scale: f64) -> Result<Self> {
        let mut fonts = TextSystem::without_system_fonts();
        fonts.register_font(
            include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
        )?;
        let mut view = Self {
            app: ViewerApp::with_text(None, fonts)?,
            scheduler: Scheduler::default(),
            waker: WindowWaker::new(Arc::new(Wake)),
            now: Duration::ZERO,
            size: PhysicalSize {
                width: (1120. * scale) as u32,
                height: (616. * scale) as u32,
            },
            scale,
        };
        let _ = view.frame(FrameKind::Resize)?;
        Ok(view)
    }
    fn frame(&mut self, kind: FrameKind) -> Result<oxiview_window::PaintedScene> {
        Ok(self.app.paint(
            FrameTiming {
                kind,
                predicted_presentation_timestamp: self.now,
                refresh_interval: REFRESH_INTERVAL,
            },
            self.size,
            self.scale,
        )?)
    }
    fn dispatch(&mut self, event: WindowEvent) -> Result<()> {
        self.app.event(&event, &mut self.scheduler, &self.waker)?;
        Ok(())
    }
    fn click(&mut self, id: NodeId) -> Result<()> {
        let [x, y, r, b] = self.app.tree.bounds(id)?.edges();
        let position = Point::new((x + r) * 0.5, (y + b) * 0.5);
        for pressed in [true, false] {
            self.dispatch(WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position,
                timestamp: self.now,
            })?;
            self.now += Duration::from_millis(1);
        }
        Ok(())
    }
    fn key(&mut self, code: KeyCode, shift: bool) -> Result<()> {
        for pressed in [true, false] {
            self.dispatch(WindowEvent::Key {
                code,
                logical: LogicalKey::Named(code),
                modifiers: KeyModifiers {
                    shift,
                    ..Default::default()
                },
                pressed,
                repeat: false,
                timestamp: self.now,
            })?;
            self.now += Duration::from_millis(1);
        }
        Ok(())
    }
    fn settled_frame(&mut self) -> Result<oxiview_window::PaintedScene> {
        // A standalone paint has no window frame context. Dispatch virtual frame events
        // to sample state transitions before capturing the static specimen.
        let deadline = self.now + Duration::from_secs(1);
        while self.now + REFRESH_INTERVAL <= deadline {
            self.now += REFRESH_INTERVAL;
            self.dispatch(WindowEvent::Frame {
                predicted_presentation_timestamp: self.now,
                refresh_interval: REFRESH_INTERVAL,
            })?;
            let frame = self.frame(FrameKind::Vsync)?;
            if !self.app.tree.frame_demand().style_animation {
                return Ok(frame);
            }
        }
        Err("style transitions did not settle within one virtual second".into())
    }
    fn image(&mut self) -> Result<oxiview_testing::RgbaImage> {
        let frame = self.settled_frame()?;
        let out = CpuRenderer.render(
            &frame.scene,
            frame.root,
            PixelSize {
                width: self.size.width,
                height: self.size.height,
            },
        )?;
        Ok(oxiview_testing::RgbaImage::new(
            out.width(),
            out.height(),
            out.pixels().to_vec(),
        )?)
    }
}

#[test]
fn live_log_viewer_at_three_scales() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let snapshots = SnapshotHarness::new(
        &root.join("../..").canonicalize()?,
        root,
        env!("CARGO_PKG_NAME"),
    )?;
    let mut failures = Vec::new();
    for (state, scale, name) in [
        (0, 1., "m7-expanded-list-1x"),
        (1, 1.5, "m7-table-selection-1_5x"),
        (2, 2., "m7-paused-follow-2x"),
    ] {
        let mut f = Fixture::new(scale)?;
        match state {
            0 => {
                f.click(
                    f.app
                        .list
                        .row_node(6)
                        .ok_or("sample row 6 is not mounted")?,
                )?;
                f.key(KeyCode::Enter, false)?;
                assert_eq!(f.app.active_key(), Some(6));
                assert!(f.app.list.height(5).is_some_and(|h| h > 40.));
                f.app.scroll_sample(13.5)?;
            }
            1 => {
                f.click(f.app.ui.mode.node(1).ok_or("Table control missing")?)?;
                assert!(f.app.is_table());
                f.click(
                    f.app
                        .table
                        .cell_node(CellKey {
                            row: 3,
                            column: Column::Level as u64,
                        })
                        .ok_or("table level cell missing")?,
                )?;
                f.key(KeyCode::ArrowRight, true)?;
                f.key(KeyCode::ArrowDown, true)?;
                f.key(KeyCode::ArrowDown, true)?;
                let selection = f.app.table.selection().ok_or("no table selection")?;
                assert_ne!(selection.anchor, selection.active);
            }
            _ => {
                f.app.book.resume_follow();
                f.dispatch(WindowEvent::Wake)?;
                f.app.scroll_sample(-187.5)?;
                let anchored = f.app.first_visible_key();
                assert!(!f.app.book.follow());
                let records = [
                    "Published batch 100001",
                    "Committed batch 100002",
                    "Committed batch 100003",
                ]
                .into_iter()
                .map(|s| Record::parse(format!("12:29:00 [INFO] storage: {s}")))
                .collect();
                f.app.book.apply(
                    Path::new("sample.log"),
                    Batch {
                        reset: false,
                        replace_partial: false,
                        records,
                    },
                    false,
                )?;
                f.dispatch(WindowEvent::Wake)?;
                assert_eq!(f.app.book.unseen(), 3);
                assert_eq!(f.app.first_visible_key(), anchored);
            }
        }
        if let Err(e) = snapshots.assert_snapshot(name, &f.image()?, &CompareOptions::default()) {
            failures.push(e.to_string());
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("\n").into())
    }
}

#[test]
fn list_headings_share_the_record_columns_and_expansion_width() -> Result<()> {
    let f = Fixture::new(1.)?;
    let tree = &f.app.tree;
    let row = f.app.list.row_node(1).ok_or("first row missing")?;
    let headings = tree.children(f.app.ui.legend.get()?)?;
    let [_, line, time, level, message] = tree.children(row)? else {
        return Err("record columns missing".into());
    };
    assert_eq!(headings.len(), 4);
    for (&heading, &column) in headings.iter().zip([line, time, level, message]) {
        assert_eq!(
            tree.bounds(heading)?.origin().x(),
            tree.bounds(column)?.origin().x()
        );
    }
    assert_eq!(
        tree.bounds(*message)?.size().width(),
        crate::view::list_message_width(tree.bounds(row)?.size().width()),
    );
    Ok(())
}

#[test]
fn appearance_changes_repaint_the_retained_log_selection_and_severity() -> Result<()> {
    let mut f = Fixture::new(1.)?;
    f.app.initialize_preferences(SystemPreferences {
        appearance: Some(SystemAppearance::Dark),
        ..Default::default()
    })?;
    let key = 6;
    let row = f
        .app
        .list
        .row_node(key)
        .ok_or("sample row 6 is not mounted")?;
    f.click(row)?;
    assert_eq!(f.app.active_key(), Some(key));
    assert_eq!(
        f.app.tree.style(row)?.background,
        LinearPalette::dark().accent_container
    );
    let body = f.app.ui.detail.get()?;
    assert_eq!(
        f.app.tree.style(body)?.background,
        LinearPalette::dark().elevated
    );

    if let Some(path) = std::env::var_os("OXIVIEW_EXAMPLE_COMPARISONS") {
        f.image()?
            .write_png(&Path::new(&path).join("log-viewer-list-dark.png"))?;
    }
    f.dispatch(WindowEvent::PreferencesChanged {
        preferences: SystemPreferences {
            appearance: Some(SystemAppearance::Light),
            ..Default::default()
        },
    })?;
    assert_eq!(f.app.active_key(), Some(key));
    assert_eq!(f.app.list.row_node(key), Some(row));
    assert_eq!(
        f.app.tree.style(row)?.background,
        LinearPalette::light().accent_container
    );

    f.click(f.app.ui.mode.node(1).ok_or("Table control missing")?)?;
    let mut level = None;
    for row in 1..=12 {
        let cell = CellKey {
            row,
            column: Column::Level as u64,
        };
        if let Some(node) = f.app.table.cell_node(cell)
            && let Some(record) = f
                .app
                .book
                .index_of(row)
                .and_then(|index| f.app.book.record_at(index))
            && record.severity == crate::model::Severity::Warn
        {
            level = Some((cell, node));
            break;
        }
    }
    let (cell, node) = level.ok_or("no warning cell is mounted")?;
    f.click(node)?;
    f.key(KeyCode::ArrowRight, true)?;
    let selected = f.app.table.selection();
    let text = *f
        .app
        .tree
        .children(node)?
        .first()
        .ok_or("no severity text")?;
    for (appearance, palette) in [
        (SystemAppearance::Light, LinearPalette::light()),
        (SystemAppearance::Dark, LinearPalette::dark()),
    ] {
        f.dispatch(WindowEvent::PreferencesChanged {
            preferences: SystemPreferences {
                appearance: Some(appearance),
                ..Default::default()
            },
        })?;
        assert_eq!(f.app.table.cell_node(cell), Some(node));
        assert_eq!(f.app.table.selection(), selected);
        assert_eq!(f.app.tree.style(node)?.background, palette.accent_container);
        assert_eq!(f.app.tree.style(body)?.background, palette.elevated);
        let severity = f.app.tree.rich_text_source(text)?;
        assert_eq!(severity.spans()[0].style.color, Some(palette.warning_text));
        assert_severity_mark_colors(&f.app, palette)?;

        if let Some(path) = std::env::var_os("OXIVIEW_EXAMPLE_COMPARISONS") {
            let name = if appearance == SystemAppearance::Dark {
                "log-viewer-table-dark.png"
            } else {
                "log-viewer-table-light.png"
            };
            f.image()?.write_png(&Path::new(&path).join(name))?;
        }
    }
    Ok(())
}

fn assert_severity_mark_colors(app: &ViewerApp, palette: LinearPalette) -> Result<()> {
    let colors = [
        palette.text_muted,
        palette.accent,
        palette.diff_add_accent,
        palette.warning_border,
        palette.error,
    ];
    for (chip, color) in app.ui.severity.iter().zip(colors) {
        let chip = chip.node().ok_or("severity chip missing")?;
        let mark = app
            .tree
            .children(chip)?
            .last()
            .ok_or("severity marker missing")?;
        assert_eq!(app.tree.style(*mark)?.background, color);
    }
    Ok(())
}
