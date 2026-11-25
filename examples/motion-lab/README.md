# Motion Lab

Motion Lab is a native desktop example of [interruptible animation](../../docs/adr/0015-interruptible-animation.md). The spring puck and the demo markers move in one retained `UiTree`. The example samples motion at the predicted presentation timestamp and updates transform and opacity through `UiTree::set_composite`. The Run demos button also uses `UiTree::transition_style` for its background color.

## Run it

```sh
cargo run --release -p motion-lab
cargo run --release -p motion-lab -- --headless
cargo run --release -p motion-lab -- --help
```

The interactive window uses the macOS adapter. The headless replay renders the same scene on the CPU with a virtual display clock.

- **Spring puck** — Drag and release toward either anchor. When the release has enough speed, its direction selects the anchor and its velocity carries into the spring. Click the track during a flight to change the destination. The ring marks the target. Use **Left** and **Right** to aim at an anchor.
- **Easing** — Click **Run demos** or press **Space** to compare four curves over the same 1.2 seconds.
- **Timeline** — The Sequence markers move one after the other, the Parallel markers start together, and the Stagger markers start 300 milliseconds apart.
- **Reduce Motion** — Click the motion control or press **R** to force reduced motion or return to the system setting. Reducing motion finishes an active run and sends new animations straight to their targets. You can still drag the puck directly.
- **Close** — Press **Esc** or use the native window close control. The window also stops requesting frames when motion settles.

## Local checks

`cargo test -p motion-lab --test process` runs the headless executable. The replay checks pointer and keyboard input, position and velocity continuity on retarget and release, clip scheduling, both reduction paths, and zero frame events and submissions across 120 virtual refresh opportunities.

`cargo test -p motion-lab --bin motion-lab m8_motion_midflight` runs the same replay through the CPU presenter and captures frame 35 at 560 ms. The test compares the frame with the approved baseline. The image uses the repository's embedded Noto Sans fixture and shows the second spring leg, four separated easing markers, and clips in different phases. [Accepted snapshot](tests/snapshots/m8-motion-midflight.png)

For a native smoke run, build first with `cargo build --release -p motion-lab`. When the owner is ready for a visible window, run `target/release/motion-lab --native-smoke` from the repository root. The exercise closes its window and has an 8.75-second watchdog. It feeds window-local events into the same application handlers, leaving the desktop pointer alone. It records successful submissions and separately counts Metal callbacks with positive presentation times. It checks idle across at least 120 refresh intervals reported by the backend. With macOS Reduce Motion already enabled, the run checks immediate targets, animation refusal, and an actual displayed update. The headless replay always covers moving retarget and drag release.
