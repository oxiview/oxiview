# Luminous Precision

Luminous Precision is the opt-in optical visual design system and kinetic component pack for `oxiview`. It coexists independently alongside the baseline [Linear Precision](ui-design.md) house style: applications that do not enable the `luminous` facade feature incur zero compile-time, binary, or visual changes. Applications adopt Luminous Precision through [oxiview-luminous](../../crates/oxiview-luminous/src/lib.rs) (re-exported via `oxiview::luminous` when `features = ["luminous"]` is enabled) and can inspect the native showcase in [luminous-precision](../../examples/luminous-precision/README.md). [Design decision](../adr/0079-luminous-precision-visual-pack.md)

Luminous Precision targets native macOS, Windows, and Linux desktop applications rendered directly by `oxiview-scene` (`oxiview-render-wgpu` and `oxiview-render-cpu`). The [opt-in browser showcase](../adr/0082-luminous-precision-webgpu.md) renders the same Rust views on WebGPU. Every control must remain legible, keyboard-operable, IME-safe, and deterministic in both `ObsidianDark` and `PorcelainLight` appearances and under system Reduce Motion.

## Coexistence and promotion criteria

1. **Zero breaking impact on Linear Precision.** Keep `oxiview-widgets`, `oxiview-widgets-extra`, and [ui-design.md](ui-design.md) untouched as the default house style while Luminous Precision matures.
2. **Reuse core semantics and editing.** Build interactive controls on `oxiview-core` focus traversal, `Action`, `Keymap`, inline IME preedit, `OverlayLayer`, and `ScrollViewport` rather than duplicating input or text engines.
3. **Promotion bar.** Luminous Precision may be promoted to the default house style only after all 16 component recipes pass Light/Dark pixel snapshots, keyboard and IME replay, `0.0 FPS` idle settlement checks, and M12 accessibility review.

## Color, OKLCH light field, and dual appearances

Luminous Precision defines 28 paired semantic and optical roles across `ObsidianDark` and `PorcelainLight`, plus a live OKLCH accent-hue parameter (`accent_hue` in `175.0..=320.0` degrees, default `238.0` degrees). All tokens resolve to straight sRGB `Color` values at theme resolution time and convert to premultiplied linear light during rendering.

| Role | Obsidian Dark | Porcelain Light | Use |
| --- | --- | --- | --- |
| `canvas` | `#090A0D` | `#F4F6FA` | Window shell and outermost backdrop |
| `base` | `#0D0F14` | `#FAFBFD` | Primary workbench stage and hero shell |
| `plate` | `#14171F` | `#FFFFFF` | Cards, panels, and elevated controls |
| `well` | `#06070A` | `#ECF0F7` | Recessed tracks, chart stages, and input wells |
| `obsidian_core` | `#0A0C12` | `#FFFFFF` | Pitch-dark high-DR active capsule and comet card interior |
| `glass_fill` | `#10131BCC` | `#FFFFFFDB` | Frosted modal, dock, and HUD backdrop fill |
| `border_hairline` | `#FFFFFF14` | `#0F172A17` | Quiet 1-point resting hairline |
| `border_strong` | `#FFFFFF29` | `#0F172A2E` | Focused containers, keycaps, and dividers |
| `catchlight` | `#FFFFFF24` | `#FFFFFFF2` | 1-point top inset specular bevel highlight |
| `grid_dot` | `#FFFFFF17` | `#0F172A17` | Technical dot-matrix backdrop markers |
| `text_primary` | `#F3F4F6` | `#111318` | Headings, active labels, and primary metrics |
| `text_secondary` | `#9CA3AF` | `#4B5563` | Descriptions, inactive tabs, and metadata |
| `text_muted` | `#6B7280` | `#6B7280` | Placeholders, captions, and axis labels |
| `cta_bg` | `#F3F4F6` | `#111318` | Monochrome porcelain/ink primary action fill |
| `cta_fg` | `#090A0D` | `#FFFFFF` | Label on monochrome primary action |
| `iris` | `#6E7BF2` | `#4F5DE0` | Primary optical accent (OKLCH hue-driven, default 238 deg) |
| `cyan` | `#22D3EE` | `#0891B2` | Secondary chromatic dispersion and telemetry highlight |
| `incandescent` | `#F8FAFC` | `#FFFFFF` | Focal highlight of comet trails and specular arcs |
| `indigo_tail` | `#6366F1` | `#4338CA` | Tapered indigo tail of comet trails |
| `emerald` | `#10B981` | `#059669` | Verified state, healthy status dot, and output bus pulses |
| `amber` | `#F59E0B` | `#D97706` | 120 Hz frame-budget threshold (8.33 ms) and warnings |
| `rose` | `#F87171` | `#DC2626` | Validation errors and destructive actions |
| `error_bg` | `#3B1519` | `#FEE2E2` | Inline error surface |
| `focus_halo` | `#6E7BF26B` | `#4F5DE06B` | 2-point keyboard focus ring |
| `scrim` | `#05060A9E` | `#0F172A4D` | Translucent modal backdrop scrim |
| `scrollbar_idle` | `#94A3B838` | `#47556938` | Floating optical scrollbar thumb at rest |
| `scrollbar_hover` | `#6E7BF294` | `#4F5DE08C` | Floating optical scrollbar thumb on pointer hover |
| `scrollbar_active` | `#22D3EECC` | `#0891B2CC` | Floating optical scrollbar thumb while dragging |

