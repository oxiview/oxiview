//! External image composition, publication and window-free snapshot coverage.

use oxiview_base::{
    Affine, Color, CornerRadii, ExternalTextureId, PixelSize, Rect, TextureEncoding,
};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_render_wgpu::RenderContext;
use oxiview_scene::{Brush, Clip, ExternalTexture, NodeId, NodeKind, Primitive, Scene};
use oxiview_testing::{CompareOptions, RgbaImage, SnapshotHarness, compare};
use std::path::Path;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const SIZE: PixelSize = PixelSize {
    width: 128,
    height: 88,
};

fn panel(texture: ExternalTexture, blur: bool) -> Result<(Scene, NodeId)> {
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::Fill(
            Rect::new(0.0, 0.0, 128.0, 88.0),
            CornerRadii::default(),
            Brush::Solid(Color::from_rgba8(54, 72, 93, 255)),
        )),
    )?;
    let offset = scene.insert(
        Some(root),
        0,
        NodeKind::Transform(Affine::new([1.0, 0.0, 0.0, 1.0, 12.0, 8.0])),
    )?;
    let clip = scene.insert(
        Some(offset),
        0,
        NodeKind::Clip(Clip::RoundedRect(
            Rect::new(0.0, 0.0, 96.0, 64.0),
            CornerRadii::uniform(9.0),
        )),
    )?;
    let group = scene.insert(Some(clip), 0, NodeKind::Opacity(0.75))?;
    scene.insert(
        Some(group),
        0,
        NodeKind::Draw(Primitive::ExternalTexture(
            Rect::new(-2.0, -2.0, 98.0, 66.0),
            texture,
        )),
    )?;
    if blur {
        scene.insert(
            Some(root),
            1,
            NodeKind::Draw(Primitive::BackdropBlur {
                rect: Rect::new(64.0, 20.0, 118.0, 78.0),
                radii: CornerRadii::uniform(5.0),
                sigma: 3.0,
            }),
        )?;
    }
    Ok((scene, root))
}

fn image(pixels: oxiview_base::RgbaImage) -> Result<RgbaImage> {
    Ok(RgbaImage::new(
        pixels.width(),
        pixels.height(),
        pixels.pixels().to_vec(),
    )?)
}

fn parity(scene: &Scene, root: NodeId) -> Result<RgbaImage> {
    let cpu = image(CpuRenderer.render(scene, root, SIZE)?)?;
    let gpu = image(RenderContext::new()?.render(scene, root, SIZE)?)?;
    let (report, _) = compare(
        &cpu,
        &gpu,
        &CompareOptions {
            channel_tolerance: 3,
            allowed_diff_ratio: 0.003,
        },
    )?;
    assert!(report.passed, "{report:?}");
    Ok(cpu)
}

#[test]
fn placeholder_is_shared_and_pixel_stable() -> Result {
    let external = ExternalTexture::new(ExternalTextureId::allocate(), TextureEncoding::Srgb);
    let (scene, root) = panel(external, false)?;
    let cpu = parity(&scene, root)?;
    let pixel = |x, y| {
        let i: usize = (y * SIZE.width as usize + x) * 4;
        &cpu.pixels()[i..i + 4]
    };
    assert_eq!(pixel(0, 0), &[54, 72, 93, 255]);
    assert_ne!(pixel(32, 28), pixel(44, 28));
    let crate_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    SnapshotHarness::new(
        &crate_root.join("../..").canonicalize()?,
        crate_root,
        env!("CARGO_PKG_NAME"),
    )?
    .assert_snapshot(
        "m10-external-texture-placeholder",
        &cpu,
        &CompareOptions::default(),
    )?;
    Ok(())
}

#[cfg(feature = "gpu")]
mod producers {
    use super::*;
    use oxiview_app::gpu::{FrameTexture, GpuContext, GpuTexture, TextureTripleBuffer, wgpu};
    use oxiview_base::{RgbaImage as Pixels, Size};
    use oxiview_core::{UiTree, node};
    use oxiview_platform::FramePolicy;
    use oxiview_scene::EncodedNode;
    use oxiview_style::{Length, Style};
    use oxiview_window::{FrameKind, FrameTiming};
    use std::time::Duration;

    const TILE: PixelSize = PixelSize {
        width: 8,
        height: 8,
    };
    const RGBA: [u8; 4] = [164, 98, 210, 170];

