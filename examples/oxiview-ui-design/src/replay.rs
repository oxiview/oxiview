//! Deterministic managed-window input, scene auditing and offscreen PNG export.
mod compositing;
mod devtools;
mod export;
mod workflows;
use crate::{
    Result,
    app::{Host, SIZE},
    catalog::{DevTool, Kind, Page, Showcase},
    i18n::Locale,
};
pub use export::render_catalog;
use oxiview::desktop::{
    KeyCode, KeyModifiers, PhysicalSize, PointerButton, TextCommitKind, TextInputEdit,
    TextInputEvent, WindowEvent, WindowWake, WindowWaker,
};
use oxiview::style::AppearanceMode;
use oxiview::window::{Application, FrameKind, FrameTiming, PaintedScene, Scheduler};
use oxiview::{ManagedWindow, NodeId, Point, UiTree};
use std::{
    fs::{self, File},
    io::BufWriter,
    path::Path,
    sync::Arc,
    time::Duration,
};

const STEP: Duration = Duration::from_millis(16);
const EXPORTS: [(&str, Page, usize); 21] = [
    ("01-design-intro-light.png", Page::Design(0), 0),
    ("01-design-intro-dark.png", Page::Design(0), 1),
    ("01b-design-get-started-light.png", Page::Design(1), 0),
    ("02-design-foundations-light.png", Page::Design(3), 0),
    ("03-components-overview-light.png", Page::Overview, 0),
    ("03-components-overview-dark.png", Page::Overview, 1),
    (
        "04-component-detail-light.png",
        Page::Detail(Kind::Button),
        0,
    ),
    (
        "04-component-detail-dark.png",
        Page::Detail(Kind::Button),
        1,
    ),
    ("05-patterns-explorer-light.png", Page::Pattern(1), 0),
    ("05b-patterns-form-light.png", Page::Pattern(0), 0),
    ("12-2d-lab-overview-light.png", Page::Extension(0), 0),
    ("13-2d-timeseries-100k-dark.png", Page::Extension(2), 1),
    ("14-2d-charts-dashboard-light.png", Page::Extension(3), 0),
    ("15-2d-dag-pipeline-light.png", Page::Extension(4), 0),
    ("16-2d-node-editor-dark.png", Page::Extension(5), 1),
    ("17-2d-diff-split-light.png", Page::Extension(6), 0),
    ("18-2d-flamegraph-dark.png", Page::Extension(7), 1),
    (
        "19-3d-viewport-light.png",
        Page::Compositing(Showcase::Viewport),
        0,
    ),
    (
        "20-frame-policies-dark.png",
        Page::Compositing(Showcase::Policies),
        1,
    ),
    (
        "21-game-hud-light.png",
        Page::Compositing(Showcase::Game),
        0,
    ),
    (
        "22-native-video-dark.png",
        Page::Compositing(Showcase::Video),
        1,
    ),
];

struct QuietWake;
impl WindowWake for QuietWake {
    fn wake(&self) -> std::result::Result<(), oxiview::desktop::Error> {
        Ok(())
    }
}

struct Replay {
    window: ManagedWindow<Host>,
    scheduler: Scheduler,
    waker: WindowWaker,
    time: Duration,
}

impl Replay {
    fn new() -> Result<Self> {
        Self::with_fonts(true)
    }

    fn with_fonts(deterministic: bool) -> Result<Self> {
        let mut tree = UiTree::new()?;
        let host = Host::mount(None, &mut tree, deterministic)?;
        let mut r = Self {
            window: ManagedWindow::new(tree, SIZE, host),
            scheduler: Scheduler::default(),
            waker: WindowWaker::new(Arc::new(QuietWake)),
            time: Duration::ZERO,
        };
        r.frame()?;
        Ok(r)
    }

    fn send(&mut self, event: WindowEvent) -> Result<()> {
        self.time += STEP;
        self.window
            .event(&event, &mut self.scheduler, &self.waker)?;
        Ok(())
    }

    fn frame(&mut self) -> Result<()> {
        self.scheduler.frame();
        self.send(WindowEvent::Frame {
            predicted_presentation_timestamp: self.time + STEP,
            refresh_interval: STEP,
        })?;
        self.window.tree_mut().layout(SIZE)?;
        Ok(())
    }

