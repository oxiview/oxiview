//! Window-thread hot-patch remounting and fallback window rebuild.

use crate::{
    AppContext, AppWindow, ManagedWindow,
    host::{WindowHost, ui_error},
};
use oxiview_base::Size;
use oxiview_core::{UiTree, View};
use oxiview_platform::PlatformCommand;
use oxiview_reactive::{ReactiveError, Scope};
use oxiview_window::{Error as WindowError, Scheduler};
use std::{
    any::Any,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

type HotViewBuilder<H> = Box<dyn FnMut(&mut H, &mut UiTree) -> Result<View, WindowError>>;
type WindowRebuildFactory = Arc<dyn Fn() -> AppWindow + Send + Sync>;

pub(crate) struct HotPatchState<H> {
    view_scope: Option<Scope>,
    build_view: HotViewBuilder<H>,
    pending_patch: Arc<AtomicBool>,
    pending_close: Arc<AtomicBool>,
    rebuilding: bool,
    context: AppContext,
    rebuild_window: Option<WindowRebuildFactory>,
    _listener: oxiview_hotpatch::PatchListenerGuard,
}

impl<H: WindowHost> HotPatchState<H> {
    fn mount_initial(
        host: &mut H,
        tree: &mut UiTree,
        mut build_view: HotViewBuilder<H>,
        context: AppContext,
        rebuild_window: Option<WindowRebuildFactory>,
    ) -> Result<Self, WindowError> {
        let view_scope = Scope::new().map_err(reactive_error)?;
        let view = run_builder_in_scope(&view_scope, || build_view(host, tree))?;
        let root = tree.root();
        tree.mount(root, view).map_err(ui_error)?;

        let pending_patch = Arc::new(AtomicBool::new(false));
        let patch_flag = Arc::clone(&pending_patch);
        let waker = context.waker();
        let listener = oxiview_hotpatch::on_patch(move || {
            patch_flag.store(true, Ordering::Release);
            let _ = waker.wake();
        });

        Ok(Self {
            view_scope: Some(view_scope),
            build_view,
            pending_patch,
            pending_close: Arc::new(AtomicBool::new(false)),
            rebuilding: false,
            context,
            rebuild_window,
            _listener: listener,
        })
    }

    pub(crate) fn handle_event(
        &mut self,
        host: &mut H,
        tree: &mut UiTree,
        scheduler: &mut Scheduler,
    ) -> Result<(), WindowError> {
        if self.rebuilding || !self.pending_patch.swap(false, Ordering::AcqRel) {
            return Ok(());
        }

        let root = tree.root();
        tree.clear(root).map_err(ui_error)?;
        // Dispose old view-scoped signals and effects while preserving signals
        // owned in the window's root scope or host state.
        self.view_scope = None;

        let new_scope = match Scope::new() {
            Ok(scope) => scope,
            Err(error) => {
                self.trigger_rebuild(&error.to_string());
                return Ok(());
            }
        };

        let outcome = catch_unwind(AssertUnwindSafe(|| {
            run_builder_in_scope(&new_scope, || (self.build_view)(host, tree))
        }));

        match outcome {
            Ok(Ok(view)) => {
                if let Err(error) = tree.mount(root, view) {
                    drop(new_scope);
                    self.trigger_rebuild(&error.to_string());
                } else {
                    self.view_scope = Some(new_scope);
                    scheduler.invalidate();
                }
            }
            Ok(Err(error)) => {
                drop(new_scope);
                self.trigger_rebuild(&error.to_string());
            }
            Err(payload) => {
                drop(new_scope);
                let reason = panic_reason(&*payload);
                self.trigger_rebuild(&reason);
            }
        }
        Ok(())
    }

    pub(crate) fn flush_platform(&mut self, commands: &mut Vec<PlatformCommand>) {
        if self.pending_close.swap(false, Ordering::AcqRel) {
            commands.push(PlatformCommand::Close);
        }
    }

    fn trigger_rebuild(&mut self, reason: &str) {
        self.rebuilding = true;
        tracing::warn!(
            name: "hot_patch.window_rebuilt",
            window_id = self.context.window_id().as_u64(),
            reason = %reason,
            "hot patch view remount failed; reopening window"
        );
        if let Some(make_window) = &self.rebuild_window {
            self.context.rebuild_window(
                make_window(),
                self.context.waker(),
                Arc::clone(&self.pending_close),
            );
        } else {
            self.pending_close.store(true, Ordering::Release);
            let _ = self.context.waker().wake();
        }
    }
}

pub(crate) fn mount_hot_hosted<H, B>(
    logical_size: Size,
    context: AppContext,
    rebuild_window: Option<WindowRebuildFactory>,
    setup: impl FnOnce(AppContext, &mut UiTree) -> Result<(H, B), WindowError>,
) -> Result<ManagedWindow<H>, WindowError>
where
    H: WindowHost + 'static,
    B: FnMut(&mut H, &mut UiTree) -> Result<View, WindowError> + 'static,
{
    let mut tree = UiTree::new().map_err(ui_error)?;
    let (mut host, mut build_view) = setup(context.clone(), &mut tree)?;
    // Wrap the concrete builder before type erasure. Calling through a saved
    // trait-object vtable inside hot_call would still dispatch to the old code.
    let build_view: HotViewBuilder<H> =
        Box::new(move |host, tree| oxiview_hotpatch::hot_call(|| build_view(host, tree)));
    let hot_state = HotPatchState::mount_initial(
        &mut host,
        &mut tree,
        build_view,
        context.clone(),
        rebuild_window,
    )?;
    let window = ManagedWindow::new(tree, logical_size, host).with_hot_patch(hot_state);
    #[cfg(feature = "devtools")]
    let window = window.with_devtools(context);
    #[cfg(not(feature = "devtools"))]
    let _ = context;
    Ok(window)
}

fn run_builder_in_scope(
    scope: &Scope,
    build: impl FnOnce() -> Result<View, WindowError>,
) -> Result<View, WindowError> {
    let mut result = None;
    scope
        .run(|| {
            result = Some(build());
            Ok(())
        })
        .map_err(reactive_error)?;
    result.unwrap_or_else(|| {
        Err(WindowError::Application(
            "hot-patch builder did not run".into(),
        ))
    })
}

fn reactive_error(error: ReactiveError) -> WindowError {
    WindowError::Application(error.to_string())
}

fn panic_reason(payload: &(dyn Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&'static str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "view builder panicked".to_owned()
    }
}
