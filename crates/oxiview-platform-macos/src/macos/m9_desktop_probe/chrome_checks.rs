//! Checks the M9 probe's title-bar hit regions on the main thread. Synthetic
//! clicks exercise the live content view's normal pointer routing.

use super::{extended_chrome, failure, native_time};
use crate::macos::Native;
use objc2::msg_send;
use objc2_app_kit::{
    NSEvent, NSEventModifierFlags, NSEventType, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectView, NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::NSPoint;
use oxiview_base::Rect;
use oxiview_platform::{Error, WindowChrome};

pub(super) fn check_chrome(native: &Native, extended: bool) -> Result<(), Error> {
    let root = native
        .window
        .contentView()
        .ok_or_else(|| failure("missing native content hierarchy"))?;
    let views = root.subviews().to_vec();
    let expected_count = if extended { 2 } else { 1 };
    if views.len() != expected_count
        || views.last().is_none_or(|view| {
            let canvas: &objc2_app_kit::NSView = &native.view;
            !std::ptr::eq(&**view, canvas)
        })
        || root.bounds().size != native.view.bounds().size
        || native.layer.isOpaque()
        || native.window.isOpaque() == extended
        || native
            .window
            .styleMask()
            .contains(NSWindowStyleMask::FullSizeContentView)
            != extended
        || native.window.titlebarAppearsTransparent() != extended
        || (native.window.titleVisibility() == NSWindowTitleVisibility::Hidden) != extended
    {
        return Err(failure(
            "AppKit window chrome or canvas hierarchy did not match the request",
        ));
    }
    if extended {
        let effect = views[0]
            .clone()
            .downcast::<NSVisualEffectView>()
            .map_err(|_| failure("sidebar effect is missing behind the Metal canvas"))?;
        if effect.material() != NSVisualEffectMaterial::Sidebar
            || effect.blendingMode() != NSVisualEffectBlendingMode::BehindWindow
            || effect.frame().size != root.bounds().size
        {
            return Err(failure(
                "native sidebar effect has the wrong material or bounds",
            ));
        }
    }
    for button in [
        NSWindowButton::CloseButton,
        NSWindowButton::MiniaturizeButton,
        NSWindowButton::ZoomButton,
    ] {
        let control = native
            .window
            .standardWindowButton(button)
            .filter(|control| !control.isHiddenOrHasHiddenAncestor())
            .ok_or_else(|| failure("native traffic-light control is missing"))?;
        let size = control.bounds().size;
        let center =
            control.convertPoint_toView(NSPoint::new(size.width / 2.0, size.height / 2.0), None);
        if size.width <= 0.0
            || size.height <= 0.0
            || native.chrome.title_bar_contains(native, center)
        {
            return Err(failure(
                "a native traffic-light control is covered by the title-bar drag area",
            ));
        }
    }
    Ok(())
}

fn title_bar_points(native: &Native) -> [NSPoint; 3] {
    let bounds = native.view.bounds();
    let layout = native
        .view
        .convertRect_fromView(native.window.contentLayoutRect(), None);
    let center = bounds.size.width / 2.0;
    let title_y = layout.origin.y / 2.0;
    [
        NSPoint::new(center - 20.0, title_y),
        NSPoint::new(center + 20.0, title_y),
        NSPoint::new(center - 20.0, layout.origin.y + 24.0),
    ]
}

pub(super) fn check_title_bar_hits(native: &Native, expected: [bool; 3]) -> Result<(), Error> {
    let actual = title_bar_points(native).map(|point| {
        native
            .chrome
            .title_bar_contains(native, native.view.convertPoint_toView(point, None))
    });
    if actual != expected {
        return Err(failure(&format!(
            "AppKit title-bar hit test expected {expected:?} and observed {actual:?}"
        )));
    }
    Ok(())
}

pub(super) fn check_title_bar_regions(native: &Native) -> Result<(), Error> {
    // An explicit empty list was sent through the window endpoint.
    check_title_bar_hits(native, [false; 3])?;
    send_title_bar_click(native)?;
    let set_regions = |regions| {
        native
            .chrome
            .set_drag_regions(regions)
            .map_err(|error| failure(&error.to_string()))
    };
    set_regions(None)?;
    check_title_bar_hits(native, [true, true, false])?;

    // Cover the strip, all traffic lights and some body area, with a gap in the strip.
    let size = native.view.bounds().size;
    let gap = title_bar_points(native)[1].x;
    set_regions(Some(vec![
        Rect::new(0.0, 0.0, gap - 5.0, size.height),
        Rect::new(gap + 5.0, 0.0, size.width, size.height),
    ]))?;
    check_title_bar_hits(native, [true, false, false])?;
    check_chrome(native, true)?;
    if native
        .chrome
        .set_drag_regions(Some(vec![Rect::new(20.0, 0.0, 0.0, 20.0)]))
        .is_ok()
    {
        return Err(failure("invalid AppKit title-bar region was accepted"));
    }

    native.chrome.apply(native, WindowChrome::default());
    check_chrome(native, false)?;
    check_title_bar_hits(native, [false; 3])?;
    native.chrome.apply(native, extended_chrome());
    check_chrome(native, true)?;
    check_title_bar_hits(native, [true, false, false])?;
    set_regions(None)?;
    check_title_bar_hits(native, [true, true, false])?;
    native.chrome.apply(native, WindowChrome::default());
    check_chrome(native, false)
}

fn send_title_bar_click(native: &Native) -> Result<(), Error> {
    let point = native
        .view
        .convertPoint_toView(title_bar_points(native)[0], None);
    let event = |kind, number, pressure| {
        NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            kind, point, NSEventModifierFlags::empty(), native_time().as_secs_f64(),
            native.window.windowNumber(), None, number, 1, pressure,
        ).ok_or_else(|| failure("could not construct an excluded title-bar click"))
    };
    let down = event(NSEventType::LeftMouseDown, -43, 1.0)?;
    let up = event(NSEventType::LeftMouseUp, -44, 0.0)?;
    // SAFETY: The view implements both exact NSResponder mouse selectors. The
    // probe sends live NSEvents in the view's window on the main thread.
    unsafe {
        let _: () = msg_send![&native.view, mouseDown: &*down];
        let _: () = msg_send![&native.view, mouseUp: &*up];
    }
    Ok(())
}
