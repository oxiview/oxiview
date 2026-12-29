# oxiview engineering conventions

oxiview is a self-drawn Rust UI framework for native macOS / Windows / Linux desktop platforms with opt-in WebGPU builds of Widget Gallery, Luminous Precision and the website. M-1 through M10 (including M3+1) are complete: see [M2](docs/plans/m2-node-tree-and-layout.md#execution-record) (layout), [M3](docs/plans/m3-reactivity-and-components.md#acceptance-record) (reactivity/components), [M4](docs/plans/m4-text-and-snake.md#acceptance-record) (text/rendering), [M5](docs/plans/m5-focus-keyboard-and-themes.md#acceptance-record) (focus/themes), [M6](docs/plans/m6-text-editing-and-markdown.md#acceptance-record) (editing/IME/Markdown), [M7](docs/plans/m7-widgets-and-scrolling.md#acceptance-record) (widgets/scrolling), [M8](docs/plans/m8-interruptible-animation.md#acceptance-record) (interruptible animation), [M9](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record) (multiple windows/desktop services), [M10](docs/plans/m10-compositing-and-external-content.md#acceptance-record) (compositing/external content), and the [roadmap](docs/roadmap.md).

## Hard rules

- Target native desktop platforms by default. The browser exceptions are the [W0–W7 Widget Gallery increment](docs/plans/wasm-webgpu.md) under [ADR-0081](docs/adr/0081-opt-in-widget-gallery-webgpu.md), [Luminous Precision](docs/adr/0082-luminous-precision-webgpu.md), and the [opt-in website](docs/adr/0084-website-rendering-modes.md). The canonical static website stays available without WebGPU. Allow WASM, WebGPU, static hosting, browser input and probes there. Keep widgets self-drawn. No WebView, DOM widget renderer, WebGL or CPU browser presenter. Implement only authorized steps.
- Follow the [Rust style guide](docs/conventions/style-guide.md). Mechanical limits run in verify; focus authoring and review on its `[Review-Only]` rules (`RO-RS-*`). When authoring or reviewing `.oxi` files, `view!` / `oxi_view!` / `oxi_module!` macros, or `oxiview-syntax` / `oxiview-lsp`, also follow the [.oxi style guide](docs/conventions/oxi-style-guide.md) (`RO-OXI-*`).
- Follow [Linear Precision](docs/conventions/ui-design.md) when creating, modifying or reviewing any official control, extension component or first-party application chrome. Use its native semantic tokens, light and dark palettes, typography, state geometry and keyboard, IME and Reduce Motion rules.
- Use Rust stable 1.100.1 and edition 2024; framework builds must not use nightly or unstable features.
- `cargo xtask verify` must pass before committing. Run verification locally only ([ADR-0019](docs/adr/0019-local-only-verification.md)).
- Before opening native or visible browser measurement windows on the owner's desktop, give the expected duration and wait for the owner to confirm readiness. This applies to the foreground WebGPU Gallery smoke (`web smoke --release`), full benchmark runs, including `bench --record` and `verify --full`, the M5 and M6 AppKit input probes, both `bench --m7-native` and `bench --m7-hitches`, the M8 Motion Lab native smoke, the M9 AppKit and workbench native probes, the M14 Window Lab native smoke, the M10 compositing probe, the M10 Compositing Lab and `oxiview-ui-design` native smokes, the interactive Windows setup preview, and the M10 fullscreen latency run (including `bench --m10-fullscreen`). Ordinary `verify` and the numbered `--m2` through `--m11` benchmark scopes run without a visible window. The repository PreToolUse hook [confirm_gates.py](.agents/hooks/confirm_gates.py) prompts for these commands and for snapshot or baseline updates in Antigravity, Claude Code, and Codex; after the owner confirms, Codex reruns with `OXIVIEW_CONFIRMED=1`.
- Library code must not use unwrap/expect/panic. See the [error conventions](docs/conventions/unsafe-panic-errors.md) for limited exceptions in tests, xtask, examples, and compile-time assertions.
- Restrict unsafe to eligible platform, rendering, media, Windows installation ([ADR-0078](docs/adr/0078-native-windows-installer.md)), and hot-patching adapters (`oxiview-hotpatch`, [ADR-0075](docs/adr/0075-subsecond-hot-patching-adapter.md)) and the two constructor declarations in `oxiview-base`, `NativeSurfaceHandle::from_native` ([ADR-0077](docs/adr/0077-win32-presentation-ownership.md)) and `NativeViewHandle::from_macos_ns_view` ([ADR-0072](docs/adr/0072-native-view-handle-constructor.md)). Every unsafe block needs `// SAFETY:` and every unsafe function needs `# Safety`; see [safety boundaries](docs/conventions/unsafe-panic-errors.md).
- Follow [xtask/layers.toml](xtask/layers.toml) for dependency direction. Convert third-party types through an anti-corruption layer instead of exposing them in public APIs.
- Internal crates on `main` use `oxiview-*`, version `0.0.0`, and `publish = false`; the existing `xtask` engineering tool and public `oxiview` facade follow the ADR naming decisions. When publishing a `crates.io` snapshot, follow [release](.agents/skills/release/SKILL.md) and the [Git conventions](docs/conventions/git-workflow.md#registry-releases-and-tags): tag the verified off-`main` release commit as `refs/tags/release/<version>` (tag only, never a `release/*` branch) before running `cargo publish`, restore `main`, do not push the tag automatically, and give the owner the manual `git push origin refs/tags/release/<version>:refs/tags/release/<version>` command afterward ([ADR-0073](docs/adr/0073-tagged-registry-release-snapshots.md)).
- While packages carry pre-release versions (`0.x.y`, including `0.0.0`, or any `-alpha`, `-beta`, or `-rc` prerelease tag before `1.0.0`), make breaking changes directly whenever they yield a cleaner design: delete superseded APIs and update workspace callers in the same change without deprecation periods, compatibility shims, or migration guides ([API stability](docs/conventions/api-stability.md), [ADR-0053](docs/adr/0053-multi-harness-conventions-and-prerelease-evolution.md)).
- Define dependency versions in the root `[workspace.dependencies]`; crates inherit them with `xxx.workspace = true`. Follow the [dependency conventions](docs/conventions/dependencies.md) when adding dependencies.
- Snapshot `--accept` and performance baseline `--record` require prior human confirmation. Never update baselines to hide failures.
- Create canonical skills only in `.agents/skills/`, never directly in `.claude/skills/` ([ADR-0053](docs/adr/0053-multi-harness-conventions-and-prerelease-evolution.md)).
- Check [documentation and website synchronization](docs/conventions/documentation.md) for every change. Update affected guides, examples, release notes, website content, snippets, links and previews together. For public documentation or website inputs, run `npm --prefix website run check:sync` in addition to `cargo xtask verify`. For live-site changes also build and test the website. Report the affected routes and checks, or explain why the website is unaffected. Never edit generated exports directly.
- The default language is **English (`en`)** for project documentation, comments, descriptions, diagnostics, and commit messages. Use English identifiers and the canonical terms in [GLOSSARY.md](GLOSSARY.md).
- Create or update translations into another language **only when explicitly requested**. Keep English documents at their unsuffixed paths; name translations with an uppercase `_LANG` suffix before the extension, for example `README.md` (English) and `README_ZH.md` (Chinese). Add language navigation at the top of each README with links to available translations.
- Write an ADR and update its index when a decision is hard to reverse, surprising without context, and involves real trade-offs; see the [Git conventions](docs/conventions/git-workflow.md).
- Maintain this file as the sole source of truth; `CLAUDE.md` and `GEMINI.md` must be relative symlinks resolving to it.
- Do not push to a remote unless the owner explicitly requests it.
- Do not append attribution, co-author lines, sign-offs, AI/tool/model credits, or other unsolicited commit footers or trailers. Include them only when the user explicitly requests them for that commit, using the identity they supply or confirm.

## Command reference

Prefix every command below with `cargo xtask`. Tools are never installed automatically. The global `--json` option restricts stdout to the JSON report.

| Subcommand | Purpose |
| --- | --- |
| `fmt` / `fmt --check` | Format the workspace / check formatting only |
| `style` / `style -p <pkg>` | Check structural, naming, architecture, observability, and .oxi style invariants |
| `lint` | Run Clippy on all workspace targets with `-D warnings` |
| `targets` | Run Clippy with `-D warnings` across non-host-only crates for Linux and Windows targets |
| `test` | Run workspace tests, including pixel snapshot self-tests |
| `deps` | Check dependency direction and run cargo-deny after refreshing the advisory database |
| `snapshot --review` | List pending snapshots for human review of actual / diff images |
| `snapshot --accept <name\|crate/name\|all>` | Update snapshot baselines after human confirmation |
| `bench` / `bench --record` | Compare this machine's performance baseline / record it after human confirmation |
| `bench --m2` .. `--m11` (`--record`) | Compare or record window-free milestone workloads: `--m2` layout, `--m3` reactivity/components, `--m4` text/raster cache, `--m5` focus/Actions/themes, `--m6` Unicode editing/IME, `--m7` virtual collections, `--m8` interrupted motion/timelines/retained layers, `--m9` menus/panels, `--m10` continuous-layer core and GPU frames, `--m11` developer tools. Recording requires human confirmation. |
| `bench --m7-native` / `bench --m7-native --record` | Measure the native 100,000-row list on this display. Recording requires human confirmation and a zero-drop result. |
| `bench --m10-fullscreen` / `bench --m10-fullscreen --record` | Measure continuous windowed and fullscreen input-to-pixel latency on the primary display. Both stages must paint and submit within one refresh interval at p95. Recording the fullscreen p95 requires human confirmation. |
| `bench --m7-hitches` | Measure Apple hitch time during the same native scroll. The target is at most 1.2 ms/s. |
| `perf-report` / `perf-report --check` | Render or check the latest five measurement campaigns in both READMEs and the complete [performance history](docs/performance/history.md). Use `--start` and `--add` for [new measurements](docs/conventions/testing-performance.md). |
| `new-crate <name> --context <context>` | Create a registered crate with inherited workspace settings; refuse overwrites |
| `install-hooks` / `install-hooks --uninstall` | Optionally install a pre-push verify hook; `--force` backs up before overwriting; uninstall removes only matching hooks |
| `web build --release` | Export the opt-in static Widget Gallery. See [WebGPU prerequisites](examples/widget-gallery/README.md#webgpu-build). |
| `web build --release --app luminous-precision` | Export the [Luminous Precision showcase](examples/luminous-precision/README.md#webgpu-preview) separately. |
| `web verify` | Build and run the separate release suite in headless Chrome with WebGPU. No visible windows. |
| `web smoke --release` | Run the foreground suite with a live Chinese IME after owner confirmation. |
| `doctor` | Check Rust 1.100.1 stable, the required `rustup` targets for cross-target checks, and `cargo-deny`. Suggest installation commands for missing requirements. |
| `verify` / `verify --full` | Run fmt, style, lint, targets, test, deps, and docs after doctor passes; full adds bench |
| `help [subcommand]` / `--help` | Show help |

Exit codes: `0` for success; `1` for failed checks; `2` for missing environment requirements, invalid arguments, or xtask errors (takes precedence over 1). verify returns early if doctor fails; other failures are aggregated.
Each invocation overwrites `target/xtask/report.json`, recording each check's name, status, duration, failure summary, and artifact paths. Logs are in `target/xtask/<check-name>.log`.
`docs` is an internal verify check with no standalone subcommand. It checks inline relative link targets in this file, Markdown under docs, workspace READMEs including website sources, and skill directories. It checks the website release copy against the latest numbered changelog entry and excludes generated site directories. The workspace tests compare the Linear catalog with its native source. The documentation check also covers the CLAUDE.md, GEMINI.md, and .claude/skills relative symlinks, translation parity, skill frontmatter, that the review checklist cites every `RO-*` rule identifier, and that all three harness hook files wire the confirmation hook. It does not validate anchors.
Skill frontmatter uses single-line unquoted values and must contain name and description, plus an optional boolean disable-model-invocation (`true` or `false`); name must match the directory name.

## Documentation index

- [ADR index](docs/adr/README.md), [roadmap](docs/roadmap.md), [plans](docs/plans/), [M-1 plan](docs/plans/m-1-engineering-baseline.md)
- [Architecture and context mapping](docs/architecture.md), [glossary](GLOSSARY.md)
- [Rust style guide](docs/conventions/style-guide.md), [.oxi style guide](docs/conventions/oxi-style-guide.md), [Unsafe, panic, and errors](docs/conventions/unsafe-panic-errors.md), [API stability](docs/conventions/api-stability.md)
- [Documentation and website synchronization](docs/conventions/documentation.md), [website build and review](website/README.md)
- [Dependency management](docs/conventions/dependencies.md), [Git workflow](docs/conventions/git-workflow.md)
- [Pixel snapshots](docs/conventions/testing-snapshots.md), [Benchmarks and performance baselines](docs/conventions/testing-performance.md)
- [AI governance and multi-agent protocol](docs/conventions/ai-governance.md), [global skill adapters](docs/agents/standards.md)

## Skill index

Canonical skills live in `.agents/skills/`; Claude Code reads them through the `.claude/skills` relative symlink, while Codex and Gemini discover `.agents/skills/` directly. Repository skills override global skills on overlapping domains: use `adr-glossary` instead of global `domain-modeling`; global `code-review` may orchestrate a review but takes its Standards axis from `review-checklist` through [docs/agents/](docs/agents/standards.md).

| Name | Purpose |
| --- | --- |
| [adr-glossary](.agents/skills/adr-glossary/SKILL.md) | Maintain ADR criteria, numbering, the index, and canonical terminology. |
| [milestone](.agents/skills/milestone/SKILL.md) | Plan, execute, and accept a milestone: plan skeleton, acceptance record, roadmap, and performance history. |
| [scaffold](.agents/skills/scaffold/SKILL.md) | Create crates under workspace and dependency rules; provide widget, `.oxi`, desktop capability, and adapter boundary checklists. |
| [review-checklist](.agents/skills/review-checklist/SKILL.md) | Review against `RO-*` judgment rules and boundary gates. |
| [verify](.agents/skills/verify/SKILL.md) | Select verification commands, interpret reports, and follow baseline approval rules. |
| [release](.agents/skills/release/SKILL.md) | Audit, verify, tag `release/<version>` before `cargo publish`, restore `main`, and report the manual tag-push command. |
