//! Virtual vsync delivery and cancellation across policy changes.

use super::*;

#[test]
fn continuous_backlog_preserves_only_explicit_opportunities_on_stop() {
    run(|mut endpoint, driver| {
        for policy in [
            FramePolicy::ContinuousWindow,
            FramePolicy::ContinuousLayer(LayerId::allocate()),
        ] {
            let start = endpoint.now();
            endpoint.set_frame_policy(policy).unwrap();
            endpoint.request_frame().unwrap();
            driver.advance_by(ms(30)).unwrap();
            for index in 1..=3 {
                assert_eq!(
                    endpoint.poll_event().unwrap(),
                    Some(WindowEvent::Frame {
                        predicted_presentation_timestamp: start + ms(index * 10),
                        refresh_interval: ms(10),
                    })
                );
            }
            assert_eq!(endpoint.poll_event().unwrap(), None);
            endpoint.request_frame().unwrap();
            driver.advance_by(ms(30)).unwrap();
            endpoint.set_frame_policy(FramePolicy::OnDemand).unwrap();
            driver.advance_by(ms(40)).unwrap();
            assert_eq!(
                endpoint.poll_event().unwrap(),
                Some(WindowEvent::Frame {
                    predicted_presentation_timestamp: start + ms(40),
                    refresh_interval: ms(10),
                })
            );
            assert_eq!(endpoint.poll_event().unwrap(), None);
        }
    });
}
