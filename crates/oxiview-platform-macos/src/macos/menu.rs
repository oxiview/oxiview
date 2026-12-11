//! Synchronizes the single AppKit menu bar on the main thread. Each window
//! retains its menu and action targets and installs them while it is key.

use super::{Native, boundary, find, natives};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, runtime::Sel, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem};
use objc2_foundation::{
    MainThreadMarker, NSCopying, NSObject, NSObjectProtocol, NSString, ns_string,
};
use oxiview_platform::{
    DesktopEvent, EditAction, EditMenuState, Menu, MenuItem, MenuItemId, TextInputSnapshot,
    WindowEvent, WindowId,
};
use std::cell::RefCell;

struct Action {
    window: WindowId,
    item: MenuItemId,
}

define_class!(
    // SAFETY: NSObject supports subclassing. Targets and callbacks stay on the main thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Action]
    struct Target;

    // SAFETY: NSObjectProtocol adds no invariants.
    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(activateMenuItem:))]
        fn activate(&self, sender: &NSMenuItem) {
            boundary(|| {
                let action = self.ivars();
                if let Some(window) = find(action.window)
                    && window.window.isKeyWindow()
                    && sender.isEnabled()
                    && window.menu.borrow().owns(self)
                {
                    window.route_input(WindowEvent::Desktop(DesktopEvent::MenuActivated(action.item)));
                }
            });
        }
    }
);

define_class!(
    // SAFETY: NSObject supports subclassing. Targets and callbacks stay on the main thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    struct QuitTarget;

    // SAFETY: NSObjectProtocol adds no invariants.
    unsafe impl NSObjectProtocol for QuitTarget {}

    impl QuitTarget {
        #[unsafe(method(quitFramework:))]
        fn quit(&self, sender: &NSMenuItem) {
            boundary(|| {
                if !sender.isEnabled() || !APPLICATION_MENU.with(|slot| {
                    slot.borrow().as_ref().is_some_and(|menu| std::ptr::eq(&*menu.quit, self))
                }) {
                    return;
                }
                for window in natives() {
                    window.route_input(WindowEvent::CloseRequested);
                }
            });
        }
    }
);

#[derive(Default)]
pub(super) struct WindowMenu {
    bar: Option<Retained<NSMenu>>,
    targets: Vec<Retained<Target>>,
}

impl WindowMenu {
    fn owns(&self, target: &Target) -> bool {
        self.targets
            .iter()
            .any(|item| std::ptr::eq(&**item, target))
    }

    pub(super) fn replace(window: &Native, menus: Vec<Menu>) {
        let mtm = window.view.mtm();
        let mut state = Self::default();
        if !menus.is_empty() {
            let bar = new_menu(mtm, ns_string!(""));
            add_application_menu(&bar, mtm);
            for menu in menus {
                let title = NSString::from_str(&menu.title);
                let submenu = add_submenu(&bar, mtm, &title);
                for entry in menu.items {
                    let item = match entry {
                        MenuItem::Separator => NSMenuItem::separatorItem(mtm),
                        MenuItem::Action { id, title, enabled } => {
                            let target = Target::alloc(mtm).set_ivars(Action {
                                window: window.shared.id,
                                item: id,
                            });
                            // SAFETY: NSObject init initializes this fresh target allocation.
                            let target: Retained<Target> =
                                unsafe { msg_send![super(target), init] };
                            let item = new_item(
                                mtm,
                                &NSString::from_str(&title),
                                Some(sel!(activateMenuItem:)),
                            );
                            // SAFETY: The target handles the item's exact action selector. The
                            // window state retains it while this menu may dispatch actions.
                            unsafe {
                                item.setTarget(Some(&target));
                            }
                            item.setEnabled(enabled);
                            state.targets.push(target);
                            item
                        }
                    };
                    submenu.addItem(&item);
                }
            }
            state.bar = Some(bar);
        }
        let old = window.menu.replace(state);
        if window.window.isKeyWindow() {
            refresh(mtm);
        }
        drop(old);
    }
}

struct ApplicationMenu {
    original: Option<Retained<NSMenu>>,
    fallback: Retained<NSMenu>,
    quit: Retained<QuitTarget>,
}

thread_local! {
    static APPLICATION_MENU: RefCell<Option<ApplicationMenu>> = const { RefCell::new(None) };
}

