# .oxi and view! style guide

Pure Rust Builders and function components are the sole primary API surface across `oxiview`; precompiled `.oxi` sources (`oxi_module!`, `oxi_view!`) and inline `view!` are optional, grammar-frozen compile-time sugar strictly for static tree topology ([ADR-0037](../adr/0037-optional-precompiled-oxi.md), [ADR-0059](../adr/0059-rust-builder-primary-and-frozen-oxi-sugar.md)).
All Rust rules in [style-guide.md](style-guide.md) govern embedded Rust expressions, helper functions, and generated Builder calls.

Every rule carries an explicit enforcement badge:

- **`[Review-Only]`** — Semantic or architectural judgment that static tools cannot verify. All `[Review-Only]` rules are co-located in Section 1 so authors and reviewers spend cognitive and context budget where tools cannot help. Each rule heading carries a stable `RO-OXI-<n>` identifier; review findings and the [review checklist](../../.agents/skills/review-checklist/SKILL.md) cite rules by identifier, and `xtask docs` checks that the checklist cites every identifier.
- **`[Tool: <check>]`** — Active enforcement by the named tool. `cargo xtask verify` checks formatting with `xtask fmt` and source-level `.oxi` rules with `xtask style`. `oxiview-lsp` provides the same formatting and publishes source-level style warnings in the editor.

---

## 1. Judgment Rules (`[Review-Only]`)

### 1.1 Selection Matrix: Rust Builder vs. `view!` vs. `.oxi` Module vs. `.oxi` Fragment `[Review-Only]` `RO-OXI-1`

Choose the authoring form from the structural role of the UI code:

| Surface | Required use |
| --- | --- |
| **Pure Rust Builder** *(canonical default)* | All framework crates, official widgets (`oxiview-widgets`), public `oxiview` facade APIs, dynamic child collections, multi-branch state machines, and generic components. |
| **Inline `view!`** | Fixed-hierarchy local subtrees (`3–15` lines) inside a `.rs` function where tag nesting clarifies parent-child structure. |
| **`.oxi` module (`oxi_module!`)** | Application-level persistent window or panel shell topology with explicit `view` function signatures and module visibility. |
| **`.oxi` fragment (`oxi_view!`)** | Strictly restricted: because fragments capture caller locals implicitly at the embedding site, reserve them for single-use leaf slots (`<= 15` lines, capturing at most `3` explicit local bindings). Promote reused or larger fragments to a named `view` or Rust function component. |

### 1.2 Thin Markup, Thick Rust `[Review-Only]` `RO-OXI-2`

Keep `view` bodies limited to binding named child handles and declaring static node hierarchy. Move state calculations, `Signal` text or style derivations, collection mapping, and side effects (`Atomic*` counters, command queues) into `.rs` helper functions and call them by name. Omit pass-through wrapper views (`view wrapper(p: Ui) { <inner props={p}/> }`); invoke `<inner props={p}/>` or the Rust component function directly.

```rust
// Good (screen.oxi): Rust helpers own state and Signal derivations; .oxi declares shell topology.
/// Mounts the persistent log-viewer window shell once per window lifetime.
pub(crate) view screen(ui: Ui, inputs: Inputs) {
    <Node theme_type={CANVAS} style_patch={shell_patch()}>
        {toolbar(&ui)}
        {filters(&ui, inputs.mode)}
        {collection(&ui, inputs.header, inputs.vertical, inputs.horizontal)}
        {detail(&ui)}
        {footer(&ui)}
    </Node>
}

// Avoid: side effects, multi-line Signal formatting closures, and pass-through wrappers in .oxi.
view footer_branch(ui: Ui) {
    <footer_bar props={ui}/>
}
```

### 1.3 Linear Precision Styling Split `[Review-Only]` `RO-OXI-3`

Express colors, typography, corner radii, and interactive state visuals through `theme_type` and Linear Precision semantic tokens ([ui-design.md](ui-design.md)). Restrict `.oxi` `style` declarations to structural box geometry (`LayoutStyle` direction, sizing, `flex_*`, alignment, `padding`, `*_gap`, positioning, and container `hit_test: false`), avoiding hardcoded RGBA literals or ad-hoc pressed opacity math in `.oxi`.

Order fields inside `LayoutStyle { ... }` from outer flow to local placement:

