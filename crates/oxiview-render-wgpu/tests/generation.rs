//! A renderer-initiated recovery publishes the replacement to application holders.

use oxiview_render_wgpu::{GpuContext, RenderContext};
use std::sync::mpsc;

#[test]
fn renderer_device_recovery_notifies_application_holder() -> Result<(), Box<dyn std::error::Error>>
{
    let renderer = RenderContext::new()?;
    let holder = GpuContext::acquire()?;
    let (tx, rx) = mpsc::channel();
    let _guard = holder.on_generation_change(move |generation| {
        let _ = tx.send(generation);
    });

    renderer.simulate_device_loss()?;
    assert!(!holder.is_current());
    assert_eq!(holder.poll_generation_change(), None);
    let _replacement = RenderContext::new()?;
    let generation = rx.try_recv()?;
    assert_eq!(generation.as_u64(), holder.generation().as_u64() + 1);
    assert_eq!(holder.poll_generation_change(), Some(generation));
    assert_eq!(holder.current()?.generation(), generation);
    Ok(())
}