pub(super) fn install(app: &NSApplication, original: Option<Retained<NSMenu>>) {
    let mtm = app.mtm();
    let target = QuitTarget::alloc(mtm).set_ivars(());
    // SAFETY: NSObject init initializes this fresh target allocation.
    let quit: Retained<QuitTarget> = unsafe { msg_send![super(target), init] };
    let fallback = new_menu(mtm, ns_string!(""));
    add_fallback_items(&fallback, app, &quit);
    add_edit_menu(&fallback, mtm);
    APPLICATION_MENU.with(|slot| {
        slot.replace(Some(ApplicationMenu {
            original,
            fallback,
            quit,
        }))
    });
    refresh(mtm);
}

pub(super) fn restore_original(app: &NSApplication) {
    if let Some(menu) = APPLICATION_MENU.with(RefCell::take) {
        app.setMainMenu(menu.original.as_deref());
    }
}

pub(super) fn refresh(mtm: MainThreadMarker) {
    let Some(default) = APPLICATION_MENU.with(|slot| {
        let slot = slot.borrow();
        let menu = slot.as_ref()?;
        Some(menu.original.as_ref().unwrap_or(&menu.fallback).clone())
    }) else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let key_window = natives()
        .into_iter()
        .find(|window| !window.is_closed() && window.window.isKeyWindow());
    let window_id = key_window.as_ref().map(|window| window.shared.id.as_u64());
    let _span = tracing::debug_span!("platform.menu_sync", window_id).entered();
    let menu = key_window
        .and_then(|window| window.menu.borrow().bar.clone())
        .unwrap_or(default);
    let current = app.mainMenu();
    if !current
        .as_deref()
        .is_some_and(|current| std::ptr::eq(current, &*menu))
    {
        app.setMainMenu(Some(&menu));
    }
}

fn add_application_menu(bar: &NSMenu, mtm: MainThreadMarker) {
    // AppKit reserves the first slot for the application menu. Keep a host
    // application's existing menu there when one was installed before run.
    let Some((original, quit)) = APPLICATION_MENU.with(|slot| {
        let slot = slot.borrow();
        let menu = slot.as_ref()?;
        Some((menu.original.clone(), menu.quit.clone()))
    }) else {
        return;
    };
    let original = original.and_then(|menu| menu.itemArray().firstObject());
    if let Some(item) = original {
        bar.addItem(&item.copy());
    } else {
        let app = NSApplication::sharedApplication(mtm);
        add_fallback_items(bar, &app, &quit);
    }
}

