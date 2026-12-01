use super::*;
use crate::macos::{app_loop::dispatch_pending, capabilities};
use oxiview_platform::{
    Capabilities, CreatedWindow, EventLoopContext, EventLoopQueue, WindowAttributes,
};

#[test]
fn cross_thread_exit_runs_in_dispatch_order_and_cancels_later_work() -> Result<(), Error> {
    use std::sync::mpsc;

    struct TestContext {
        queue: EventLoopQueue,
        record: mpsc::Sender<&'static str>,
    }

    impl EventLoopContext for TestContext {
        fn capabilities(&self) -> Capabilities {
            capabilities()
        }

        fn create_window(&mut self, _: WindowAttributes) -> Result<CreatedWindow, Error> {
            Err(failure("test context does not create windows"))
        }

        fn request_exit(&mut self) -> Result<(), Error> {
            self.record.send("exit").expect("record exit");
            self.queue.close();
            Ok(())
        }
    }

    let control = MacOsControl::default();
    control.request_exit()?;
    let queue = EventLoopQueue::new(|| {});
    let dispatcher = queue.dispatcher();
    let active_dispatch = control.register_dispatcher(dispatcher.clone())?;
    let (record, observed) = mpsc::channel();
    let open_record = record.clone();
    let next_batch = dispatcher.clone();
    dispatcher.dispatch(move |_| {
        open_record.send("open").expect("record queued open");
        next_batch
            .dispatch(move |_| open_record.send("next batch").expect("record next batch"))
            .expect("queue work during the earlier operation");
    })?;

    let worker_control = control.clone();
    std::thread::spawn(move || worker_control.request_exit())
        .join()
        .expect("join exit requester")?;
    let followup_record = record.clone();
    dispatcher.dispatch(move |_| followup_record.send("same batch").expect("record followup"))?;

    assert!(observed.try_iter().next().is_none());
    let mut context = TestContext { queue, record };
    assert!(dispatch_pending(&mut context, |context| &context.queue));
    assert_eq!(observed.try_iter().collect::<Vec<_>>(), ["open", "exit"]);
    assert!(context.queue.take_pending().is_empty());
    assert!(dispatcher.dispatch(|_| {}).is_err());
    control.request_exit()?;
    drop(active_dispatch);
    let state = control.state.lock().expect("control state");
    assert!(state.dispatcher.is_none());
    drop(state);
    control.request_exit()?;
    Ok(())
}
