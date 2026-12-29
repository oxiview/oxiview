# oxiview website

This standalone static site presents the [framework](../README.md), its two design systems, and all workspace examples. The default site is English. The language control switches to Simplified Chinese on the same page. The page shell is ordinary HTML. Live oxiview applications keep their Rust views and render to their own WebGPU canvases.

## Run locally

Use Node.js 20.2 or later. The build uses Node built-ins and has no npm dependencies. For the live site, first check the [WebGPU build prerequisites](../examples/widget-gallery/README.md#webgpu-build). The existing workspace runner builds Widget Gallery and Luminous Precision with the versions pinned by this checkout.

```sh
cd website
npm run dev
```

Open [localhost on port 4173](http://127.0.0.1:4173/). The preview server only listens on loopback. Set `PORT` to change the port. Run the build again after editing. The server reads the new files on the next request.

| Command | Result |
| --- | --- |
| `npm run build` | Generate both language trees and include both Rust demos. Reuse current WebGPU exports if available. |
| `npm run build -- --force` | Rebuild the demos even when local exports look current. |
| `npm run build:static` | Build the catalog, docs, search and source pages without Rust tooling or live launchers. |
| `npm start` | Serve the last export without building it. |
| `node scripts/measure.mjs` | Inspect WASM sections, estimated compression, embedded fonts and PNGs, and decoded WebP sizes from the local export. |
| `npm test` | Check the built site, routes, local resources, search indexes, language pairs and demo payloads. |

Upload the contents of `dist/` to a static host. Keep directory indexes enabled and serve `.wasm` with `application/wasm`. Relative links allow a subdirectory deployment. Only the live examples require WebGPU, hardware acceleration and a secure context (HTTPS or localhost). The home page loads no WASM. Opening a demo mounts it in a dialog with a separate full-tab link. Use **Shift + Escape** in the canvas to close the dialog, since individual controls also use **Escape**.

## Content

- [Linear Precision](content/linear.mjs) contains 24 controls, seven design pages, and 20 extension, tooling and pattern pages. Run `sh website/scripts/linear.sh` from the repository root to refresh the data and lossless screenshots. This uses the [window-free catalog exporter](../examples/oxiview-ui-design/README.md#website-catalog) and an existing `cwebp` executable. The original studio text in screenshots is English.
- [Luminous Precision](content/luminous.mjs) has 19 direct demo destinations. Each ID maps to a card or a view in the [startup router](../examples/luminous-precision/src/app/launch.rs). Previews under `assets/luminous/` are captured from the application. The mountain backdrop uses the studio's Alpine Pine Ridge scenery. To inspect a specific view, open [the bilingual border lab](http://127.0.0.1:4173/demos/luminous/?case=border-trail&lang=zh&theme=light).
- [Applications](content/examples.mjs) maps each workspace example to a screenshot, local run command and source path. Native-only examples are illustrated with actual frames. The 3D previews use the offline renderer and the video preview uses its poster frame.
- The design page reads the [Linear](../docs/conventions/ui-design.md) and [Luminous](../docs/conventions/luminous-precision.md) tables and the native [icon catalog](../crates/oxiview-widgets/src/icon/names.rs). The site bundles the [existing typefaces and licenses](../examples/luminous-precision/fonts/README.md).
- [Repository metadata](content/repository.json) holds the GitHub and X destinations and a dated fallback star count. A successful public GitHub API response is cached in the visitor's browser for 15 minutes. No API token is used. When offline or rate-limited the previous count stays visible.

Run `cargo xtask verify` from the repository root for workspace changes and `npm test` after a site build. The website does not publish, push, record performance baselines or approve snapshots.

## WebGPU site mode

[W8–W13](../docs/plans/website-webgpu.md) compares a Web-first site with
an optional self-drawn interface against automatic WebGPU startup and
fallback renderers. The current site launches individual demos only.
