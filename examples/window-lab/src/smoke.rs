//! Explicit native presentation smoke. Both windows must submit a frame,
//! deliver a background reply and paint two one-second deadlines before close.

use crate::{Lab, Result, WindowResult, attributes, failure};
use oxiview::{
    AppContext, AppWindow, HostTurn, Size, UiTree, WindowHost,
    desktop::{PlatformCommand, WindowEvent, WindowId},
    window::{FrameKind, FrameSubmission, current_window_clock_now},
};
use std::{sync::mpsc, thread, time::Duration};

const LIMIT: Duration = Duration::from_secs(12);

#[expect(clippy::print_stdout, reason = "report measured native smoke results")]
pub(super) fn run() -> Result {
    let (stop, done) = mpsc::channel::<()>();
    let watchdog = thread::Builder::new()
        .name("lab-watchdog".into())
        .spawn(move || {
            if done.recv_timeout(LIMIT) == Err(mpsc::RecvTimeoutError::Timeout) {
                // Even a blocked native pump must not leave an unattended test open.
                std::process::exit(124);
            }
        })?;
    let (send, reports) = mpsc::channel();
    let primary = send.clone();
    let mut peer = attributes();
    peer.title.push_str(" · Shared");
    let result = oxiview::run_multi_window(vec![
        AppWindow::try_hosted(attributes(), move |context, tree| {
            Probe::mount(context, tree, "dedicated", primary)
        }),
        AppWindow::try_shared_hosted(peer, move |context, tree| {
            Probe::mount(context, tree, "shared", send)
        }),
    ]);
    drop(stop);
    watchdog.join().map_err(|_| "watchdog failed")?;
    result?;

    let received: Vec<_> = reports.try_iter().collect();
    let [first, second] = received.as_slice() else {
        return Err("both windows must receive Destroyed".into());
    };
    if first.id == second.id || first.mode == second.mode {
        return Err("expected distinct dedicated and shared windows".into());
    }
    for report in received {
        let progress = report.progress;
        if !progress.complete() {
            return Err(format!("{} window closed early: {progress:?}", report.mode).into());
        }
        let wake = progress.wake_delay().ok_or("missing worker reply time")?;
        let submit = progress
            .wake_to_submit()
            .ok_or("missing reply submission time")?;
        println!(
            "window={} mode={} submissions={} timer_frames={} max_deadline_to_submit_us={} ping_to_wake_us={} wake_to_submit_us={} destroyed=true",
            report.id.as_u64(),
            report.mode,
            progress.frames,
            progress.timer_frames,
            progress.max_delay.as_micros(),
            wake.as_micros(),
            submit.as_micros()
        );
    }
    Ok(())
}

struct Probe {
    lab: Lab,
    mode: &'static str,
    progress: Progress,
    send: mpsc::Sender<Report>,
}

impl Probe {
    fn mount(
        context: AppContext,
        tree: &mut UiTree,
        mode: &'static str,
        send: mpsc::Sender<Report>,
    ) -> WindowResult<Self> {
        Ok(Self {
            lab: Lab::mount(context, tree, None)?,
            mode,
            progress: Progress::default(),
            send,
        })
    }
}

impl WindowHost for Probe {
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> WindowResult {
        // Manual actions must not open another window or a panel mid-run.
        self.lab.ui.action.take();
        let deadline = self.lab.next_deadline();
        self.lab.event(event, tree, turn)?;
        if matches!(event, WindowEvent::Wake)
            && self.lab.ui.wakes.get()? > 0
            && self.progress.woken.is_none()
        {
            let now = current_window_clock_now().ok_or_else(|| failure("missing backend clock"))?;
            self.progress.woken = Some(now);
        }
        if matches!(event, WindowEvent::Frame { .. })
            && let Some(due) = deadline.filter(|&at| turn.now >= at)
        {
            self.progress.due = Some(due);
        }
        Ok(())
    }

    fn next_deadline(&self) -> Option<Duration> {
        self.lab.next_deadline()
    }

    fn frame_submitted(&mut self, _tree: &UiTree, frame: FrameSubmission) {
        if self.progress.frames == 0 {
            self.progress.ping = current_window_clock_now();
            let _ = self.lab.wake_worker.send(());
        }
        self.progress.submitted(frame);
        if self.progress.complete() {
            self.lab.commands.push(PlatformCommand::Close);
        }
    }

    fn flush_platform(
        &mut self,
        tree: &mut UiTree,
        viewport: Size,
        commands: &mut Vec<PlatformCommand>,
    ) -> WindowResult {
        self.lab.flush_platform(tree, viewport, commands)
    }

    fn destroyed(&mut self, _tree: &mut UiTree) {
        let _ = self.send.send(Report {
            id: self.lab.context.window_id(),
            mode: self.mode,
            progress: self.progress,
        });
    }
}

struct Report {
    id: WindowId,
    mode: &'static str,
    progress: Progress,
}

#[derive(Default, Debug, Clone, Copy)]
struct Progress {
    frames: u64,
    timer_frames: u64,
    due: Option<Duration>,
    max_delay: Duration,
    ping: Option<Duration>,
    woken: Option<Duration>,
    submitted_reply: Option<Duration>,
}

impl Progress {
    fn submitted(&mut self, frame: FrameSubmission) {
        let at = frame.submission_timestamp;
        self.frames = self.frames.saturating_add(1);
        if self.woken.is_some() {
            self.submitted_reply.get_or_insert(at);
        }
        if let Some(due) = self.due.take()
            && frame.timing.kind == FrameKind::Vsync
            && at >= due
        {
            self.timer_frames = self.timer_frames.saturating_add(1);
            self.max_delay = self.max_delay.max(at.saturating_sub(due));
        }
    }

    fn wake_delay(&self) -> Option<Duration> {
        self.woken?.checked_sub(self.ping?)
    }

    fn wake_to_submit(&self) -> Option<Duration> {
        self.submitted_reply?.checked_sub(self.woken?)
    }

    fn complete(&self) -> bool {
        self.frames >= 3
            && self.timer_frames >= 2
            && self.wake_delay().is_some()
            && self.wake_to_submit().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview::window::FrameTiming;

    fn frame(kind: FrameKind, millis: u64) -> FrameSubmission {
        let at = Duration::from_millis(millis);
        FrameSubmission {
            timing: FrameTiming {
                predicted_presentation_timestamp: at,
                refresh_interval: Duration::from_millis(16),
                kind,
            },
            submission_timestamp: at,
            latency: None,
        }
    }

    #[test]
    fn smoke_one_wake_and_two_timed_submissions_allow_close() {
        let mut progress = Progress::default();
        progress.submitted(frame(FrameKind::Resize, 10));
        progress.ping = Some(Duration::from_millis(11));
        progress.woken = Some(Duration::from_millis(13));
        progress.submitted(frame(FrameKind::Vsync, 27));
        assert_eq!(progress.wake_delay(), Some(Duration::from_millis(2)));
        assert_eq!(progress.wake_to_submit(), Some(Duration::from_millis(14)));

        progress.due = Some(Duration::from_secs(1));
        progress.submitted(frame(FrameKind::Vsync, 1010));
        progress.submitted(frame(FrameKind::Vsync, 1030));
        assert!(!progress.complete());
        progress.due = Some(Duration::from_secs(2));
        progress.submitted(frame(FrameKind::Vsync, 2020));
        assert!(progress.complete());
        assert_eq!(progress.max_delay, Duration::from_millis(20));
    }
}
