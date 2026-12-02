# Desktop Workbench

A native macOS sample for collecting project folders, files, notes, and images. It opens Cedar Atlas and Harbor Notes, each with its own UI tree, attachments, and window appearance. The clipboard is shared by the two windows and other apps.

```sh
cargo run -p desktop-workbench
cargo run -p desktop-workbench -- --shared
cargo run -p desktop-workbench -- --headless
```

The default gives each project its own window thread. `--shared` puts the windows on one window thread. `--headless` runs the same application on the CPU presenter in both modes and reports the results. The CLI replay test runs under `cargo xtask verify`.

## Native smoke

On macOS, build the example and run each placement with the desktop owner's readiness confirmation. Each run opens windows for up to nine seconds.

```sh
cargo build --release -p desktop-workbench
target/release/desktop-workbench --native-smoke
target/release/desktop-workbench --shared --native-smoke
```

Each project must submit an ordinary frame through the native GPU presenter and receive a later Metal callback with a positive presentation time for that window. The initial resize synchronizes surface geometry, and AppKit requests one ordinary redraw when the window becomes visible. Cedar Atlas opens a third project through the New Window action, and Harbor Notes closes through a Workbench command. The third project wakes, updates its status, submits another ordinary frame, and receives another positive presentation callback. The smoke checks the window thread identities and waits for all windows to close. The report counts successful resize and ordinary submissions, positive Metal presentations, and zero-time callbacks separately for each window. The exercise uses in-memory project status and window lifecycle actions.

## Manual journey

1. Drag Harbor Notes by its title bar to see both projects. In Cedar Atlas, choose a project folder. In Harbor Notes, attach multiple files. The selected folder, attached paths, and last operation appear in the window that requested them. Reopen either picker and cancel to retain the previous selection.
2. Use **Copy Text** in Cedar Atlas and **Paste** in Harbor Notes to transfer the project note. Repeat with **Copy PNG** to transfer the preview. The image preview reports its dimensions, and **Copy PNG** copies the current preview back to the clipboard.
3. Drag files from Finder or selected text from another app onto either project. The file list distinguishes attached and dropped paths. Dropped text appears below the clipboard text. To send a file, press and hold the primary mouse button on its row in **Project files**, then drag it onto the other project or another app that accepts files. Release to drop or press Escape to cancel. The source window reports the result in its status bar.
4. In **Chrome**, click **Material** to expose the system sidebar through the navigation rail. Click **Title Bar** to extend content behind the native window controls. Each button shows the current setting.
5. Choose **Project → New Window** in the native menu or use **+ New Window** in the sidebar. The keyboard shortcut is Command+N on macOS and Ctrl+N on Windows and Linux. Close a project and continue working in a remaining one. The last window closes the application.

The sample keeps project state in memory. It displays paths from pickers and drops without reading or modifying the selected files.
