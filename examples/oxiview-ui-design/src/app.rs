//! Window-owned navigation, locale, appearance, clipboard receipts and presentation deadlines.
use crate::{
    catalog::{Page, Portal},
    i18n::Locale,
    shell,
};
use oxiview::desktop::{
    ClipboardRequest, ClipboardResponse, PlatformCommand, RequestId, WindowEvent,
};
use oxiview::input::ReducedMotionPolicy;
use oxiview::style::{AppearanceMode, Theme};
use oxiview::text::TextSystem;
use oxiview::window::Error;
use oxiview::{
    AppContext, HostTurn, Scope, Signal, Size, ToastQueue, ToastSpec, ToastTone, UiTree, WindowHost,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

pub(crate) const SIZE: Size = Size::new(1280., 840.);
pub(crate) fn failure(e: impl std::fmt::Display) -> Error {
    Error::Application(e.to_string())
}
#[derive(Clone)]
pub(crate) struct Studio {
    pub portal: Signal<Portal>,
    pub page: Signal<Page>,
    pub locale: Signal<Locale>,
    pub cjk_capable: bool,
    pub external: Rc<RefCell<crate::compositing::Scenes>>,
    pub devtools: Rc<RefCell<crate::devtools::DevTools>>,
    pub reduced_motion: Rc<std::cell::Cell<bool>>,
    pub appearance_mode: Signal<AppearanceMode>,
    pub modifiers: Signal<oxiview::desktop::KeyModifiers>,
    pub focused_row: Signal<String>,
    pub appearance: Signal<usize>,
    pub code_syntax: Signal<usize>,
    pub full_code: Signal<bool>,
    pub query: Signal<String>,
    pub palette: Signal<bool>,
    pub reduce: Signal<bool>,
    pub toasts: ToastQueue,
    notices: Rc<RefCell<std::collections::VecDeque<(oxiview::ToastId, Duration)>>>,
    clock: Rc<std::cell::Cell<Duration>>,
    pub tick: Signal<u64>,
    pub active_revision: Signal<bool>,
    pub revision_status: Signal<String>,
    pub submitting: Signal<Option<String>>,
    clipboard: Rc<RefCell<Vec<(String, String)>>>,
}
impl Studio {
    fn new(cjk_capable: bool, context: Option<AppContext>) -> Result<Self, oxiview::ReactiveError> {
        use oxiview::signal;
        Ok(Self {
            portal: signal(Portal::Design)?,
            page: signal(Page::Design(0))?,
            locale: signal(Locale::En)?,
            cjk_capable,
            external: Rc::new(RefCell::new(crate::compositing::Scenes::new(context))),
            devtools: Rc::new(RefCell::new(crate::devtools::DevTools::new())),
            reduced_motion: Rc::default(),
            appearance_mode: signal(AppearanceMode::Light)?,
            modifiers: signal(Default::default())?,
            focused_row: signal(String::new())?,
            appearance: signal(0)?,
            code_syntax: signal(0)?,
            full_code: signal(false)?,
            query: signal(String::new())?,
            palette: signal(false)?,
            reduce: signal(false)?,
            toasts: ToastQueue::new()?,
            notices: Rc::default(),
            clock: Rc::default(),
            tick: signal(0)?,
            submitting: signal(None)?,
            active_revision: signal(true)?,
            revision_status: signal("Ready".into())?,
            clipboard: Rc::default(),
        })
    }
    pub(crate) fn go(&self, page: Page) {
        let _ = self.portal.set_if_changed(page.portal());
        let _ = self.page.set_if_changed(page);
    }
    pub(crate) fn notify(&self, message: impl Into<String>) {
        let _ = self.show_toast(ToastSpec::new(message).tone(ToastTone::Success));
    }
    pub(crate) fn show_toast(&self, spec: ToastSpec) -> Result<(), oxiview::ReactiveError> {
        let mut notices = self.notices.borrow_mut();
        if notices.len() >= 3
            && let Some((old, _)) = notices.pop_front()
        {
            self.toasts.dismiss(old)?;
        }
        let id = self.toasts.push(spec)?;
        notices.push_back((id, self.clock.get() + Duration::from_secs(8)));
        Ok(())
    }
    fn advance_clock(&self, now: Duration) -> Result<(), oxiview::ReactiveError> {
        self.clock.set(now);
        let mut notices = self.notices.borrow_mut();
        while notices.front().is_some_and(|(_, at)| *at <= now) {
            if let Some((id, _)) = notices.pop_front() {
                self.toasts.dismiss(id)?;
            }
        }
        Ok(())
    }
    pub(crate) fn copy(&self, text: impl Into<String>, receipt: impl Into<String>) {
        self.clipboard
            .borrow_mut()
            .push((text.into(), receipt.into()));
    }
}
pub(crate) struct Host {
    pub studio: Studio,
    _scope: Scope,
    next_tick: Option<Duration>,
    finish: Option<Duration>,
    next_id: u64,
    receipts: HashMap<RequestId, (Page, String)>,
    previous_page: Page,
}
impl Host {
    pub(crate) fn mount(
        context: Option<AppContext>,
        tree: &mut UiTree,
        deterministic: bool,
    ) -> Result<Self, Error> {
        if deterministic {
            let mut system = TextSystem::without_system_fonts();
            system
                .register_font(
                    include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf")
                        .to_vec(),
                )
                .map_err(failure)?;
            tree.set_text_system(Rc::new(RefCell::new(system)));
        }
        let palette_keys = [true, false].map(|meta| {
            let modifiers = oxiview::desktop::KeyModifiers {
                meta,
                control: !meta,
                ..Default::default()
            };
            let chord = oxiview::input::KeyChord::logical(
                oxiview::desktop::LogicalKey::Character("k".into()),
                modifiers,
            );
            oxiview::input::KeyBinding::new("oxiview.command_palette.open", [chord])
        });
        tree.set_keymap(
            tree.root(),
            oxiview::input::Keymap::new(palette_keys).map_err(failure)?,
        )?;
        tree.set_state_transitions_enabled(true)?;
        tree.set_appearance_mode(AppearanceMode::Light)?;
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(failure)?)?;
        let scope = Scope::new().map_err(failure)?;
        let studio = scope
            .owner()
            .run(|| Studio::new(!deterministic, context))
            .map_err(failure)?;
        let model = studio.clone();
        tree.mount(tree.root(), oxiview::component(move || shell::view(model)))?;
        Ok(Self {
            studio,
            _scope: scope,
            next_tick: None,
            finish: None,
            next_id: 1 << 62,
            receipts: HashMap::new(),
            previous_page: Page::Design(0),
        })
    }
    fn sync(&mut self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        let s = &self.studio;
        s.advance_clock(now).map_err(failure)?;
        let portal = s.portal.get().map_err(failure)?;
        let mut page = s.page.get().map_err(failure)?;
        if page.portal() != portal {
            page = portal.home();
            s.page.set(page).map_err(failure)?;
        }
        if self.previous_page != page
            && matches!(self.previous_page, Page::Compositing(_) | Page::DevTools(_))
        {
            tree.set_frame_policy(oxiview::FramePolicy::OnDemand);
            if matches!(self.previous_page, Page::DevTools(_)) {
                tree.set_inspector_highlight(None);
            }
            self.receipts
                .retain(|_, (origin, _)| *origin != self.previous_page);
            for (id, _) in s.notices.borrow_mut().drain(..) {
                s.toasts.dismiss(id).map_err(failure)?;
            }
        }
        self.previous_page = page;
        let mode = if s.appearance.get().map_err(failure)? == 1 {
            AppearanceMode::Dark
        } else {
            AppearanceMode::Light
        };
        s.appearance_mode.set_if_changed(mode).map_err(failure)?;
        if tree.appearance_mode() != mode {
            tree.set_appearance_mode(mode)?;
        }
        // Scope the Design Principles motion-policy sandbox to that page so navigating
        // away never leaves spinners or transitions unexpectedly frozen elsewhere.
        if page != Page::Design(2) && s.reduce.get().map_err(failure)? {
            s.reduce.set(false).map_err(failure)?;
        }
        let policy = if page == Page::Design(2) && s.reduce.get().map_err(failure)? {
            ReducedMotionPolicy::Always
        } else {
            ReducedMotionPolicy::System
        };
        if tree.reduced_motion_policy() != policy {
            tree.set_reduced_motion_policy(policy)?;
        }
        s.reduced_motion.set(tree.reduced_motion());
        self.next_tick = if matches!(page, Page::Design(4) | Page::Extension(0)) {
            s.tick.set_if_changed(now.as_secs()).map_err(failure)?;
            Some(Duration::from_secs(now.as_secs() + 1))
        } else {
            None
        };
        if let Some(name) = s.submitting.get().map_err(failure)? {
            let deadline = self.finish.get_or_insert(now + Duration::from_millis(650));
            if now >= *deadline {
                let l = s.locale.get().map_err(failure)?;
                let msg = match l {
                    Locale::En => format!("Created workspace {name}"),
                    Locale::Zh => format!("已创建工作区 {name}"),
                };
                s.notify(msg);
                s.submitting.set(None).map_err(failure)?;
                self.finish = None;
            }
        }
        Ok(())
    }
}
impl WindowHost for Host {
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), Error> {
        let old_deadline = self.next_deadline();
        check_dispatch(turn.dispatch)?;
        self.studio.devtools.borrow_mut().observe(event, turn.now);
        if let WindowEvent::Key { modifiers, .. } = event {
            self.studio
                .modifiers
                .set_if_changed(*modifiers)
                .map_err(failure)?;
        }
        if self.studio.page.get().map_err(failure)? == Page::Detail(crate::catalog::Kind::Tree) {
            let focused = tree
                .focused_node()
                .and_then(|id| tree.semantics(id).ok().flatten())
                .filter(|s| s.role == oxiview::input::SemanticRole::TreeItem)
                .map(|s| s.label.clone())
                .unwrap_or_default();
            self.studio
                .focused_row
                .set_if_changed(focused)
                .map_err(failure)?;
        }
        if let WindowEvent::Clipboard { id, result } = event
            && let Some((origin, receipt)) = self.receipts.remove(id)
            && (!matches!(origin, Page::Compositing(_) | Page::DevTools(_))
                || origin == self.studio.page.get().map_err(failure)?)
        {
            let l = self.studio.locale.get().unwrap_or_default();
            let message = match result {
                Ok(ClipboardResponse::Written) => receipt,
                Err(reason) => match l {
                    Locale::En => format!("Copy failed: {reason}"),
                    Locale::Zh => format!("复制失败：{reason}"),
                },
                _ => l
                    .tr(
                        "Clipboard write was not acknowledged",
                        "剪贴板写入未收到确认",
                    )
                    .into(),
            };
            self.studio
                .show_toast(ToastSpec::new(message))
                .map_err(failure)?;
        }
        self.sync(tree, turn.now)?;
        // Host-owned deadlines and navigation may change bindings after retained input dispatch.
        check_dispatch(&tree.flush_updates(turn.viewport, |_, _, _| {})?)?;
        let transport = self
            .studio
            .external
            .borrow_mut()
            .sync(tree, turn.now, matches!(event, WindowEvent::Frame { .. }))
            .map_err(failure)?;
        self.studio
            .devtools
            .borrow_mut()
            .sync(tree, turn.now)
            .map_err(failure)?;
        self.next_tick = self.next_tick.or(transport);
        turn.scheduler.set_frame_policy(tree.frame_policy());
        if old_deadline != self.next_deadline() {
            turn.scheduler.cancel_timed_request();
        }
        Ok(())
    }
    fn before_paint(
        &mut self,
        tree: &mut UiTree,
        viewport: Size,
        _: bool,
        timing: oxiview::window::FrameTiming,
    ) -> Result<(), Error> {
        self.studio
            .external
            .borrow_mut()
            .prepare(tree, viewport, timing.predicted_presentation_timestamp)
            .map_err(failure)
    }
    fn frame_submitted(&mut self, _: &UiTree, _: oxiview::window::FrameSubmission) {
        self.studio.external.borrow_mut().submitted();
    }
    fn destroyed(&mut self, tree: &mut UiTree) {
        tree.set_frame_policy(oxiview::FramePolicy::OnDemand);
        let _ = self.studio.external.borrow_mut().leave();
        self.studio.devtools.borrow_mut().leave(Some(tree));
        self.next_tick = None;
    }
    fn next_deadline(&self) -> Option<Duration> {
        self.next_tick
            .into_iter()
            .chain(self.finish)
            .chain(self.studio.notices.borrow().front().map(|(_, at)| *at))
            .min()
    }
    fn flush_platform(
        &mut self,
        _: &mut UiTree,
        _: Size,
        commands: &mut Vec<PlatformCommand>,
    ) -> Result<(), Error> {
        for (text, receipt) in self.studio.clipboard.borrow_mut().drain(..) {
            let id = RequestId(self.next_id);
            self.next_id += 1;
            self.receipts
                .insert(id, (self.studio.page.get().map_err(failure)?, receipt));
            commands.push(PlatformCommand::Clipboard(ClipboardRequest::Write {
                id,
                text,
            }));
        }
        Ok(())
    }
}

fn check_dispatch(dispatch: &oxiview::input::UiDispatchResult) -> Result<(), Error> {
    for report in &dispatch.reports {
        for outcome in &report.outcomes {
            if let Err(error) = &outcome.result {
                return Err(failure(error));
            }
        }
    }
    Ok(())
}
