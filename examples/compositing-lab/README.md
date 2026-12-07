# Compositing Lab

The fullscreen latency probe measures a moving reticle on the primary macOS display. It collects 120 inputs in a window and another 120 in fullscreen. Each sample ends when Metal reports that the drawable carrying the input appeared on screen.

Use `cargo run --release -p compositing-lab -- --help` to inspect the options. After the owner confirms desktop readiness, run `cargo xtask bench --m10-fullscreen` to compare the fullscreen p95 with the machine baseline. [Measurement protocol](../../docs/conventions/testing-performance.md#m10-fullscreen-latency)
