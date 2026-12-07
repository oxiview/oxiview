//! Window-free display queue transitions shared by the CA and Metal clocks.

use super::*;
use oxiview_platform::LayerId;

#[test]
fn continuous_queue_coalesces_and_discards_automatic_drawable_on_stop() {
    let mut queue = Queue::new();
    let tick = Duration::from_millis(8);
    assert!(!queue.can_queue_frame());
    for policy in [
        FramePolicy::ContinuousWindow,
        FramePolicy::ContinuousLayer(LayerId::allocate()),
    ] {
        assert_eq!(queue.set_policy(policy).unwrap(), None);
        assert!(queue.can_queue_frame());
        queue.queue_frame(tick, tick);
        assert!(!queue.can_queue_frame());
        assert_eq!(queue.set_policy(FramePolicy::OnDemand).unwrap(), Some(tick));
        assert!(queue.events.is_empty());
        assert!(!queue.wants_frames());
        assert_eq!(queue.policy_change, Some(FramePolicy::OnDemand));
    }
    queue.destroy();
    assert!(matches!(
        queue.set_policy(FramePolicy::ContinuousWindow),
        Err(Error::WindowDestroyed)
    ));
}

#[test]
fn on_demand_preserves_explicit_request_before_and_after_delivery() {
    let mut queue = Queue::new();
    queue.frame = true;
    queue.set_policy(FramePolicy::OnDemand).unwrap();
    assert!(queue.can_queue_frame());
    queue.set_policy(FramePolicy::ContinuousWindow).unwrap();
    queue.set_policy(FramePolicy::OnDemand).unwrap();
    assert!(queue.frame);
    queue.set_policy(FramePolicy::ContinuousWindow).unwrap();
    queue.queue_frame(Duration::from_secs(1), Duration::from_millis(10));
    queue.set_policy(FramePolicy::OnDemand).unwrap();
    assert_eq!(queue.events.len(), 1);
    assert!(!queue.wants_frames());
}

#[test]
fn visibility_service_wakes_continuous_policies_on_exposure_and_occlusion() {
    let mut queue = Queue::new();
    assert!(!queue.needs_visibility_service(true, true));
    assert!(!queue.needs_visibility_service(true, false));

    queue.frame = true;
    assert!(queue.needs_visibility_service(true, true));
    assert!(!queue.needs_visibility_service(false, true));
    assert!(!queue.needs_visibility_service(true, false));
    queue.frame = false;

    for policy in [
        FramePolicy::ContinuousWindow,
        FramePolicy::ContinuousLayer(LayerId::allocate()),
    ] {
        queue.set_policy(policy).unwrap();
        assert!(queue.needs_visibility_service(true, true));
        assert!(queue.needs_visibility_service(true, false));
        assert!(!queue.needs_visibility_service(false, true));
    }

    queue.request_close();
    assert!(!queue.needs_visibility_service(true, true));
    assert!(!queue.needs_visibility_service(true, false));
}
