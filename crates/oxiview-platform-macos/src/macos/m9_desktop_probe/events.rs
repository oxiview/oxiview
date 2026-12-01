//! Drives the M9 probe on its window thread. Endpoints wake one shared waiter;
//! ordered replies determine when playback can advance.

use super::{
    AFTER_QUIT, ITEM, LABELS, PANELS, POINT, Playback, TIMEOUT, extended_chrome, payload, request,
};
use crate::macos::{failure, native_time};
use oxiview_platform::{
    DesktopCapabilities, DesktopCommand, DesktopError, DesktopEvent, DesktopResponse,
    DropAcceptance, Error, Menu, MenuItem, MenuItemId, PointerButton, RequestId, WindowEndpoint,
    WindowEvent,
};
use std::sync::{Arc, mpsc};

type Windows = [Box<dyn WindowEndpoint>; 2];

#[derive(Default, Debug, PartialEq, Eq, Clone, Copy)]
enum QuitReceipt {
    #[default]
    Pending,
    Requested,
    WorkConfirmed,
}

#[derive(Default, Debug, PartialEq, Eq)]
enum NativeCheck {
    #[default]
    Pending,
    Passed,
    StaleDragRejected,
}

#[derive(Default, PartialEq, Eq)]
enum PlaybackStage {
    #[default]
    AwaitingMenus,
    Playing,
    AwaitingQuit,
}

#[derive(Default)]
struct Progress {
    responses: [u32; 2],
    activated: [bool; 2],
    dropped: bool,
    stage: PlaybackStage,
    native_check: NativeCheck,
    title_click: u8,
    panels: [bool; 2],
    requested_panels: usize,
    quit: [QuitReceipt; 2],
}

pub(super) fn check_events(
    mut windows: Windows,
    playback: mpsc::Sender<Playback>,
    native: mpsc::Receiver<Result<(), Error>>,
    wake_tx: mpsc::SyncSender<()>,
    wake_rx: mpsc::Receiver<()>,
) -> Result<(), Error> {
    let deadline = native_time() + TIMEOUT;
    let notify = Arc::new(move || {
        let _ = wake_tx.try_send(());
    });
    for (index, window) in windows.iter_mut().enumerate() {
        window.set_event_notifier(notify.clone())?;
        setup_window(index, &mut **window)?;
    }

    let mut progress = Progress::default();
    while native_time() < deadline {
        match native.try_recv() {
            Ok(result) => {
                result?;
                if progress.native_check == NativeCheck::Pending {
                    progress.native_check = NativeCheck::Passed;
                }
                windows[1]
                    .flush_platform(vec![request(4, DesktopCommand::BeginDrag(payload()))])?;
            }
            Err(mpsc::TryRecvError::Empty | mpsc::TryRecvError::Disconnected) => {}
        }
        for (index, window) in windows.iter_mut().enumerate() {
            while let Some(event) = window.poll_event()? {
                progress.handle(index, &mut **window, event)?;
            }
        }
        progress.advance(&mut windows, &playback)?;
        if progress.quit == [QuitReceipt::WorkConfirmed; 2] {
            for window in &mut windows {
                window.request_close()?;
            }
            return Ok(());
        }
        // A notification racing with the poll is retained in the one-slot channel.
        let _ = wake_rx.recv_timeout(deadline.saturating_sub(native_time()));
    }
    Err(progress.timeout())
}

fn setup_window(index: usize, window: &mut dyn WindowEndpoint) -> Result<(), Error> {
    if window.capabilities().desktop != DesktopCapabilities::all() {
        return Err(failure(
            "AppKit did not advertise the M9 desktop capabilities",
        ));
    }
    let menu = vec![Menu {
        title: LABELS[index].into(),
        items: vec![
            MenuItem::Action {
                id: ITEM,
                title: "Activate".into(),
                enabled: true,
            },
            MenuItem::Separator,
            MenuItem::Action {
                id: MenuItemId(99),
                title: "Disabled".into(),
                enabled: false,
            },
        ],
    }];
    let mut commands = vec![request(1, DesktopCommand::SetMenu(menu))];
    if index == 1 {
        commands.push(request(
            2,
            DesktopCommand::SetDropAcceptance(DropAcceptance {
                files: true,
                text: true,
            }),
        ));
        commands.push(request(
            3,
            DesktopCommand::SetWindowChrome(extended_chrome()),
        ));
        commands.push(request(
            5,
            DesktopCommand::SetTitleBarDragRegions(Some(Vec::new())),
        ));
    }
    window.flush_platform(commands)
}

