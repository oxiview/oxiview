# oxiview website

This standalone static site presents the [framework](../README.md), its two design systems, and all workspace examples. The default site is English. The language control switches to Simplified Chinese on the same page. Visitors start with a regular HTML page. The header switch starts a self-drawn oxiview session for the entire site. Each live application runs on a separate WebGPU canvas.

## Run locally

Use Node.js 20.2 or later. The build uses Node built-ins and has no npm dependencies. For the live site, first check the [WebGPU build prerequisites](../examples/widget-gallery/README.md#webgpu-build). The existing workspace runner builds Widget Gallery and Luminous Precision with the versions pinned by this checkout.

```sh
cd website
npm run dev
```

Open [localhost on port 4173](http://127.0.0.1:4173/). The preview server only listens on loopback. Set `PORT` to change the port. Run the build again after editing. The server reads the new files on the next request.

| Command | Result |
| --- | --- |
| `npm run build` | Generate both language trees, the site renderer and both Rust demos. Reuse current WebGPU exports if available. |
| `npm run build -- --force` | Rebuild the demos even when local exports look current. |
| `npm run build:static` | Build the catalog, docs, search and source pages without Rust tooling or live launchers. |
| `npm start` | Serve the last export without building it. |
| `node scripts/measure.mjs` | Inspect WASM sections, estimated compression, embedded fonts and PNGs, and decoded WebP sizes from the local export. |
| `npm run check:sync` | Build and check a disposable static export against current workspace sources. Keep the running preview and `dist/` unchanged. |
| `npm test` | Check the built site, routes, local resources, search indexes, language pairs and demo payloads. |

Upload the contents of `dist/` to a static host. Keep directory indexes enabled and serve `.wasm` with `application/wasm`. Relative links allow a subdirectory deployment. The optional renderer and live examples require WebGPU, hardware acceleration and a secure context (HTTPS or localhost). A default visit loads no WASM. Opening a demo mounts it in a dialog with a separate full-tab link. Use **Shift + Escape** in the canvas to close the dialog, since individual controls also use **Escape**.

## Content

Follow the [documentation synchronization checklist](../docs/conventions/documentation.md)
before changing public instructions, examples or their sources. From the
repository root, run `npm --prefix website run check:sync` with the existing
Node installation. This checks the two language trees, example excerpts,
local paths, launch IDs and the release guide without building the demos.
The numbered [changelog](../CHANGELOG.md) entry selects the public version.
Review [release.json](content/release.json) when that version changes.
The guide reads the Rust version and edition from [Cargo.toml](../Cargo.toml).
Match the [studio starter](../examples/oxiview-ui-design/src/design/getting_started.rs)
to the same toolchain and published dependency pins, then refresh its capture.

- [Linear Precision](content/linear.mjs) contains 24 controls, seven design pages, and 20 extension, tooling and pattern pages. Run `sh website/scripts/linear.sh` from the repository root to refresh the data and lossless screenshots. This uses the [window-free catalog exporter](../examples/oxiview-ui-design/README.md#website-catalog) and an existing `cwebp` executable. The original studio text in screenshots is English.
- [Luminous Precision](content/luminous.mjs) has 19 direct demo destinations. Each ID maps to a card or a view in the [startup router](../examples/luminous-precision/src/app/launch.rs). Previews under `assets/luminous/` are captured from the application. The mountain backdrop uses the studio's Alpine Pine Ridge scenery. To inspect a specific view, open [the bilingual border lab](http://127.0.0.1:4173/demos/luminous/?case=border-trail&lang=zh&theme=light).
- [Applications](content/examples.mjs) maps each workspace example to a screenshot, local run command and source path. Native-only examples are illustrated with actual frames. The 3D previews use the offline renderer and the video preview uses its poster frame.
- The design page reads the [Linear](../docs/conventions/ui-design.md) and [Luminous](../docs/conventions/luminous-precision.md) tables and the native [icon catalog](../crates/oxiview-widgets/src/icon/names.rs). The site bundles the [existing typefaces and licenses](../examples/luminous-precision/fonts/README.md).
- [Repository metadata](content/repository.json) holds the GitHub and X destinations and a dated fallback star count. A successful public GitHub API response is cached in the visitor's browser for 15 minutes. No API token is used. When offline or rate-limited the previous count stays visible.

Run `cargo xtask verify` from the repository root for workspace changes and `npm test` after a site build. The website does not publish, push, record performance baselines or approve snapshots.

## WebGPU site mode

[W8–W13](../docs/plans/website-webgpu.md) compares a Web-first site with
an optional self-drawn interface against automatic WebGPU startup and
fallback renderers. Visit [Web](http://127.0.0.1:4173/) or
[WebGPU](http://127.0.0.1:4173/?render=webgpu) on the local preview.
Choose Web or press **Alt + Shift + W** to return. Press the selector again
during startup to cancel. GPU activation keeps the Web page available until
the device validates the first frame. Browser Find returns to Web, as does
an unsuccessful startup or device replacement.

Drag across text or code in WebGPU, double-click a word, or triple-click
a paragraph. Use **Command + C** or **Ctrl + C** to copy, and **Escape** to
clear the selection. The browser receives a plain-text range when the
selection finishes. The visible highlight is drawn by oxiview from the
original glyph layout. Text inside preview images is part of the image.

**Command + K** or **Ctrl + K** opens the glass search panel in either mode.
Type to filter, use the arrow keys to select a result, then press **Enter**.
A shared pointer highlight follows the mouse across neighboring cards.
Reduce Motion disables the moving light and the animated search border.

The site renderer uses the [Rust view](runtime/src/draw.rs) for layout, text,
hit testing and painting. The HTML document supplies semantic content,
platform editing and browser navigation. The optional build uses an existing
`cwebp` executable for responsive thumbnails when available. Keep the
`gpu/`, `assets/`, `demos/` and localized page directories together.
The preview server negotiates Brotli or gzip. Cache hashed resources and
revalidate entry documents and manifests on deployment.

## Local review

Use the live export for these checks. For a nested deployment, start the
server with `OXIVIEW_SITE_BASE=/oxiview/ PORT=4174 npm start` in this directory.
The browser probes use an isolated, disposable Chrome profile, a mock
keychain and a private debugging pipe. They run headlessly, one at a time.
Set `CHROME` to an existing browser executable if necessary. The hardware
checks require a working WebGPU adapter. The comparison also uses ImageMagick 7.

```sh
base=http://127.0.0.1:4174/oxiview/
out="$HOME/.tmp/reports/oxiview-webgpu-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$out"
node --test scripts/images.test.mjs
node scripts/browser/negative.mjs "$base"
node scripts/browser/rejection.mjs "$base"
node scripts/browser/lifecycle.mjs "$base"
node scripts/browser/interaction.mjs "$base" "$out/interaction"
node scripts/browser/parity.mjs "$base" "$out" --full
node scripts/browser/performance.mjs "$base" "$out/wheel.json"
node scripts/browser/performance.mjs "$base" "$out/gesture.json" --gesture
```

Open `index.html` in the output directory to inspect the paired Web, WebGPU
and difference images. The performance probes report input timestamps,
delivery to the page and GPU submission separately. Each run includes five
cold loads, one cache prime, three warm loads, five catalog traversals,
a 30-second idle interval and a wake event. A missed target returns a nonzero
exit code and keeps the measurements for review. These are browser
submission times. Measuring display latency requires separate instrumentation.

For native document selection, the browser link menu or system fonts outside
the site subsets, switch to Web. For hardware-dependent test coverage and
known differences see the [acceptance record](../docs/plans/website-webgpu.md#acceptance-record).
