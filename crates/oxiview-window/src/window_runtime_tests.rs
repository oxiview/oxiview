use super::{WindowFrameContext, WindowFrameSlot};
use crate::{FrameDemand, FrameKind, FrameTiming};
use oxiview_platform::PointerCursor;
use std::{rc::Rc, time::Duration};

fn timing() -> FrameTiming {
    FrameTiming {
        predicted_presentation_timestamp: Duration::from_millis(16),
        refresh_interval: Duration::from_millis(16),
        kind: FrameKind::Vsync,
    }
}

#[test]
fn registered_slots_aggregate_only_while_their_window_is_alive() {
    let slot = Rc::new(WindowFrameSlot::new());
    assert_eq!(slot.demand(), FrameDemand::default());
    assert!(!slot.demand().needs_frame());
    slot.update_demand(|demand| demand.needs_paint = true);
    slot.set_demand(FrameDemand {
        style_animation: true,
        ..FrameDemand::default()
    });
    assert!(slot.demand().needs_frame());
    slot.set_demand(FrameDemand {
        scroll_animation: true,
        ..FrameDemand::default()
    });
    assert!(slot.demand().needs_frame());
    slot.set_cursor(PointerCursor::Text);
    assert_eq!(slot.cursor(), PointerCursor::Text);

    let link = WindowFrameContext::enter_standalone(|context| {
        assert!(context.is_current());
        assert!(context.pointer_position().is_none());
        assert_eq!(context.demand(), FrameDemand::default());
        {
            let temporary = Rc::new(WindowFrameSlot::new());
            temporary.set_demand(FrameDemand {
                needs_paint: true,
                ..FrameDemand::default()
            });
            context.register(&temporary);
            assert!(context.demand().needs_paint);
        }
        assert_eq!(context.demand(), FrameDemand::default());
        context.register(&slot);
        let other = Rc::new(WindowFrameSlot::new());
        other.set_demand(FrameDemand {
            needs_paint: true,
            ..FrameDemand::default()
        });
        context.register(&other);
        let demand = context.demand();
        assert!(demand.scroll_animation);
        assert!(demand.needs_paint);
        assert!(WindowFrameContext::current_paint().is_none());
        let seen = WindowFrameContext::with_frame_timing(timing(), || {
            WindowFrameContext::current_paint().map(|(current, frame)| {
                assert!(current.is_current());
                assert!(current.ptr_eq(context));
                frame
            })
        });
        assert_eq!(seen, Some(timing()));
        assert!(WindowFrameContext::current_paint().is_none());
        assert_eq!(context.demand(), FrameDemand::default());
        let nested = WindowFrameContext::enter_standalone(|inner| {
            assert!(inner.is_current());
            assert!(!context.is_current());
            assert!(!inner.ptr_eq(context));
            inner.downgrade()
        });
        assert!(context.is_current());
        assert!(nested.upgrade().is_none());
        context.downgrade()
    });
    assert!(link.upgrade().is_none());
}