    fn paint(&mut self) -> Result<PaintedScene> {
        self.frame()?;
        let timing = FrameTiming {
            predicted_presentation_timestamp: self.time,
            refresh_interval: STEP,
            kind: FrameKind::Vsync,
        };
        let scene = self.window.paint(
            timing,
            PhysicalSize {
                width: 1280,
                height: 840,
            },
            1.,
        )?;
        self.scheduler.produced(timing, self.time);
        self.window
            .frame_submitted(oxiview::window::FrameSubmission {
                timing,
                submission_timestamp: self.time,
                latency: None,
            });
        Ok(scene)
    }

    fn scene(&mut self, p: Page, mode: usize) -> Result<PaintedScene> {
        self.window.host().studio.go(p);
        self.window.host().studio.appearance.set(mode)?;
        self.frame()
            .map_err(|e| format!("Mount {p:?} in appearance {mode}: {e}"))?;
        if p == Page::Compositing(Showcase::Policies) {
            self.paint()?;
        }
        self.time += Duration::from_secs(1);
        self.paint()
    }

    fn nodes(&self, predicate: impl Fn(&str) -> bool) -> Result<Vec<NodeId>> {
        let t = self.window.tree();
        let mut ids = vec![t.root()];
        let mut found = vec![];
        while let Some(id) = ids.pop() {
            if t.semantics(id)?.is_some_and(|s| predicate(&s.label)) {
                found.push(id);
            }
            ids.extend(t.children(id)?.iter().rev());
        }
        Ok(found)
    }

    fn target_center(&self, name: &str) -> Result<Point> {
        let tree = self.window.tree();
        for id in self.nodes(|s| s == name)? {
            let [l, t, r, b] = tree.bounds(id)?.edges();
            let point = Point::new((l + r) / 2., (t + b) / 2.);
            let mut hit = tree.hit_test(point)?;
            while let Some(target) = hit {
                if target == id {
                    return Ok(point);
                }
                hit = tree.parent(target)?;
            }
        }
        let matches = self
            .nodes(|s| s == name)?
            .into_iter()
            .map(|id| Ok((id, tree.bounds(id)?.edges())))
            .collect::<Result<Vec<_>>>()?;
        Err(format!("No visible pointer target named {name}: {matches:?}").into())
    }

    fn click(&mut self, name: &str) -> Result<()> {
        let position = self.target_center(name)?;
        for pressed in [true, false] {
            self.send(WindowEvent::PointerButton {
                position,
                button: PointerButton::Primary,
                pressed,
                timestamp: self.time + STEP,
            })
            .map_err(|e| format!("Click {name:?}: {e}"))?;
        }
        self.frame()
            .map_err(|e| format!("After clicking {name:?}: {e}").into())
    }

    fn input(&mut self, value: &str) -> Result<()> {
        let snapshot = self
            .window
            .tree_mut()
            .focused_text_input_snapshot(SIZE)?
            .ok_or("Expected a focused native editor")?;
        self.send(WindowEvent::TextInput(TextInputEvent {
            session: snapshot.session,
            revision: snapshot.revision,
            sequence: snapshot.acknowledged + 1,
            timestamp: self.time + STEP,
            edit: TextInputEdit::Commit {
                range: 0..snapshot.text.len(),
                text: value.into(),
                kind: TextCommitKind::Typing,
            },
        }))?;
        self.frame()
    }

    fn key(&mut self, code: KeyCode, modifiers: KeyModifiers) -> Result<()> {
        for pressed in [true, false] {
            self.send(WindowEvent::Key {
                code,
                logical: code.us_logical_key(),
                modifiers,
                pressed,
                repeat: false,
                timestamp: self.time + STEP,
            })?;
        }
        self.frame()
    }

    fn require_page(&self, page: Page) -> Result<()> {
        let actual = self.window.host().studio.page.get()?;
        if actual != page {
            return Err(format!("Expected {page:?}, reached {actual:?}").into());
        }
        Ok(())
    }
}

