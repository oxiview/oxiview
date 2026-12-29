//! Resolve browser notifications by unique registration, without moving local state
//! into a Send callback or routing old loss notifications to a new generation.

use crate::Error;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

thread_local! {
    static SESSIONS: RefCell<HashMap<u64,Weak<State>>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const {Cell::new(1)};
}

#[derive(Default)]
struct State {
    wake: RefCell<Option<Rc<dyn Fn()>>>,
    error: RefCell<Option<String>>,
    pending: Cell<u32>,
}

impl State {
    fn signal(&self) {
        let wake = self.wake.borrow().clone();
        if let Some(wake) = wake {
            wake();
        }
    }

    fn report(&self, message: String) {
        if self.error.borrow().is_none() {
            self.error.replace(Some(message));
            self.signal();
        }
    }
}

pub(super) struct Events {
    pub(super) generation: u64,
    pub(super) lost: Arc<AtomicBool>,
    _lifetime_buffer: wgpu::Buffer,
    lifetime_range: js_sys::ArrayBuffer,
    id: u64,
    state: Rc<State>,
}

impl Events {
    pub(super) fn new(device: &wgpu::Device, generation: u64) -> Result<Self, Error> {
        // Device destruction detaches mapped ranges synchronously. A frame can
        // arrive before GPUDevice.lost resolves, when Vello's staging belt can
        // no longer upload data. Keep one mapping per generation as a guard.
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("canvas device lifetime"),
            size: 4,
            usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: true,
        });
        let range = buffer
            .as_webgpu()
            .and_then(|raw| raw.get_mapped_range().ok())
            .ok_or_else(|| Error::DeviceLost("cannot map canvas device lifetime buffer".into()))?;
        let id = NEXT.with(|seq| {
            let current = seq.get();
            seq.set(current.wrapping_add(1));
            current
        });
        let state = Rc::new(State::default());
        SESSIONS.with(|map| map.borrow_mut().insert(id, Rc::downgrade(&state)));
        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        device.set_device_lost_callback(move |_, _| {
            flag.store(true, Ordering::Release);
            if let Some(state) = lookup(id) {
                state.signal();
            }
        });
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            if let Some(state) = lookup(id) {
                state.report(format!("generation {generation} uncaptured {error}"));
            }
        }));
        Ok(Self {
            generation,
            lost,
            _lifetime_buffer: buffer,
            lifetime_range: range,
            id,
            state,
        })
    }

    pub(super) fn retire(&self) {
        SESSIONS.with(|map| map.borrow_mut().remove(&self.id));
        self.state.wake.borrow_mut().take();
    }
    pub(super) fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire) || self.lifetime_range.byte_length() == 0
    }
    pub(super) fn on_loss(&self, wake: impl Fn() + 'static) {
        self.state.wake.replace(Some(Rc::new(wake)));
        if self.is_lost() || self.state.error.borrow().is_some() {
            self.state.signal();
        }
    }
    pub(super) fn take_error(&self) -> Option<String> {
        self.state.error.take()
    }
    pub(super) fn pending(&self) -> u32 {
        self.state.pending.get()
    }
    pub(super) fn validate(&self, scopes: Scopes, submission: u64) {
        let future = scopes.finish();
        let id = self.id;
        let generation = self.generation;
        self.state.pending.set(self.pending().saturating_add(1));
        wasm_bindgen_futures::spawn_local(async move {
            let result = future.await;
            if let Some(state) = lookup(id) {
                state.pending.set(state.pending.get().saturating_sub(1));
                if let Err(error) = result {
                    state.report(format!(
                        "generation {generation} submission {submission} {error}"
                    ));
                }
            }
        });
    }
}

fn lookup(id: u64) -> Option<Rc<State>> {
    SESSIONS.with(|map| map.borrow().get(&id).and_then(Weak::upgrade))
}

impl Drop for Events {
    fn drop(&mut self) {
        self.retire();
    }
}

pub(super) struct Scopes {
    internal: wgpu::ErrorScopeGuard,
    memory: wgpu::ErrorScopeGuard,
    validation: wgpu::ErrorScopeGuard,
}

impl Scopes {
    pub(super) fn begin(device: &wgpu::Device) -> Self {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        Self {
            internal,
            memory,
            validation,
        }
    }
    // Pop all three synchronously before another event can submit work.
    pub(super) fn finish(self) -> impl Future<Output = Result<(), Error>> {
        let internal = self.internal.pop();
        let memory = self.memory.pop();
        let validation = self.validation.pop();
        async move {
            if let Some(error) = [internal.await, memory.await, validation.await]
                .into_iter()
                .flatten()
                .next()
            {
                return Err(Error::SceneEncoding(error.to_string()));
            }
            Ok(())
        }
    }
}
