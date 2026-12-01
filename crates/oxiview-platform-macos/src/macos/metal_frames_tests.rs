use super::*;

#[test]
fn discarding_a_display_link_drawable_releases_its_layer_on_a_rust_thread()
-> Result<(), Box<dyn std::error::Error>> {
    let (weak_layer, handle, offered) = autoreleasepool(|_| {
        let device = objc2_metal::MTLCreateSystemDefaultDevice().ok_or("missing Metal device")?;
        let (layer, handle) =
            presentation_probe::layer(Arc::new(presentation_probe::Feedback::default()))?;
        CATransaction::begin();
        layer.setDevice(Some(&device));
        layer.setDrawableSize(NSSize::new(16.0, 16.0));
        CATransaction::commit();
        let weak_layer = objc2::rc::Weak::from_retained(&layer);
        let raw = layer.nextDrawable().ok_or("detached layer drawable")?;
        let offered = Offered {
            raw: ManuallyDrop::new(raw),
            deadline: 0.0,
            slot: Duration::ZERO,
            interval: Duration::ZERO,
            sample: None,
            feedback: Arc::new(presentation_probe::Feedback::default()),
        };
        Ok::<_, Box<dyn std::error::Error>>((weak_layer, handle, offered))
    })?;
    assert!(weak_layer.load().is_some());
    std::thread::spawn(move || {
        drop(offered);
        drop(handle);
    })
    .join()
    .map_err(|_| "drawable release worker panicked")?;
    assert!(weak_layer.load().is_none());
    Ok(())
}

#[test]
fn unclaimed_drawable_waits_for_demand_and_never_overwrites_dispatched_frame()
-> Result<(), Box<dyn std::error::Error>> {
    autoreleasepool(|_| {
        let device = objc2_metal::MTLCreateSystemDefaultDevice().ok_or("missing Metal device")?;
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(&device));
        layer.setDrawableSize(NSSize::new(16.0, 16.0));
        let raw = layer.nextDrawable().ok_or("detached layer drawable")?;
        let id = raw.drawableID();
        let frames = MetalFrames::default();
        let feedback = Arc::new(presentation_probe::Feedback::default());
        let first = Duration::from_secs(1);
        let later = Duration::from_secs(2);
        let interval = Duration::from_nanos(8_333_333);
        let stage = |slot, deadline, now| {
            let mut state = frames.0.lock().map_err(|e| e.to_string())?;
            let staged = state.can_stage(slot, deadline, now);
            if staged {
                state.pending = Some(Offered {
                    raw: ManuallyDrop::new(raw.clone()),
                    deadline,
                    slot,
                    interval,
                    sample: None,
                    feedback: feedback.clone(),
                });
            }
            Ok::<_, String>(staged)
        };
        let now = host_time();
        let live = now + 60.0;
        assert!(!stage(first, live, now)?);
        frames.attach();
        assert!(!stage(first, now, now)?);
        assert!(!stage(first, f64::INFINITY, now)?);
        assert!(!stage(Duration::ZERO, live, now)?);

        assert!(stage(first, live, now)?);
        assert!(matches!(frames.take(first), MetalFrame::Skipped));
        assert!(!stage(first, live, now)?);
        assert!(stage(later, live, now)?);
        assert_eq!(frames.claim(), Some((later, interval)));
        assert_eq!(frames.claim(), None);
        assert!(!stage(later + interval, live, now)?);
        frames.discard_unclaimed();
        assert!(matches!(frames.take(first), MetalFrame::Skipped));
        let MetalFrame::Drawable(mut drawable) = frames.take(later) else {
            return Err("late demand lost its drawable".into());
        };
        assert_eq!(drawable.offered.raw.drawableID(), id);
        assert!(matches!(frames.take(later), MetalFrame::Skipped));
        assert!(drawable.can_submit());
        drawable.offered.deadline = now;
        assert!(!drawable.can_submit());
        assert_eq!(drawable.submit(|_| id), None);

        check_drawable_retirement(&frames, stage, later + interval, interval, now, live)
    })
}

