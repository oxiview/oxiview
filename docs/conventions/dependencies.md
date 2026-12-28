# Dependency management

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

## Distribution tools

The installer core uses RustCrypto SHA-256, Ed25519 verification and a bounded classic ZIP subset. `zip` writes archives and `flate2` uses the Rust backend for Deflate. The reader checks CRC-32, declared sizes and per-file digests independently. `semver` validates labels. Release ordering uses an integer revision. The CLI uses OS randomness, `zeroize` for private seed buffers and `same-file` to exclude key aliases. The MSI writer uses `msi`, `cab` and `uuid` for native tables, cabinets and component identities. Only the CLI incurs their compound-file, code-page and date dependencies. MSIX reuses PNG, base64 and ZIP support. These codecs require no external installer toolchain. Windows system integration reuses the workspace Windows bindings.

Keep archive and signing dependencies pinned and check advisories with `cargo xtask deps`. Avoid additional network runtimes by restricting online transfers to the Windows adapter. The optional publisher signing command invokes the developer's own Windows SDK tool. Neither the installed application nor the portable ZIP depends on that tool.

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
| `src/render.rs` | Adds `RenderContext::render_linear` and `render_linear_region` for float compositing and straight-sRGB output over full frames or bounded filter regions. |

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

## Historical milestone assessments

Per-milestone dependency reviews, graph footprints, and provenance records for M0 through M9 live in [Milestone dependency assessments](dependencies-history.md).
