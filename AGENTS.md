# oxiview engineering conventions

oxiview is a self-drawn Rust UI framework exclusively for native macOS / Windows / Linux desktop platforms. M-1 through M9 are complete, including M3+1. Consult the [M2 execution record](docs/plans/m2-node-tree-and-layout.md#execution-record) for Layout Lab, the [M3 acceptance record](docs/plans/m3-reactivity-and-components.md#acceptance-record) for reactivity and components, the [M4 acceptance record](docs/plans/m4-text-and-snake.md#acceptance-record) for text and rendering, the [M5 acceptance record](docs/plans/m5-focus-keyboard-and-themes.md#acceptance-record) for focus and themes, the [M6 acceptance record](docs/plans/m6-text-editing-and-markdown.md#acceptance-record) for editing, IME and the Markdown demo, and the [M7 acceptance record](docs/plans/m7-widgets-and-scrolling.md#acceptance-record) for the log viewer and its native scrolling follow-up. The [roadmap](docs/roadmap.md) lists later milestones.

The [M8 acceptance record](docs/plans/m8-interruptible-animation.md#acceptance-record) covers interruptible animation and retained composition. The [M9 acceptance record](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record) covers multiple windows and desktop services.

## Hard rules

- Target native platforms only; do not use WebView, HTML/CSS, WASM, or browser targets. Implement only the specified milestone step.
- Follow the [Rust style guide](docs/conventions/style-guide.md). Mechanical limits run in verify; focus authoring and review on its `[Review-Only]` rules: deep module seams with SRP/SLA and port-only dependency inversion, CQS unidirectional data flow and closed `enum` state sums, explicit pixel/coordinate/color-space units in Rustdoc, why/invariant comments, canonical `*Style`/`*Patch`/`*Options`/`*Spec` naming, scalar stage tracing with finite/ordered clamp bounds, and hermetic behavioral tests. When authoring or reviewing `.oxi` files, `view!` / `oxi_view!` / `oxi_module!` macros, or `oxiview-syntax` / `oxiview-lsp`, also follow the [.oxi style guide](docs/conventions/oxi-style-guide.md).
- Follow [Linear Precision](docs/conventions/ui-design.md) when creating, modifying or reviewing any official control, extension component or first-party application chrome. Use its native semantic tokens, light and dark palettes, typography, state geometry and keyboard, IME and Reduce Motion rules.
- Use Rust stable 1.97 and edition 2024; framework builds must not use nightly or unstable features.
- `cargo xtask verify` must pass before committing. Run verification locally only ([ADR-0019](docs/adr/0019-local-only-verification.md)).
- Before opening native measurement windows on the owner's desktop, give the expected duration and wait for the owner to confirm readiness. This applies to full benchmark runs, including `bench --record` and `verify --full`, the M5 and M6 AppKit input probes, both `bench --m7-native` and `bench --m7-hitches`, the M8 Motion Lab native smoke, and the M9 AppKit and workbench native probes. Ordinary `verify` and the numbered `--m2` through `--m9` benchmark scopes run without a visible window.
- Library code must not use unwrap/expect/panic. See the [error conventions](docs/conventions/unsafe-panic-errors.md) for limited exceptions in tests, xtask, examples, and compile-time assertions.
- Restrict unsafe to platform and rendering adapters, except the single native surface handle constructor declaration in `oxiview-base` ([ADR-0048](docs/adr/0048-reclaimable-native-surface-handles.md)). Every unsafe block needs `// SAFETY:` and every unsafe function needs `# Safety`; see [safety boundaries](docs/conventions/unsafe-panic-errors.md).
- Follow [xtask/layers.toml](xtask/layers.toml) for dependency direction. Convert third-party types through an anti-corruption layer instead of exposing them in public APIs.
- Internal crates use `oxiview-*`, version `0.0.0`, and `publish = false`; the existing `xtask` engineering tool and public `oxiview` facade follow the ADR naming decisions.
- While packages carry pre-release versions (`0.x.y`, including `0.0.0`, or any `-alpha`, `-beta`, or `-rc` prerelease tag before `1.0.0`), make breaking changes directly whenever they yield a cleaner design: delete superseded APIs and update workspace callers in the same change without deprecation periods, compatibility shims, or migration guides ([API stability](docs/conventions/api-stability.md), [ADR-0053](docs/adr/0053-multi-harness-conventions-and-prerelease-evolution.md)).
- Define dependency versions in the root `[workspace.dependencies]`; crates inherit them with `xxx.workspace = true`. Follow the [dependency conventions](docs/conventions/dependencies.md) when adding dependencies.
- Snapshot `--accept` and performance baseline `--record` require prior human confirmation. Never update baselines to hide failures.
- Create canonical skills only in `.agents/skills/`, never directly in `.claude/skills/` ([ADR-0053](docs/adr/0053-multi-harness-conventions-and-prerelease-evolution.md)).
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
| `bench --m2` / `bench --m2 --record` | Compare or record the eight M2 tree and layout metrics without opening a window. Recording requires human confirmation. |
| `bench --m3` / `bench --m3 --record` | Compare or record the four reactive and component metrics without opening a window. Recording requires human confirmation. |
| `bench --m4` / `bench --m4 --record` | Compare or record four text shaping and raster cache metrics without opening a window. Recording requires human confirmation. |
| `bench --m5` / `bench --m5 --record` | Compare or record three focus, Action and theme workloads without opening a window. Recording requires human confirmation. |
| `bench --m6` / `bench --m6 --record` | Compare or record three Unicode editing, selection geometry and preedit workloads without opening a window. Recording requires human confirmation. |
| `bench --m7` / `bench --m7 --record` | Compare or record three virtual collection workloads without opening a window. Recording requires human confirmation. |
| `bench --m7-native` / `bench --m7-native --record` | Measure the native 100,000-row list on this display. Recording requires human confirmation and a zero-drop result. |
| `bench --m7-hitches` | Measure Apple hitch time during the same native scroll. The target is at most 1.2 ms/s. |
| `bench --m8` / `bench --m8 --record` | Compare or record three window-free workloads for interrupted motion, timelines and retained transform and opacity. Recording requires human confirmation. |
| `bench --m9` / `bench --m9 --record` | Compare or record the two window-free M9 menu and panel workloads. Recording requires human confirmation. |
| `perf-report` / `perf-report --check` | Render or check the latest five measurement campaigns in both READMEs and the complete [performance history](docs/performance/history.md). Use `--start` and `--add` for [new measurements](docs/conventions/testing-performance.md). |
| `new-crate <name> --context <context>` | Create a registered crate with inherited workspace settings; refuse overwrites |
| `install-hooks` / `install-hooks --uninstall` | Optionally install a pre-push verify hook; `--force` backs up before overwriting; uninstall removes only matching hooks |
| `doctor` | Check Rust 1.97 stable, the required `rustup` targets for cross-target checks, and `cargo-deny`. Suggest installation commands for missing requirements. |
| `verify` / `verify --full` | Run fmt, style, lint, targets, test, deps, and docs after doctor passes; full adds bench |
| `help [subcommand]` / `--help` | Show help |

Exit codes: `0` for success; `1` for failed checks; `2` for missing environment requirements, invalid arguments, or xtask errors (takes precedence over 1). verify returns early if doctor fails; other failures are aggregated.
Each invocation overwrites `target/xtask/report.json`, recording each check's name, status, duration, failure summary, and artifact paths. Logs are in `target/xtask/<check-name>.log`.
`docs` is an internal verify check with no standalone subcommand. It checks inline relative link targets in this file, Markdown under docs, and skill bodies; it also checks the CLAUDE.md, GEMINI.md, and .claude/skills relative symlinks and skill frontmatter. It does not validate anchors.
Skill frontmatter uses single-line unquoted strings and must contain exactly name and description; name must match the directory name.

## Documentation index

- [ADR index](docs/adr/README.md), [roadmap](docs/roadmap.md), [plans](docs/plans/), [M-1 plan](docs/plans/m-1-engineering-baseline.md)
- [Architecture and context mapping](docs/architecture.md), [glossary](GLOSSARY.md)
- [Rust style guide](docs/conventions/style-guide.md), [.oxi style guide](docs/conventions/oxi-style-guide.md), [Unsafe, panic, and errors](docs/conventions/unsafe-panic-errors.md), [API stability](docs/conventions/api-stability.md)
- [Dependency management](docs/conventions/dependencies.md), [Git workflow](docs/conventions/git-workflow.md)
- [Pixel snapshots](docs/conventions/testing-snapshots.md), [Benchmarks and performance baselines](docs/conventions/testing-performance.md)

## Skill index

Canonical skills live in `.agents/skills/`; Claude Code reads them through the `.claude/skills` relative symlink, while Codex and Gemini discover `.agents/skills/` directly.

| Name | Purpose |
| --- | --- |
| [adr-glossary](.agents/skills/adr-glossary/SKILL.md) | Maintain ADR criteria, numbering, the index, and canonical terminology. |
| [scaffold](.agents/skills/scaffold/SKILL.md) | Create crates under workspace and dependency rules; provide widget and capability checklists. |
| [review-checklist](.agents/skills/review-checklist/SKILL.md) | Review dependencies, safety boundaries, APIs, tests, and observability. |
| [verify](.agents/skills/verify/SKILL.md) | Select verification commands, interpret reports, and follow baseline approval rules. |
