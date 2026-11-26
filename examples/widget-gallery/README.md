# Widget Gallery

A native Linear Precision reference for the oxiview Button, Toggle, Segmented,
TextField and Scrollbar. The 120 sample records use a retained `VirtualList`
that mounts the visible rows and a small buffer.

Run from the repository root.

```sh
cargo run -p widget-gallery
cargo run -p widget-gallery -- --headless
cargo run -p widget-gallery -- --render examples/widget-gallery/.artifacts
cargo test -p widget-gallery
```

The first command opens the macOS window. The other commands work without a
display and use the repository's Noto Sans font fixture. The render command
writes `light.png` and `dark.png` from the same mounted tree.

The macOS window renders on demand through the standard Metal surface. Run
`cargo run -p widget-gallery --features native-smoke -- --native-smoke` to open
the window and check its presentation in the debug build. Before and after an
AppKit move and resize, the probe posts an AppKit pointer event over **Reset
name** and checks that Metal displays the drawable submitted for that input.
It also measures process CPU over two idle seconds and checks for zero frame
events, submissions and drawable callbacks. The window closes within 12 seconds.

Use Tab or Shift–Tab to move between controls. Select Light or Dark with the
arrow keys when the appearance control has focus. Correct the sample workspace
name or use **Reset name**. **Apply name** starts an in-memory operation, and
**Finish** completes it. **Show row numbers** updates the list. Scroll the
records with the wheel or trackpad, drag the scrollbar thumb, or focus the
scrollbar and use the arrows, Page Up, Page Down, Home or End.

The form and records stack in narrow windows. In a short window, scroll outside
the records to move through the page, or use Tab to bring a control into view.