/// Replays navigation, starter guide, bilingual toggle, committed editor input and theme changes.
/// # Errors
/// Reports the first failed interaction or retained UI error.
pub fn exercise() -> Result<()> {
    let mut r = Replay::new()?;
    if r.window.host().studio.locale.get()? != Locale::En {
        return Err("Expected English locale by default".into());
    }
    r.click("Get Started")?;
    r.require_page(Page::Design(1))?;
    let zh_target = if r.window.host().studio.cjk_capable {
        "中文"
    } else {
        "ZH"
    };
    r.click(zh_target)?;
    if r.window.host().studio.locale.get()? != Locale::Zh {
        return Err("Header language switcher did not activate Chinese".into());
    }
    r.click("EN")?;
    if r.window.host().studio.locale.get()? != Locale::En {
        return Err("Header language switcher did not restore English".into());
    }
    r.click("Color & Contrast")?;
    r.require_page(Page::Design(3))?;
    r.click("Components")?;
    r.require_page(Page::Overview)?;
    if r.nodes(|n| n.starts_with("Explore "))?.len() != 24 {
        return Err("Expected 24 component cards".into());
    }
    r.click("Search components")?;
    r.input("split-pane")?;
    if r.nodes(|n| n.starts_with("Explore "))?.len() != 1 {
        return Err("Search did not narrow the catalog".into());
    }
    r.click("Explore SplitPane")?;
    r.require_page(Page::Detail(Kind::Split))?;
    r.click("Back to Component Overview")?;
    r.require_page(Page::Overview)?;
    if r.nodes(|n| n.starts_with("Explore "))?.len() != 1
        || r.window.host().studio.query.get()? != "split-pane"
    {
        return Err("Returning lost the catalog query".into());
    }
    r.click("Patterns")?;
    r.require_page(Page::Pattern(0))?;
    r.click("Filterable Data Explorer")?;
    r.require_page(Page::Pattern(1))?;
    r.key(
        KeyCode::KeyK,
        KeyModifiers {
            meta: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    )?;
    if !r.window.host().studio.palette.get()? {
        return Err("Global shortcut did not open the command palette".into());
    }
    r.input("Elevation")?;
    r.key(KeyCode::Enter, KeyModifiers::default())?;
    r.require_page(Page::Design(5))?;
    for (label, mode) in [
        ("Dark", AppearanceMode::Dark),
        ("Light", AppearanceMode::Light),
    ] {
        r.click(label)?;
        if r.window.tree().appearance_mode() != mode {
            return Err(format!("Could not select {label}").into());
        }
    }
    workflows::exercise(&mut r)
}

/// Visits every route in both appearances, paging through long documents at native scale.
/// The callback receives the page name, appearance and the actual clipped scene.
/// # Errors
/// Propagates rendering errors or a failure reported by the supplied scene audit.
pub fn audit_pages(
    mut inspect: impl FnMut(&str, AppearanceMode, &PaintedScene) -> Result<()>,
) -> Result<()> {
    let mut r = Replay::new()?;
    for p in Page::all() {
        for mode in 0..2 {
            let scene = r.scene(p, mode)?;
            let appearance = r.window.tree().appearance_mode();
            inspect(p.name(), appearance, &scene)?;
            let document = page_scroll_area(&r)?;
            assert_page_contained(&r, document, p)?;
            let viewport = r.window.tree().children(document)?[0];
            let scroll = r.window.tree().scroll_state(viewport)?;
            let mut y = 0.;
            while y < scroll.max_offset.y() {
                y = (y + scroll.viewport.height().max(1.)).min(scroll.max_offset.y());
                r.window
                    .tree_mut()
                    .set_scroll_offset(viewport, Point::new(0., y))?;
                inspect(p.name(), appearance, &r.paint()?)?;
            }
            if let Page::Detail(_) = p {
                for (syntax, full) in [(0, true), (1, false), (1, true)] {
                    r.window.host().studio.code_syntax.set(syntax)?;
                    r.window.host().studio.full_code.set(full)?;
                    inspect(p.name(), appearance, &r.paint()?)?;
                    assert_page_contained(&r, page_scroll_area(&r)?, p)?;
                }
                r.window.host().studio.code_syntax.set(0)?;
                r.window.host().studio.full_code.set(false)?;
                r.frame()?;
            }
            r.window
                .tree_mut()
                .set_scroll_offset(viewport, Point::default())?;
            // Also verify horizontal containment at a narrower 980x720 window width.
            r.window.tree_mut().layout(oxiview::Size::new(980., 720.))?;
            assert_page_contained(&r, page_scroll_area(&r)?, p)?;
            r.window.tree_mut().layout(SIZE)?;
        }
    }
    Ok(())
}

/// Audits Chinese (`Locale::Zh`) pages using native system fonts without opening a window.
/// # Errors
/// Propagates rendering, glyph-completeness or containment failures.
pub fn audit_chinese_pages(
    mut inspect: impl FnMut(&str, &PaintedScene) -> Result<()>,
) -> Result<()> {
    let mut r = Replay::with_fonts(false)?;
    r.window.host().studio.locale.set(Locale::Zh)?;
    r.window.host().studio.full_code.set(true)?;
    for p in [
        Page::Design(0),
        Page::Design(1),
        Page::Design(2),
        Page::Design(4),
        Page::Overview,
        Page::Detail(Kind::Button),
        Page::Detail(Kind::Typography),
        Page::Detail(Kind::Chip),
        Page::Detail(Kind::Image),
        Page::Detail(Kind::Radio),
        Page::Detail(Kind::Field),
        Page::Detail(Kind::TextArea),
        Page::Detail(Kind::NumberInput),
        Page::Detail(Kind::Tree),
        Page::Extension(0),
        Page::Extension(1),
        Page::Extension(2),
        Page::Extension(3),
        Page::Extension(4),
        Page::Extension(5),
        Page::Extension(6),
        Page::Extension(7),
        Page::Pattern(0),
        Page::Pattern(1),
    ]
    .into_iter()
    .chain(Showcase::ALL.map(Page::Compositing))
    .chain(DevTool::ALL.map(Page::DevTools))
    {
        let appearances = if matches!(p, Page::Compositing(_) | Page::DevTools(_)) {
            2
        } else {
            1
        };
        for mode in 0..appearances {
            let scene = r.scene(p, mode)?;
            inspect(p.name(), &scene)?;
            let document = page_scroll_area(&r)?;
            assert_page_contained(&r, document, p)?;
            r.window.tree_mut().layout(oxiview::Size::new(980., 720.))?;
            assert_page_contained(&r, document, p)?;
            r.window.tree_mut().layout(SIZE)?;
        }
    }
    Ok(())
}

fn page_scroll_area(r: &Replay) -> Result<NodeId> {
    r.nodes(|name| name == "Page content")?
        .into_iter()
        .find(|id| {
            r.window
                .tree()
                .semantics(*id)
                .ok()
                .flatten()
                .is_some_and(|s| s.role == oxiview::input::SemanticRole::ScrollArea)
        })
        .ok_or_else(|| "Missing page scroll area".into())
}

fn assert_page_contained(r: &Replay, document: NodeId, p: Page) -> Result<()> {
    let tree = r.window.tree();
    if matches!(p, Page::Compositing(_) | Page::DevTools(_)) {
        let header = r
            .nodes(|name| name == "Portals")?
            .into_iter()
            .next()
            .ok_or("Missing portal tabs")?;
        let bar = tree.parent(header)?.ok_or("Missing portal header")?;
        assert_children_contained(tree, tree.root(), bar, "Window header")?;
        assert_children_contained(tree, header, header, "Portal tabs")?;
        for portal in [
            crate::catalog::Portal::Design,
            crate::catalog::Portal::Components,
            crate::catalog::Portal::Extensions,
            crate::catalog::Portal::Compositing,
            crate::catalog::Portal::DevTools,
            crate::catalog::Portal::Patterns,
        ] {
            r.target_center(r.window.host().studio.locale.get()?.portal_title(portal))?;
        }
    }
    if p == Page::Extension(3) {
        let id = r
            .nodes(|name| name == "Donut chart")?
            .into_iter()
            .next()
            .ok_or("Missing donut plot")?;
        assert_children_contained(tree, id, id, "Donut plot labels")?;
    }
    assert_contained(tree, document, p.name())
}

fn assert_contained(tree: &UiTree, document: NodeId, page: &str) -> Result<()> {
    let viewport = tree.children(document)?[0];
    assert_children_contained(tree, document, viewport, page)
}

fn assert_children_contained(
    tree: &UiTree,
    container: NodeId,
    parent: NodeId,
    page: &str,
) -> Result<()> {
    use oxiview::style::{Display, Overflow};
    let [doc_l, _, doc_r, _] = tree.bounds(container)?.edges();
    let active_overlays = tree.active_overlays();
    fn walk(
        tree: &UiTree,
        id: NodeId,
        clip_x: [f64; 2],
        overlays: &[NodeId],
        page: &str,
    ) -> Result<()> {
        if overlays.contains(&id) {
            return Ok(());
        }
        let style = tree.style(id)?.clone();
        if style.layout.display == Display::None {
            return Ok(());
        }
        let [l, t_edge, r, b_edge] = tree.bounds(id)?.edges();
        let w = r - l;
        let h = b_edge - t_edge;
        if w > 0.5 && h > 0.5 && (l < clip_x[0] - 4.0 || r > clip_x[1] + 4.0) {
            let sem = tree
                .semantics(id)?
                .map(|s| s.label.clone())
                .unwrap_or_default();
            return Err(format!(
                "Horizontal overflow on page {page:?} (node {id:?} {sem:?}): {l:.1}..{r:.1} escapes container {:.1}..{:.1}",
                clip_x[0], clip_x[1]
            )
            .into());
        }
        if style.overflow == Overflow::Clip {
            return Ok(());
        }
        let next_clip = if style.layout.border_width.left > 0.0 {
            [l.max(clip_x[0]), r.min(clip_x[1])]
        } else {
            clip_x
        };
        for &child in tree.children(id)? {
            walk(tree, child, next_clip, overlays, page)?;
        }
        Ok(())
    }
    for &child in tree.children(parent)? {
        walk(tree, child, [doc_l, doc_r], &active_overlays, page)?;
    }
    Ok(())
}

/// Writes representative 1280 by 840 pixel scenes (including Get Started, full code and Chinese) to `directory`.
/// # Errors
/// Returns rendering, encoding and file errors.
pub fn render(directory: &Path) -> Result<()> {
    fs::create_dir_all(directory)?;
    let mut r = Replay::with_fonts(!cfg!(target_os = "macos"))?;
    for (name, page, mode) in EXPORTS {
        r.window.host().studio.code_syntax.set(0)?;
        r.window.host().studio.full_code.set(false)?;
        let mut scene = r.scene(page, mode)?;
        if let Some(control) = match page {
            Page::Extension(2) => Some("100,000 pts (LTTB)"),
            Page::Extension(6) => Some("Split"),
            _ => None,
        } {
            r.click(control)?;
            r.time += Duration::from_secs(1);
            scene = r.paint()?;
        }
        write_png(&directory.join(name), &scene)?;
    }
    r.window.host().studio.full_code.set(true)?;
    let full_rust_scene = r.scene(Page::Detail(Kind::Button), 0)?;
    write_png(
        &directory.join("04a-component-detail-full-rust.png"),
        &full_rust_scene,
    )?;
    r.window.host().studio.code_syntax.set(1)?;
    let oxi_scene = r.scene(Page::Detail(Kind::Flex), 0)?;
    write_png(
        &directory.join("04b-component-detail-oxi-light.png"),
        &oxi_scene,
    )?;
    r.window.host().studio.full_code.set(false)?;
    r.window.host().studio.code_syntax.set(0)?;
    for (name, page) in [
        ("04c-textfield-modes-light.png", Page::Detail(Kind::Field)),
        ("04d-textarea-notes-light.png", Page::Detail(Kind::TextArea)),
        ("06-typography-inline-centered.png", Page::Design(4)),
        ("07-principles-motion-wide.png", Page::Design(2)),
        ("08-chip-and-keycap-centered.png", Page::Detail(Kind::Chip)),
        ("09-imagefit-crisp-landscape.png", Page::Detail(Kind::Image)),
    ] {
        let scene = r.scene(page, 0)?;
        write_png(&directory.join(name), &scene)?;
    }
    r.scene(Page::Extension(4), 0)?;
    for _ in 0..11 {
        r.click("+")?;
    }
    let zoomed_dag = r.paint()?;
    write_png(
        &directory.join("15b-2d-dag-zoom-600-light.png"),
        &zoomed_dag,
    )?;
    // Render Chinese locale previews using system CJK fonts when available on host.
    if cfg!(target_os = "macos") {
        let mut zh = Replay::with_fonts(false)?;
        zh.window.host().studio.locale.set(Locale::Zh)?;
        for (name, page, mode) in EXPORTS {
            if matches!(page, Page::Compositing(_)) {
                write_png(
                    &directory.join(format!("zh-{name}")),
                    &zh.scene(page, mode)?,
                )?;
            }
        }
        let zh_get_started = zh.scene(Page::Design(1), 0)?;
        write_png(
            &directory.join("10-zh-get-started-light.png"),
            &zh_get_started,
        )?;
        zh.window.host().studio.full_code.set(true)?;
        let zh_button = zh.scene(Page::Detail(Kind::Button), 0)?;
        write_png(&directory.join("11-zh-button-full-code.png"), &zh_button)?;
    }
    Ok(())
}

fn write_png(path: &Path, scene: &PaintedScene) -> Result<()> {
    let image = oxiview::headless::render_headless_scene(
        scene,
        oxiview::PixelSize {
            width: 1280,
            height: 840,
        },
    )?;
    encode_png(path, image.width(), image.height(), image.pixels())
}

fn encode_png(path: &Path, width: u32, height: u32, pixels: &[u8]) -> Result<()> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(())
}
