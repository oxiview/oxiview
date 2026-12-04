//! Serializes capability negotiation, device replacement and publication to observers.

use crate::{
    DeviceGeneration, GpuError, GpuRequirements,
    device::{Gpu, block_on},
};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak, atomic::Ordering};

pub(crate) type Listener = dyn Fn(DeviceGeneration) + Send + Sync;
static PROCESS: OnceLock<Arc<Mutex<Process>>> = OnceLock::new();

pub(crate) struct Process {
    pub(crate) instance: wgpu::Instance,
    pub(crate) gpu: Option<Gpu>,
    pub(crate) generation: Option<DeviceGeneration>,
    pub(crate) listeners: Vec<Weak<Listener>>,
    requirements: GpuRequirements,
    pending: Option<GpuRequirements>,
}

pub(crate) fn shared() -> &'static Arc<Mutex<Process>> {
    PROCESS.get_or_init(|| Arc::new(Mutex::new(Process::new())))
}

/// Negotiates application capabilities before the event loop opens windows.
/// Native startup always needs the device. A CPU-only run can skip initialization.
///
/// # Errors
/// Returns a typed capability or initialization failure on the calling thread.
pub fn prepare_gpu(requirements: Option<&GpuRequirements>, native: bool) -> Result<(), GpuError> {
    if !native && requirements.is_none() {
        let Some(process) = PROCESS.get() else {
            return Ok(());
        };
        if process
            .lock()
            .map_err(|_| GpuError::DeviceLost)?
            .pending
            .is_none()
        {
            return Ok(());
        }
    }
    drop(active(shared(), requirements)?);
    Ok(())
}

pub(crate) fn active<'a>(
    process: &'a Mutex<Process>,
    mut requested: Option<&GpuRequirements>,
) -> Result<MutexGuard<'a, Process>, GpuError> {
    loop {
        let mut state = process.lock().map_err(|_| GpuError::DeviceLost)?;
        let old = state.generation;
        state.initialize(requested.take())?;
        if let Some(generation) = state.generation
            && old.is_some()
            && old != Some(generation)
            && !state.listeners.is_empty()
        {
            let listeners: Vec<_> = state.listeners.iter().filter_map(Weak::upgrade).collect();
            drop(state);
            for listener in listeners {
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| listener(generation)))
                    .is_err()
                {
                    tracing::error!(%generation, "GPU generation listener panicked");
                }
            }
            // A listener can re-enter and even replace the device before we resume.
            continue;
        }
        return Ok(state);
    }
}

impl Process {
    pub(crate) fn new() -> Self {
        Self {
            instance: wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::METAL | wgpu::Backends::VULKAN | wgpu::Backends::DX12,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            }),
            gpu: None,
            generation: None,
            listeners: Vec::new(),
            requirements: GpuRequirements::default(),
            pending: None,
        }
    }

    fn adapter(&self) -> Result<wgpu::Adapter, GpuError> {
        block_on(
            self.instance
                .request_adapter(&wgpu::RequestAdapterOptions::default()),
        )
        .map_err(|error| GpuError::NoAdapter(error.to_string()))
    }

    pub(crate) fn live_gpu(&self) -> Option<&Gpu> {
        self.gpu
            .as_ref()
            .filter(|gpu| !gpu.lost.load(Ordering::Acquire))
    }

    fn combined(&self, requested: &GpuRequirements) -> GpuRequirements {
        self.pending
            .as_ref()
            .unwrap_or(&self.requirements)
            .merge(requested)
    }

    pub(crate) fn declare(&mut self, requested: &GpuRequirements) -> Result<(), GpuError> {
        let candidate = self.combined(requested);
        if let Some(gpu) = self.live_gpu() {
            candidate.validate(&gpu.adapter)?;
            if !gpu.device.features().contains(candidate.required_features)
                || !candidate.required_limits.check_limits(&gpu.device.limits())
            {
                return Err(GpuError::DeviceAlreadyInitialized);
            }
            self.requirements = candidate;
        } else {
            candidate.validate(&self.adapter()?)?;
            self.pending = Some(candidate);
        }
        Ok(())
    }

    fn initialize(&mut self, requested: Option<&GpuRequirements>) -> Result<(), GpuError> {
        if self.live_gpu().is_some() {
            if let Some(requested) = requested {
                self.declare(requested)?;
            }
            return Ok(());
        }
        let base = self.pending.as_ref().unwrap_or(&self.requirements);
        let candidate = requested.map_or_else(|| base.clone(), |request| base.merge(request));
        let adapter = self.adapter()?;
        candidate.validate(&adapter)?;
        let next = DeviceGeneration::next(self.generation)?;
        let mut gpu = Gpu::new(adapter, &candidate, next)?;
        if let Some(previous) = &self.gpu {
            gpu.layer_cache.inherit_settings(&previous.layer_cache);
        }
        self.gpu = Some(gpu);
        self.requirements = candidate;
        self.pending = None;
        self.generation = Some(next);
        Ok(())
    }

    pub(crate) fn lose_device(&mut self) {
        if let Some(gpu) = &self.gpu {
            gpu.lost.store(true, Ordering::Release);
            gpu.device.destroy();
        }
    }

    #[cfg(test)]
    pub(crate) fn ensure_device(&mut self) -> Result<(), crate::Error> {
        self.initialize(None).map_err(crate::Error::initialization)
    }
    #[cfg(test)]
    pub(crate) fn render(
        &mut self,
        commands: &crate::encoding::Commands,
        size: crate::PixelSize,
    ) -> Result<crate::RgbaImage, crate::Error> {
        self.ensure_device()?;
        let gpu = self
            .gpu
            .as_ref()
            .ok_or_else(|| crate::Error::DeviceLost("device unavailable".into()))?;
        let result = gpu.render(commands, size, None, true).and_then(|image| {
            image.ok_or_else(|| crate::Error::DeviceLost("missing readback".into()))
        });
        if matches!(result, Err(crate::Error::DeviceLost(_))) {
            self.lose_device();
        }
        result
    }
}
