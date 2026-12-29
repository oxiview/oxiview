//! Synchronizes native layer geometry and display cadence on the main thread.
//! Resize waits service only the resize run-loop mode until acknowledgement or timeout.

use super::{Native, RESIZE_DEPTH, native_time, natives, run_source, service};
use objc2::MainThreadOnly;
use objc2_app_kit::NSWindowStyleMask;
use objc2_foundation::NSSize;
use objc2_quartz_core::CATransaction;
use oxiview_platform::{PhysicalSize, ResizeToken, WindowEvent};
use std::{sync::atomic::Ordering, time::Duration};

// Extrapolate the display clock while paused; startup uses one real tick to
// establish its phase. Compositor feedback never changes the slot cadence.
pub(super) fn unused_slot(slot: Duration, used: Duration, interval: Duration) -> bool {
    // Recalibration timestamps may differ by microseconds for the same vsync.
    used.is_zero() || slot.saturating_sub(used) >= interval / 2
}
pub(super) fn next_slot(w: &Native, now: Duration) -> Duration {
    let anchor = w.target.get();
    let interval = w.interval.get();
    if anchor > now {
        return anchor;
    }
    anchor
        + interval.mul_f64(
            (now.saturating_sub(anchor).as_secs_f64() / interval.as_secs_f64()).floor() + 1.0,
        )
}
fn prediction(w: &Native, slot: Duration) -> Duration {
    w.shared
        .feedback
        .slot
        .store(slot.as_nanos() as u64, Ordering::Release);
    w.shared
        .feedback
        .interval
        .store(w.interval.get().as_nanos() as u64, Ordering::Release);
    slot + w.shared.feedback.offset()
}
pub(super) fn deliver(w: &Native, slot: Duration) {
    let exposed = !w.is_closed() && w.is_exposed();
    let Ok(mut q) = w.shared.lock() else {
        w.link.setPaused(true);
        return;
    };
    if !exposed || !q.can_queue_frame() {
        w.link
            .setPaused(!(exposed && q.is_live() && !q.close_requested() && q.wants_frames()));
        return;
    }
    if !unused_slot(slot, w.used_slot.get(), w.interval.get()) {
        w.link.setPaused(false);
        return;
    }
    q.queue_frame(prediction(w, slot), w.interval.get());
    w.used_slot.set(slot);
    w.link.setPaused(!q.policy.is_continuous());
    w.shared.notify_events(&q);
}
pub(super) fn physical(size: NSSize, scale: f64) -> PhysicalSize {
    PhysicalSize {
        width: (size.width * scale).round().max(0.0) as u32,
        height: (size.height * scale).round().max(0.0) as u32,
    }
}
pub(super) fn frame_rate(peak: isize) -> Option<objc2_quartz_core::CAFrameRateRange> {
    if peak <= 0 {
        return None;
    }
    let maximum = peak as f32;
    Some(objc2_quartz_core::CAFrameRateRange {
        minimum: maximum.min(30.),
        maximum,
        preferred: maximum,
    })
}

pub(super) fn display_resize_needed(
    previous: Option<PhysicalSize>,
    previous_scale: f64,
    next: PhysicalSize,
    next_scale: f64,
) -> bool {
    previous != Some(next) || previous_scale != next_scale
}

// AppKit can deliver both a backing-properties notification and a screen
// notification for the same move. Only the first geometry change needs the
// synchronous resize handshake. The ordinary redraw still presents a fresh
// drawable on the destination display.
pub(super) fn display_geometry_changed(w: &Native) {
    if w.awaiting_initial_resize() || w.is_closed() {
        return;
    }
    let scale = w.window.backingScaleFactor();
    let size = physical(w.view.bounds().size, scale);
    if display_resize_needed(w.configured_size.get(), w.scale.get(), size, scale) {
        resize(w);
    }
    w.shared.emit(WindowEvent::RedrawRequested);
}

pub(super) fn resize(w: &Native) {
    resize_with_mode(w, w.view.inLiveResize());
}

