//! Full-window repaint of a text-heavy static workspace beside one continuous viewport.

use oxiview_app::{
    FramePolicy, LayerId, RichText, TextSpan, TextSpanStyle, TextStyle, TextSystem, rich_text, text,
};
use oxiview_base::{Color, CornerRadii, PixelSize, Rect, Size};
use oxiview_core::{UiError, UiTree, View, node};
use oxiview_render_wgpu::RenderContext;
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::{Edges, Length, Position, Style, linear::LinearPalette};
use oxiview_window::{FrameKind, FrameTiming, PaintedScene};
use std::{cell::RefCell, rc::Rc, time::Duration};

const VIEWPORT: Size = Size::new(1280.0, 800.0);
const SCALE: f64 = 2.0;
const PIXELS: PixelSize = PixelSize {
    width: 2560,
    height: 1600,
};
const INTERVAL: Duration = Duration::from_nanos(8_333_333);

fn main() {
    divan::main();
}

fn area(x: f64, y: f64, width: f64, height: f64) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.inset.top = Length::Points(y);
    style.layout.width = Length::Points(width);
    style.layout.height = Length::Points(height);
    style
}

fn panel(bounds: Style, palette: LinearPalette) -> Style {
    let mut style = Style {
        background: palette.elevated,
        border_color: palette.border_subtle,
        border_radii: CornerRadii::uniform(8.0),
        ..bounds
    };
    style.layout.border_width = Edges::all(1.0);
    style
}

fn typography(size: f64, color: Color) -> TextStyle {
    TextStyle {
        family: Some("Noto Sans".into()),
        font_size: size,
        color,
        tabular_nums: true,
        ..Default::default()
    }
}

fn navigation(p: LinearPalette) -> View {
    let entries = [
        "Overview",
        "Frame timings",
        "Compositing",
        "Input events",
        "Resources",
        "History",
    ];
    node()
        .style(panel(area(16.0, 16.0, 176.0, 768.0), p))
        .repaint_boundary()
        .children(entries.into_iter().zip(0..).map(|(name, row)| {
            text(name, typography(13.0, p.text_primary)).style(area(
                12.0,
                20.0 + f64::from(row) * 32.0,
                148.0,
                24.0,
            ))
        }))
}

fn header(p: LinearPalette) -> View {
    node()
        .style(panel(area(204.0, 16.0, 1060.0, 60.0), p))
        .repaint_boundary()
        .child(
            text("Frame activity", typography(20.0, p.text_primary))
                .style(area(16.0, 14.0, 420.0, 32.0)),
        )
        .child(
            text("Recording   •   120 Hz", typography(12.0, p.accent)).style(Style {
                background: p.accent_container,
                border_radii: CornerRadii::uniform(4.0),
                ..area(880.0, 18.0, 152.0, 24.0)
            }),
        )
}

fn metric_rows(p: LinearPalette) -> Result<View, oxiview_text::Error> {
    let mut table = node()
        .style(panel(area(204.0, 88.0, 672.0, 696.0), p))
        .repaint_boundary();
    for index in 0..48 {
        let name = format!("Frame {:03}    ", index + 1);
        let value = format!("{:02}.{:02} ms", 3 + index % 7, index * 9 % 100);
        let label = format!("{name}{value}    Composited");
        let rich = RichText::new(
            label,
            vec![
                TextSpan {
                    range: 0..name.len(),
                    style: TextSpanStyle {
                        weight: Some(600),
                        ..Default::default()
                    },
                },
                TextSpan {
                    range: name.len()..name.len() + value.len(),
                    style: TextSpanStyle {
                        color: Some(p.accent),
                        ..Default::default()
                    },
                },
            ],
        )?;
        let x = 12.0 + f64::from(index / 24) * 328.0;
        let y = 12.0 + f64::from(index % 24) * 28.0;
        table = table.child(
            rich_text(rich, typography(12.0, p.text_secondary)).style(area(x, y, 318.0, 24.0)),
        );
    }
    Ok(table)
}

fn moving_tiles(timing: FrameTiming, p: LinearPalette) -> Vec<Primitive> {
    let phase =
        (timing.predicted_presentation_timestamp.as_nanos() / INTERVAL.as_nanos() % 240) as u32;
    (0..32)
        .map(|i| {
            let x = 12.0 + f64::from((phase * 3 + i * 13) % 262);
            let y = 12.0 + f64::from(i * 21);
            Primitive::Fill(
                Rect::new(x, y, x + 76.0, y + 12.0),
                CornerRadii::uniform(4.0),
                Brush::Solid(if i % 4 == 0 {
                    p.accent
                } else {
                    p.container_high
                }),
            )
        })
        .collect()
}

