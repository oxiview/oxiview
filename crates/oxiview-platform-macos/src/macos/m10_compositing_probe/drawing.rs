//! Real Metal submissions and measured display feedback, independent of wgpu.

use super::{Error, Feedback, failure};
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_metal::{
    MTLClearColor, MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLLoadAction,
    MTLRenderPassDescriptor, MTLStoreAction,
};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};
use oxiview_base::{NativeFrameClaim, NativeSurfaceHandle, NativeSurfaceLease};
use std::time::Duration;

type Drawable = Retained<ProtocolObject<dyn CAMetalDrawable>>;

pub(super) struct Canvas {
    lease: NativeSurfaceLease,
    queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
}

impl Canvas {
    pub(super) fn new(handle: NativeSurfaceHandle) -> Result<Self, Error> {
        let lease = handle
            .try_acquire()
            .ok_or_else(|| failure("surface unavailable"))?;
        let queue = layer(&lease)
            .device()
            .and_then(|device| device.newCommandQueue())
            .ok_or_else(|| failure("missing command queue"))?;
        Ok(Self { lease, queue })
    }

    pub(super) fn present(&self, timestamp: Option<Duration>) -> Result<bool, Error> {
        autoreleasepool(|_| self.present_frame(timestamp))
    }

    fn present_frame(&self, timestamp: Option<Duration>) -> Result<bool, Error> {
        let source = self
            .lease
            .handle()
            .frame_source()
            .ok_or_else(|| failure("missing frame source"))?;
        let prepared = match timestamp.map(|t| source.take_frame(t)) {
            Some(NativeFrameClaim::Lease(lease)) => Some(lease),
            Some(NativeFrameClaim::Skipped) => return Ok(false),
            _ => None,
        };
        let target = if source.needs_transaction() {
            let NativeFrameClaim::Lease(lease) = source.transaction_frame(prepared) else {
                return Ok(false);
            };
            Some(lease)
        } else {
            prepared
        };
        if let Some(lease) = target {
            let drawable = lease
                .resource()
                .downcast_ref::<Drawable>()
                .ok_or_else(|| failure("unexpected drawable type"))?;
            let command = self.clear(drawable, 0.0)?;
            let transaction = lease.presents_with_transaction();
            let drawable = drawable.clone();
            Ok(lease.submit(&mut |_| {
                if !transaction {
                    command.presentDrawable(ProtocolObject::from_ref(&*drawable));
                }
                command.commit();
                if transaction {
                    command.waitUntilScheduled();
                }
                true
            }))
        } else {
            let drawable = layer(&self.lease)
                .nextDrawable()
                .ok_or_else(|| failure("no UI drawable"))?;
            let command = self.clear(&drawable, 0.0)?;
            command.presentDrawable(ProtocolObject::from_ref(&*drawable));
            command.commit();
            Ok(true)
        }
    }

    fn clear(
        &self,
        drawable: &Drawable,
        intensity: f64,
    ) -> Result<Retained<ProtocolObject<dyn MTLCommandBuffer>>, Error> {
        let command = self
            .queue
            .commandBuffer()
            .ok_or_else(|| failure("missing command buffer"))?;
        let pass = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: Render pass descriptors always contain attachment slot zero.
        let target = unsafe { pass.colorAttachments().objectAtIndexedSubscript(0) };
        target.setTexture(Some(&drawable.texture()));
        target.setClearColor(MTLClearColor {
            red: intensity,
            green: intensity / 2.0,
            blue: intensity / 4.0,
            alpha: if intensity == 0.0 { 0.0 } else { 1.0 },
        });
        target.setLoadAction(MTLLoadAction::Clear);
        target.setStoreAction(MTLStoreAction::Store);
        command
            .renderCommandEncoderWithDescriptor(&pass)
            .ok_or_else(|| failure("no render encoder"))?
            .endEncoding();
        Ok(command)
    }
}

fn layer(lease: &NativeSurfaceLease) -> &CAMetalLayer {
    let pointer = std::ptr::with_exposed_provenance::<CAMetalLayer>(lease.handle().address().get());
    // SAFETY: This probe acquires only the MacOsPlatform's Metal layer handles. The exclusive
    // lease retains the live layer and its hosting delegate through the borrow.
    unsafe { &*pointer }
}

pub(super) fn produce(
    handle: NativeSurfaceHandle,
    interval: Duration,
    feedback: &Feedback,
) -> Result<(), Error> {
    let canvas = Canvas::new(handle)?;
    let mut last_command = None;
    for frame in 1..=45 {
        let command = autoreleasepool(|_| {
            let drawable = layer(&canvas.lease)
                .nextDrawable()
                .ok_or_else(|| failure("underlay acquisition timed out"))?;
            let command = canvas.clear(&drawable, f64::from(frame) / 45.0)?;
            command.presentDrawable(ProtocolObject::from_ref(&*drawable));
            command.commit();
            Ok::<_, Error>(command)
        })?;
        last_command = Some(command);
    }
    if let Some(command) = last_command {
        command.waitUntilCompleted();
    }
    // Wait up to four display intervals for the final in-flight presentation callbacks.
    let deadline = crate::macos::native_time() + interval.saturating_mul(4);
    while crate::macos::native_time() < deadline {
        let ready = feedback
            .completed
            .lock()
            .map_err(|_| failure("feedback poisoned"))?
            .iter()
            .filter(|(_, time, _)| *time > 0.0)
            .count();
        if ready >= 40 {
            break;
        }
        std::thread::yield_now();
    }
    let records = feedback
        .completed
        .lock()
        .map_err(|_| failure("feedback poisoned"))?;
    let mut times: Vec<_> = records
        .iter()
        .map(|(_, time, _)| *time)
        .filter(|t| *t > 0.0)
        .collect();
    times.sort_by(f64::total_cmp);
    if times.len() < 35 {
        return Err(Error::OperationFailed(format!(
            "too few underlay scanouts: {} of {} completed records",
            times.len(),
            records.len()
        )));
    }
    let steady = &times[3..];
    let mean = (steady[steady.len() - 1] - steady[0]) / (steady.len() - 1) as f64;
    if !(0.8..=1.25).contains(&(mean / interval.as_secs_f64())) {
        return Err(Error::OperationFailed(format!(
            "underlay cadence {mean:.5}s, expected {interval:?}"
        )));
    }
    Ok(())
}
