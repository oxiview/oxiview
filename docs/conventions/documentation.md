# Documentation and website synchronization

Every change needs a documentation impact check before handoff or commit.
Compare the behavior users can observe with the instructions they will read
and the output they will see on the [website](../../website/README.md).
Include affected sources in the same change. A private refactor with no
change to public behavior, excerpts, or exported data needs no copy edit.

## What to check

| When a change affects | Check these sources and outputs |
| --- | --- |
| Installation, supported platforms, public APIs, feature flags or commands | Check the [root README](../../README.md), crate docs, example guides, [roadmap](../roadmap.md), [homepage](../../website/src/home.mjs) and [getting started guide](../../website/src/docs.mjs). Check both Rust and `.oxi` examples. State required features, platform limits and which commands open a window. |
| A release or change in availability | Record user-visible work under Unreleased in the [changelog](../../CHANGELOG.md). For a numbered release, review the [website release copy](../../website/content/release.json), installation command, dependency pins in the [native starter](../../examples/oxiview-ui-design/src/design/getting_started.rs), its website capture, release tag links and docs.rs links together. Check claims about features available only in a source checkout. |
| A workspace example | Add, rename or remove its [catalog entry](../../website/content/examples.mjs), preview, local command, source paths and excerpts together. Check the example README, index card, detail page and search result. Run commands must select the correct package and flags. |
| A Linear control, shortcut or studio page | Update the native studio and its [catalog exporter](../../examples/oxiview-ui-design/src/replay/export.rs). Refresh the [generated catalog](../../website/content/linear.mjs) and affected captures with `sh website/scripts/linear.sh`. Review the diff. Never hand-edit generated entries. |
| A Luminous case, demo entry point or shortcut | Match [case IDs and recipes](../../website/content/luminous.mjs) to the [launch router](../../examples/luminous-precision/src/app/launch.rs). Check the actual destination, Widget Gallery shortcuts, screenshot fallback and local run instructions. Distinguish abbreviated recipes, poster frames and native-only behavior from runnable examples. |
| A design token, type role or icon | Check the [Linear](ui-design.md) and [Luminous](luminous-precision.md) tables, native implementations and [icon catalog](../../crates/oxiview-widgets/src/icon/names.rs). Verify that the [design explorer](../../website/src/design.mjs) still includes every affected row, both appearances and the correct copy value. |
| Project status, architectural decisions or measurements | Reconcile the relevant plan, roadmap, ADR index and glossary. Update public claims wherever they appear. Follow the [performance reporting procedure](testing-performance.md) for measured figures. Preserve historical evidence and label unverified claims. |

## Editing rules

- Use the current implementation for development instructions and the latest
  numbered release for published installation guidance. The workspace
  placeholder `0.0.0` and Unreleased entries do not establish a published API.
  Compare the workspace toolchain with the documented release before updating
  the guide. Never advance a version marker alone to silence a failure.
- Edit the canonical inputs. The shared page model supplies Web and WebGPU.
  Keep titles, descriptions, navigation, search terms, code tabs, actions,
  image descriptions and source links consistent across both presentations.
  Keep the existing Web fallback usable. Never edit or commit `website/dist/`
  or a staging directory.
- Check English and Simplified Chinese output, including labels and search.
  Follow the [language rules](../../AGENTS.md) for translations. Report any
  translation that needs authorization, with its path and the stale fact.
  Do not claim full synchronization while such a difference remains.
- Review changed captures against the running example or a window-free
  render. File existence cannot establish visual accuracy. Follow the
  existing [snapshot approval rules](testing-snapshots.md). Never refresh
  a baseline as part of routine documentation maintenance.

## Verification and handoff

1. Run `cargo xtask verify` before committing. Its documentation check covers
   website READMEs and release metadata. Its test suite compares the
   committed Linear catalog with the native studio, including both locales,
   keyboard hints and snippets. These checks do not require Node or WebGPU.
2. When a change affects public guidance or any website input above, run
   `npm --prefix website run check:sync` from the repository root. This builds
   and checks a fresh, disposable static export with no browser, WASM build
   or network request. It leaves the current preview intact. An old export
   passing `npm test` alone is insufficient.
3. For changes to launchers, hosted demos, shared UI, assets or rendering,
   also run `npm --prefix website run build` followed by
   `npm --prefix website test`. Check the affected routes in both modes,
   languages and appearances using the [local review tools](../../website/README.md#local-review)
   as appropriate. Visible measurement windows still require owner readiness.
4. In the handoff or review, name the affected documents and website routes,
   the checks run and their results. If no website content changed, explain
   which source was checked and why its output is unaffected. List remaining
   mismatches or unavailable checks explicitly. Generated reports stay local.