1. `display` / `flex_direction`
2. Sizing (`width`, `height`, `min_*`, `max_*`, `flex_*`)
3. Alignment (`justify_content`, `align_items`, `align_self`)
4. Spacing (`padding`, `margin`, `row_gap`, `column_gap`)
5. Positioning (`position`, `inset`)
6. `..base_or_default`

```rust
// Good: theme_type owns surface palette and borders; .oxi style owns box geometry.
<Node theme_type={"toolbar"} style_patch={themed_layout(header().layout)}>
    {title}
    {status_badge}
</Node>

style header() {
    layout: LayoutStyle {
        height: px(64.0),
        flex_shrink: 0.0,
        align_items: Alignment::Center,
        padding: Edges::symmetric(px(16.0), px(0.0)),
        column_gap: px(20.0),
        ..row()
    },
    // Let pointer hit-testing fall through layout chrome to interactive children.
    hit_test: false,
}

// Avoid: hardcoded sRGB literals and scrambled LayoutStyle field order in .oxi.
style header() {
    layout: LayoutStyle {
        column_gap: px(20.0),
        height: px(64.0),
        ..row()
    },
    background: color([24, 26, 32]),
}
```

#### Sparse layout and appearance patches `[Review-Only]`

Use a Rust helper when a node overrides just a few theme properties. For example, this toolbar
declares its spacing and bottom border width while inheriting the border color from its role.

```rust
use oxiview_style::{Alignment, Edges, LayoutPatch, Length::Points, StylePatch};

fn toolbar_patch() -> StylePatch {
    StylePatch::layout(
        LayoutPatch::row(Points(12.0))
            .height(Points(44.0))
            .align_items(Alignment::Center)
            .padding(Edges::horizontal(Points(16.0)))
            .border_width(Edges::bottom(1.0)),
    )
}
```

`Edges::symmetric(x, y)` and `Edges::axes(x, y)` take horizontal spacing first.
For `Length` and `f64` edges, `horizontal`, `vertical`, `left`, `right`, `top` and `bottom` set
the other edges to zero logical points. `LayoutPatch::new()` starts empty. `row(gap)` and
`column(gap)` set the flex direction and its gap. `fill()` grows from a zero basis with zero
minimum dimensions, and `fixed()` disables flex shrinking. Chain `size`, `width`, `height`,
`padding`, `margin`, `border_width`, `align_items` and `justify_content` as needed.
`StylePatch::layout(...)` supports local overrides through `with_background`,
`with_border_color`, `with_radii` and `with_opacity`. Use `inert()` on decorative geometry
that should let pointer hits pass through.

### 1.4 Cohesive Component Inputs (`props={...}`) and *Why* Comments `[Review-Only]` `RO-OXI-4`

Bundle multi-field or boolean-bearing component inputs into a named `*Props` or `*Options` struct in `.rs` (using domain enums in place of ambiguous booleans per [style-guide.md](style-guide.md)) and pass it via `props={...}`.

Place `//` comments on their own line solely to record *why*—such as `hit_test: false` pointer pass-through, `z_index` plane ordering, or focus-context boundaries—and omit comments that merely echo adjacent tag names (`// header`, `// footer`).

```rust
// Good: cohesive *Props struct and an invariant comment explaining pointer routing.
let action = ActionButtonProps::primary(ui, Action::StartGame, "Start game");
<Node style={overlay_plane()}>
    // Keep the scrim non-interactive so clicks outside action_button reach the board dismiss handler.
    <Node style={scrim()}/>
    <action_button props={action}/>
</Node>
```

---

## 2. Ordering and Sorting Rules

1. **Top-level file item order (`Source::Module`)** `[Tool: xtask fmt + oxiview-lsp]`:
   1. Top-of-file `//` purpose and mount-lifetime header comment
   2. Optional `crate = ...;` directive (framework test overrides only)
   3. `use` import block
   4. Exported views (`pub view`, `pub(crate) view`), ordered top-down from outer shell to sub-views
   5. Private helper views (`view`)
   6. Styles (`pub style` / `pub(crate) style`, then private `style`)
