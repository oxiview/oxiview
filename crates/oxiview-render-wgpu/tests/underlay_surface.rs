//! Exercises the public producer across device replacement in its own process, independent
//! of renderer tests that deliberately invalidate the process-wide device.

#![cfg(target_os = "macos")]

#[path = "support/metal_layer.rs"]
mod metal_layer;
use metal_layer::{detached_layer, owned_handle};
use oxiview_render_wgpu::{FrameOutcome, GpuContext, GpuError, PixelSize, UnderlaySurface};

#[test]
fn underlay_reconfigures_across_resize_and_device_replacement()
-> Result<(), Box<dyn std::error::Error>> {
    let handle = owned_handle(detached_layer())?;
    let content = oxiview_base::UnderlayContent::default();
    let mut surface = UnderlaySurface::new(handle.clone(), content.clone())?;
    assert!(matches!(
        UnderlaySurface::new(handle.clone(), content.clone()),
        Err(GpuError::SurfaceInUse)
    ));
    let ctx = GpuContext::acquire()?;
    let empty = |active: &GpuContext, _: &wgpu::Texture| {
        Ok(active
            .device()
            .create_command_encoder(&Default::default())
            .finish())
    };
    assert_eq!(surface.present(&ctx, empty)?, FrameOutcome::Suspended);
    for edge in [12, 24] {
        content.set_physical_size(PixelSize {
            width: edge,
            height: edge,
        });
        assert_eq!(
            surface.present(&ctx, |active, texture| {
                assert_eq!(texture.width(), edge);
                empty(active, texture)
            })?,
            FrameOutcome::Presented
        );
    }
    let next = ctx.simulate_device_loss()?;
    assert_eq!(
        surface.present(&ctx, |active, texture| {
            assert_eq!(active.generation(), next);
            empty(active, texture)
        })?,
        FrameOutcome::Presented
    );
    drop(surface);
    let mut reclaimed = UnderlaySurface::new(handle.clone(), content)?;
    handle.invalidate();
    assert!(matches!(
        reclaimed.present(&ctx, empty),
        Err(GpuError::WindowClosed)
    ));
    Ok(())
}