### Contrast floor and dynamic-range law

- Primary body text on `plate`, `base`, and `obsidian_core` must measure at least **12:1** contrast. Secondary labels and primary action labels (`cta_fg` on `cta_bg`) must measure at least **4.5:1**.
- **Pitch-dark contrast floor:** At least 90% of the interior area of an active command row, segmented capsule, or `BorderTrail` card must stay at `obsidian_core` (or crisp white in `PorcelainLight`). Never wash an entire row interior with a milky semi-opaque accent fill; darkness behind the interior is what gives a 1-point incandescent rim perceived HDR brilliance.
- Pair every status color (`emerald`, `amber`, `rose`, `cyan`) with a written label, glyph, or geometric indicator so meaning never relies on hue alone.

## Typography, kinetic text, and micro-geometry

Resolve `Inter` first for interface copy, followed by the native system sans and CJK fallbacks (`PingFang SC`, `Noto Sans SC`, `Microsoft YaHei`, `Hiragino Sans GB`). Resolve `JetBrains Mono` first for metrics, shader identifiers, and keycaps, followed by `SF Mono`, `Cascadia Code`, and platform monospace. Enable OpenType `tnum` tabular figures on all counters, frame times, and table numerals.

| Role | Size / line height (pt) | Weight | Tracking (pt) | Use |
| --- | --- | --- | --- | --- |
| `HeroDisplay` | 34 / 39 | 700 | -0.85 | Stage hero headline (`BlurTextHeadline`) |
| `SectionTitle` | 22 / 28 | 700 | -0.45 | Matrix and modal titles |
| `OdometerDigit` | 23 / 28 | 600 | 0.0 | Mod-10 rolling metric reels (tabular monospace) |
| `CardTitle` | 14 / 20 | 600 | -0.15 | Bento card headings |
| `Body` | 13 / 20 | 400 | 0.0 | Command rows, prose, and descriptions |
| `ControlLabel` | 12 / 16 | 500 | 0.0 | Buttons, segmented options, and switches |
| `MonoMeta` | 11 / 16 | 500 | 0.1 | Telemetry HUD, badges, and status capsules |
| `Keycap` | 10 / 14 | 500 | 0.0 | Shortcut badges (`⌘K`, `ESC`, `⇧⌘L`) |

### Kinetic text rules

