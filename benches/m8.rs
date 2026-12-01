//! Window-free M8 workloads for motion, timelines, and retained compositing.

use oxiview_base::{Affine, Color, Size};
use oxiview_core::{NodeId, UiTree};
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::{
    Length, Position, Style,
    motion::{Easing, Motion, MotionSample, MotionSpec, Spring, Timeline, TimelinePhase},
};
use oxiview_window::PaintedScene;
use std::time::Duration;

const VIEWPORT: Size = Size::new(512.0, 512.0);
const POSES: [(Affine, f64); 2] = [
    (Affine::new([1.0, 0.0, 0.0, 1.0, 3.0, -2.0]), 0.8),
    (Affine::new([1.0, 0.0, 0.0, 1.0, 6.0, 4.0]), 0.6),
];

fn main() {
    divan::main();
}

struct MotionTrack {
    motion: Motion,
    interruption: Option<(f64, MotionSpec)>,
}

impl MotionTrack {
    #[expect(
        clippy::expect_used,
        reason = "a failed fixture operation invalidates the benchmark measurement"
    )]
    fn sample(&self, interrupt_at: Duration, sample_at: Duration) -> MotionSample {
        if let Some((target, spec)) = self.interruption {
            // Retarget a local copy so each pass interrupts the same moving leg.
            let mut motion = self.motion.clone();
            motion
                .retarget(target, spec, interrupt_at)
                .expect("interrupt active motion");
            motion.sample(sample_at)
        } else {
            self.motion.sample(sample_at)
        }
    }
}

#[divan::bench(sample_count = 100, sample_size = 64)]
#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn interrupted_motion_256(bencher: divan::Bencher) {
    let timed = |easing| MotionSpec::Timed {
        duration: Duration::from_millis(240),
        easing,
    };
    let specs = [
        MotionSpec::Spring(Spring::default()),
        timed(Easing::Linear),
        timed(Easing::EaseIn),
        timed(Easing::EaseOut),
        timed(Easing::EaseInOut),
    ];
    let tracks: Vec<_> = (0..256u32)
        .zip((0..specs.len()).cycle())
        .map(|(index, curve)| {
            let initial = f64::from(index) / 2.0;
            let mut motion = Motion::new(initial).expect("finite motion position");
            motion
                .retarget(
                    initial + 24.0 + f64::from(index % 8),
                    specs[curve],
                    Duration::ZERO,
                )
                .expect("start motion");
            MotionTrack {
                motion,
                interruption: index
                    .is_multiple_of(4)
                    .then_some((initial - 24.0, specs[(curve + 1) % specs.len()])),
            }
        })
        .collect();
    let times =
        [32, 48, 64, 80].map(|ms| (Duration::from_millis(ms), Duration::from_millis(ms + 16)));
    for (interrupt_at, sample_at) in times {
        for track in &tracks {
            let before = track.motion.sample(interrupt_at);
            assert!(before.active && before.velocity > 0.0);
            let sample = track.sample(interrupt_at, sample_at);
            assert!(sample.active && sample.value.is_finite() && sample.velocity.is_finite());
            if track.interruption.is_some() {
                assert_ne!(sample.value, track.motion.sample(sample_at).value);
            }
        }
    }

    let mut times = times.into_iter().cycle();
    bencher
        .with_inputs(|| times.next().expect("sample timestamps"))
        .bench_local_values(|(interrupt_at, sample_at)| {
            for track in &tracks {
                divan::black_box(track.sample(interrupt_at, sample_at));
            }
        });
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn parallel_clips(base_ms: u64) -> Timeline {
    let clips = (0..4)
        .map(|index| {
            Timeline::delayed(
                Duration::from_millis(index * 3),
                Timeline::clip(Duration::from_millis(base_ms + index * 5)),
            )
            .expect("clip delay")
        })
        .collect();
    Timeline::parallel(clips).expect("four simultaneous clips")
}

