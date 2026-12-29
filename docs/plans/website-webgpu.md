# Website rendering modes and staged delivery

Visitors open the [oxiview website](../../website/README.md) in Web mode.
They can choose **WebGPU** in the header to use a fully self-drawn version
of the current page, then switch back without losing their place. A visitor
without a usable GPU can still read every guide, inspect every case and copy
code. The reference is the site at `06b0560`.

**Approved, 2026-12-29.** [ADR-0084](../adr/0084-website-rendering-modes.md)
compares Web-first and WebGPU-first entry, CPU, WebGL and existing Web
fallbacks. The two live demos shipped separately under [W0–W7](wasm-webgpu.md)
and [ADR-0082](../adr/0082-luminous-precision-webgpu.md). This plan covers
the site itself. The outstanding foreground W7 checks remain open.

## Delivery plan

| Step | Implementation | Acceptance |
| --- | --- | --- |
| W8 · Entry and fallback | Share a route model, browser capability checks and a startup result protocol with both existing demos. Reproduce adapter denial, then validate a reversible first route behind a development switch. | A cold Web visit requests zero WASM and zero GPU adapters. The startup replay rejects missing API, null adapter, insufficient limits, timeout and failed first submission while the page remains usable. Both demos show their own screenshot on failure. |
| W9 · Ordered loading and size reduction | Add a versioned resource manifest, a dependency-aware loader, a small website module and a dedicated size build. Move fonts, case data and artwork out of the initial binary. | A recorded request trace proves the phase ordering below. No demo, inactive locale, full-resolution gallery art or unrelated source file is requested by a first site frame. Compare encoded bytes, compilation and first submission for five cold loads and a warm revisit. |
| W10 · External images and visual foundations | Add external image loading, responsive variants, bounded decode and GPU residency. Complete the font repertoire, gradient headline, glass materials and layered artwork. | Image replay covers relative and cross-origin URLs, cache reuse, cancellation, corrupt data, failure and retry. Check the glow and typography on both appearances, all page strings and the largest image. Report decoded and GPU bytes separately. |
| W11 · Homepage and browser interaction | Rebuild the homepage, both headers, search and live launchers in oxiview. Add history, focus, clipboard, keyboard, touch and semantic projection. | Compare the two homepages at the same size, locale, theme and animation sample. Switch in both directions during scrolling, search and resize. Back, Forward, deep links, browser reload, keyboard, IME and touch pass on the selected devices. |
| W12 · Complete catalog | Rebuild the docs, token and icon explorers, component and example lists, all detail pages and both hosted demo sessions. Share the existing data and preserve native-only cases as captures. | Check all 90 routes in both languages and both modes. Verify 85 unique case IDs, 19 direct Luminous destinations, the two live applications, Rust and .oxi snippets, source links, GitHub stars and X. Release the public switch only with complete route coverage. |
| W13 · Parity, recovery and performance | Validate the packaged site in a subdirectory, with and without hardware acceleration. Exercise cold and cached loads, scrolling, device loss and repeated switches. | Pass the verification matrix below. Publish measured budgets, exceptions and visual diffs for review. Do not remove the fallback. A GPU-first default would require a separate decision. |

## Execution model

Each route has one content definition. The current build generates its canonical
HTML, semantic metadata and links. The same inputs generate a locale-specific
route manifest and data for the Rust view. Both presentations use stable IDs
for pages, sections, controls and cases.

```mermaid
flowchart TD
    R[Canonical route and content] --> W[Web page active]
    W -->|WebGPU requested| P[Capability check]
    P -->|Unsupported| W
    P -->|Candidate| C[Stage site module and visible resources]
    C --> D[Create device and validate first frame]
    C -->|Cancelled or failed| W
    D -->|Rejected or timed out| W
    D -->|Ready| G[oxiview owns visible UI and input]
    G -->|Web selected| W
    G -->|Device lost| L[Bounded recovery]
    L -->|Replacement validated| G
    L -->|Failed| W
    G -->|Open example| E[On-demand demo session]
    E -->|Dismiss| G
```

