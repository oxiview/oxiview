use super::*;

#[test]
fn native_surface_clones_keep_the_layer_and_delegate_alive_until_the_last_release()
-> Result<(), Box<dyn std::error::Error>> {
    let (layer, handle, weak_layer, weak_delegate) = autoreleasepool(|_| {
        let (layer, handle) = layer(Arc::new(Feedback::default()))?;
        let delegate = layer
            .delegate()
            .ok_or_else(|| failure("missing delegate"))?;
        let weak_layer = objc2::rc::Weak::from_retained(&layer);
        let weak_delegate = objc2::rc::Weak::from_retained(&delegate);
        Ok::<_, Error>((layer, handle, weak_layer, weak_delegate))
    })?;
    let stale = handle.clone();
    drop(layer);
    drop(handle);
    assert!(weak_layer.load().is_some());
    assert!(weak_delegate.load().is_some());
    let lease = stale
        .try_acquire()
        .ok_or_else(|| failure("missing lease"))?;
    stale.invalidate();
    assert!(stale.try_acquire().is_none());
    drop(stale);
    assert!(weak_layer.load().is_some());
    assert!(weak_delegate.load().is_some());
    std::thread::spawn(move || drop(lease))
        .join()
        .map_err(|_| "native owner release panicked")?;
    assert!(weak_delegate.load().is_none());
    assert!(weak_layer.load().is_none());
    Ok(())
}

#[test]
fn delayed_feedback_keeps_original_slot_and_reports_drops() -> Result<(), String> {
    let feedback = Arc::new(Feedback::default());
    feedback.diagnostics.store(true, Ordering::Relaxed);
    feedback.interval.store(10_000_000, Ordering::Release);
    // A later acquisition must not invalidate an earlier callback's slot.
    feedback.slot.store(2_000_000_000, Ordering::Release);
    feedback.acquired(1, 1_000_000_000);
    feedback.acquired(2, 2_000_000_000);
    let worker = Arc::clone(&feedback);
    std::thread::spawn(move || {
        worker.presented(1, 1.02, Duration::from_secs(1), true);
        worker.presented(2, 0.0, Duration::from_secs(2), true);
    })
    .join()
    .map_err(|_| "feedback worker panicked")?;
    assert_eq!(feedback.offset(), Duration::from_millis(20));
    feedback.acquired(3, 2_000_000_000);
    feedback.presented(3, 2.028, Duration::from_secs(2), true);
    assert_eq!(feedback.offset(), Duration::from_millis(21));
    let records = feedback.completed.lock().map_err(|e| e.to_string())?;
    assert_eq!(
        records.as_slice(),
        &[
            (1, 1.02, Duration::from_secs(1)),
            (2, 0.0, Duration::from_secs(2)),
            (3, 2.028, Duration::from_secs(2)),
        ]
    );
    Ok(())
}

#[test]
fn production_feedback_does_not_collect_diagnostics() -> Result<(), String> {
    let feedback = Feedback::default();
    feedback.acquired(1, 1_000_000_000);
    feedback.presented(1, 1.02, Duration::from_secs(1), true);
    assert_eq!(feedback.offset(), Duration::from_millis(20));
    assert!(
        feedback
            .completed
            .lock()
            .map_err(|e| e.to_string())?
            .is_empty()
    );
    Ok(())
}