#[divan::bench(sample_count = 100, sample_size = 256)]
#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn mixed_timeline_64(bencher: divan::Bencher) {
    let sequences = (0..8)
        .map(|index| {
            Timeline::sequence(vec![parallel_clips(24 + index), parallel_clips(48 + index)])
                .expect("sequence the two parallel groups")
        })
        .collect();
    let timeline = Timeline::stagger(Duration::from_millis(18), sequences)
        .expect("stagger the eight sequences");
    let times = [82, 98, 114, 130].map(Duration::from_millis);
    for at in times {
        assert!(at < timeline.duration());
        let samples = timeline.sample(at);
        assert_eq!(samples.len(), 64);
        for phase in [
            TimelinePhase::Active,
            TimelinePhase::Pending,
            TimelinePhase::Finished,
        ] {
            assert!(samples.iter().any(|sample| sample.phase == phase));
        }
    }

    let mut times = times.into_iter().cycle();
    bencher
        .with_inputs(|| times.next().expect("timeline sample timestamps"))
        .bench_local_values(|at| timeline.sample(at));
}

fn tile(x: f64, y: f64, size: f64) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.inset.top = Length::Points(y);
    style.layout.width = Length::Points(size);
    style.layout.height = Length::Points(size);
    style
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn composite_fixture() -> (UiTree, Vec<NodeId>) {
    let mut tree = UiTree::new().expect("root");
    let mut mounts = Vec::with_capacity(64);
    for row in 0..8 {
        for column in 0..8 {
            let mount = tree
                .append(
                    tree.root(),
                    tile(f64::from(column) * 56.0, f64::from(row) * 56.0, 48.0),
                )
                .expect("mount a composite subtree");
            let mut back = tile(4.0, 4.0, 32.0);
            back.background = Color::from_rgba8(48, 92, 160, 255);
            tree.append(mount, back).expect("back tile");
            let mut front = tile(16.0, 16.0, 28.0);
            front.background = Color::from_rgba8(192, 72, 40, 255);
            tree.append(mount, front).expect("overlapping front tile");
            mounts.push(mount);
        }
    }
    (tree, mounts)
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn composite_frame(
    tree: &mut UiTree,
    mounts: &[NodeId],
    (transform, opacity): (Affine, f64),
) -> PaintedScene {
    for &mount in mounts {
        tree.set_composite(mount, transform, opacity)
            .expect("update subtree transform and opacity");
    }
    tree.paint(VIEWPORT, 1.0).expect("prepare composited scene")
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn verify_composite_frame(
    frame: PaintedScene,
    (expected_transform, expected_opacity): (Affine, f64),
) -> Vec<Primitive> {
    let encoded = frame
        .scene
        .encode(frame.root)
        .expect("encode fixture scene");
    let mut content = Vec::with_capacity(128);
    let mut groups = 0;
    let mut draws_in_group = None;
    for node in encoded.nodes {
        match node {
            EncodedNode::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(color)),
                ..
            } if color.to_srgb()[3] == 0.0 => {}
            EncodedNode::Draw {
                primitive,
                transform,
                ..
            } => {
                assert_eq!(transform, expected_transform);
                *draws_in_group
                    .as_mut()
                    .expect("draw inside its opacity group") += 1;
                content.push(primitive);
            }
            EncodedNode::BeginOpacity(opacity) => {
                assert_eq!(opacity, expected_opacity);
                assert!(draws_in_group.replace(0).is_none());
                groups += 1;
            }
            EncodedNode::EndOpacity => assert_eq!(draws_in_group.take(), Some(2)),
        }
    }
    assert_eq!(groups, 64);
    assert_eq!(content.len(), 128);
    content
}

#[divan::bench(sample_count = 100, sample_size = 32)]
fn composite_subtrees_64(bencher: divan::Bencher) {
    let (mut tree, mounts) = composite_fixture();
    let initial = verify_composite_frame(composite_frame(&mut tree, &mounts, POSES[0]), POSES[0]);
    let prepared = tree.diagnostics();
    let updated = verify_composite_frame(composite_frame(&mut tree, &mounts, POSES[1]), POSES[1]);
    let before = tree.diagnostics();
    assert_eq!(updated, initial);
    assert_eq!(before.scene_updates, prepared.scene_updates + 1);

    let mut pose = 0;
    bencher.bench_local(|| {
        // Release each snapshot before editing the retained cache again.
        divan::black_box(composite_frame(&mut tree, &mounts, POSES[pose]));
        pose ^= 1;
    });
    let after = tree.diagnostics();
    assert_eq!(after.layout_passes, prepared.layout_passes);
    assert_eq!(after.scene_builds, prepared.scene_builds);
    assert_eq!(after.painted_nodes, prepared.painted_nodes);
    assert_eq!(after.scene_cache_hits, prepared.scene_cache_hits);
    assert!(after.scene_updates > before.scene_updates);
}
