# Compositing Lab

Compositing Lab shows one mineral scene in an embedded GPU viewport and on a separate game surface, then switches to a local HEVC player. The header selects the mode, appearance, and Reduce Motion preference. Its telemetry counts successful UI submissions.

| Mode | Controls | Frame scheduling |
| --- | --- | --- |
| 3D viewport | Rotate or pause the field, orbit the camera, change its tilt, and slide the frosted inspector. | A shared-device `FrameTexture` draws depth-tested geometry in a continuous repaint boundary. Pause or Reduce Motion returns the window to on-demand rendering. |
| Game mode | Change survey speed and switch between orbit and overhead cameras. | A separate producer presents the macOS underlay. The HUD updates on demand. Leaving the page joins the producer and releases the surface. |
| Video panel | Play or pause, restart, seek to one second, and toggle mute. Scroll the player and its controls. Tab and Shift+Tab move focus through them. | AVKit plays the two-second fixture in its own child view. The paused window settles to zero UI frames. [Fixture details](../../crates/oxiview-media-macos/fixtures/README.md) |

Use **1**, **2**, and **3** to switch modes. **D** switches appearance and **R** toggles Reduce Motion. In the viewport, **A** toggles rotation, **O** orbits, **T** tilts, and **I** toggles the inspector. In game mode, **S** changes speed and **C** changes the camera. In the video panel, **P** plays or pauses, **B** restarts, **J** seeks, and **M** toggles mute.

## Run

`cargo run --release -p compositing-lab -- --headless` drives a virtual display through all three modes in both appearances. It uses a software depth buffer for the mineral scene, composites an underlay fallback beneath the HUD, and records placement and focus for a placeholder player. The replay checks continuous vsync, one UI submission per HUD edit, and silence over 120 idle display intervals. `cargo test -p compositing-lab` also compares the viewport and HUD against pixel snapshots using the embedded Noto Sans font.

On a ready macOS desktop, `cargo run --release -p compositing-lab` opens the interactive lab. Add `--native-smoke` for the bounded automated journey, typically 5–8 seconds with a 14-second watchdog. Run `cargo run --release -p compositing-lab -- --help` for the CLI options.

## Fullscreen latency

The fullscreen latency probe measures a moving reticle on the primary macOS display. It collects 120 inputs in a window and another 120 in fullscreen. Each sample ends when Metal reports that the drawable carrying the input appeared on screen.

After the owner confirms desktop readiness, run `cargo xtask bench --m10-fullscreen` to compare the fullscreen p95 with the machine baseline. The direct command accepts `--fullscreen-latency [--samples <N>] [--json]`. [Measurement protocol](../../docs/conventions/testing-performance.md#m10-fullscreen-latency)