- **`BlurTextHeadline`**: Split headlines by whitespace into word spans; stagger entrance by `42 ms` per word, transitioning `opacity: 0 -> 1`, `blur: 10pt -> 0pt`, and `translateY: 14pt -> 0pt` over `520 ms` with `cubic-bezier(0.23, 1.0, 0.32, 1.0)`.
- **`RollingOdometer`**: Clip each decimal digit inside a `28pt` viewport (`Overflow::Clip`) and drive the `0..9` vertical reel with a damped spring (`520 ms` ease-out equivalent); flash the enclosing box border to `cyan` for `360 ms` on bursts.
- **`TextScramble`**: Deterministically decode characters left-to-right over `480 ms` from the technical glyph set `0123456789ABCDEF◈▒░×·` using monotonic `Duration` timestamps.
- **`GraphemeMorph`**: Crossfade per-grapheme clusters (`opacity: 0 -> 1`, `blur: 4pt -> 0pt`, `translateY: 6pt -> 0pt`) staggered at `18 ms` per cluster.

### Geometry and floating optical scrollbars

Lay out on a 4-point grid with `16pt` Bento gutters and `18pt` card padding. Use radii of `4pt` for keycaps, `7pt` for segmented thumbs, `8pt` for buttons and command rows, `10pt` for recessed wells, `14pt` for Bento cards, `16pt` for modals, and `18pt` for hero shells and floating docks.

Every scrollable surface (`LuminousScrollArea`) replaces thick native gutters with a **floating optical capsule scrollbar**: `10pt` total track width, transparent track background, `3pt` transparent inset on all sides yielding a `4pt` pill thumb (`scrollbar_idle` at rest, `scrollbar_hover` on hover, `scrollbar_active` while dragging).

## Optical materials and photometry

### 1. Constant-arc-length `CometBorderTrail`

Measure the highlight's clockwise position by distance along the rounded
rectangle. At a fixed period, continuous trails cover equal arc lengths in
equal time through both straight edges and corners. Reserve the center-origin
`SweepGradient` for `LegacyPolarCompare` in `BorderTrailLab`, where it demonstrates
how constant angular speed changes the apparent speed along a long edge.

Draw a quiet `1pt` hairline around the full perimeter. Build the glow from up
to five rounded paths, each inset by half its stroke width. Align their peaks
at the same fractional position on the current edge or corner. Draw the
tapered indigo tail, cyan body and short highlight over the glow. Use an
incandescent white tip on dark surfaces and a deep indigo tip on porcelain.
Split the gradients at each turn and wrap across the path origin without an
extra cap. Keep the reflection inside the border. Avoid a separate blurred
disk, which forms a visible semicircle when clipped at the edge.

The default `CometTrailOptions` uses perimeter fractions of `0.175` for the
tail, `0.074` for the body and `0.006` for the core. Cap the core length by
preset so a wider control keeps a short highlight.

Choose the intensity independently of the playback mode. The
[optical profiles](../../crates/oxiview-luminous/src/comet/optics.rs) use
logical points and limit the glow depth to fit the available space.

| `CometPreset` | Nominal stroke width | Maximum glow depth | Intended use |
| --- | ---: | ---: | --- |
| `Subtle` | 1.2 pt | 6 pt | Default for controls and command rows |
| `Standard` | 1.45 pt | 9 pt | Interactive cards and the initial setting in case 01 |
| `Showcase` | 1.8 pt | 12 pt | A broader, brighter demonstration |

Use one [`CometClock`](../../crates/oxiview-luminous/src/comet/clock.rs) per
independent animation. Share its `CometFrame` across the highlight and glow.
`SingleComet` defaults to a 4600 ms orbit. `DualFiber` places the second tip
half a turn away. Changing the period affects subsequent frame intervals
without resetting the phase.

