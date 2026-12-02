//! A fixed logical viewport, bundled font registry and CPU rasterizer for every proof.
use oxiview::{
    Color, NodeId, PixelSize, Point, RgbaImage, Size, UiTree, View,
    desktop::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent},
    headless::render_headless_scene,
    input::{ReducedMotionPolicy, UiDispatchResult},
    node,
    style::{AppearanceMode, Edges, FlexDirection, LayoutPatch, Length, Position, StylePatch},
    text::{TextStyle, TextSystem},
};
use oxiview_testing::assert_no_missing_glyphs;
use std::{cell::RefCell, error::Error, rc::Rc, time::Duration};

pub(super) type Result<T = ()> = std::result::Result<T, Box<dyn Error>>;

pub(super) struct Canvas {
    pub(super) tree: UiTree,
    pub(super) mode: AppearanceMode,
    size: PixelSize,
    viewport: Size,
    now: Duration,
}

impl Canvas {
    pub(super) fn new(mode: AppearanceMode, width: u32, height: u32) -> Result<Self> {
        let mut fonts = TextSystem::without_system_fonts();
        assert!(
            fonts.register_font(
                include_bytes!("../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec()
            )? > 0
        );
        let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts)))?;
        tree.set_appearance_mode(mode)?;
        tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
        let root = tree.root();
        let mut style = tree.style(root)?.clone();
        style.background = tree.linear_palette().canvas;
        tree.set_style(root, style)?;
        let viewport = Size::new(width.into(), height.into());
        tree.layout(viewport)?;
        Ok(Self {
            tree,
            mode,
            size: PixelSize { width, height },
            viewport,
            now: Duration::ZERO,
        })
    }

    pub(super) fn place(&mut self, x: u32, y: u32, w: u32, h: u32, view: View) -> Result<NodeId> {
        assert!(x + w <= self.size.width && y + h <= self.size.height);
        let frame = self.tree.mount(
            self.tree.root(),
            node().style_patch(StylePatch {
                layout: LayoutPatch {
                    position: Some(Position::Absolute),
                    inset: Some(Edges {
                        left: Length::Points(x.into()),
                        top: Length::Points(y.into()),
                        ..Edges::all(Length::Auto)
                    }),
                    width: Some(Length::Points(w.into())),
                    height: Some(Length::Points(h.into())),
                    flex_direction: Some(FlexDirection::Column),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )?;
        Ok(self.tree.mount(frame, view)?)
    }

    pub(super) fn caption(&mut self, x: u32, y: u32, w: u32, title: &str) -> Result {
        let style = TextStyle {
            family: Some("Noto Sans".into()),
            color: self.tree.linear_palette().text_secondary,
            font_size: 13.,
            weight: 600,
            ..Default::default()
        };
        self.place(x, y, w, 24, oxiview::text(title, style))?;
        Ok(())
    }

    pub(super) fn flush(&mut self) -> Result {
        check(self.tree.flush_updates(self.viewport, |_, _, _| {})?)?;
        self.tree.layout(self.viewport)?;
        Ok(())
    }

    pub(super) fn render(&mut self) -> Result<RgbaImage> {
        self.flush()?;
        let scene = self.tree.paint(self.viewport, 1.)?;
        assert_no_missing_glyphs(&scene.scene, scene.root)?;
        let image = render_headless_scene(&scene, self.size)?;
        assert_eq!(
            (image.width(), image.height()),
            (self.size.width, self.size.height)
        );
        Ok(image)
    }

    fn send(&mut self, event: impl FnOnce(Duration) -> WindowEvent) -> Result {
        self.now += Duration::from_millis(16);
        check(
            self.tree
                .dispatch(&event(self.now), self.viewport, |_, _, _| {})?,
        )
    }

    pub(super) fn hover(&mut self, position: Point) -> Result {
        self.send(|timestamp| WindowEvent::PointerMoved {
            position,
            timestamp,
        })
    }

    pub(super) fn press(&mut self, position: Point, button: PointerButton) -> Result {
        self.send(|timestamp| WindowEvent::PointerButton {
            button,
            pressed: true,
            position,
            timestamp,
        })
    }

    pub(super) fn key(&mut self, code: KeyCode) -> Result {
        for pressed in [true, false] {
            self.send(|timestamp| WindowEvent::Key {
                code,
                logical: LogicalKey::Named(code),
                modifiers: KeyModifiers::default(),
                repeat: false,
                pressed,
                timestamp,
            })?;
        }
        Ok(())
    }
}

fn check(result: UiDispatchResult) -> Result {
    for report in result.reports {
        for outcome in report.outcomes {
            outcome.result?;
        }
    }
    Ok(())
}

pub(super) fn pixel(image: &RgbaImage, x: u32, y: u32) -> Color {
    assert!(x < image.width() && y < image.height());
    let start = ((y * image.width() + x) * 4) as usize;
    let p = &image.pixels()[start..start + 4];
    Color::from_rgba8(p[0], p[1], p[2], p[3])
}

pub(super) fn different_pixels(
    a: &RgbaImage,
    b: &RgbaImage,
    x: std::ops::Range<u32>,
    y: std::ops::Range<u32>,
) -> usize {
    assert_eq!((a.width(), a.height()), (b.width(), b.height()));
    y.map(|row| {
        x.clone()
            .filter(|&col| pixel(a, col, row) != pixel(b, col, row))
            .count()
    })
    .sum()
}
