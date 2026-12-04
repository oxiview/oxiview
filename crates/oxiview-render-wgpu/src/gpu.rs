//! Owned snapshots of the shared device and per-holder generation notifications.

use crate::{
    DeviceGeneration, GpuError, GpuRequirements, Process,
    process::{self, Listener},
};
use std::sync::{
    Arc, Weak,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

/// A Send + Sync handle to one generation of the process-wide device and queue.
/// Each clone independently observes replacements. Use `refresh` to replace held resources.
pub struct GpuContext {
    device: wgpu::Device,
    queue: wgpu::Queue,
    info: Arc<wgpu::AdapterInfo>,
    generation: DeviceGeneration,
    lost: Arc<AtomicBool>,
    observed: AtomicU64,
}

impl Clone for GpuContext {
    fn clone(&self) -> Self {
        Self {
            device: self.device.clone(),
            queue: self.queue.clone(),
            info: self.info.clone(),
            generation: self.generation,
            lost: self.lost.clone(),
            observed: AtomicU64::new(self.generation.as_u64()),
        }
    }
}

impl GpuContext {
    /// Declares additional requirements from any thread, deferring device creation.
    ///
    /// # Errors
    /// Returns unsupported adapter requirements or a conflict with an already active device.
    pub fn require(requirements: GpuRequirements) -> Result<(), GpuError> {
        process::shared()
            .lock()
            .map_err(|_| GpuError::DeviceLost)?
            .declare(&requirements)
    }

    /// Acquires or recreates the process device on the calling thread.
    ///
    /// # Errors
    /// Returns the adapter, requirement or device creation failure.
    pub fn acquire() -> Result<Self, GpuError> {
        let state = process::active(process::shared(), None)?;
        let gpu = state.live_gpu().ok_or(GpuError::DeviceLost)?;
        let generation = state.generation.ok_or(GpuError::DeviceLost)?;
        Ok(Self {
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
            info: Arc::new(gpu.adapter.get_info()),
            generation,
            lost: gpu.lost.clone(),
            observed: AtomicU64::new(generation.as_u64()),
        })
    }

    /// Adapter information for the held generation.
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.info
    }

    /// Device shared with the renderer for the held generation.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Submission queue shared with the renderer for the held generation.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Device generation captured by this handle.
    pub fn generation(&self) -> DeviceGeneration {
        self.generation
    }

    /// Features enabled on the held device.
    pub fn features(&self) -> wgpu::Features {
        self.device.features()
    }

    /// Limits enabled on the held device, in wgpu units.
    pub fn limits(&self) -> wgpu::Limits {
        self.device.limits()
    }

    /// Whether this handle's device is still live.
    pub fn is_current(&self) -> bool {
        !self.lost.load(Ordering::Acquire)
    }

    /// Replaces this handle with a snapshot of the current device.
    ///
    /// # Errors
    /// Returns the device acquisition failure.
    pub fn refresh(&mut self) -> Result<DeviceGeneration, GpuError> {
        *self = self.current()?;
        Ok(self.generation)
    }

    /// Returns a fresh handle to the active device, recreating it if needed.
    ///
    /// # Errors
    /// Returns the device acquisition failure.
    pub fn current(&self) -> Result<Self, GpuError> {
        Self::acquire()
    }

    /// Reports the newest replacement once per holder, coalescing multiple replacements.
    pub fn poll_generation_change(&self) -> Option<DeviceGeneration> {
        let latest = process::shared().lock().ok()?.generation?;
        let previous = self.observed.fetch_max(latest.as_u64(), Ordering::AcqRel);
        (latest.as_u64() > previous).then_some(latest)
    }

    /// Registers a callback on the thread publishing a replacement device. Callbacks may
    /// acquire or refresh a context. Dropping the guard unregisters the listener. A callback
    /// already collected for dispatch can still run.
    pub fn on_generation_change(
        &self,
        listener: impl Fn(DeviceGeneration) + Send + Sync + 'static,
    ) -> GpuListenerGuard {
        let listener: Arc<Listener> = Arc::new(listener);
        process::shared()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listeners
            .push(Arc::downgrade(&listener));
        GpuListenerGuard(listener)
    }

    /// Destroys the held device and synchronously acquires its replacement for all holders.
    ///
    /// # Errors
    /// Returns a loss error for an obsolete handle, or the device recreation failure.
    pub fn simulate_device_loss(&self) -> Result<DeviceGeneration, GpuError> {
        {
            let mut state = process::shared().lock().map_err(|_| GpuError::DeviceLost)?;
            self.check_current(&state)?;
            state.lose_device();
        }
        Ok(self.current()?.generation())
    }

    pub(crate) fn scoped<T>(&self, operation: impl FnOnce() -> T) -> Result<T, crate::Error> {
        crate::device::scoped(&self.device, &self.lost, operation)
    }

    pub(crate) fn check_current(&self, state: &Process) -> Result<(), GpuError> {
        if state.generation == Some(self.generation) && self.is_current() {
            Ok(())
        } else {
            Err(GpuError::DeviceLost)
        }
    }
}

/// Send + Sync registration. Drop from any thread to unsubscribe.
#[must_use]
pub struct GpuListenerGuard(Arc<Listener>);

impl Drop for GpuListenerGuard {
    fn drop(&mut self) {
        let weak = Arc::downgrade(&self.0);
        process::shared()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .listeners
            .retain(|listener| !Weak::ptr_eq(listener, &weak));
    }
}