Entering `OneShot` starts a single decelerating lap. The default duration is
760 ms and callers can override it with `period_ms` after selecting the mode.
Fade in over the first tenth and out over the last quarter. At completion
leave only the hairline and release frame demand. Use `restart(at)` to replay
from the input timestamp. Editing a slider or preset must leave a completed
pulse at rest.

### 2. Cursor-steered specular rims (`ProximityRimCard` and `CursorGlowingGrid`)

- **Resting state**: Quiet `1pt` `border_hairline` and `0.0 FPS` idle cost.
- **Hover / proximity state**: Set `Style.border_gradient` to a radial gradient centered at the pointer's local coordinates (`incandescent` `0%` -> `iris` `26%` -> `cyan` `52%` -> transparent `76%`), paired with a subtle interior subsurface radial tint (`iris` `0.11` -> transparent).
- **Stable geometry**. Ordinary cards keep an identity transform on hover. Reserve `ProximityRimCard::tilt(true)` for the small labeled sample in case 08. Its container and neighboring controls stay fixed. Reduce Motion suppresses tilt.
- In `CursorGlowingGrid`, an enclosing container translates pointer coordinates into every child tile's local frame simultaneously so adjacent corners across `6pt` seams illuminate in unison.
- Secondary buttons (`LuminousButton`) anchor a tight `92pt` incandescent radial border gradient at the cursor with a `48pt` `0.13`-alpha edge glow and zero continuous spinning.

### 3. `OpticalGlass`, `ProgressiveBlur`, and `PrismLamp`

- **`OpticalGlass`**: `Style.backdrop_blur` of `18..=26pt` over `glass_fill`, `1pt` `border_strong` outline, and `1pt` top inset `catchlight` shadow.
- **`ProgressiveBlur`**: Stack 4 `Primitive::MaskedBackdropBlur` bands (`σ = 1.5, 4.0, 9.0, 16.0pt`) with linear alpha-gradient masks (`1.0 -> 0.0`) along the top and bottom `48pt` edges of scrolling logs. Use `NodeKind::AlphaMask` for foreground list edge fading over glass modals.
- **`PrismLamp`**: A `2pt` horizontal white-hot emitter slit (`transparent -> accent -> #FFFFFF -> accent -> transparent`) paired with two opposing `SweepGradient` cones rendered with `BlendMode::Screen` and `LayerBlur(22.0)`, steered horizontally by a damped pointer spring.

### 4. Two-Tier Frosted Matte vs. Clear Liquid Glass (`ClearGlassStudio`)

The source checkout opts into `BlurQuality::Adaptive` on both rails.
Use the following Rust style for a single pane. The quality setting applies
only to the backdrop. The default `Exact` path remains available when
matching bounded reference images matters.

```rust
use oxiview::style::{BlurQuality, Style};

let pane = Style {
    backdrop_blur: 16.0,
    backdrop_quality: BlurQuality::Adaptive,
    ..Style::default()
};
```

To sample a single backdrop across several panes, supply one
`oxiview::window::Primitive::BackdropGroup` before their foreground
draws. The group takes one sigma, a quality and an array of local
`(Rect, CornerRadii)` pairs converted with `.into()`. Separate draws
sample the earlier panes again. Keep independent groups for backgrounds
that change separately. See [ADR-0085](../adr/0085-backdrop-quality-and-shared-sampling.md).

