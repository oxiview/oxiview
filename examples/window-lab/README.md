# Window Lab

This example uses only the default `oxiview` facade. A single `WindowHost`
mounts the same `.oxi` view in a native window or a headless replay.

Run the window-free checks from the workspace root.

```sh
cargo run -p window-lab -- --headless
cargo test -p window-lab
```

The replay advances a virtual clock, clicks mounted controls, receives a real
background wake, commits Unicode text, checks the clipboard request, cancels
both file panels and opens a second window.

Run `cargo run -p window-lab` on the desktop to exercise native presentation.
The timer advances once per second while the window is drawable. Select
**Ping worker** to update the reply count from a background thread. Try typing
with an IME in the title and note. **Copy note** writes the note to the system
clipboard. Paste text in the secure field and check that Copy and Cut leave the
clipboard unchanged. **Open** and **Save as** display the selected path without
reading or writing files.

Use **New window** and keep editing one window while the other has a panel
open. Resize, minimize, restore and move the windows between displays. Check
that caret and candidate positions follow the active editor and that closing
the last window ends the run.

## Native smoke

Confirm desktop readiness before using the `--native-smoke`
option. Run the release binary with this option to open two windows for
about three seconds, with a twelve-second watchdog after launch.

On Windows x64 or macOS, build the executable first.

```sh
cargo build --release -p window-lab
cargo run --release -p window-lab -- --native-smoke
```

To test CPU presentation on Windows, use a fresh PowerShell session.

```powershell
$env:OXIVIEW_FORCE_CPU = "1"
try { cargo run --release -p window-lab -- --native-smoke }
finally { Remove-Item Env:OXIVIEW_FORCE_CPU }
```

Leave both windows visible. One runs on a dedicated window thread and one
on the shared thread. Each pings its worker after the first submission,
waits for the reply and two one-second timer frames, then requests close.
The command checks both destruction events and reports successful frame
counts, maximum deadline-to-submission delay, ping-to-wake delay and
wake-to-submission delay in microseconds. Submission timings exclude display
scanout. An early close fails the check. A watchdog timeout exits with 124.
