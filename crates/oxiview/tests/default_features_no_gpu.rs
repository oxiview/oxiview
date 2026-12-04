//! Any GPU export colliding with these glob imports makes name resolution ambiguous.

#![cfg(not(feature = "gpu"))]

mod probes {
    pub(crate) mod gpu {
        pub(crate) struct Probe;
    }
    pub(crate) mod wgpu {
        pub(crate) struct Probe;
    }
    pub(crate) struct GpuContext;
    pub(crate) struct Device;
    pub(crate) struct Queue;
}

#[test]
fn facade_default_features_exclude_gpu_exports() {
    use oxiview::*;
    use probes::*;

    let _ = (
        AppRunOptions::default(),
        gpu::Probe,
        wgpu::Probe,
        None::<(GpuContext, Device, Queue)>,
    );
}