- **Dual-rail split architecture**: Pair a `52pt` Tier 1 smoked-glass icon rail and a `224pt` Tier 2 translucent workspace glass sidebar (each with independent `Style.backdrop_blur`) against a solid `#0B0C0F` obsidian project stage across a crisp `1pt` vertical glass-to-obsidian seam.
- **Frosted Matte Acrylic (`Clear glass = OFF`)**: `backdrop_blur = 30.0pt`, warm-charcoal matte tint `rgba(26, 29, 34, 0.58)`, and subtle matte border `rgba(255, 255, 255, 0.10)`, diffusing high-DR scenic wallpaper into a calm creamy gradient.
- **Clear Liquid Glass (`Clear glass = ON`)**: `backdrop_blur = 16.0pt`, crystal tint `rgba(255, 255, 255, 0.08)` plus a subtle vertical sky-reflection gradient, crisp `1pt` specular white-alpha refraction rim `rgba(255, 255, 255, 0.26)`, and `1pt` top/left inset bevel catchlight so alpine ridges and dark pine silhouettes refract vividly through the glass.
- **Liquid-glass hover pill**: Inactive workspace navigation rows illuminate on hover with a translucent `rgba(255, 255, 255, 0.16)` capsule, `1pt` specular border, and `1pt` top inset catchlight while active items hold a crisp `#F4F5F7` porcelain pill with `#0F1117` dark ink.
- **Optical physics settlement**: Interpolate `sigma`, tint alpha, specular rim, and `Focus mode` outer wallpaper dim via `LuminousSprings::DYNAMIC_ISLAND`, settling to `0.0 FPS` at rest and snapping immediately under Reduce Motion.

## Dual-speed physical motion and zero-frame idle discipline

All pointer-initiated transitions use analytical closed-form damped springs from [motion.rs](../../crates/oxiview-style/src/motion.rs) with velocity-preserving mid-flight `retarget`:

| Preset | Mass | Stiffness | Damping | Epsilon | Target use |
| --- | --- | --- | --- | --- | --- |
| `SegmentedPill` | `0.35` | `320.0` | `24.0` | `0.05` | Sliding segmented capsule and command row glide |
| `DynamicIsland` | `0.32` | `310.0` | `24.0` | `0.10` | Container width/height morphing without glyph distortion |
| `DockWave` | `0.14` | `200.0` | `14.0` | `0.001` | Floating Optical Dock Gaussian magnification (`σ = 56pt`) |
| `ParallaxTilt` | `0.50` | `220.0` | `20.0` | `0.001` | Card 2D affine parallax and multi-plane depth shift |
| `LoupeFollow` | `0.25` | `320.0` | `24.0` | `0.05` | `2.5x` `OpticalLoupe` pointer chase |

### Mandatory desktop motion contracts

1. **Dual-speed keyboard iron law (`0 ms` lock):** Repeated `ArrowLeft` / `ArrowRight` in `DualSpeedSegmented` and `ArrowUp` / `ArrowDown` in `OpticalCommandPalette` MUST snap immediately (`Duration::ZERO`), bypassing spring lag while pointer hover/clicks retain full spring glide.
2. **Zero-frame idle settlement (`0.0 FPS`).** Use the `UiTree` frame clock and return `Settled` when no animation remains. Pausing live playback holds continuous trails at their current phase and dims the highlight. The border lab still allows an explicit pulse to finish. When hiding a panel, call `CometClock::pause()` to preserve both phase and brightness. Resuming excludes the inactive interval.
3. **Reduce Motion.** Under `ReducedMotionPolicy::Reduce`, suppress comet movement, including lab pulses. Hold the current phase with reduced intensity. A newly mounted trail starts at `REDUCED_MOTION_PHASE` (`0.08` turns). FLIP and `Presence` transitions settle immediately or crossfade opacity within 60 ms. Disable translation and scale for parallax and dock magnification.

## Component recipes (16 primitives and controls)