struct Workload {
    tree: UiTree,
    policy: FramePolicy,
    prediction: Duration,
}

impl Workload {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let mut fonts = TextSystem::without_system_fonts();
        fonts.register_font(
            include_bytes!("../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
        )?;
        let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts)))?;
        let root = tree.root();
        let p = LinearPalette::light();
        tree.set_style(
            root,
            Style {
                background: p.canvas,
                ..Default::default()
            },
        )?;
        tree.mount(root, navigation(p))?;
        tree.mount(root, header(p))?;
        tree.mount(root, metric_rows(p)?)?;
        let viewport = LayerId::allocate();
        tree.mount(
            root,
            node()
                .style(panel(area(888.0, 88.0, 376.0, 696.0), p))
                .bind_layer_frame(viewport, move |timing| moving_tiles(timing, p)),
        )?;
        let mut fixture = Self {
            tree,
            policy: FramePolicy::ContinuousLayer(viewport),
            prediction: Duration::ZERO,
        };
        let first = fixture.frame()?;
        let encoded = first.scene.encode(first.root)?;
        assert_eq!(encoded.repaint_boundaries().len(), 4);
        let glyph_draws = encoded
            .nodes
            .iter()
            .filter(|draw| {
                matches!(
                    draw,
                    EncodedNode::Draw {
                        primitive: Primitive::Glyph(_) | Primitive::Image(..),
                        ..
                    }
                )
            })
            .count();
        assert!(
            glyph_draws > 1000,
            "static text produced only {glyph_draws} glyph draws"
        );
        drop(first);
        let before = fixture.tree.diagnostics();
        fixture.frame()?;
        let after = fixture.tree.diagnostics();
        assert_eq!(after.scene_builds, before.scene_builds);
        assert_eq!(after.layout_passes, before.layout_passes);
        assert_eq!(after.painted_nodes, before.painted_nodes);
        assert_eq!(after.content_paints, before.content_paints + 1);
        assert_eq!(after.scene_updates, before.scene_updates + 1);
        Ok(fixture)
    }

    fn frame(&mut self) -> Result<PaintedScene, UiError> {
        self.prediction += INTERVAL;
        self.tree.paint_frame(
            VIEWPORT,
            SCALE,
            FrameTiming {
                kind: FrameKind::Vsync,
                refresh_interval: INTERVAL,
                predicted_presentation_timestamp: self.prediction,
            },
            self.policy,
        )
    }
}

#[divan::bench(sample_count = 100, sample_size = 32)]
#[expect(
    clippy::expect_used,
    reason = "a failed frame invalidates its measurement"
)]
fn continuous_layer_core_frame(bencher: divan::Bencher) {
    let mut workload = Workload::new().expect("mount continuous workspace");
    bencher.bench_local(|| drop(divan::black_box(workload.frame().expect("paint vsync"))));
}

#[divan::bench(sample_count = 30, sample_size = 1)]
#[expect(
    clippy::expect_used,
    reason = "a failed frame invalidates its measurement"
)]
fn continuous_layer_gpu_frame(bencher: divan::Bencher) {
    let mut workload = Workload::new().expect("mount continuous workspace");
    let gpu = RenderContext::new().expect("shared offscreen device");
    let frame = workload.frame().expect("warm frame");
    let warm = gpu
        .render(&frame.scene, frame.root, PIXELS)
        .expect("warm readback");
    // The first moving tile is accent-colored on this warm-up frame.
    let center = (212 * PIXELS.width + 1880) as usize;
    let sample = warm.pixels().as_chunks::<4>().0[center];
    assert!(
        sample
            .into_iter()
            .zip([94, 106, 210, 255])
            .all(|(a, b)| a.abs_diff(b) <= 2),
        "expected the moving accent tile, got {sample:?}"
    );
    drop(frame);
    drop(warm);
    let mut target = gpu
        .create_offscreen_target(PIXELS)
        .expect("persistent output texture");
    bencher.bench_local(|| {
        let frame = workload.frame().expect("paint vsync");
        target
            .render_and_wait(&frame.scene, frame.root)
            .expect("complete GPU frame");
    });
}
