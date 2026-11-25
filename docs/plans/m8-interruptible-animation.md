# M8 — Interruptible animation

Motion Lab lets a user drag an object, release it into a spring, retarget a running animation and compare the timing of several objects in one native window. The same retained view runs under an injected headless clock. M8 applies the existing decisions on animation, scheduling, state variants and reduced motion. [Animation](../adr/0015-interruptible-animation.md) · [Frame scheduling](../adr/0004-frame-scheduling.md) · [Styling](../adr/0008-typed-style-with-css-vocabulary.md)

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| 1. Sample motion | Specify spring mass, damping and stiffness and the duration and easing of a timed motion. Use elapsed time from a supplied timestamp. Sample the current position and velocity before changing a moving object's target. | Test underdamped, critically damped and overdamped springs, exact timed endpoints and interruption. Compare samples at equal timestamps reached through different frame cadences. Reject invalid inputs without disturbing live motion. |
| 2. Orchestrate and drag | Compose parallel, sequential and staggered clips. Track timestamped pointer positions and hand the release velocity to a new motion. | Check nested offsets, zero-length clips, sleep between clips, mid-drag input and a release after a pause. |
| 3. Integrate with retained views | Resolve a state variant to its target style. Interpolate compatible values, publish discrete changes at a boundary and sample at predicted presentation time. Honor reduced motion and an application opt-out. | Drive ordinary interaction and frame events, interrupt an in-flight variant, change the system preference while moving and remove an animated node. Stop frame demand after the last change is presented. |
| 4. Composite transform and opacity | Update retained Scene groups when only a transform or opacity changes. The layout stays in its original coordinate system. Hit testing maps input into the presented coordinate system. | Check stable content and shared Scene snapshots, clip and stack ordering, transformed descendants, scroll offsets and singular transforms. Verify that transform and opacity samples avoid layout and content paint. |
| 5. Deliver and measure | Run Motion Lab on macOS and headless. Exercise both M9 workbench placements against the integrated runtime. Record and compare the three new window-free M8 workloads on the same machine. | Check visible Metal presentation, the deterministic mid-motion image, settled idle frame counts, and all earlier tests and accepted snapshots. |

## Using animation in a window

A retained view animates state variants by default after its first paint. Use `UiTree::transition_style` to change a target explicitly, and choose `MotionSpec::Spring` for a physical response or `MotionSpec::Timed` when the destination must be reached at a particular time. Compatible scalar properties, colors and lengths interpolate. Discrete properties and changes of length unit take effect at the start. The runtime supplies the frame's predicted presentation time to the painted tree. [Tree API](../../crates/oxiview-core/src/ui/motion.rs)

An application that owns a draggable object's motion can track input with `DragMotion`, pass the release velocity to a spring, and apply the sampled transform with `UiTree::set_composite`. The change moves the node's painted subtree and its hit target together. Returning to system Reduce Motion is a window preference. An application-wide opt-out for automatic state transitions can be passed once to `run_multi_window_with_options`; dynamically opened windows inherit that setting. [Drag tracking](../../crates/oxiview-style/src/motion/drag.rs) · [Window inheritance test](../../crates/oxiview-app/tests/m8_run_options.rs)

## Reproduce

The replay, test suite and scoped benchmarks run without opening a window.

```sh
cargo run --release -p motion-lab -- --headless
cargo xtask bench --m8
cargo xtask verify
```

The release smoke and the interactive sample use the owner's Mac display. The smoke uses bounded scripted input. The default launch accepts ordinary pointer and keyboard input. [Desktop readiness](../../AGENTS.md)

```sh
cargo run --release -p motion-lab -- --native-smoke
cargo run --release -p motion-lab
```

## Acceptance record

The local release runs on November 25, 2026 exercised the framework through Motion Lab and the M9 desktop workbench.