pub(super) fn resize_with_mode(w: &Native, live: bool) {
    if w.awaiting_initial_resize() || w.is_closed() {
        return;
    }
    let outer_resize = w.resizing.replace(true);
    w.stop_metal_link();
    let scale = w.window.backingScaleFactor();
    let bounds = w.view.bounds();
    let size = physical(bounds.size, scale);
    // Core Animation synchronizes individual native property accesses. Geometry
    // changes precede publication of the resize event; worker configure follows
    // that event. Each window-thread drawable acquisition follows an event
    // published by this main thread (Resized or a display-link Frame), observing
    // the flag set before publication. wgpu-hal 30.0.2 metal/surface.rs,
    // acquire_texture, snapshots presentsWithTransaction after nextDrawable.
    // Exception: after a resize timeout, a drawable acquired with the flag on
    // may present late, after this transaction commits; trace that risk below.
    // A hosting view owns layer geometry. Keep this nested transaction open
    // through acknowledgement, merging it into AppKit's enclosing transaction.
    // Disable implicit animations so old contents never animate between sizes.
    // Live resize and visible underlay changes need transaction-synchronized presentation.
    // AppKit reparents the layer during fullscreen transitions; presenting their
    // final frame with a transaction can discard it and leave the window blank
    // until new input. Normal asynchronous presentation survives that transition.
    CATransaction::begin();
    RESIZE_DEPTH.set(RESIZE_DEPTH.get() + 1);
    CATransaction::setDisableActions(true);
    let fullscreen =
        w.window.styleMask().contains(NSWindowStyleMask::FullScreen) || w.transitioning.get();
    let has_native_geometry = w.chrome.underlay.active() || w.chrome.children.active();
    let synchronize = live || (!fullscreen && has_native_geometry);
    use super::underlay::ResizeMode;
    let mode = if synchronize && has_native_geometry {
        ResizeMode::Transaction
    } else if fullscreen {
        ResizeMode::FullscreenTransition
    } else {
        ResizeMode::Ordinary
    };
    w.shared.geometry.begin_resize(mode);
    w.layer.setPresentsWithTransaction(synchronize);
    w.refresh_underlay();
    w.layer.setFrame(bounds);
    w.layer.setContentsScale(scale);
    w.layer
        .setDrawableSize(NSSize::new(f64::from(size.width), f64::from(size.height)));
    w.configured_size.set(Some(size));
    if w.scale.replace(scale) != scale {
        w.shared.emit(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
    }
    let Some(sequence) = w.sequence.get().checked_add(1) else {
        std::process::abort()
    };
    w.sequence.set(sequence);
    let token = ResizeToken::new(w.shared.id, sequence);
    let now = native_time();
    let Some(deadline) = now.checked_add(w.timeout) else {
        std::process::abort()
    };
    if let Ok(mut q) = w.shared.lock() {
        q.resize = Some((token, deadline));
    }
    let predicted = prediction(w, next_slot(w, now));
    w.shared.emit(WindowEvent::Resized {
        display_sync: w.window.styleMask().contains(NSWindowStyleMask::FullScreen),
        physical_size: size,
        scale_factor: scale,
        token,
        predicted_presentation_timestamp: predicted,
        refresh_interval: w.interval.get(),
    });
    let acknowledged = wait_for_resize(w, token, deadline);
    if !acknowledged && token == ResizeToken::new(w.shared.id, w.sequence.get()) {
        w.configured_size.set(None);
    }
    w.finish_underlay_resize(acknowledged);
    CATransaction::commit();
    w.layer.setPresentsWithTransaction(false);
    RESIZE_DEPTH.set(RESIZE_DEPTH.get() - 1);
    w.resizing.set(outer_resize);
    w.request_initial_redraw();
    if w.shared.metal.is_some() {
        w.shared.signal();
    }
    w.invalidate_text_coordinates();
    // The resize-only mode may consume a dispatch notification. Re-signal
    // when leaving the outermost resize so the main loop can process it.
    if RESIZE_DEPTH.get() == 0
        || w.input.has_pending()
        || natives().iter().any(|w| {
            w.shared
                .lock()
                .is_ok_and(|q| !q.platform_flushes.is_empty())
        })
    {
        w.shared.signal();
    }
}

fn wait_for_resize(w: &Native, token: ResizeToken, deadline: Duration) -> bool {
    loop {
        service();
        let pending = w
            .shared
            .lock()
            .is_ok_and(|q| q.resize.is_some_and(|(t, _)| t == token));
        if !pending {
            return !w.is_closed() && ResizeToken::new(w.shared.id, w.sequence.get()) == token;
        }
        let now = native_time();
        if now >= deadline {
            if let Ok(mut q) = w.shared.lock()
                && q.resize.is_some_and(|(t, _)| t == token)
            {
                q.resize = None;
            }
            tracing::warn!(window = ?w.shared.id, ?token, timeout = ?w.timeout, "macOS resize timed out; a transaction-enabled drawable may present late");
            return false;
        }
        run_source::wait_in_resize_mode(deadline - now, w.view.mtm());
    }
}