    fn fill(ctx: &GpuContext, target: &GpuTexture, rgba: [u8; 4]) {
        let [r, g, b, a] = Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3])
            .to_linear()
            .map(f64::from);
        let view = target.texture().create_view(&Default::default());
        let mut encoder = ctx.device().create_command_encoder(&Default::default());
        drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: r * a,
                        g: g * a,
                        b: b * a,
                        a,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        }));
        ctx.queue().submit([encoder.finish()]);
    }

    fn fallback(rgba: [u8; 4]) -> Result<Pixels> {
        Ok(Pixels::new(TILE, rgba.repeat(64))?)
    }

    fn sampled(mut external: ExternalTexture) -> Result<[u8; 4]> {
        external.fallback = Some(fallback([0, 0, 0, 255])?);
        let mut scene = Scene::new();
        let root = scene.insert(
            None,
            0,
            NodeKind::Draw(Primitive::ExternalTexture(
                Rect::new(0.0, 0.0, 8.0, 8.0),
                external,
            )),
        )?;
        let pixels = RenderContext::new()?.render(&scene, root, TILE)?;
        Ok(pixels.pixels()[0..4].try_into()?)
    }

    fn check_external(external: ExternalTexture) -> Result {
        let actual = sampled(external.clone())?;
        assert!(
            actual.iter().zip(RGBA).all(|(&a, b)| a.abs_diff(b) <= 3),
            "{actual:?}"
        );
        let (scene, root) = panel(external.clone(), true)?;
        parity(&scene, root)?;
        // An effects pass that accidentally samples the CPU fallback would pass
        // the parity comparison above. Change only that fallback and render again.
        let gpu = RenderContext::new()?;
        let expected = gpu.render(&scene, root, SIZE)?;
        let (scene, root) = panel(external.with_fallback(fallback([0, 0, 0, 255])?), true)?;
        assert_eq!(gpu.render(&scene, root, SIZE)?.pixels(), expected.pixels());
        Ok(())
    }

    #[test]
    fn both_producers_match_cpu_inside_frosted_composition() -> Result {
        let ctx = GpuContext::acquire()?;
        for encoding in [TextureEncoding::Srgb, TextureEncoding::Linear] {
            let (mut producer, consumer) = TextureTripleBuffer::create(&ctx, TILE, encoding)?;
            fill(&ctx, producer.back_texture(&ctx)?, RGBA);
            producer.publish_with_fallback(&ctx, fallback(RGBA)?)?;
            check_external(consumer.latest().1)?;

            let mut tree = UiTree::new()?;
            let mut style = Style::default();
            style.layout.width = Length::Percent(1.0);
            style.layout.height = Length::Percent(1.0);
            let timing = FrameTiming {
                kind: FrameKind::Resize,
                predicted_presentation_timestamp: Duration::from_millis(22),
                refresh_interval: Duration::from_millis(10),
            };
            let mut expected_edge = 8;
            let frame = FrameTexture::new(encoding, move |ctx, target, observed| {
                assert_eq!(observed, timing);
                assert_eq!(
                    target.size(),
                    PixelSize {
                        width: expected_edge,
                        height: expected_edge
                    }
                );
                expected_edge *= 2;
                fill(ctx, target, RGBA);
                Ok(())
            })
            .with_fallback(fallback(RGBA)?);
            tree.mount(tree.root(), frame.mount(node().style(style)))?;
            let untimed = tree.paint(Size::new(8.0, 8.0), 1.0)?;
            let cpu = CpuRenderer.render(&untimed.scene, untimed.root, TILE)?;
            assert_eq!(&cpu.pixels()[..4], &RGBA);
            for scale in [1.0, 2.0] {
                let painted =
                    tree.paint_frame(Size::new(8.0, 8.0), scale, timing, FramePolicy::OnDemand)?;
                let encoded = painted.scene.encode(painted.root)?;
                let texture = encoded
                    .nodes
                    .iter()
                    .find_map(|node| match node {
                        EncodedNode::Draw {
                            primitive: Primitive::ExternalTexture(_, texture),
                            ..
                        } => Some(texture),
                        _ => None,
                    })
                    .ok_or("missing callback texture")?;
                check_external(texture.clone())?;
            }
        }
        Ok(())
    }

    #[test]
    fn newest_complete_slot_stays_pinned_until_the_next_publish() -> Result {
        let ctx = GpuContext::acquire()?;
        let (mut producer, consumer) =
            TextureTripleBuffer::create(&ctx, TILE, TextureEncoding::Srgb)?;
        let external = || consumer.latest().1;
        assert_eq!(sampled(external())?, [0, 0, 0, 255]);
        for rgba in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
            fill(&ctx, producer.back_texture(&ctx)?, rgba);
            producer.publish(&ctx)?;
        }
        assert_eq!(sampled(external())?, [0, 0, 255, 255]);
        fill(&ctx, producer.back_texture(&ctx)?, [255, 0, 255, 255]);
        assert_eq!(sampled(external())?, [0, 0, 255, 255]);
        producer.publish(&ctx)?;
        assert_eq!(sampled(external())?, [255, 0, 255, 255]);
        Ok(())
    }
    struct WakeNotice(std::sync::mpsc::Sender<()>);

    impl oxiview_app::WindowHost for WakeNotice {
        fn event(
            &mut self,
            event: &oxiview_platform::WindowEvent,
            _: &mut UiTree,
            _: &mut oxiview_app::HostTurn<'_>,
        ) -> std::result::Result<(), oxiview_window::Error> {
            if matches!(event, oxiview_platform::WindowEvent::Wake) {
                let _ = self.0.send(());
            }
            Ok(())
        }
    }

    #[test]
    fn publish_burst_wakes_one_on_demand_frame() -> Result {
        use oxiview_app::{
            HeadlessOutput, ManagedWindow, gpu::mount_texture_consumer, run_headless, ui_error,
        };
        use oxiview_platform::{WindowAttributes, WindowId};
        use oxiview_platform_headless::{Driver, HeadlessPlatform, WaitKind};
        use std::{sync::mpsc, thread};
        struct Close(Driver, WindowId);
        impl Drop for Close {
            fn drop(&mut self) {
                let _ = self.0.request_user_close(self.1);
            }
        }
        let interval = Duration::from_millis(10);
        let timeout = Duration::from_secs(5);
        let (platform, driver) = HeadlessPlatform::new(interval)?;
        let ctx = GpuContext::acquire()?;
        let (mut producer, consumer) =
            TextureTripleBuffer::create(&ctx, TILE, TextureEncoding::Srgb)?;
        let (ready_tx, ready_rx) = mpsc::channel::<(WindowId, HeadlessOutput)>();
        let (tick_tx, tick_rx) = mpsc::channel();
        thread::scope(|scope| -> Result {
            let observer = scope.spawn(move || -> std::result::Result<(), String> {
                let mut check = || -> Result {
                    let (id, output) = ready_rx.recv_timeout(timeout)?;
                    let _close = Close(driver.clone(), id);
                    let initial = output
                        .wait_frame_timeout(0, timeout)?
                        .ok_or("missing resize")?;
                    driver.wait_until_blocked(id, WaitKind::Event)?;
                    assert_eq!((driver.counters(id)?.frames, initial.presents), (0, 1));
                    for color in [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]] {
                        fill(&ctx, producer.back_texture(&ctx)?, color);
                        producer.publish_with_fallback(&ctx, fallback(color)?)?;
                    }
                    tick_rx.recv_timeout(timeout)?;
                    driver.wait_until_blocked(id, WaitKind::Event)?;
                    driver.advance_by(interval)?;
                    let presented = output
                        .wait_frame_timeout(1, timeout)?
                        .ok_or("missing published frame")?;
                    assert_eq!((driver.counters(id)?.frames, presented.presents), (1, 2));
                    let pixels = presented.image.ok_or("missing CPU presentation")?;
                    assert_eq!(&pixels.pixels()[..4], &[0, 0, 255, 255]);
                    driver.wait_until_blocked(id, WaitKind::Event)?;
                    for _ in 0..10 {
                        driver.advance_by(interval)?;
                    }
                    assert_eq!(
                        (driver.counters(id)?.frames, output.snapshot()?.presents),
                        (1, 2)
                    );
                    Ok(())
                };
                check().map_err(|e| e.to_string())
            });
            let viewport = Size::new(8.0, 8.0);
            run_headless(
                platform,
                WindowAttributes {
                    logical_size: viewport,
                    title: "External texture".into(),
                    resize_timeout: timeout,
                },
                move || {
                    let mut tree = UiTree::new().map_err(ui_error)?;
                    let mut style = Style::default();
                    style.layout.width = Length::Points(8.0);
                    style.layout.height = Length::Points(8.0);
                    let view = mount_texture_consumer(node().style(style), consumer, None);
                    tree.mount(tree.root(), view).map_err(ui_error)?;
                    Ok(ManagedWindow::new(tree, viewport, WakeNotice(tick_tx)))
                },
                move |_, id, output| {
                    ready_tx
                        .send((id, output))
                        .map_err(|e| oxiview_platform::Error::OperationFailed(e.to_string()))
                },
            )?;
            observer.join().map_err(|_| "producer thread failed")??;
            Ok(())
        })
    }
}
