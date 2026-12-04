//! Headless preflight rejects invalid capabilities before platform initialization.

#![cfg(feature = "gpu")]

use oxiview::{
    AppError, AppRunOptions, AppWindow, Size, WindowAttributes,
    desktop::WindowId,
    gpu::{GpuContext, GpuError, GpuRequirements, wgpu},
    headless::{HeadlessPlatform, run_headless_multi_window_with_options},
};
use std::{
    sync::Arc,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

fn rejected(requirements: GpuRequirements) -> Result<GpuError, Box<dyn std::error::Error>> {
    let (platform, control) = HeadlessPlatform::new(Duration::from_millis(16))?;
    let ready = AtomicBool::new(false);
    let built = Arc::new(AtomicBool::new(false));
    let factory = built.clone();
    let attributes = WindowAttributes {
        title: "GPU preflight".into(),
        logical_size: Size::new(8.0, 8.0),
        resize_timeout: Duration::from_secs(1),
    };
    let window = AppWindow::view(attributes, move |_, _| {
        factory.store(true, Ordering::SeqCst);
        oxiview::node()
    });
    let result = run_headless_multi_window_with_options(
        platform,
        AppRunOptions::default().with_gpu_requirements(requirements),
        vec![window],
        |main, _| {
            ready.store(true, Ordering::SeqCst);
            main.request_exit()
        },
    );
    assert!(!ready.load(Ordering::SeqCst));
    assert!(!built.load(Ordering::SeqCst));
    // Headless retains counters for every allocated ID, starting at one.
    assert!(control.counters(WindowId::new(1)).is_err());
    match result {
        Err(AppError::Gpu(error)) => Ok(error),
        other => Err(format!("expected typed GPU failure, received {other:?}").into()),
    }
}

#[test]
fn startup_unsatisfied_requirements_leave_zero_windows_and_allow_retry()
-> Result<(), Box<dyn std::error::Error>> {
    let impossible = wgpu::Limits {
        max_texture_dimension_2d: u32::MAX,
        ..Default::default()
    };
    let error = rejected(GpuRequirements::new().with_limits(impossible))?;
    assert!(
        matches!(error, GpuError::UnsupportedRequirements { limit_violations, .. }
        if limit_violations.iter().any(|&(name, requested, allowed)|
            name == "max_texture_dimension_2d" && requested > allowed))
    );

    let error = rejected(GpuRequirements::new().with_features(wgpu::Features::all()))?;
    assert!(
        matches!(error, GpuError::UnsupportedRequirements { missing_features, .. } if !missing_features.is_empty())
    );

    let device = GpuContext::acquire()?;
    assert_eq!(device.generation().as_u64(), 1);
    let tighter = wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES;
    assert!(!device.features().contains(tighter));
    assert!(matches!(
        rejected(GpuRequirements::new().with_features(tighter))?,
        GpuError::DeviceAlreadyInitialized
    ));
    assert!(device.is_current());
    Ok(())
}

#[test]
fn requirements_merge_unions_features_and_uses_stricter_alignments() {
    let a = GpuRequirements::new()
        .with_features(wgpu::Features::TIMESTAMP_QUERY)
        .with_limits(wgpu::Limits {
            min_uniform_buffer_offset_alignment: 64,
            max_bind_groups: 8,
            ..Default::default()
        });
    let b = GpuRequirements::new()
        .with_features(wgpu::Features::IMMEDIATES)
        .with_limits(wgpu::Limits {
            min_storage_buffer_offset_alignment: 32,
            ..Default::default()
        });
    let combined = a.merge(&b);
    assert_eq!(combined, b.merge(&a));
    assert_eq!(
        combined.required_features,
        a.required_features | b.required_features
    );
    assert_eq!(
        combined.required_limits.min_uniform_buffer_offset_alignment,
        64
    );
    assert_eq!(
        combined.required_limits.min_storage_buffer_offset_alignment,
        32
    );
    assert_eq!(combined.required_limits.max_bind_groups, 8);
}