2. **Pure `.oxi` module items**: forbid raw Rust `struct`, `enum`, `trait`, `impl`, `fn`, `const`, `static`, `type`, and `mod` declarations inside `.oxi` files; define all Rust types, constants, and functions in `.rs` `[Tool: oxiview-lsp + xtask style]`.
3. **`use` import sorting**: merge shared module prefixes and sort `use` paths lexicographically in ascending ASCII order (`rustfmt` style), followed by a single blank line `[Tool: xtask fmt + oxiview-lsp]`.
4. **`<Node>` attribute five-bucket canonical order**: sort `<Node>` attributes monotonically across the five buckets below, and alphabetically by attribute name within the same bucket `[Tool: xtask fmt + oxiview-lsp]`:

   | Bucket | Attributes (alphabetical within bucket) |
   | --- | --- |
   | **1. Identity & Theme** | `id`, `key`, `theme_type`, `theme_variant` |
   | **2. Static Geometry & Appearance** | `auto_scroll`, `style`, `style_patch`, `text_system` |
   | **3. Reactive Bindings** | `bind_content`, `bind_semantics`, `bind_style`, `bind_text`, `bind_*` |
   | **4. Semantics, Focus & Overlay** | `focusable`, `keymap`, `overlay`, `semantics`, `tab_index` |
   | **5. Lifecycle & Event Callbacks *(always last)*** | `on_action`, `on_editor_commit`, `on_focus`, `on_mount`, `on_pointer`, `on_*` |

5. **`style` top-level field order and base spread**: order outer `style` fields as `layout` -> visual surface (`background`, `border_*`, `corner_radii`, `opacity`, `z_index`, `overflow`) -> interaction (`hit_test`, `cursor`) -> explicit `..base`; omit redundant outer `..Default::default()` because `oxiview-syntax` appends it automatically when no `..base` is present `[Tool: xtask fmt + oxiview-lsp]`.

---

## 3. Naming Rules

- **File names**: name files in lowercase `snake_case.oxi` matching the primary view or slot (`screen.oxi`, `sidebar.oxi`, `button_face.oxi`) `[Tool: xtask style]`.
- **`view` names**: name views as lowercase `snake_case` UI region or component nouns (`screen`, `game_panel`, `status_bar`); forbid verb prefixes `render_*`, `build_*`, `make_*`, `create_*`, and `draw_*` `[Tool: oxiview-lsp + xtask style]`.
- **`style` names**: name styles as lowercase `snake_case` layout role nouns (`window_surface`, `play_area`, `header`); forbid redundant `*_style` suffixes `[Tool: oxiview-lsp + xtask style]`.
- **Tag casing**: write the built-in retained container in PascalCase **`<Node>`** (the formatter normalizes the lowercase `<node>` alias) `[Tool: xtask fmt + oxiview-lsp]`. Write custom function component tags in lowercase `snake_case` `[Tool: oxiview-lsp + xtask style]`.
- **Parameter caps**: limit `view` and `style` signatures to at most **`3` parameters** and forbid **`2` or more bare `bool` parameters** `[Tool: oxiview-lsp + xtask style]`.
- **Facade path hygiene**: invoke the public facade macros (`oxiview::{view, oxi_view, oxi_module}`) in application crates rather than hardcoding internal `crate = ::oxiview_core;` directives `[Tool: xtask style]`.

### Theme role literals and catalogs `[Tool: rustc + oxiview-lsp]`

Write literal role names with lowercase ASCII letters, digits and interior hyphens. The
compiler and language server check `theme_type={"toolbar"}` and each literal in
`theme_variant={("button", "button-primary")}`, including a literal paired with a dynamic
expression. Constants and other Rust expressions retain their normal Builder semantics.
Existing TOML rule names such as `button_label` can be referenced through generated constants.

For a theme owned by the application, add `oxiview-macros` to its dependencies and both
`oxiview-macros` and `oxiview-style` to its build-dependencies. Register the full theme in
the application's `build.rs`. Cargo checks it with `Theme::from_toml`, including token
references, palette overrides and numeric bounds, and reruns the build script on edits.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    oxiview_macros::prepare_oxi_theme!("theme.toml")
}
```

Use the same package-relative path in application Rust to expose typed constants for its
declared rules. For example, `[rules.toolbar]` supplies `roles::TOOLBAR` and
`[rules.button-primary]` supplies `roles::BUTTON_PRIMARY`. A digit-leading role gets a
`ROLE_` prefix. The macro reports both rule names if they produce the same Rust identifier.
Group each catalog in its own Rust module when an application has multiple themes.

```rust
oxiview_macros::oxi_theme!("theme.toml");