| Exercise | Observed result |
| --- | --- |
| Motion and interaction | The scalar tests cover spring damping regimes, fresh easing curves, interruption from both velocity directions, timestamp validation and nested timeline boundaries. The workbench uses automatically animated state variants. A run can disable these across its initial and dynamically opened windows with `AppRunOptions { state_transitions_enabled: false }`. Independent runs retain their own policy. [Motion](../../crates/oxiview-style/src/motion.rs) · [Run options](../../crates/oxiview-app/src/multi_window.rs) |
| Composition and input | Tests retained a previous Scene while changing the next sample, checked unchanged content and layout counts, nested transforms with clipping and scrolling, and input after a singular transform. The integration tests verify frame demand and per-window isolation, a final exact sample and system Reduce Motion during an active transition. [Composition tests](../../crates/oxiview-core/src/ui/composition_tests.rs) · [Style transition tests](../../crates/oxiview-core/tests/m8_style_motion.rs) |
| Deterministic release replay | Retargeting preserved a measured 103.9 pt/s. Drag release handed 3750.0 pt/s to the spring. Both the system setting and explicit Reduce Motion policy settled active motion and suppressed a subsequent animation. The CPU presenter received 83 submissions. There were zero frame events and submissions across the following 120 idle opportunities. [Replay driver](../../examples/motion-lab/src/replay.rs) |
| Native release smoke | The final integrated run on the owner's Mac reported 62 frame events, 63 submissions, 61 positive Metal presentation timestamps and two zero-time callbacks. After motion settled, 2.020 seconds of observation used 0.024% process CPU and recorded zero frame events, submissions or presentation callbacks. Two earlier runs also recorded zero idle frames. The existing native benchmark measures idle CPU over 30 seconds. [Native smoke](../../examples/motion-lab/src/native.rs) |
| Integrated M9 exercise | The M9 workbench ran with default state transitions enabled on dedicated and shared window threads. Both native runs displayed a newly opened third project and repainted a survivor after a sibling closed. Both headless runs produced 31 presentations and no idle frames over 360 refresh opportunities. [M9 acceptance record](m9-multiple-windows-and-desktop-services.md#acceptance-record) |

The owner accepted Motion Lab's first pixel baseline on November 25, 2026. It captures the CPU presentation at 560 ms during the second spring leg, with the puck in flight, four distinct easing positions and clips in different phases. [Accepted snapshot](../../examples/motion-lab/tests/snapshots/m8-motion-midflight.png) · [Snapshot test](../../examples/motion-lab/src/snapshot.rs)

The owner approved recording the three new M8 performance baselines on the M2 Pro. A separate comparison passed all three against the existing 10% allowance. [Workloads](../../benches/m8.rs) · [Machine baseline](../../perf/baselines/macos-8a09e0b60732277a.json)

| Workload | Recorded | Independent comparison |
| --- | ---: | ---: |
| Sample 256 motions with 64 interruptions | 21.17 µs | 21.08 µs |
| Sample a 64-clip timeline | 197.0 ns | 198.2 ns |
| Update 64 retained subtrees | 6.249 µs | 6.202 µs |

The first M2 comparison found that a paint-only edit cost 260.5 ns against a 226.7 ns baseline. Reusing the sparse paint queue and removing duplicate layout-style comparisons brought the final three-round median to 235.5 ns. All eight original M2 metrics then passed, along with the M5, M7 and M9 scopes. The earlier baseline values were preserved.

After the owner accepted both images, `cargo test --workspace --locked --no-fail-fast` completed 109 test harnesses with 707 tests passed, zero failed and four ignored. Both new pixel baselines and the earlier snapshots passed. The delayed-clip integration test also observed zero frame events between clips, a wake at each injected deadline and idle after the last clip. The local test log is `target/xtask/m8-m9-workspace-tests.log`. [Timeline scheduling test](../../crates/oxiview-app/tests/headless.rs) · [Snapshot conventions](../conventions/testing-snapshots.md)

`cargo xtask verify` passed the toolchain, formatting, Clippy, workspace test, dependency and documentation checks for the joint M8 and M9 delivery. The local report is `target/xtask/m8-m9-verification.json`.