1. **`AuroraLightField`**: Hero OKLCH 4-octave FBM optical light field with spring-damped pointer luminance. Runs as a shared `wgpu` WGSL fragment pass (`ExternalTexture`) when `features = ["luminous", "gpu"]` is enabled, with a deterministic CPU fallback rasterizer for `oxiview-render-cpu` snapshots.
2. **`BlurTextHeadline` & `RollingOdometer`**: Staggered word reveal and mod-10 rolling metric strip with burst flash halo.
3. **`LuminousButton`**: Monochrome `cta_bg`/`cta_fg` primary button, cursor-steered incandescent `1pt` rim secondary button, optional magnetic spring pull, and blur-bridged state morph (`Commit Frame -> Compiling WGSL -> Committed`).
4. **`DualSpeedSegmented`**: Recessed `well` track, `obsidian_core` spring thumb with cursor catchlight and `680 ms` one-shot switch comet, plus `0 ms` arrow-key navigation.
5. **`SquishSwitch`, `StatusCapsule`, `LuminousKeycap`**: Tactile pill switch with press knob elongation (`16pt -> 20pt`), pulsing telemetry capsule, and bottom-lipped monospace keycap.
6. **`LuminousScrollArea`**: `ScrollViewport` paired with the `10pt` floating optical capsule scrollbar.
7. **`ProximityRimCard` & `FlipMorphDialog`**: Bento card with colorful fluid radial `border_gradient`, stationary content by default, and `⤢` trigger opening a `shared_layout` FLIP modal with `Presence` exit and `ESC` focus restoration.
8. **`OpticalDock`**: Bottom-centered `OpticalGlass` dock applying Gaussian magnification `1 + 0.46 * exp(-d^2 / (2 * 56^2))` and tooltip popovers.
9. **`OpticalCommandPalette` (`⌘K`)** uses an `OpticalGlass` modal up to `580pt` wide with a search `TextField`, an `AlphaMask` edge fade and an `obsidian_core` active pill with a `Subtle` comet. Pointer selection glides on a spring and `↑/↓` selection snaps immediately.
10. **`LuminousTelemetryChart` & `RangeScrubber`**: 100k-point LTTB streaming spline chart (`Live` / `Burst` / `Calm` interpolation), gradient area fade, `8.33 ms` dashed budget line, pulsing 3-ring cursor halo, `OpticalGlass` HUD, and draggable mini-waveform scrubber.
11. **`SpringOscilloscope`**: 140-sample live spring displacement and velocity (`px/s`) trace paired with `DualSpeedSegmented`.
12. **`SignalPulseDag` & `OpticalLoupe`**: Draggable reactive node cards (`Signal<Query>` inline `TextField`, `Memo`, `OpticalGlassPass`, `VirtualTable`), cubic Bézier wires with multi-hop trimmed light pulses, and `Shift`-activated `2.5x` circular zero-copy `NodeKind::Reference` magnifier.
13. **`BorderTrailLab` & `CursorGlowingGrid`** pair a border workbench with a `2×2` shared-cursor obsidian grid. The lab's capsule and card share a clock with a fixed phase offset. Both respond to the four playback modes, three intensity presets, tail and cycle sliders, and pulse replay.
14. **`DynamicStatusIsland`**: 4-state (`Idle`, `Compiling WGSL`, `Frame Profiler` 18-bar sparkline, `Verified ✓`) spring-morphed hardware capsule with velocity-preserving interruption.
15. **`ProgressiveBlurScroll` & `PrismLampHeader`**: 4-layer `MaskedBackdropBlur` render-pass log with legacy-fade comparison toggle, and spring-steered dual-cone prism lamp header.
16. **`AnimatedBeamHub`, `TextScrambleLab`, `MultiPlaneParallaxCard`**: Bidirectional asynchronous cubic Bézier fiber bus into `Vello Hub`, cryptographic scramble / grapheme blur morph readout, and 4-plane (`Z = 0, +12, +26, +42pt`) subpixel-safe 2D affine parallax card.

## Acceptance

Every component in `oxiview-luminous` must pass hermetic unit and headless `UiTree` behavioral tests covering both `ObsidianDark` and `PorcelainLight`, WCAG contrast ratios, pointer spring vs. `0 ms` keyboard lock, IME preedit safety, Reduce Motion fallbacks, and `0.0 FPS` idle settlement. Full-page visual review runs through the `examples/luminous-precision` showcase (`--headless`, `--render <dir>`, and owner-confirmed native 120 Hz review) under the [snapshot conventions](testing-snapshots.md).
