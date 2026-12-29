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
- The original failure case concerned demo fallback. At the starting commit,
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

### Starting point at 06b0560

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

The website build and test verify the site, both demos and both language
trees. The browser suite runs independently. Keep the existing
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

### Shipped scope · 2026-12-29

The Web page is the default. A visitor can explicitly select the site renderer
in the header or follow a `?render=webgpu` link. WebGPU is opt-in, including
on supported hardware. A new Web visit needs no adapter, binary or live demo.
The [review commands](../../website/README.md#local-review) recreate the
paired captures, the offline comparison viewer and JSON measurements.

| Step | Result |
| --- | --- |
| W8 | The shared host defers presentation until a real first submission clears validation. Both demo launchers use scoped messages and an independent screenshot fallback. |
| W9 | The site, Widget Gallery and Luminous Precision are separate applications. The resource graph checks the release, dependency order and phase before loading the site. The demo documents request their own application on launch. |
| W10 | The image loader validates origin, format, dimensions and hash, bounds simultaneous decoding, and retires stale requests. The site uses a 32 MiB decoded cache. Device diagnostics report atlas and standalone residency separately. |
| W11 | Rust draws the responsive shell, home page, animated plates, spotlight previews and search. The browser supplies the URL, accessibility tree, input method client, native scroll extent and clipboard. |
| W12 | The same Rust scene now renders the docs, design tools, component and example indexes and all 85 case routes. Internal same-language navigation replaces the semantic content and reuses the GPU session. |
| W13 | The local harness exercises a nested deployment, compares fixed-time Web and WebGPU renders, tracks actual submitted offsets and checks failure, replacement, cleanup and idle behavior. |

### Initial W13 export sizes

Measured with `node website/scripts/measure.mjs` on the live export.
Amounts below are bytes. The final column is the original module's raw
length before the independent size profile and external resources.

| Application | Raw | Brotli 9 | gzip 9 | Code | Data | Original raw |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Site | 7,560,308 | 3,407,134 | 3,741,431 | 3,197,362 | 4,325,825 | N/A |
| Widget Gallery | 9,280,170 | 3,847,942 | 4,306,170 | 4,849,639 | 4,387,505 | 12,910,889 |
| Luminous Precision | 10,120,502 | 4,117,371 | 4,637,327 | 5,612,951 | 4,459,681 | 21,298,642 |

None contains a name section or a verbatim copy of the original font or
gallery PNG inputs used by the size scan. The WebGPU font subsets occupy
138,800 bytes for Sans, 75,364 for Mono and 547,580 for CJK. English needs
CJK only when requested by an edit. The coverage scan checked 854 printable
characters and weights 400, 500, 600 and 700. Characters outside those fonts
can use system fallback in Web. The preview server served the same site
module with identity, gzip and Brotli encodings and the correct WASM MIME.

### Local checks

The test host ran Chrome headless on macOS with a private profile and mock
keychain. All browser tests ran serially. No foreground acceptance, baseline
update or physical scanout measurement was performed.

- Static and live outputs each passed link, locale, search, source, icon and
  case checks for 180 HTML pages. All 19 Luminous case links specify their
  own launch destination. Native-only applications keep their captures.
- The unavailable-hardware probe checked a normal visit, a rejected deep link,
  eight switch failures and both demo fallbacks. The separate fault replay
  covered interruption, mismatched revision, wrong MIME, corrupt binary,
  rejected device, shader failure, late validation failure, cancellation
  and superseded completion.
- The lifecycle probe exercised 20 actual round trips, anchor retention,
  zero-sized startup, deferred composition, search, code tabs, same-document
  history, touch emulation, DPR changes, both live demo handshakes, a quiet
  background site, device destruction, successful replacement, failed
  replacement, locale, theme and the keyboard return to Web.
- Seven image unit checks covered URL policy, limits, variant selection,
  coalescing, cancellation, retry and eviction. A real decoder preserved a
  red pixel at alpha 128 and a transparent neighbor, and delivered a
  1,293 × 3,241 WebP variant without exceeding the pixel limit.
- The separate Widget Gallery `cargo xtask web verify` probe passed 20
  checks including its existing recovery and performance checks. It uses
  a separate diagnostic build. The website release omits those fixtures.
- The style runner now includes `website/runtime` in the default worklist
  and accepts `cargo xtask style -p oxiview-site`.

### Initial W13 visual review

All 90 GPU routes submitted valid frames in each language and theme
(360 combinations). The comparison viewer includes 40 matched pairs, with
both DPR 1 and 2 at widths 320, 390, 768, 1024 and 1440. It shows the Web
image, GPU image and unaligned absolute difference. The median mean absolute
error per 8-bit channel was 7.38, with a range of 3.81 to 13.79. The narrow
English Luminous detail page originally wrapped the heading and actions
onto extra lines. Adjusting the font fit and compact action padding reduced
its mean error from 57.28 to 9.35. A native layout test covers that case.

The renderings still differ. The active mode and compact switch label
necessarily change. Chrome and oxiview also differ in glyph rasterization,
CJK shaping, line breaks and the edge treatment of light fields and shadows.
The visual checks use a fixed animation time and representative image pairs.
They cover route and theme availability without claiming pixel equality on
every page or validating the motion on a physical display.

### Browser boundaries

The semantic document remains the browser entry point. A route request
contains the markup for that page, including both code tabs when present.
The Rust projection sends the selected snippet. Source downloads, the search
index and demo applications remain separate. The release does not split a
single linked program into executable fragments.

Use Web for native selection, browser link context menus and reader
workflows. The standard Find shortcut restores the Web document at the
current section. Ctrl or Command clicks and middle clicks can open a link
from the GPU view. The page keeps the original copy buttons and a manual
copy prompt for permission denial. Foreground clipboard permission UI,
screen readers, real IME composition, physical touch devices, other operating
systems and display refresh remain manual checks. No macOS keychain setting
is required by the application.

### Initial W13 load and interaction results

Headless Chrome 159 served from loopback under `/oxiview/` at 1440 × 900,
DPR 1. Cold runs cleared the HTTP cache within one browser process. A cache
prime preceded three warm loads. The medians below come from the gesture
replay and include a normal Web navigation before opt-in tests. Local
network transfer and a pre-existing GPU process limit comparisons to other
machines. The module initialization interval includes binding setup. First
submission and readiness are relative to navigation start.

| Metric | Five cold loads | Three warm loads |
| --- | ---: | ---: |
| Web first contentful paint | 72 ms | 76 ms |
| Site module initialization | 11.5 ms | 11.7 ms |
| Device creation | 8.4 ms | 6.2 ms |
| First site submission | 203.5 ms | 200.7 ms |
| Validated site ready | 408.2 ms | 412.9 ms |
| Site WASM on the wire | 3,407,462 B | 0 B |
| Other bytes during activation | 586,491 B | 1,055 B |
| Whole navigation on the wire | 4,638,052 B | 3,646 B |

Both size budgets passed. Warm caching saved network bytes on this host.
First-frame validation and visible resources still contributed about 200 ms
after the first submission. The normal Web page requested zero WASM. The
site requested one module, no inactive CJK subset, demos, source files or
full-size gallery originals. The hosted applications were exercised separately.

The catalog used an observed median frame interval of 16.7 ms. Both input
paths traverse the full catalog five times and record the actual offset in
each submitted Rust frame. The harness matches an event only when the
submission has reached its requested offset. Each p95 is independent.

| Input path | Events | Browser delivery p95 | Listener to submit p95 | Event to submit p95 | Paint to submit p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Continuous browser gesture | 250 | 20.0 ms | 8.3 ms | 27.2 ms | 8.2 ms |
| Individually dispatched wheel events | 240 | 31.4 ms | 8.5 ms | 38.0 ms | 8.3 ms |

The continuous gesture passed both timing targets. The discrete event run
**missed the 33.4 ms end-to-end target** and returns a failing result. The
first version measured 74.4 ms at p95 on the same input path. Updating the
browser offset in the wheel handler and retaining fractional deltas removed
a deferred scroll round trip. The final discrete replay spent 31.4 ms at p95
before the page listener ran. Replacing this metric with listener-only
latency would hide the remaining delay. Further diagnosis needs foreground
input tracing on the target display.

Both replays matched every input, with no observed submission gaps longer
than 1.5 refresh intervals during motion. In each run a separate 30-second
settled interval with Reduce Motion had zero frames and zero submissions.
The next wheel woke the page. Peak cached decoded pixels occupied 19,160,000
bytes. Peak GPU image textures occupied 37,972,608 bytes, including the
8,388,608-byte atlas. This excludes swapchains, temporary render targets,
browser decode buffers and other GPU resources. No baseline was recorded.

### Visual and interaction follow-up · 2026-12-29

The next pass used the same 40 Web references, animation time, language
pairs, themes and screen matrix. Rust now shapes type using Inter’s optical
size axis, follows the Web line metrics and button geometry, and accounts
for linear-light blending on pale glyph edges and transparent artwork.
The font retains its optical sizes from 14 to 32 rather than relying on
one set of glyph outlines at all sizes. The site opts into the shaping
setting. Other text clients keep their previous default.

| Measure | Initial W13 | Follow-up |
| --- | ---: | ---: |
| Mean of the 40 per-image RGB errors, 8-bit channels | 7.91 | 2.77 |
| Median per-image error | 7.38 | 2.44 |
| Maximum per-image error | 13.79 | 6.06 |
| Mean fraction of pixels with any channel above 16 error | 9.68% | 3.79% |

All 40 comparisons improved against the original Web PNGs. The latest
matched pairs give the same aggregate error to two decimal places. The
360-route replay passed. Differences remain in CJK contours and wrapping,
antialiasing, glows, and the active Web or WebGPU label. The site binary is
7,626,974 bytes raw and 3,429,495 bytes with Brotli 9. The variable Sans
subset is 181,940 bytes. The earlier performance results describe the
initial W13 export.

The [interaction probe](../../website/scripts/browser/interaction.mjs)
checks the new glass search panel in both themes and modes, moving between
groups with the keyboard, returning to the top after filtering, and settling
the pointer light. It uses the original layout's character clusters for
selection, including reverse drags, soft wraps, code line breaks, Chinese
word boundaries and native search input offsets. It checks the browser copy
event with an isolated data transfer. The system clipboard is untouched.
The selected page text is plain text. The browser's native document selection
and link context menus are still available through Web mode. The test
outputs use fixed animation time for comparisons. Live motion and physical
input remain subject to the foreground checks above.