fn add_fallback_items(bar: &NSMenu, app: &NSApplication, target: &QuitTarget) {
    let mtm = app.mtm();
    let menu = add_submenu(bar, mtm, ns_string!("Application"));
    let hide = new_item(mtm, ns_string!("Hide"), Some(sel!(hide:)));
    let quit = new_item(mtm, ns_string!("Quit"), Some(sel!(quitFramework:)));
    quit.setKeyEquivalent(ns_string!("q"));
    quit.setKeyEquivalentModifierMask(NSEventModifierFlags::Command);
    // SAFETY: Both targets implement the corresponding one-argument action and
    // live for the platform run.
    unsafe {
        hide.setTarget(Some(app));
        quit.setTarget(Some(target));
    }
    menu.addItem(&hide);
    menu.addItem(&quit);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EditMenuEntry {
    Item {
        title: &'static str,
        action: EditAction,
        key: &'static str,
        shift: bool,
    },
    Separator,
}

pub(super) const EDIT_MENU_AUTOENABLES_ITEMS: bool = true;
pub(super) const CUSTOM_MENU_AUTOENABLES_ITEMS: bool = false;

pub(super) const EDIT_MENU_SPEC: &[EditMenuEntry] = &[
    EditMenuEntry::Item {
        title: "Undo",
        action: EditAction::Undo,
        key: "z",
        shift: false,
    },
    EditMenuEntry::Item {
        title: "Redo",
        action: EditAction::Redo,
        key: "z",
        shift: true,
    },
    EditMenuEntry::Separator,
    EditMenuEntry::Item {
        title: "Cut",
        action: EditAction::Cut,
        key: "x",
        shift: false,
    },
    EditMenuEntry::Item {
        title: "Copy",
        action: EditAction::Copy,
        key: "c",
        shift: false,
    },
    EditMenuEntry::Item {
        title: "Paste",
        action: EditAction::Paste,
        key: "v",
        shift: false,
    },
    EditMenuEntry::Separator,
    EditMenuEntry::Item {
        title: "Select All",
        action: EditAction::SelectAll,
        key: "a",
        shift: false,
    },
];

pub(super) fn selector_for_edit_action(action: EditAction) -> Option<Sel> {
    match action {
        EditAction::Undo => Some(sel!(undo:)),
        EditAction::Redo => Some(sel!(redo:)),
        EditAction::Cut => Some(sel!(cut:)),
        EditAction::Copy => Some(sel!(copy:)),
        EditAction::Paste => Some(sel!(paste:)),
        EditAction::SelectAll => Some(sel!(selectAll:)),
        _ => None,
    }
}

pub(super) fn add_edit_menu(bar: &NSMenu, mtm: MainThreadMarker) {
    let menu = add_submenu(bar, mtm, ns_string!("Edit"));
    // Enable NSMenuItemValidation solely on the standard Edit submenu so AppKit
    // queries the active First Responder (ContentView or an embedded NativeChildView).
    menu.setAutoenablesItems(EDIT_MENU_AUTOENABLES_ITEMS);
    for &entry in EDIT_MENU_SPEC {
        match entry {
            EditMenuEntry::Separator => menu.addItem(&NSMenuItem::separatorItem(mtm)),
            EditMenuEntry::Item {
                title,
                action,
                key,
                shift,
            } => {
                let Some(selector) = selector_for_edit_action(action) else {
                    continue;
                };
                let modifiers = if shift {
                    NSEventModifierFlags::Command | NSEventModifierFlags::Shift
                } else {
                    NSEventModifierFlags::Command
                };
                add_edit_item(
                    &menu,
                    mtm,
                    &NSString::from_str(title),
                    selector,
                    &NSString::from_str(key),
                    modifiers,
                );
            }
        }
    }
}

fn add_edit_item(
    menu: &NSMenu,
    mtm: MainThreadMarker,
    title: &NSString,
    action: Sel,
    key: &NSString,
    modifiers: NSEventModifierFlags,
) {
    // Keep target as nil so AppKit dispatches through the First Responder chain.
    let item = new_item(mtm, title, Some(action));
    item.setKeyEquivalent(key);
    item.setKeyEquivalentModifierMask(modifiers);
    menu.addItem(&item);
}

pub(super) fn edit_action_for_selector(action: Sel) -> Option<EditAction> {
    if action == sel!(undo:) {
        Some(EditAction::Undo)
    } else if action == sel!(redo:) {
        Some(EditAction::Redo)
    } else if action == sel!(cut:) {
        Some(EditAction::Cut)
    } else if action == sel!(copy:) {
        Some(EditAction::Copy)
    } else if action == sel!(paste:) {
        Some(EditAction::Paste)
    } else if action == sel!(selectAll:) {
        Some(EditAction::SelectAll)
    } else {
        None
    }
}

pub(super) fn edit_action_enabled(
    snapshot: Option<&TextInputSnapshot>,
    menu_state: EditMenuState,
    action: EditAction,
) -> bool {
    if let Some(snapshot) = snapshot {
        let has_selection = !snapshot.selection.is_empty();
        match action {
            EditAction::Copy => has_selection && !snapshot.secure,
            EditAction::Cut => has_selection && !snapshot.secure && !snapshot.read_only,
            EditAction::Paste => !snapshot.read_only,
            EditAction::SelectAll => true,
            EditAction::Undo => !snapshot.read_only && snapshot.can_undo,
            EditAction::Redo => !snapshot.read_only && snapshot.can_redo,
            _ => false,
        }
    } else {
        match action {
            EditAction::Copy => menu_state.can_copy,
            EditAction::SelectAll => menu_state.can_select_all,
            _ => false,
        }
    }
}

fn add_submenu(bar: &NSMenu, mtm: MainThreadMarker, title: &NSString) -> Retained<NSMenu> {
    let submenu = new_menu(mtm, title);
    let parent = new_item(mtm, title, None);
    bar.addItem(&parent);
    bar.setSubmenu_forItem(Some(&submenu), &parent);
    submenu
}

fn new_menu(mtm: MainThreadMarker, title: &NSString) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), title);
    menu.setAutoenablesItems(CUSTOM_MENU_AUTOENABLES_ITEMS);
    menu
}

fn new_item(
    mtm: MainThreadMarker,
    title: &NSString,
    action: Option<objc2::runtime::Sel>,
) -> Retained<NSMenuItem> {
    // SAFETY: Nil is valid for a submenu item. When an action is provided, callers
    // either attach a retained target implementing that exact one-argument selector
    // or leave target nil so AppKit dispatches standard responder selectors (such as
    // undo:/redo:/cut:/copy:/paste:/selectAll:) through the First Responder chain.
    unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            title,
            action,
            ns_string!(""),
        )
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