impl Progress {
    fn handle(
        &mut self,
        index: usize,
        window: &mut dyn WindowEndpoint,
        event: WindowEvent,
    ) -> Result<(), Error> {
        let mut commands = Vec::new();
        match event {
            WindowEvent::Resized { token, .. } => window.acknowledge_resize(token)?,
            WindowEvent::Desktop(DesktopEvent::Response {
                id: RequestId(AFTER_QUIT),
                result: Ok(DesktopResponse::Applied),
            }) if self.quit[index] == QuitReceipt::Requested => {
                self.quit[index] = QuitReceipt::WorkConfirmed;
            }
            WindowEvent::Desktop(DesktopEvent::Response {
                id: RequestId(4),
                result: Err(DesktopError::Failed(_)),
            }) if index == 1 && self.native_check != NativeCheck::Pending => {
                self.native_check = NativeCheck::StaleDragRejected;
            }
            WindowEvent::Desktop(DesktopEvent::Response {
                id,
                result: Ok(DesktopResponse::Panel(None)),
            }) if id.0 == PANELS[index].0
                && self.requested_panels > index
                && !self.panels[index] =>
            {
                self.panels[index] = true;
            }
            WindowEvent::Desktop(DesktopEvent::Response {
                id,
                result: Ok(DesktopResponse::Applied),
            }) if matches!(id.0, 1 | 2 | 3 | 5) => self.responses[index] |= 1 << id.0,
            WindowEvent::Desktop(DesktopEvent::MenuActivated(ITEM)) if !self.activated[index] => {
                self.activated[index] = true;
            }
            WindowEvent::Desktop(DesktopEvent::Dropped {
                position,
                payload: data,
            }) if index == 1 && !self.dropped && position == POINT && data == payload() => {
                self.dropped = true;
            }
            WindowEvent::Desktop(other) => {
                return Err(failure(&format!(
                    "unexpected native desktop event for {}: {other:?}",
                    LABELS[index]
                )));
            }
            WindowEvent::Destroyed => return Err(failure("probe window closed during playback")),
            WindowEvent::CloseRequested
                if self.stage == PlaybackStage::AwaitingQuit
                    && self.quit[index] == QuitReceipt::Pending =>
            {
                self.quit[index] = QuitReceipt::Requested;
                // Defer closing and verify this endpoint can still perform work.
                commands.push(request(
                    AFTER_QUIT,
                    DesktopCommand::SetDropAcceptance(DropAcceptance::default()),
                ));
            }
            WindowEvent::CloseRequested => {
                return Err(failure("unexpected or duplicate AppKit close request"));
            }
            WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                ..
            } if index == 1 && matches!((self.title_click, pressed), (0, true) | (1, false)) => {
                self.title_click += 1;
            }
            _ => {}
        }
        window.flush_platform(commands)
    }

    fn advance(
        &mut self,
        windows: &mut Windows,
        playback: &mpsc::Sender<Playback>,
    ) -> Result<(), Error> {
        if self.responses == [0b000010, 0b101110] && self.stage == PlaybackStage::AwaitingMenus {
            playback
                .send(Playback::Menu(0))
                .map_err(|_| failure("native playback timer disappeared"))?;
            self.stage = PlaybackStage::Playing;
        }
        if let Some(&(id, kind)) = PANELS.get(self.requested_panels)
            && self.native_check == NativeCheck::StaleDragRejected
            && (self.requested_panels == 0 || self.panels[0])
        {
            playback
                .send(Playback::Panel(self.requested_panels))
                .map_err(|_| failure("native panel timer disappeared"))?;
            windows[self.requested_panels]
                .flush_platform(vec![request(id, DesktopCommand::OpenPanel(kind))])?;
            self.requested_panels += 1;
        }
        if self.stage == PlaybackStage::Playing
            && self.native_check == NativeCheck::StaleDragRejected
            && self.activated == [true; 2]
            && self.dropped
            && self.title_click == 2
            && self.panels == [true; 2]
        {
            playback
                .send(Playback::Quit)
                .map_err(|_| failure("native Quit timer disappeared"))?;
            self.stage = PlaybackStage::AwaitingQuit;
        }
        Ok(())
    }

    fn timeout(&self) -> Error {
        failure(&format!(
            "M9 probe timed out. Menu activations {:?}, drop {}, native assertions {:?}, replies {:?}, title click events {}, panel cancellations {:?}, Quit receipts {:?}",
            self.activated,
            self.dropped,
            self.native_check,
            self.responses,
            self.title_click,
            self.panels,
            self.quit,
        ))
    }
}