fn check_drawable_retirement(
    frames: &MetalFrames,
    stage: impl Fn(Duration, f64, f64) -> Result<bool, String>,
    next: Duration,
    interval: Duration,
    now: f64,
    live: f64,
) -> Result<(), Box<dyn std::error::Error>> {
    assert!(stage(next, now, now - 1.0)?);
    assert_eq!(frames.claim(), None);
    assert!(stage(next, live, now)?);
    frames.discard_unclaimed();
    assert_eq!(frames.claim(), None);
    assert!(stage(next, live, now)?);
    frames.detach();
    frames.attach();
    assert_eq!(frames.claim(), None);
    assert!(matches!(frames.take(next), MetalFrame::Skipped));

    assert!(stage(next, live, now)?);
    assert_eq!(frames.claim(), Some((next, interval)));
    frames.detach();
    frames.attach();
    assert!(!stage(next + interval, live, now)?);
    frames.detach();
    assert!(matches!(frames.take(next), MetalFrame::Skipped));
    frames.attach();
    assert!(stage(next + interval, live, now)?);
    // Rechecking the retired event cannot take its successor.
    assert!(matches!(frames.take(next), MetalFrame::Skipped));
    assert_eq!(frames.claim(), Some((next + interval, interval)));
    Ok(())
}

#[test]
fn actual_drawables_keep_identity_and_only_current_leases_submit()
-> Result<(), Box<dyn std::error::Error>> {
    autoreleasepool(|_| {
        let device = objc2_metal::MTLCreateSystemDefaultDevice().ok_or("missing Metal device")?;
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(&device));
        layer.setDrawableSize(NSSize::new(16.0, 16.0));
        let first = layer
            .nextDrawable()
            .ok_or("first detached layer drawable")?;
        let second = layer
            .nextDrawable()
            .ok_or("second detached layer drawable")?;
        let first_id = first.drawableID();
        let second_id = second.drawableID();
        assert_ne!(first_id, second_id);

        let frames = MetalFrames::new(true);
        let feedback = Arc::new(presentation_probe::Feedback::default());
        feedback.diagnostics.store(true, Ordering::Relaxed);
        let put = |raw, at, deadline| {
            let mut state = frames.0.lock().map_err(|e| e.to_string())?;
            state.offered_at = Some(at);
            state.awaiting_take = true;
            state.pending = Some(Offered {
                raw: ManuallyDrop::new(raw),
                deadline,
                slot: at,
                interval: Duration::from_micros(8333),
                sample: None,
                feedback: Arc::clone(&feedback),
            });
            Ok::<_, String>(())
        };
        let t1 = Duration::from_secs(1);
        let t2 = Duration::from_secs(2);
        let t3 = Duration::from_secs(3);
        let t4 = Duration::from_secs(4);
        let future = host_time() + 60.0;

        assert!(matches!(frames.take(t1), MetalFrame::Fallback));
        frames.attach();
        put(first.clone(), t1, future)?;
        assert!(matches!(frames.take(t2), MetalFrame::Skipped));
        let MetalFrame::Drawable(drawable) = frames.take(t1) else {
            return Err("first opportunity lost its drawable".into());
        };
        assert!(drawable.can_submit());
        assert!(matches!(frames.take(t1), MetalFrame::Skipped));
        let id = |resource: &dyn Any| {
            resource
                .downcast_ref::<Retained<ProtocolObject<dyn CAMetalDrawable>>>()
                .map(|drawable| drawable.drawableID())
        };
        assert_eq!(id(drawable.resource()), Some(first_id));
        assert_eq!(drawable.submit(id), Some(Some(first_id)));
        assert_eq!(feedback.acquired.load(Ordering::Acquire), first_id as u64);
        assert_eq!(
            feedback.acquired_slot.load(Ordering::Acquire),
            t1.as_nanos() as u64
        );

        put(first, t2, 0.0)?;
        assert!(matches!(frames.take(t2), MetalFrame::Skipped));

        put(second.clone(), t3, future)?;
        let MetalFrame::Drawable(stale) = frames.take(t3) else {
            return Err("second opportunity lost its drawable".into());
        };
        assert_eq!(id(stale.resource()), Some(second_id));
        put(second, t4, future)?;
        frames.discard(t4);
        assert!(matches!(frames.take(t4), MetalFrame::Skipped));
        frames.detach();
        frames.attach();
        assert!(!stale.can_submit());
        assert_eq!(stale.submit(id), None);
        assert_eq!(feedback.acquired.load(Ordering::Acquire), first_id as u64);
        Ok(())
    })
}