// The second path declares the complete catalog for this view, including both variant roles.
oxiview::oxi_module!("src/screen.oxi", "theme.toml");
```

Use `node().theme_type(roles::TOOLBAR)` in Rust or import the constant in a view and write
`<Node theme_type={TOOLBAR}/>`. Both file macros accept the optional theme path.
With that association, compilation and editor diagnostics also check every literal role
against the catalog. Omit the second path for views that obtain roles from a parent
application, add rules in Rust, or compose several theme fragments at runtime.

---

## 4. Comment Rules

- **No `//!` or `<!-- -->` comments**: `oxi_module!` emits a leading `const _: ()` dependency tracker inside the enclosing Rust module, so `//!` inner doc attributes fail macro expansion, and HTML `<!-- -->` comments are invalid syntax `[Tool: oxiview-lsp + xtask style]`.
- **File header comment**: begin every `.oxi` file with 1–3 `//` lines stating its UI region and mount lifetime `[Tool: xtask style]`.
- **Exported item Rustdoc**: document every `pub` and `pub(crate)` `view` and `style` item with `///` outer doc comments, which lower onto the generated Rust `fn` `[Tool: oxiview-lsp + rustc missing_docs]`.

---

## 5. Line Length, Wrapping, and Complexity Bounds

- **Whitespace and width**: format `.oxi` sources with 4-space indentation, no tabs, **`<= 100` columns** per line, no trailing whitespace, a single trailing `\n`, 1 blank line between top-level items, and at most 1 consecutive blank line `[Tool: xtask fmt + oxiview-lsp]`.
- **File and view complexity caps**:
  - `.oxi` file length: **`<= 180` lines** `[Tool: oxiview-lsp + xtask style]`.
  - Leading `let` setup statements in a `view` body: **`<= 12` statements** `[Tool: oxiview-lsp + xtask style]`.
  - Visual tag nesting depth inside a single `view` or fragment: **`<= 6` levels** (parser hard ceiling remains `64` `[Tool: oxiview-syntax + fuzz]`) `[Tool: oxiview-lsp + xtask style]`.
  - Attribute `{...}` expressions: **single expression only** (forbid `;`-separated statement blocks `{ a; b }`) and **`<= 3` lines** `[Tool: oxiview-lsp + xtask style]`.
- **Opening tag wrapping** `[Tool: xtask fmt + oxiview-lsp]`:
  - Keep an opening tag on a single line when it has `<= 2` attributes and total line length is `<= 100` columns.
  - Wrap to multi-line when an opening tag has `>= 3` attributes or exceeds `100` columns: place **1 attribute per line**, indented `+4` spaces from `<Tag` (never column-aligned to `<Node `), with the closing `>` or `/>` on its own line aligned with `<Tag`:

```rust
<Node
    theme_type={"board"}
    style={board_surface()}
    bind_content={board_scene(&ui)}
    focusable={true}
    on_mount={record_board_slot(&ui)}
>
    <Node
        key={overlay_key}
        style={overlay_plane()}
        bind_style={overlay_visibility(&ui)}
    />
    {status_banner}
</Node>
```

- **Self-closing tags and child line-breaking** `[Tool: xtask fmt + oxiview-lsp]`:
  - Write empty elements in compact self-closing form with no space before `/>` (`<Node style={spacer()}/>`, `<sidebar props={props}/>`; forbid `<Node></Node>` and `<Node />`).
  - Allow a single inline child (`<Node style={badge()}>{label}</Node>`) only when the opening tag is single-line, there is **exactly 1** short `{expr}` child, and total line length is **`<= 80` columns**.
  - Whenever an element has **`>= 2` children** (forbid `{title}{subtitle}` on one line) or any nested `<Tag>` child, place **1 child per line** at `+4` indent with `</Tag>` on its own aligned line.
- **Compiler, LSP, and Neovim integration**:
  - Every referenced `.oxi` source expands through `rustc` and `clippy -D warnings` `[Tool: xtask lint]`.
  - Parser UTF-8 byte-range invariants across valid and incomplete inputs run in unit, `proptest`, and corpus regression suites `[Tool: xtask test]` and under coverage-guided fuzzing ([fuzz/README.md](../../fuzz/README.md)) `[Tool: oxiview-syntax + fuzz]`.
  - The same formatter backs `cargo xtask fmt [--check]` and `oxiview-lsp` (`textDocument/formatting`). [oxi.nvim](../../editors/oxi.nvim/README.md) connects Neovim to the server for formatting and style warnings (`publishDiagnostics`) `[Tool: xtask fmt + oxiview-lsp + oxi.nvim]`.
