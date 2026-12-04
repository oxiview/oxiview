//! Main-thread title-bar geometry and the effect view behind the Metal canvas.
//! The content view remains the hit-test and drawing surface.

use super::{ContentView, Native};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSTitlebarSeparatorStyle, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    NSWindow, NSWindowButton, NSWindowOrderingMode, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSPoint, NSRect};
use oxiview_base::Rect;
use oxiview_platform::{
    DesktopError, TitleBarStyle, WindowChrome, WindowEvent, WindowMaterial,
    valid_title_bar_drag_regions,
};
use std::cell::{Cell, RefCell};

const FILL: NSAutoresizingMaskOptions =
    NSAutoresizingMaskOptions::ViewWidthSizable.union(NSAutoresizingMaskOptions::ViewHeightSizable);

pub(super) struct Chrome {
    pub(super) root: Retained<NSView>,
    pub(super) children: super::child_views::Hosts,
    pub(super) underlay: super::underlay::Host,
    sidebar: RefCell<Option<Retained<NSVisualEffectView>>>,
    background: Retained<NSColor>,
    title_bar: Cell<TitleBarStyle>,
    drag_regions: RefCell<Option<Vec<Rect>>>,
}

impl Chrome {
    pub(super) fn attach(
        window: &NSWindow,
        canvas: &ContentView,
        underlay: super::underlay::Host,
    ) -> Self {
        let root = NSView::initWithFrame(NSView::alloc(canvas.mtm()), canvas.frame());
        root.setWantsLayer(true);
        canvas.setAutoresizingMask(FILL);
        root.addSubview(&underlay.view);
        root.addSubview(canvas);
        window.setContentView(Some(&root));
        Self {
            root,
            children: Default::default(),
            underlay,
            sidebar: RefCell::new(None),
            background: window.backgroundColor(),
            title_bar: Cell::new(TitleBarStyle::System),
            drag_regions: RefCell::new(None),
        }
    }

    pub(super) fn apply(&self, native: &Native, chrome: WindowChrome) {
        let window = &native.window;
        self.set_material(native, chrome.material);
        if self.title_bar.replace(chrome.title_bar) != chrome.title_bar {
            let extended = chrome.title_bar == TitleBarStyle::Extended;
            let mut mask = window.styleMask();
            mask.set(NSWindowStyleMask::FullSizeContentView, extended);
            window.setTitleVisibility(if extended {
                NSWindowTitleVisibility::Hidden
            } else {
                NSWindowTitleVisibility::Visible
            });
            window.setTitlebarAppearsTransparent(extended);
            window.setTitlebarSeparatorStyle(if extended {
                NSTitlebarSeparatorStyle::None
            } else {
                NSTitlebarSeparatorStyle::Automatic
            });
            window.setStyleMask(mask);
        }
        native.shared.emit(WindowEvent::RedrawRequested);
    }

    fn set_material(&self, native: &Native, material: WindowMaterial) {
        let window = &native.window;
        match material {
            WindowMaterial::Opaque => {
                let old = self.sidebar.take();
                if let Some(old) = old {
                    old.removeFromSuperview();
                    window.setBackgroundColor(Some(&self.background));
                    window.setOpaque(true);
                }
            }
            WindowMaterial::Sidebar if self.sidebar.borrow().is_none() => {
                let effect = NSVisualEffectView::initWithFrame(
                    NSVisualEffectView::alloc(native.view.mtm()),
                    self.root.bounds(),
                );
                effect.setAutoresizingMask(FILL);
                effect.setMaterial(NSVisualEffectMaterial::Sidebar);
                effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                effect.setState(NSVisualEffectState::FollowsWindowActiveState);
                window.setOpaque(false);
                window.setBackgroundColor(Some(&NSColor::clearColor()));
                self.root.addSubview_positioned_relativeTo(
                    &effect,
                    NSWindowOrderingMode::Below,
                    Some(&self.underlay.view),
                );
                self.sidebar.replace(Some(effect));
            }
            WindowMaterial::Sidebar => {}
        }
    }

    pub(super) fn set_drag_regions(&self, regions: Option<Vec<Rect>>) -> Result<(), DesktopError> {
        if !regions.as_deref().is_none_or(valid_title_bar_drag_regions) {
            return Err(DesktopError::Failed(
                "title bar drag regions must have finite, ordered edges and finite extents".into(),
            ));
        }
        self.drag_regions.replace(regions);
        Ok(())
    }

    pub(super) fn title_bar_contains(&self, native: &Native, window_point: NSPoint) -> bool {
        let window = &native.window;
        if self.title_bar.get() != TitleBarStyle::Extended
            || window.styleMask().contains(NSWindowStyleMask::FullScreen)
        {
            return false;
        }
        let point = native.view.convertPoint_fromView(window_point, None);
        let layout = native
            .view
            .convertRect_fromView(window.contentLayoutRect(), None);
        if point.y >= layout.origin.y || !contains(native.view.bounds(), point) {
            return false;
        }
        if self.drag_regions.borrow().as_ref().is_some_and(|regions| {
            !regions.iter().any(|region| {
                let [left, top, right, bottom] = region.edges();
                left <= point.x && point.x < right && top <= point.y && point.y < bottom
            })
        }) {
            return false;
        }
        for button in [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ] {
            if let Some(button) = window.standardWindowButton(button)
                && !button.isHiddenOrHasHiddenAncestor()
                && contains(
                    button.bounds(),
                    button.convertPoint_fromView(window_point, None),
                )
            {
                return false;
            }
        }
        true
    }
}

fn contains(rect: NSRect, point: NSPoint) -> bool {
    point.x >= rect.origin.x
        && point.x < rect.origin.x + rect.size.width
        && point.y >= rect.origin.y
        && point.y < rect.origin.y + rect.size.height
}