### Switching contract

- A normal visit starts in Web. Use a compact, accessible **Web / WebGPU**
  selector beside the language and theme controls, including in compact
  navigation. It controls the entire site. Keep each case’s **Run live demo**
  action separate. Never label a link to the existing Luminous demo as the
  WebGPU version of the site.
- A proposed `?render=webgpu` link expresses explicit intent. Retain the
  canonical HTML URL without this parameter. Preserve the choice during
  internal navigation. Do not silently upgrade a fresh visit or probe every
  visitor. Web removes the mode parameter. Use `replaceState` for a mode
  change and normal history entries for navigation. Handle Back, Forward,
  anchors, restoration from the back/forward cache and subdirectory hosting.
- Capture page and case IDs, locale, theme, Reduce Motion, query and filter,
  code tab, focused control and scroll anchor with local offset. Resolve
  anchors after target layout and clamp to the new range. Reconcile edits
  made during loading. Wait for an active composition to finish or be
  cancelled. Preserve committed text only. Do not serialize clipboard content
  or private editor state into URLs.
- When requested, check the secure context, WebAssembly features used by the
  build, `navigator.gpu`, then [request an adapter](https://developer.mozilla.org/en-US/docs/Web/API/GPU/requestAdapter).
  A null result, rejection, fallback adapter, or insufficient limits keeps
  Web active and explains why in the current language. Share the required
  limits and formats with [WebRenderer](../../crates/oxiview-render-wgpu/src/web.rs).
  An early JavaScript check is advisory. Let the actual Rust session acquire
  and validate its device. Avoid creating a disposable test device followed by
  a second real device.
- Mount a single candidate at the actual nonzero viewport and DPR. It must
  neither steal focus nor receive input during warmup. Keep the Web page
  visible. Delay animation until the candidate has submitted the intended
  route, the first submission’s GPU error scopes have resolved, and the
  application can accept input. A successful download, iframe load, adapter
  request, skipped draw or arbitrary animation callback is insufficient.
  This boundary does not measure physical scanout.
- Use a request generation and an abort signal for each attempt. Cancel
  stale navigation, superseded loads and waits on disposal. Keep an explicit
  cancel action during startup. Ignore late successes, release any resulting
  resources, and do not let stale failures replace a newer page. Suspend
  deadlines for an intentionally hidden or zero-sized surface.
- On success, transfer input, focus and visible presentation together.
  Suspend the inactive view’s observers, shortcuts and animation loops.
  A modal demo owns its own session while the site behind it is quiescent.
  On return to Web, close its demo, dispose the GPU session, free bindings,
  release images and remove the canvas, editor and listeners. Preserve a
  host-level keyboard exit and a route back to Web even after a lost device.
- Reuse [session recovery](../../crates/oxiview-app/src/web.rs) on
  [device loss](https://developer.mozilla.org/en-US/docs/Web/API/GPUDevice/lost).
  Limit recovery to one replacement attempt per incident. On failure,
  repeated loss before a stable frame, or timeout, return to the matching
  Web route, clear the pending intent and offer a manual retry. No loop.
- Fix the existing demo fallback as the first runnable test. Today
  [site.js](../../website/src/site.js) checks API presence and uses the Widget
  Gallery title as an error signal. A Luminous adapter failure can leave its
  own error text inside the dialog. Have both demos explicitly signal ready,
  failure and disposal. Validate sender window, origin and request generation.
  Fall back to the case screenshot and local run instructions for the demo,
  independently of which presentation hosts the rest of the page.

### Ordered WASM delivery and trimming

Order work by dependency and user intent. Requests in the same phase may run
in parallel. Use a build revision, relative URL, content hash, byte length,
dependency list and media type for each manifest entry. Reject cycles or
mixed revisions during the build. Avoid downloading a second copy of a
resource already present in the HTTP cache.

| Phase | Trigger | What may load | What stays deferred |
| --- | --- | --- | --- |
| 0 | Normal navigation | Current HTML, CSS, small host, visible assets and current typography | All WASM, adapter requests and demo resources |
| 1 | Explicit WebGPU intent | Small capability check, including the selected build’s SIMD requirements | Site and demo binaries if the client is ineligible |
| 2 | Candidate passes preliminary checks | Minimal site bindings and WASM, current route data, essential font subsets and first-view visuals | Other routes, code samples outside the viewport, gallery originals and both demo modules |
| 3 | First valid frame or a subsequent user action | Visible thumbnails, current-language search index on demand, selected snippet and route data | Unrelated full-size media and unused locales |
| 4 | Open a live demo or original artwork | Exactly the selected demo and its dependencies, or the requested full-resolution image | All other demos and original images |

1. Keep one site renderer and three independently loadable applications
   overall. Plan a website `cdylib` with a minimal feature set. Keep Luminous
   and Widget Gallery outside its dependency graph. Share plain data and
   host services across applications, never Rust heap pointers or GPU handles.
   Split additional executable code only at a measured boundary with an
   explicit message contract. Start with per-route data chunks.
2. The current generated bindings already use
   [streaming instantiation](https://developer.mozilla.org/en-US/docs/WebAssembly/Reference/JavaScript_interface/instantiateStreaming_static)
   when supported. This overlaps transfer and compilation of one module.
   It does not defer the rest of that module. Splitting JavaScript imports
   alone also leaves linked Rust code in the binary.
3. Remove duplicate font embeddings and exclude headless fixtures, optional
   diagnostics, unused examples, development names and unused renderer
   features from the website release. Preserve the diagnostic build for
   tests and debug symbols separately. Evaluate size-optimized codegen,
   LTO and the pinned bindgen CLI’s `--remove-name-section` independently.
   Compare bytes **and** time to interactive, frame time and input latency
   on the same target. Keep a change only when the trade-off is measured.
4. Serve `application/wasm`, Brotli or gzip negotiation, immutable hashed
   assets and a revalidated entry manifest. Test wrong MIME, unavailable
   compression, corrupt or mismatched revisions, interrupted requests and
   warm-cache navigation. Report code, data, custom sections, fonts, images
   and glue separately. Count the total cold journey, including external
   resources. Moving the same bytes to another request saves no bandwidth
   unless they are deferred, reduced, or shared.
5. Proposed initial budgets for the prototype are **zero WASM bytes** before
   opt-in, **at most 4 MiB** of Brotli-compressed site WASM before first input,
   and **at most 1.5 MiB** of additional compressed route data, fonts, script
   and images from selection to readiness on the reference homepage. Include
   all first-frame dependencies even if loaded from another origin. Report
   actual transfer and wait time separately under cold and warm caches.
   Validate these proposed targets in W9 before setting performance baselines.

### External images and fonts

Expose an image source that accepts embedded bytes, a site-relative URL or
an absolute HTTPS URL. Keep HTTP, browser decoding and cancellation in the
browser adapter. The component receives dimensions and state through the
existing reactive image binding. Preserve the
[retained image update](../../crates/oxiview-core/src/ui/image/retained.rs)
path when dimensions are stable. Keep native constructors available.

- Resolve paths against the deployment base. For remote assets require an
  allowed origin, a valid [CORS response](https://developer.mozilla.org/en-US/docs/Web/HTTP/Guides/CORS),
  no ambient credentials, supported image content and byte and pixel limits.
  Distinguish decoded color space and alpha convention before creating a
  straight-sRGB RGBA image. Verify a transparent edge and compare CPU and
  GPU results. Never send an arbitrary remote URL through a proxy by default.
- Publish width, height, aspect ratio, localized alt text and content version
  with thumbnail and detail variants. Reserve geometry before decoding.
  Select a variant by physical display size. Start with visible items,
  then one adjacent viewport. Limit concurrent decoding, coalesce duplicate
  requests and cancel unused work on navigation. Handle out-of-order replies,
  missing or corrupt assets, offline mode and retry without shifting layout.
- Track network cache, CPU pixels and GPU uploads separately. Budget decoded
  images by bytes and use least-recently-used eviction outside the visible
  set. Reuse the renderer’s [standalone texture policy](../adr/0083-isolated-filtered-surfaces.md).
  Its 64 MiB budget does not cover all decoded source images, temporary decode
  buffers or atlas storage. Use reduced variants or tiles for tall pages.
  Recreate visible resources after a device change and release old references.
- Fetch essential Latin and localized CJK subsets independently. Keep the
  original fonts as build inputs with their licenses. Scan each generated
  page, search hints and dynamic status strings. Test both weights and line
  breaks at each breakpoint. Provide additional glyph coverage on demand
  for user-entered text and visible feedback for unavailable glyphs.

### Visual parity and browser semantics

- Use the same Inter and JetBrains Mono inputs. Implement the current responsive
  breakpoints, sticky header, code blocks, drawers and focus rings in Rust.
  The [homepage art](../../website/src/stack.mjs) needs clipped glass faces,
  highlights, patterned fills and masks. Start with separate transparent
  plate assets and draw moving glints, offsets and background traces in
  oxiview. Do not flatten the whole page into a picture. Evaluate path
  clipping, gradient glyphs and backdrop saturation against the reference
  before generalizing those capabilities.
- Bridge URL history, GitHub star fetching with its cached count, X, opening
  a link in a new tab, copying code and tokens, permission denial and IME
  composition. Implement pointer modifiers, keyboard activation, touch
  panning, nested scroll handoff and zoom. Keep browser shortcuts outside
  the active control and respect browser text scaling and Reduce Motion.
- Keep real HTML titles, canonical links, language alternates, landmarks,
  headings, links, code text, image descriptions and status announcements.
  Use the same content model for static output and the
  [retained semantics](../../crates/oxiview-core/src/ui/semantics.rs).
  A [canvas by itself](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/canvas#accessibility)
  supplies pixels. Publish one accessible representation of each control
  with synchronized label, value, state, focus and activation. Suppress the
  inactive tree’s duplicate focus stops and announcements. Keep an editable
  bridge for native IME, and a working Web exit accessible without the GPU.
- Test browser Find, link context menus, selection, copying and reader
  navigation separately. Metadata alone cannot supply those interactions.
  If the host cannot map a native document action to the drawn content,
  provide the canonical Web page at that section and record the difference.
- Preserve the existing scope. The 51 Linear entries include 24 controls,
  seven design references and 20 specialist cases. Add 19 Luminous entries
  and 15 application entries to reach 85. Keep English captions embedded
  in native captures and original artwork. Identify poster frames and
  source excerpts as such.
  The six control shortcuts into Widget Gallery still share one application.
  Porting native panels, OS windows or video playback would be separate work.

## Backend coverage

| Capability | macOS | Headless | Windows / Linux |
| --- | --- | --- | --- |
| Web default and recovery | Test the same static pages in a desktop browser | Exercise routes with WASM blocked and GPU disabled | Same Web output independently of native ports |
| WebGPU website | Test the hardware adapter, DPR changes and real IME | Run hardware and negative capability probes separately | Apply the same runtime checks, with manual coverage reported per device |
| Existing native examples | Retain their desktop entry points | Use existing offline captures and replays | Follow each example’s native availability |
| CPU and WebGL in-browser presentation | Out of scope | CPU stays an offline reference | Out of scope |

## Verification

### Current evidence

Local export from `06b0560` on 2026-12-29. Offline compression used Node
Brotli quality 9 and gzip level 9. The local preview server sent uncompressed
WASM. These estimates are for the two existing demos. The website module
has yet to be built. The name payload excludes the five bytes that encode
the custom section label.

| Module | Raw bytes | Brotli estimate | gzip estimate | Code payload | Data payload | Name payload |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Widget Gallery | 12,910,889 | 4,345,552 | 5,104,409 | 6,555,222 | 4,576,865 | 1,739,832 |
| Luminous Precision | 21,298,642 | 8,898,215 | 10,108,994 | 7,446,551 | 11,712,185 | 2,097,347 |

- Matching the original font and PNG bytes in Luminous found 5,487,796
  font bytes, including two identical 2,049,096-byte Noto Sans payloads,
  and 1,610,860 bytes of gallery art. Together these occupy 7,098,656 bytes
  of the raw module. Externalize the gallery originals first and load only
  the requested screen. Audit the [browser font setup](../../examples/luminous-precision/src/web.rs)
  and [shared host](../../examples/luminous-precision/src/app.rs) together.
- The 85 case WebPs occupy 5,242,790 bytes. Summing width × height × 4 for
  those images gives 857,502,560 bytes of RGBA8 if all were decoded together,
  before GPU uploads. The separate mountain background brings the total
  to 870,462,560 bytes. These figures describe a worst-case source-pixel
  allocation. Measure runtime memory separately.
- The 90 Chinese pages contained 689 distinct basic Han characters in their
  generated text. The four existing Luminous font maps lacked 190. Regenerate
  coverage from the website content, including the docs and code tabs.
- In the local negative test, Chrome exposed `navigator.gpu` but found no
  adapter. The Web docs still had seven headings and 43 links. Luminous failed
  before mounting. This is a mandatory regression case for the switch.

### Checks

Start with the existing window-free commands from the repository root.

```sh
npm --prefix website run build
npm --prefix website test
node website/scripts/measure.mjs
cargo xtask verify
```

The [size report](../../website/scripts/measure.mjs) reads the export
without network access. It counts byte-for-byte copies of the known fonts
and original PNGs, including repeated copies. Compressed or transformed
assets need separate manifest accounting.

The website build and test currently verify the two demos and both language
trees. Add a separate site harness in W8. Keep the existing
[Widget Gallery evidence validator](../../xtask/src/web/evidence.rs) scoped to
its own fixture. Also build and test the static-only output in isolation.

| Exercise | Required evidence before rollout |
| --- | --- |
| No acceleration | No WASM on a normal visit. Test insecure context, missing API, null or unsuitable adapter, device rejection, missing feature, shader error, late validation failure and blocked module. Web stays navigable and never becomes blank. |
| Switching | Twenty round trips, including cancellation, delayed completion, rapid reselection, search, locale and route changes, zero-size resume and tab restoration. One input owner and no leftover sessions, frame callbacks or editor elements after return to Web. |
| Visual comparison | All routes, both locales and both themes. Compare matched motion phases on representative desktop and phone widths, including 320, 390, 768, 1024 and 1440 CSS pixels at DPR 1 and 2. Check wrapping, geometry, clipping, animation and focus visually and by image diff. |
| Assets | Record per-phase request logs, cold and warm transfer, first usable frame and first input. Inspect peak decoded bytes and GPU residency over repeated full catalog scrolls. Unused full-size images and unselected demos must have zero requests. |
| Interaction | Measure input and scroll at the observed refresh interval T. Target p95 input-to-submission ≤ 2T, p95 paint-to-submit ≤ T, no blank frames and no site submissions during 30 seconds of settled idle with motion disabled. Exercise resize, real device loss and failed recovery. |
| Document access | Check titles, alternate URLs, headings, landmark order, focus transfer, accessible names, native link actions, clipboard denial, search, IME, touch and keyboard navigation. Verify the Web recovery link with the graphics device unavailable. |

Report foreground screen-reader, IME, mobile touch and display tests separately.
Opening visible measurement windows requires advance duration and owner
readiness. Changes to snapshots or benchmark baselines require separate
approval. No new baseline or acceptance result is implied by the estimates.

## Acceptance record
