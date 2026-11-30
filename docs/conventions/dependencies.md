# Dependency management

## M6 Markdown preview

These exact workspace pins are inherited only by `markdown-editor-oxi`. The
example translates parser events, diagram pixels, and math boxes into owned
preview data before returning results to the window thread.

| Dependency | Assessment and enabled capabilities |
| --- | --- |
| `pulldown-cmark =0.13.6` | MIT, Rust 1.71.1. Offset events provide CommonMark syntax and GFM tasks, tables and strikethrough, plus inline and display math delimiters. Default features are disabled, including the HTML emitter. [Release](https://docs.rs/crate/pulldown-cmark/0.13.6) |
| `fermaid =0.5.1` | MIT OR Apache-2.0 OR BSD-3-Clause OR 0BSD, Rust 1.85. The example enables the renderer's diagram families, including flowcharts, sequence, state, class and ER. The additional parsers introduce no runtime dependencies. Fermaid accepts native text measurements for its labels, bounds diagram work, and includes line and column in syntax errors. [Release](https://docs.rs/crate/fermaid/0.5.1) |
| `resvg =0.50.0` | Apache-2.0 OR MIT, Rust 1.85. Enables `text` and `system-fonts`. The example rasterizes the engine's intermediate SVG in-process to a bounded straight-sRGB image. It supplies the same preferred font used for measuring the labels. SVG image resolution is disabled. [Release](https://docs.rs/crate/resvg/0.50.0) |
| `ratex-parser`, `ratex-layout`, `ratex-types`, `ratex-katex-fonts` at `=0.1.16` | MIT. The parser and layout crate run with default features disabled. RaTeX provides a validated display list with glyph baselines, paths, and rules in logical em coordinates. The example translates it to Scene primitives and uses the existing `skrifa =0.49.0` pin to resolve glyph IDs in the bundled KaTeX faces. [RaTeX source](https://github.com/erweixin/RaTeX) · [Layout release](https://docs.rs/crate/ratex-layout/0.1.16) |
| `image =0.25.10` | MIT OR Apache-2.0, Rust 1.88. Defaults are disabled. Decodes local PNG, JPEG, GIF and WebP into static RGBA images. The standard library provides file reads and the workspace PNG crate provides only PNG decoding. [Release](https://docs.rs/crate/image/0.25.10) |
| `unicode-bidi =0.3.18`, `unicode-linebreak =0.1.5` | MIT OR Apache-2.0 and Apache-2.0, respectively. The former is shared with resvg's text graph. They resolve visual order and wrap points for paragraphs containing inline graphics. The text system shapes the associated text fragments. [Bidi release](https://docs.rs/crate/unicode-bidi/0.3.18) · [Line break release](https://docs.rs/crate/unicode-linebreak/0.1.5) |

The selected graph uses native Rust code. Resvg adds usvg, Fontdb, Tiny Skia
and their parsing and geometry dependencies. Resvg shares the workspace
HarfRust and Skrifa versions. RaTeX adds its metric tables and lexer, plus
perfect-hash tables and their macros. The image crate adds its format
decoders and color management. The diagram adapter loads the existing
licensed Noto Sans fixtures first and uses installed fonts for fallback.
[Noto Sans fixture licenses](../../crates/oxiview-text/tests/fonts/README.md)

Resvg's font database and RaTeX retain duplicate `roxmltree`,
`phf_shared`, and `thiserror` versions alongside the existing workspace
versions. The local cargo-deny check reports those as warnings. Its
license, cached advisory, source and ban checks passed on the selected graph.

The RaTeX font package embeds the KaTeX TrueType faces and ships their SIL
Open Font License 1.1. The published KaTeX Main Regular file has SHA-256
`d0332f52868370fd83ae7fa46470f90c8f2eab2fcf12bc4f88080b340c95a830`.
[Bundled font license](https://docs.rs/crate/ratex-katex-fonts/0.1.16/source/fonts/OFL.txt)

The first prototype built the Mermaid-RS fork `document-graphics-mermaid
0.2.1` and LaTeX-Rust 2.1.1 on Rust 1.97. Cargo-deny rejected its graph
because `ttf-parser` and `rustybuzz` are unmaintained. LaTeX-Rust 3.0.3
requires Rust 1.99. Fermaid and RaTeX provide the required layouts with the
workspace's supported font stack. [TTF Parser advisory](https://rustsec.org/advisories/RUSTSEC-2026-0192.html)
· [Rustybuzz advisory](https://rustsec.org/advisories/RUSTSEC-2026-0206.html)
· [LaTeX-Rust 3.0.3 manifest](https://docs.rs/crate/latex-rust/3.0.3/source/Cargo.toml)

## M5 development theme files

The styling port uses the existing `toml` workspace dependency to parse
versioned theme files into owned typed declarations. The app composition root
pins `notify =8.2.2` for native file notifications. It watches the parent
directory so an editor can replace the theme file by renaming a sibling file.
The standard library supplies file I/O but has no file notification API.

Notify 8.2.2 builds with Rust 1.88 and has a scoped CC0-1.0 license exception
in `deny.toml`. It uses FSEvents on macOS, inotify on Linux and
`ReadDirectoryChangesW` on Windows through Rust system bindings. The default
features are disabled and macOS FSEvents is selected explicitly. The workspace
reuses `libc`, `log`, `walkdir`, and the Core Foundation bindings. The app
adds nine watcher packages across Cargo targets. The unpacked Notify release
is approximately 324 KiB. The app exposes owned errors and theme values. The
optional file source starts its worker when requested by an application. Local
dependency checks review the resolved platform bindings, licenses and advisories.

[Notify release](https://docs.rs/crate/notify/8.2.2) ·
[Notify platform support](https://docs.rs/crate/notify/8.2.2/source/README.md)

## M4 Vello GPU adapter

The GPU adapter pins `vello_gpu =0.4.0` with native `wgpu`, text, image sampling,
and sweep gradients enabled. This is the Vello Sparse Strips renderer. It
preprocesses paths on the CPU and rasterizes and composites on the GPU. Its
published manifest requires wgpu 30 and glifo 0.5.0, and the lockfile resolves
the existing wgpu 30.0.2 and Metal backend. Vello's texture bindings sample
the adapter's persistent atlas and standalone images directly. The shader
crate builds WGSL with WESL and Naga in Rust. Defaults are disabled to avoid
adding other backend features.

The adapter uses existing `glifo =0.5.0` and `skrifa =0.49.0` graph versions
to translate COLR paints and outline glyphs. It uses `guillotiere =0.7.0`
for reclaiming atlas rectangles and `half =2.7.1` to upload linear
premultiplied RGBA16F texels. Both were already resolved in the workspace.
The standard library and existing adapter lack an atlas allocator, half
conversion on stable Rust, and a general vector GPU renderer. All of
these APIs remain internal to the rendering adapters. The selected
dependencies offer a compatible MIT or Apache-2.0 license and require
no new native runtime libraries. The published versions build on Rust
1.97. Dependency licenses, advisories, and duplicate versions are checked
with `cargo xtask deps`.

[Vello GPU release](https://docs.rs/crate/vello_gpu/0.4.0) ·
[Vello GPU shader release](https://docs.rs/crate/vello_gpu_shaders/0.4.0) ·
[Glifo release](https://docs.rs/crate/glifo/0.5.0)

## M4 static font text (2026-11-17)

The text port pins `parley =0.13.0` and `swash =0.2.10`, implementing the
previously selected Rust shaping/rasterization direction in ADR-0010. Both
offer MIT or Apache-2.0 license branches accepted by this workspace.
[Parley release metadata](https://docs.rs/crate/parley/0.13.0) records the
2026-11-12 release and Rust 1.88 minimum; its recent 0.11/0.12/0.13 releases
and the [maintained upstream repository](https://github.com/linebender/parley)
establish current development activity.
[Swash metadata](https://docs.rs/crate/swash/0.2.10) records the 2026-07-17
release and the [upstream scaling implementation](https://github.com/dfrg/swash)
supplies hinting and grayscale/color glyph rasterization. The selected build
compiles on this workspace's Rust 1.97 toolchain. The packages are approximately
597 kB and 1.3 MB of source respectively, before transitive dependencies.

Parley disables defaults and explicitly enables `system` and `complex-scripts`;
the latter enables the ICU-backed complex-script/segmentation path used by the
Unicode tests. Fontique 0.13.0 discovers and resolves fonts, HarfRust 0.15.0
shapes glyphs, and Parley supplies line breaking, bidi ordering, and metrics.
Swash enables only `std`, `scale`, and `render`. Shaping, paragraph layout, and
glyph rasterization operate on font bytes in Rust. Fontique's system discovery
uses platform bindings: CoreText for font discovery on macOS, and Fontconfig
bindings/system availability on Linux. The implementation does not ask CoreText
to shape or lay out text. No font server, browser, or external rendering process
is introduced.

The workspace pins `fontique =0.13.0` with default features disabled.
`oxiview-text` inherits it directly only on `target_os = "linux"` and
enables `fontconfig-dlopen`. Linux font discovery loads `libfontconfig` at
runtime and falls back to pure-Rust `fonts.conf` parsing when the library is
unavailable. Cross-target Clippy checks and minimal Linux builds can compile
font discovery without host `pkg-config` or a Linux C sysroot.
[ADR-0058](../adr/0058-local-cross-target-gates-and-parallel-verification.md)

The initial resolution added 39 packages across all targets, including the
ICU data crates, Fontique/Parley/HarfRust, Swash/Zeno/Yazi, and platform font
discovery support. Parley reuses existing Peniko/resource-handle dependencies.
Swash currently needs Skrifa 0.44/read-fonts 0.41 while the existing graph uses
Skrifa 0.49/read-fonts 0.46; these duplicate versions are retained deliberately
instead of an unreviewed patch or rasterizer substitution. The standard library
and existing workspace provided neither shaping/fallback nor glyph masks.
All direct text dependencies stay in `oxiview-text`; public text/layout/image
APIs expose only framework-owned or standard-library types. Advisory and full
license validation remain the normal integrated `cargo xtask deps` gate.

`PixelSize` and immutable `RgbaImage` now belong to `oxiview-base`, shared by
the text and Scene contexts; Scene reexports preserve existing renderer imports.
Raw RGBA validation uses the foundation's owned `Error::InvalidImage`. Text
returns owned positioned `GlyphImage { rect, image }` records, and core converts
them into Scene primitives. This preserves the existing text-to-base dependency
boundary without a text-to-Scene dependency or duplicate pixel storage.
The Scene image primitive references that shared straight-sRGB RGBA8 data. Both renderers
convert/filter premultiplied pixels; the GPU interpreter samples a deduplicated
command-buffer image atlas and composites text with existing clips and opacity.
It does not CPU-rasterize the whole frame. The glyph cache is bounded and DPI
aware. Large-text vector glyphs, full COLRv1 painting, and a Vello GPU backend
migration are not claimed by this initial text implementation.

Unmodified Noto Sans and Noto Sans Arabic test fonts are vendored under SIL OFL
1.1 with their license texts, pinned source URLs, and SHA-256 hashes in the
[font fixture manifest](../../crates/oxiview-text/tests/fonts/README.md). They
are test assets, not Cargo dependencies; their redistribution terms are carried
with the files. Tests can register them without system font discovery, a display
session, or network access. No snapshot baseline was accepted as part of adding
these fixtures.

## M3 view macros

M3+1 editor tooling shares the existing parser pins through `oxiview-syntax`.
Source analysis uses proc-macro2 span locations and syn's visitor to retain
original byte ranges. The native server uses `lsp-server =0.10.0` from
rust-analyzer for LSP framing, requests and errors, and `url =2.5.9` for
platform file paths and escaped file URIs. Both are pure Rust and offer MIT
or Apache-2.0. Rust's standard library supplies neither protocol. The
unpacked sources inspected locally were approximately 100 KiB and 616 KiB.
The lockfile adds eight packages including the channels and URL/IDNA
adapters. These dependencies belong only to the editor binary. Workspace
verification checks their licenses and current advisories.
The November 2026 `url` patch addresses the vulnerable origin calculation
in 2.5.8. [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2026-0592.html)
[rust-analyzer LSP transport](https://github.com/rust-lang/rust-analyzer/tree/master/lib/lsp-server) · [rust-url](https://github.com/servo/rust-url)

`oxiview-macros` uses the workspace pins for `syn =2.0.119`,
`quote =1.0.47` and `proc-macro2 =1.0.107`. All three versions were already
present in the M1 lockfile. They run at compile time to parse Rust expressions
and emit Builder calls and props Builders. Applications using handwritten
Builders can depend directly on core. [Component API](../adr/0006-builder-api-and-function-components.md)

## M2 layout adapter (2026-11-17)

`taffy =0.15.1` implements the previously selected layout backend in ADR-0009.
It is pure Rust, licensed MIT, and declares Rust 1.71 as its minimum version;
the selected build is checked with this workspace's Rust 1.97 toolchain.
[Release metadata](https://docs.rs/crate/taffy/0.15.1) records the 2026-10-25
release, following several 2026 releases, and the
[upstream release history](https://github.com/DioxusLabs/taffy/releases)
documents continued fixes to layout and positioning. Advisory status is checked
by the existing local `cargo xtask deps` gate rather than inferred from release
activity.

Enable only `std`, `flexbox`, `grid`, `block_layout`, and `content_size` with
default features disabled. The selected normal dependency graph adds Taffy
itself and reuses the already resolved `smallvec 1.16.5`; it does not add native
build tools, a parser, a second slotmap, or a duplicate geometry dependency.
The source package is approximately 1.4 MB according to release metadata.
The standard library and existing workspace crates do not provide Flex/Grid/
Block algorithms. The dependency remains confined to `oxiview-layout` behind
owned style inputs, geometry, errors, and traversal/measurement interfaces.
The adapter borrows the core tree and disables `taffy_tree`; it maintains no
second authoritative parent/child topology. Parsing, float layout, calc values,
balanced flex lines, and detailed grid diagnostics are disabled.

The first preview used Taffy's cache only within each compute pass. The adapter
now retains private per-node caches across successful passes, keyed by owned
layout inputs, parent/ordered-child identities, and measurement revisions.
Changes invalidate their ancestors; reparenting and display/positioning changes
conservatively invalidate affected descendants. Private stable Taffy IDs keep
cached out-of-flow candidates valid when traversal indices change. No second
authoritative topology is introduced. Failure preserves previous geometry and
caches. Core continues to skip clean and paint-only layout passes. Numerical
fresh-versus-cached tests and per-branch measurement counters cover the supported
cases; full benchmark and milestone acceptance remain separate.

The preview supports 64 node levels including the root. A 256-level Block
fixture overflowed the default Rust test-thread stack; lowering the bound to
64 passed fixed-size deep-tree fixtures for Flex, Grid, and Block without
increasing thread stack sizes. Structural validation and the adapter reject
excessive depth before mutation or Taffy traversal. This is a measured preview
bound, not a claim of arbitrary-depth layout support.

## Adding and upgrading dependencies

Record the following assessments before adding a dependency. Recheck when an upgrade changes sources, licenses, or the dependency tree:

- A selectable license branch is allowed by the root [deny.toml](../../deny.toml) and compatible with MIT / Apache-2.0 distribution. Do not duplicate the allowlist here.
- Active maintenance: inspect recent releases, commits, issue responses, and security advisories rather than download counts alone.
- Whether it is pure Rust; for non-Rust parts, assess build tools, system libraries, target support, and distribution cost. Prefer pure Rust without treating system bindings as violations.
- Whether the added transitive dependencies, duplicate versions, compilation time, and source footprint are worthwhile.
- Whether the workspace or standard library already provides equivalent functionality that can be reused.
- Whether it can be encapsulated within its owning context without exposing third-party types in public APIs.

Define versions only in `[workspace.dependencies]` in the root [Cargo.toml](../../Cargo.toml). Crates inherit them with `xxx.workspace = true` in dependencies / dev-dependencies / build-dependencies as appropriate; do not repeat versions. Foundation libraries follow [ADR-0022](../adr/0022-foundation-libraries.md).

Register restricted external dependencies with `packages` and `allow` in [layers.toml](../../xtask/layers.toml) `[[external]]` entries. Package names support exact matching and trailing `*`. Checks cover direct consumers declared by the workspace across normal / build / dev, optional, and target-specific dependencies, resolving renames by real package name. They do not restrict transitive consumers inside third-party libraries. Type-level anti-corruption layers still require code review; see [architecture](../architecture.md).

Run `cargo xtask deps` to review direction, licenses, advisories, duplicate versions, and sources. Duplicate versions currently produce warnings rather than a blanket ban. Pass `cargo xtask verify` again before committing. Advisory refresh failure is an environment error; do not present old results as success.

## Upstream patch queue

Use version-controlled local paths in the root `[patch.crates-io]` table
and register each package and path in `[[patches]]`. Record the published
version, archive SHA-256, license files, checksum manifest, and sorted list of
added or changed files. `cargo xtask deps` checks both registrations, verifies
license presence and file digests, and rejects unlisted files and symlinks.
[Workspace manifest](../../Cargo.toml) · [Dependency rules](../../xtask/layers.toml)

| Crate | Reason | Upstream issue / PR | Removal condition |
| --- | --- | --- | --- |
| `vello_cpu 0.4.0` | Decode straight sRGB images before filtering, retain linear float precision through compositing, and encode straight sRGB on output. The published RGBA8 interface loses low-coverage colors when quantized before conversion. | [Upstream pixel-format interface discussion](https://github.com/linebender/vello/issues/2010) and [pinned upstream renderer](https://github.com/linebender/vello/blob/b7e8f523b45c07a5edb806bb7241ef5afe34a882/vello_cpu/src/render.rs). The upstream issue concerns BGRA8. The linear transfer extension is maintained locally. | Remove when a release exposes equivalent sampling and float-to-straight-sRGB output and passes the analytic, snapshot and Snake parity tests. |

The local Vello CPU source starts from the published 0.4.0 archive with SHA-256
`5d6b3db720c5d3aa8783cb1c042d8a77142df70bd0f742dc9005f6d6efe33ebf`.
The checksum manifest covers 36 byte-identical upstream files, including both
licenses. The vendor copy excludes eight archive files consisting of package
metadata, the changelog, the upstream lockfile, and four examples.
[Vendored crate](../../vendor/vello_cpu) · [Checksum manifest](../../vendor/vello_cpu/.upstream-checksums.toml)

| File under `vendor/vello_cpu` | Local change |
| --- | --- |
| `Cargo.toml` | Disables publishing and removes target declarations for the omitted upstream examples. |
| `src/dispatch/mod.rs` | Adds the optional linear image resources to the rasterizer dispatch interface. |
| `src/dispatch/multi_threaded.rs` | Passes the resources and straight-sRGB output flag to the parallel fine rasterizer. |
| `src/dispatch/single_threaded.rs` | Passes linear image resources through single-threaded rendering and selects straight-sRGB packing for the final strips. |
| `src/fine/common/image.rs` | Samples linear tiles and decodes and premultiplies straight-sRGB texels before filtering. |
| `src/fine/mod.rs` | Selects the linear image sampler and packs composited strips as straight-sRGB RGBA8. |
| `src/lib.rs` | Registers the linear module and exports `LinearImages`. |
| `src/linear.rs` (added) | Defines `LinearImages::insert_srgb`, `LinearImages::insert_tile`, and the `pack_srgb` conversion. |
| `src/render.rs` | Adds the `RenderContext::render_linear` entry point for float compositing and straight-sRGB output. |

### Upstream upgrade and patch removal checklist

1. Check whether the new `vello_cpu` release supports straight-sRGB image
   decoding before bilinear filtering and packing linear-float strips to
   straight sRGB.
2. If upstream provides both, delete `vendor/vello_cpu`, the root
   `[patch.crates-io]` override, and the matching `[[patches]]` entry.
3. If the local extension is still required, unpack the published `.crate`
   archive and record its SHA-256. Replay only the files in `modified`, regenerate
   `.upstream-checksums.toml` from the untouched archive files retained in the
   vendor tree, and retain `LICENSE-APACHE` and `LICENSE-MIT`.
4. Run the analytic linear-blending tests in `oxiview-render-cpu`, the full
   pixel snapshot suite against the existing baselines, the CPU/GPU comparison
   tests, and `cargo xtask verify`. Wait for explicit confirmation before
   accepting any snapshot changes.
   [CPU composition tests](../../crates/oxiview-render-cpu/src/tests.rs) · [Snapshot conventions](testing-snapshots.md)

## When to write an ADR

For costly choices that lock in public interfaces, data formats, runtimes, platform bindings, or extensive implementation, apply the [three Git convention criteria](git-workflow.md). An ADR is required when the decision is hard to reverse, surprising without context, and involves real trade-offs. A routine local tooling dependency does not need an ADR merely because it is new; a complete review record is still required.

## Shared foundation dependencies (M0 S1)

The following exact pins implement ADR-0022. They are the current published
versions reviewed for S1; exact pins keep geometry and color behavior stable
until an explicit dependency review. All three are pure Rust with no native
build tools or system-library distribution requirements, and offer an
MIT license branch compatible with the workspace policy.

| Dependency | Assessment and scope |
| --- | --- |
| `kurbo =0.13.1` | MIT OR Apache-2.0. [Release metadata](https://docs.rs/crate/kurbo/0.13.1) and [upstream commits](https://github.com/linebender/kurbo/commits/main/) show continued Linebender maintenance, including numerical test improvements and Rust toolchain updates in 2026. The selected default features add `arrayvec`, `smallvec`, and `polycool`; no native code or duplicate geometry version is required. Neither std nor the existing workspace provides affine and geometry primitives. Private wrappers in `oxiview-base` prevent upstream types from entering public signatures. |
| `peniko =0.6.1` | MIT OR Apache-2.0. [Release metadata](https://docs.rs/crate/peniko/0.6.1) and the [upstream project](https://github.com/linebender/peniko) show ongoing Linebender graphics maintenance. Its selected graph reuses `kurbo` and `smallvec`, adding `color` and `linebender_resource_handle`. S1 uses its re-exported typed color representation and conversions; std and the existing workspace have no equivalent color-space implementation. Color storage stays private, and no brush or renderer API is introduced. |
| `tracing =0.1.44` | MIT. [Release metadata](https://docs.rs/crate/tracing/0.1.44) and the [upstream project](https://github.com/tokio-rs/tracing) establish the maintained Tokio tracing ecosystem. Only `std` is enabled; attributes and log bridging are disabled. The selected graph adds `tracing-core`, `once_cell`, and `pin-project-lite`, without another proc-macro dependency. Existing workspace dependencies provide no tracing dispatcher. The helper accepts an explicitly supplied subscriber and owns its thread-local guard, avoiding a new subscriber implementation or dependency. |

`cargo tree -p oxiview-base` shows eight new transitive runtime packages shared
across these dependencies and no duplicate versions in this crate's graph.
`thiserror` reuses the existing workspace definition. The lockfile also records
optional resolution dependencies (`euclid`, `num-traits`, and `autocfg`) that are
not compiled by the selected feature graph. The small pure Rust graph is
appropriate for shared geometry, color conversion, and observability; it adds
no renderer or platform runtime.

Upstream issue-list requests were unavailable during this assessment, so recent
issue-response activity could not be independently confirmed. Advisory freshness
must be established by the mandatory `cargo xtask verify` dependency check; a
network failure refreshing the database is not evidence of an advisory pass.

## Retained scene property tests (M0 S2)

| Dependency | Assessment and scope |
| --- | --- |
| `proptest =1.12.0` | MIT OR Apache-2.0. The published release is dated 2026-10-10. Upstream commits show maintenance of random generation, toolchain compatibility, and safety fixes during 2026. Pure Rust, with no native build tool or system-library requirement beyond Rust's platform support. Dev-only consumers are `oxiview-scene` for generated Scene edits, `oxiview-core` for UI tree edit equivalence, `oxiview-syntax` for `.oxi` and Rust span-range invariants, and `snake` for generated game inputs. Neither std nor the existing workspace test harness provides generated strategies and automatic shrinking. [Published release](https://docs.rs/crate/proptest/1.12.0) · [Upstream commits](https://github.com/proptest-rs/proptest/commits/main/) · [ADR-0059](../adr/0059-rust-builder-primary-and-frozen-oxi-sugar.md) |

Only `std` is enabled; default fork, timeout, and bit-set support are disabled.
The published dependency metadata lists `bitflags`, `chacha20`, `core_detect`,
`num-traits`, `rand`, `rand_xorshift`, and `unarray` as nonoptional dependencies;
`std` also supports regex strategies. Disabling fork/timeout avoids their
`rusty-fork` and `tempfile` machinery. This test-only footprint buys generated
edit sequences and minimized counterexamples without adding a production
runtime dependency. The version is pinned exactly at the workspace root.

An initial DNS failure delayed resolution. The workspace lockfile now pins
1.12.0, and the local dependency check reviews its resolved graph.

## CPU rasterizer (M0 S3)

| Dependency | Assessment and scope |
| --- | --- |
| `vello_cpu =0.4.0` | Apache-2.0 OR MIT, compatible with the workspace license policy. Maintained by the [Linebender Vello project](https://github.com/linebender/vello). The cached 0.4.0 source changelog records the 2026-11-11 release, including compositing fixes and API changes. Pure Rust, including SIMD support, with no native build tools or system libraries. The existing workspace provides geometry, retained scenes, and pixel comparison, but no CPU rasterization implementation. Only `oxiview-render-cpu` may depend on it; all upstream types remain private. |

M0 disabled default features and enabled `std` and `u8_pipeline`. The observed
`cargo tree --offline -p oxiview-render-cpu` runtime graph adds `vello_common`,
`fearless_simd`, `fearless_simd_macros`, `bytemuck` and its derive macro,
`hashbrown`/`foldhash`, `guillotiere`/`euclid`/`num-traits` (with `autocfg` at
build time), and `log`. It reuses the workspace's `peniko`, `kurbo`, `color`,
`smallvec`, `thiserror`, and proc-macro dependencies. There are no duplicate
versions in the rasterizer's runtime graph. The test harness graph retains
its existing two `miniz_oxide` versions. This initial footprint provided path
rasterization and compositing without implementing those algorithms inside
the framework.

The workspace now enables `std` and `f32_pipeline` with default features
disabled. `CpuRenderer::render` composites scenes in linear float precision
through `RenderContext::render_linear` and packs straight-sRGB RGBA8 bytes
per strip. The adapter uses Vello CPU for coverage and floating-point blend
operators. It directly pins its existing pure-Rust SIMD dependency with
default features disabled under MIT OR Apache-2.0.
[Workspace features](../../Cargo.toml) · [CPU renderer](../../crates/oxiview-render-cpu/src/lib.rs) · [Fearless SIMD 1.2.0](https://docs.rs/crate/fearless_simd/1.2.0)

The text port and CPU adapter pin [Skrifa 0.49.0](https://docs.rs/crate/skrifa/0.49.0)
with only `std` enabled. It provides color glyph detection, outline extraction,
and typed font table access. The CPU adapter resolves the original COLR paint
and color-line values, then replays them into bounded linear-light tiles.
Swash handles hinted masks and embedded color strikes. Vello CPU's `text`,
PNG, and multithreading features stay disabled. Rasterizer and font parsing
types stay private.

The API is unstable, output can change between versions, gradient quality is
below the GPU path, and pixels will not match the GPU renderer byte for byte.
Snapshots catch silent output drift. Review output changes on rasterizer and
transitive dependency upgrades, and retain Cargo.lock to pin the transitive graph.

Both adapters use the owned straight-RGBA8 image and physical pixel size
introduced in Scene in M1 S4 and moved to `oxiview-base` in M4. Existing
adapter imports remain available through compatibility re-exports. Snapshot tests still convert to the separate
`oxiview-testing` image: that crate is dev-only and is not a production API.
The rasterizer has its own external allowlist entry; the GPU entry is unchanged.

The exact cached crate sources were inspected for path, paint, transform, clip,
opacity-layer, and pixmap APIs. Live registry fetching failed DNS resolution;
offline resolution and compilation succeeded. Fresh advisory status is assessed
by `cargo xtask deps`; cached source availability does not establish that status.

## Offscreen GPU renderer (M0 S4)

| Dependency | Assessment and scope |
| --- | --- |
| `wgpu =30.0.2` | MIT OR Apache-2.0. Maintained by the [wgpu project](https://github.com/gfx-rs/wgpu); the exact cached 30.0.2 release sources and manifests were inspected for adapter requests, device-loss callbacks, compute pipelines, and readback. Pure Rust implementation, with native API bindings and operating-system graphics drivers required at runtime. The workspace previously had geometry, retained scenes, and CPU rasterization, but no GPU renderer or GPU resource/device management. All wgpu types remain private to `oxiview-render-wgpu`. |

The exact version is defined only in workspace dependencies. Default features
are disabled; `std`, `metal`, `vulkan`, `dx12`, and `wgsl` are enabled together.
`webgpu` is disabled. No direct geometry, executor, or additional rendering
library dependency is added. A small safe standard-library executor waits for
native adapter/device requests. Geometry uses the existing foundation API and
now takes the SDF fast path for rounded rectangles under similarity transforms;
other transforms retain polygon coverage. Both execute in the compute interpreter.
M1 S4 uses the existing wgpu render-pass API to copy intermediate pixels to
surface attachments, without requesting storage usage on surface textures.

Offline resolution added 78 lockfile packages, including target-specific and
optional resolution packages. The observed macOS build graph includes
`wgpu-core`, `wgpu-hal`, `wgpu-types`, `wgpu-naga-bridge`, `naga`, `naga-types`,
`half`/`zerocopy`, `parking_lot`/`lock_api`, shader diagnostic utilities,
`objc2` and its Metal/Foundation/QuartzCore bindings, and `raw-window-metal`.
`cargo tree --offline -p oxiview-render-wgpu -d` reports `syn` 2.0.119 and
3.0.10 in proc-macro dependencies. Windows/Vulkan resolution adds `ash`,
`gpu-allocator`, and Windows bindings; browser-related packages appearing in
the lockfile do not imply an enabled browser backend. This larger footprint
provides shader translation, native GPU abstraction, validation, synchronization,
and safe readback that neither std nor the existing workspace provides.
Transitive native bindings do not widen the direct-consumer external allowlist.

All three backend **features** compile together in the macOS build. Upstream
wgpu target gates exclude Vulkan and DX12 backend implementations on this Mac;
this is not evidence of compiling or running their Windows/Linux implementations.
Runtime verification is restricted to macOS through Metal. GPU tests require an
adapter and fail when none is available; they do not silently skip. Shader
validation also runs without a device. Cross-adapter CPU/GPU comparisons live in
`oxiview-app` integration tests with a dev-only GPU adapter dependency, preserving
the prohibition on dependencies between rendering adapters. They share the CPU
snapshot scene definitions and compare premultiplied RGBA with documented bounds;
straight-RGBA metrics are reported too. This is not a byte-for-byte CPU promise.

Scene reexports the foundation's image type. Process-wide device state
is shared by both clones and independent contexts; real loss callbacks and
simulated destruction invalidate the same state for replacement on next use.
Per-window surfaces track the device identity and reconfigure after replacement.
Surface warnings reuse the existing workspace `tracing` pin; no new third-party
package is introduced. Native creation is confined to the rendering adapter's
unsafe boundary under [ADR-0048](../adr/0048-reclaimable-native-surface-handles.md).

During the initial M1 review, dependency direction checks passed but DNS
failure prevented the RustSec refresh. Subsequent local verification fetched
the advisory data and passed cargo-deny. [M1 verification record](../plans/m1-first-window.md)

## Native AppKit window backend (M1 S5)

| Dependency | Assessment and scope |
| --- | --- |
| `objc2 =0.6.5` | MIT. Objective-C runtime bindings, restricted as a direct dependency to `oxiview-platform-macos`. Reuses the version already resolved by the Metal renderer. |
| `objc2-foundation =0.3.2` | MIT. Main-thread markers, NSObject, strings, geometry, and run-loop bindings. Restricted to the same adapter. |
| `objc2-app-kit =0.3.2` | Zlib OR Apache-2.0 OR MIT; select MIT. Native application, window, custom content view, input events, and view display links. Restricted to the same adapter. |
| `objc2-quartz-core =0.3.2` | MIT. CALayer, CAMetalLayer, and CADisplayLink bindings, already resolved transitively by wgpu. Now a direct dependency of the macOS adapter only, under the existing `objc2-*` allowlist. |

Exact versions live in workspace dependencies; the adapter inherits them only
on macOS. These are the maintained [objc2 project](https://github.com/madsmtm/objc2)
bindings. The cached release sources were inspected for feature gates, ownership,
callback signatures, and display-link operations. No network research was used
in S5. Native operation requires the Apple SDK/linker and a macOS display session.
The backend requires **macOS 14 or later**, checked before application startup,
for NSView's CADisplayLink. No system library is bundled or downloaded.

Defaults are disabled. AppKit enables `std`, `NSApplication`,
`NSRunningApplication`, `NSResponder`, `NSWindow`, `NSView`, `NSEvent`,
`NSTrackingArea` (M2 pointer entry and exit),
`NSGraphics` (backing-store type), `NSGraphicsContext` (event constructors),
`objc2-core-foundation` (backing scale), and `objc2-quartz-core` (view layers and
display links). The M0 image-view, image, image-representation, bitmap, and control
features are removed. Foundation enables `std`, `NSObject`,
`NSString`, `NSGeometry`, and `NSRunLoop`. QuartzCore enables `std`, `CALayer`,
`CAMetalLayer`, `CADisplayLink`, `CATransaction`, and `objc2-core-foundation`.
Feature dependencies also enable the declarations needed by those APIs.
No new package or dispatch dependency is required. Core Foundation run-loop
source calls use a small private FFI boundary with the system framework.

The custom flipped content view hosts a CAMetalLayer. It uses top-left content
placement and redraw-during-resize policy, with explicit hosting-layer geometry
and disabled implicit animations inside the resize transaction.
Owning handles keep the native layer and its weak hosting delegate alive as
long as the platform or renderer needs them. The main thread invalidates the
handle at close and detaches the view and layer at retirement. Renderer leases
keep the native resources alive through drawable and surface cleanup. Controls
track live window state weakly. Run-loop sources use shared ownership and are
invalidated and released after their last owner disappears. Surface ownership
uses the existing Objective-C bindings and the Rust standard library.
[`NativeSurfaceHandle` decision](../adr/0048-reclaimable-native-surface-handles.md)

M9 enables the menu, dragging, image representation and visual-effect declarations in the existing AppKit bindings. The headless adapter uses the workspace's existing dev-only Divan dependency for its two desktop-service workloads. The desktop workbench reuses the PNG codec for clipboard previews. The macOS adapter offers a `presentation-diagnostics` feature for per-window Metal callback observations. Collection is opt-in at runtime. [Adapter features](../../crates/oxiview-platform-macos/Cargo.toml) · [M9 workloads](testing-performance.md)

The main thread pumps AppKit; the window thread owns application state, scene
painting, surface configuration, and presentation. A CFRunLoopSource services
commands in common modes and in a dedicated resize-wait mode. That mode also
services display links, so skipped resize frames can retry before the bounded
wait expires. The display link is paused unless a frame is armed, and pauses
again when delivering its one coalesced opportunity. The layer enables
`presentsWithTransaction` during interactive live resize and clears it after
the resize wait. Ordinary windowed and fullscreen frames acquire a drawable
asynchronously. [Native frame pacing](../adr/0036-fifo-drawable-readiness.md)

All timestamps use mach absolute uptime in seconds: `CACurrentMediaTime`,
`NSEvent.timestamp`, and CADisplayLink's `targetTimestamp`, converted to Duration.
Input uses capture time. Resize prediction uses a future display-link target if
available, otherwise current uptime plus the last known refresh interval
(initially 1/60 second).

The composition root adds target-gated native adapter and GPU renderer wiring.
No Objective-C or renderer-specific type enters the platform or core APIs.
Core's presentation outcome preserves dirty state and input attribution on a
skipped presentation and defers resize acknowledgement until success.

The S5 functional checks used `window --idle-check 5`. Debug builds then supported
`OXIVIEW_WINDOW_INPUT_CHECK=1 cargo run -p window`, which posted two native mouse
motion events through AppKit, checked that each produced a frame, and invoked
native close intent. The S6 diagnostics below replaced that probe. The current idle
baseline measures 30 seconds.

## Native performance diagnostics (M1 S6)

`libc =0.2.191` (MIT OR Apache-2.0) is now an optional direct dependency of
`oxiview-platform-macos`, enabled only by its off-by-default `diagnostics`
feature. This exact version already existed transitively in Cargo.lock; no new
package is introduced. The version is defined at the workspace root. It
provides the platform-correct `rusage` layout and `getrusage(RUSAGE_SELF)`
binding; std does not expose process user/system CPU time. The adapter keeps
unsafe calls and libc types private, returning only `Duration`. The maintained
Rust libc project's cached Darwin declarations were used; this step makes no
new claim about upstream release activity. The normal dependency review checks
licenses and advisories. The example also reuses workspace `serde_json` for
its strict measurement output protocol.

The former S5 debug-only input probe is replaced by this explicit,
release-capable diagnostics feature. See the
[performance conventions](testing-performance.md) for its measurement scope.

The presented-callback fix uses `block2 =0.6.2` (MIT) and
`objc2-metal =0.3.2` (MIT), both already transitive dependencies in Cargo.lock
from the same maintained [objc2 project](https://github.com/madsmtm/objc2).
The cached release sources were inspected for callback ABI, block copying,
ownership, and feature gates. This assessment makes no new claim about recent
upstream activity; verification checks licenses and fresh advisories.
`block2` provides Rust closures with the native Objective-C block ABI required
by `MTLDrawable::addPresentedHandler`; std has no equivalent. It uses the system
Blocks runtime on macOS, with no bundled runtime or additional build tools.
Metal enables only `std`, `MTLDrawable`, `block2`, and `objc2-core-foundation`
(for `presentedTime`). Both exact pins live in workspace dependencies and are
inherited only by the macOS adapter. `block2` joins the existing objc2-family
external rule, restricted to that adapter. No new package or version is added;
the existing transitive graph is reused. All native block and Metal types stay
private to the adapter, with no public API or baseline changes.

## Display-link drawable output (M7)

The opt-in macOS display-link path uses the pinned Objective-C bindings in
both native adapters. The platform uses QuartzCore's `CAMetalDisplayLink`
feature to receive and retain each actual drawable. The wgpu adapter uses the
same pinned `objc2`, `objc2-quartz-core`, `objc2-foundation`, `objc2-metal`, and
`block2` directly for drawable validation, the final Metal render pass, and
optional command-buffer timing. These are macOS-only direct dependencies
inherited from the workspace. Both adapters explicitly enable QuartzCore's
Metal bindings so each builds independently. AppKit is a platform dependency.

The composition root forwards a scoped Rust `Any` borrow and invokes the
consuming platform submission guard. Each adapter keeps its native types
private. The two adapters share no crate dependency, and the existing surface
handle remains the only unsafe constructor in the shared foundation.