#[test]
fn frame_source_maps_claims_and_retains_timing_after_submit()
-> Result<(), Box<dyn std::error::Error>> {
    use oxiview_base::{NativeFrameClaim, NativeFrameSource, NativeRenderEvent};

    let idle = MetalFrames::default();
    assert!(matches!(
        idle.take_frame(Duration::from_secs(1)),
        NativeFrameClaim::Fallback
    ));
    idle.attach();
    assert!(matches!(
        idle.take_frame(Duration::from_secs(1)),
        NativeFrameClaim::Skipped
    ));

    autoreleasepool(|_| {
        let device = objc2_metal::MTLCreateSystemDefaultDevice().ok_or("missing Metal device")?;
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(&device));
        layer.setDrawableSize(NSSize::new(16.0, 16.0));
        let raw = layer.nextDrawable().ok_or("detached layer drawable")?;
        let drawable_id = raw.drawableID();
        let frames = MetalFrames::new(true);
        frames.attach();
        let slot = Duration::from_secs(3);
        let future = host_time() + 60.0;
        let sample = MetalTimingSample(Arc::new(Mutex::new(MetalTiming {
            drawable_id: drawable_id as u64,
            callback_time: host_time(),
            target_timestamp: future,
            target_presentation_timestamp: 0.0,
            preferred_frame_latency: 1.0,
            offered: false,
            taken_time: None,
            scene_encoded_time: None,
            scene_submitted_time: None,
            commit_time: None,
            scheduled_time: None,
            gpu_start_time: None,
            gpu_end_time: None,
            command_status: None,
        })));
        {
            let mut state = frames.0.lock().map_err(|error| error.to_string())?;
            state.offered_at = Some(slot);
            state.awaiting_take = true;
            state.pending = Some(Offered {
                raw: ManuallyDrop::new(raw),
                deadline: future,
                slot,
                interval: Duration::from_micros(8333),
                sample: Some(sample.clone()),
                feedback: Arc::new(presentation_probe::Feedback::default()),
            });
        }
        let NativeFrameClaim::Lease(lease) = frames.take_frame(slot) else {
            return Err("display-link claim did not yield a lease".into());
        };
        assert!(matches!(frames.take_frame(slot), NativeFrameClaim::Skipped));
        assert!(lease.can_submit());
        let observed = lease
            .resource()
            .downcast_ref::<Retained<ProtocolObject<dyn CAMetalDrawable>>>();
        assert_eq!(
            observed.map(|drawable| drawable.drawableID()),
            Some(drawable_id)
        );
        let observer = lease.observer().ok_or("missing timing observer")?;
        observer(NativeRenderEvent::SceneEncoded);
        observer(NativeRenderEvent::SceneSubmitted);
        let presented = lease.submit(&mut |resource| {
            resource
                .downcast_ref::<Retained<ProtocolObject<dyn CAMetalDrawable>>>()
                .is_some_and(|drawable| drawable.drawableID() == drawable_id)
        });
        assert!(presented);
        observer(NativeRenderEvent::Scheduled);
        observer(NativeRenderEvent::Completed {
            start: 1.25,
            end: 1.5,
            status: 4,
        });
        let timing = sample.0.lock().map_err(|error| error.to_string())?;
        assert!(timing.scene_encoded_time.is_some());
        assert!(timing.scene_submitted_time.is_some());
        assert!(timing.commit_time.is_some());
        assert!(timing.scheduled_time.is_some());
        assert_eq!(timing.gpu_start_time, Some(1.25));
        assert_eq!(timing.gpu_end_time, Some(1.5));
        assert_eq!(timing.command_status, Some(4));
        Ok(())
    })
}
