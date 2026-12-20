# CHANGELOG

## Unreleased

Everything since 1.2.0 (the quant catalog, S1-S6 of the 2027
roadmap). Proposed release chain: 1.3.0 (the S1-S4 arcs), then
1.6 with the year's arcs per the roadmap's S6 exit - ratification
renames this section (the release-notes drafts: docs/RELEASE-NOTES-1.3.0-draft.md,
docs/RELEASE-NOTES-1.6.0-draft.md).

Additive highlights:

- **GPU effects in the present path** (S1): the GP-5 effect set
  composes in `present_scene` at 0/0.00 parity vs the CPU raster;
  Android pacing evidence for both devices, browser glass card
  build-verified across the wasm gates.
- **Gradients, shadows, charts on the scene path** (S2): premultiplied
  gradient brushes (0/0.49), onion-stack shadows (0/0.05), charts
  scene-path parity (0/0.01); the premul double-premultiply GPU bug
  fixed (found by the corpus the same arc).
- **Damage depth** (S3): L1 partial uploads (device-space oracle,
  stale-region contract), the workshop damage-plan derivation
  (per-window comp_sigs, semantic panel-component pairing), and L2
  closed by measurement (the scene encode at 54 ms p50 makes full
  re-record the winning strategy - no incremental cache wall).
- **Text depth** (S4): the shaping cache (REQ-T6, cache-cold equals
  cache-warm), run-aware caret geometry with hit tests (REQ-T7,
  mixed-direction render with no bail), registered font chains and
  honored letter spacing (REQ-T8).
- **Widget breadth** (S5): the Menu widget with wrapping keyboard
  navigation and action-queue activation (REQ-W5, the kestrel menu
  surface migrated), tooltips with hit-then-ancestor resolution
  (REQ-W6), the ScrollPane clip-layer rebuild (clips are required
  trait methods - a renderer cannot silently skip them - with the
  overlay-pass and nested-pane oracles), list virtualization-lite
  (paint cost independent of row count, proven on the kestrel feed
  where the migration caught a pane-absolute window bug), and the
  kestrel context-menu popup layer.
- **A11y depth** (S6): the a11y tree snapshot oracle (the tree a
  screen reader sees, corpus-pinned as verbatim text), focus-order
  pins, and the incremental accesskit bridge (REQ-K18: only changed
  nodes re-announced - unchanged trees emit silence, single-widget
  changes emit exactly that node).
- **Trust infra**: the boot-game Android automation feature (adb
  injection cannot reach NativeActivity apps), the force-gpu-debug
  capture feature, atomic-write-kit adoption (crash-safe trace and
  best-score writes), cpal 0.18 and vello_common 0.2 -> 0.5 merges
  through the full gate matrix.

## 1.2.0 (2026-12-09)

The browser-present release, plus the backend-agnostic sprite
contract. Additive on top of 1.1.0, with one compatibility note:

Compatibility:

- **`PaintBackend` routes sprites**: `Atlas::draw`,
  `DrawListPainter.painter`, and `GameScreen::paint` now take
  `&mut dyn PaintBackend`. Existing `&mut Painter` call sites coerce
  transparently; the estate consumers (all lockstep in this repo)
  are already on the new signatures. `Painter`'s trait impl
  overrides `draw_image_region` and `has_image_support` so the CPU
  raster keeps drawing through dyn dispatch - the trait's default is
  a deliberate silent no-op, and the probe contract exists so
  callers never rely on it.
- **`window_kit::gpu_present::dims_bytes`** grew the Android
  present-orientation flag (5 -> 6 x u32); callers update the call.

cargo-semver-checks additionally flags three auto-trait / arity
changes, owner-accepted for this release (the estate consumers are
lockstep in this repo): fresco-layout-kit and fresco-widget-kit
lose one auto-trait impl each (the taffy 0.16 tree and the dyn
painter field), and the dims_bytes arity change above.

Additive highlights since 1.1.0:

- **Browser present**: a `web` feature (wasm32) with
  `GpuPresent::from_canvas` - the recorded Vello scene paints and
  presents on a WebGPU canvas, async (wasm cannot block on adapter
  or device requests). Verified in a headed browser on the real
  compositor; desktop code paths untouched.
- **GPU images in the recorded scene**: `PaintBackend::draw_image_region`
  with a `has_image_support` probe; `GpuPainter` records the region
  via a premultiplied-Rgba8 peniko image (identity-keyed cache, one
  blob per atlas) under a clip layer. CPU-vs-GPU image parity:
  block-mean 0 bad / worst 17 / mean 0.90.
- **The Play screen presents on the GPU**: the game screen draws
  through `&mut dyn PaintBackend` - rects, round rects, polys and
  atlas sprite blits all record - when the present path is live.
  The CPU paint remains the oracle reference, the fallback, and the
  pacing row.
- **Android GPU present orientation fix**: on some devices
  (Samsung panel mounts) the Vulkan swapchain delivered our buffer
  Y-mirrored while the scene texture is upright (proven by
  `GpuPresent::debug_dump_scene` on Mali). The dims uniform composes
  pre-flipped on Android (Android-gated, like the bgra flag).
  `debug_dump_scene` (new) dumps the raw scene texture for exactly
  this class of analysis. On-device evidence: the GPU scene path
  delivers 60.8 fps p50 (vsync-capped) vs 35.6 fps softbuffer, and
  text renders crisp on Mali after the 1.1-era glyph contour fix.
- **Glyph contour fix (the 1.1 tolerance lesson)**: `glyph_path` had
  emitted move_to before every outline segment, shattering each
  contour into zero-area fragments that the loose text-parity
  tolerance certified as AA math. Contours now continue across
  consecutive segments, outlines are CPU-flattened (kurbo f64, tol
  0.25) so text is line-only in the scene and backend-independent,
  and the text parity tolerance tightened 30 -> 8.
- **fleet-dash session 4**: every estate text feed (sys-check,
  capability discovery, budgets) renders as a bounded dashboard
  panel; feeds poll at 1 Hz and a missing file is an empty feed,
  never an error.
- **Dependency migrations**: taffy 0.7 -> 0.16, pollster 0.4 -> 1.0,
  vello 0.12.1. wgpu stays 30 (vello pins ^30).

Android still ships the softbuffer present by default (the proven
path); the GPU path is opt-in via `FORCE_GPU_DEBUG` and now renders
correctly on-device.

## 1.1.0 (2026-12-08)

Additive: the GPU scene-painting path. The frame can now be painted
and presented entirely on the GPU - the widget tree records into a
Vello scene, text draws as real glyph outlines, and the presenter
paints the scene directly with no CPU surface and no full-frame
upload. Every increment is oracle-gated against the CPU reference.

- **Widget tree on the GPU** (`GpuWidgetRenderer`, paint-gpu-kit):
  the retained tree paints through a WidgetRenderer into a recorded
  Vello scene; CPU-vs-GPU block-mean 0.11.
- **Glyph outlines** (increment 2): each glyph's outline curves
  become kurbo BezPaths filled at the CPU path's exact pen geometry.
  Text parity against the CPU coverage raster: mean 1.69 - the
  wedge is antialiasing math only.
- **`GpuPresent::present_scene(&Scene)`** (increment 3): the Vello
  renderer lives in the presenter; the scene renders on the GPU then
  the existing integer NN upscale presents it. The same rect op list
  through both paths is block-mean 0/0/0.00 (byte-identical).
- **Game wiring** (increment 4): the menu presents its scene on the
  GPU when the present path is live; the CPU paint remains the
  oracle reference, the fallback, and the pacing row.

No API breaks; the GPU scene path stays behind the existing present
switch.

## 1.0.0 (2026-12-02)

The first stable release. The parity roadmap is fully executed: a
corpus-pinned retained-mode UI engine with a byte-exact CPU reference
raster, a GPU fast path verified pixel-identical against it, shaped
bidi text with IME, contract-level accessibility delivered through
ATSPI, deterministic media cores, and two-vendor on-device evidence.

Highlights since 0.8.7:

- **The GPU ladder (GP-1..GP-5)**: the PaintBackend contract trait,
  Vello scene recording, a wgpu-30 offscreen harness with a
  byte-exact parity oracle, the window-kit present path (integer-math
  NN upscale, pixel-identical), and backdrop blur + glass with the
  shared-kernel composite (blur FNV-pinned 0x3a13f737; tint composite
  pixel-identical).
- **Accessibility closed at the contract**: the AccessKit Label-role
  value-field fix live-verified under a running screen reader; the
  full tree walks with correct roles, names, and states.
- **Measurement plane**: iai instruction benchmarks on the raster
  core and effects (ADR-0022) and alloc-kit frame allocation budgets
  (fill_rect is 0-alloc on the hot path).
- **Two-vendor device evidence**: Pixel 10 Pro (Tensor) and Galaxy
  A53 (Mali, Android 16) - menu safe-area insets, 33-70 fps pacing,
  softbuffer present baseline 7.8ms, starvation self-heal verified on
  both GPU vendors (the screen never stays black; the GPU path
  self-heals to softbuffer on starvation).
- **Release infrastructure**: semver-checked against the 0.8.7
  baselines (19/19 no update required), publish pipeline scripted and
  rehearsed, the chronological ledger index, and announcement-grade
  release notes.

19 crates publish at 1.0.0 in dependency order. The GPU backend
`fresco-paint-gpu-kit` remains in-workspace (publishes when the
on-device trigger fires); Android ships the software present path
with the self-healing guarantee; iOS remains decision-gated.

## 0.9.0-rc.2 (2026-12-01)

The second release candidate: the parity roadmap's GPU ladder is
complete (GP-1 through GP-5), accessibility is live-verified at the
ATSPI contract level, and the device sweeps are current. 555
workspace tests; byte-exact oracles on the CPU↔GPU boundary.

- **GP-4 `fresco-paint-gpu-kit`** (unpublished, in-workspace):
  Vello scene recording (GP-2.1), the wgpu-30 offscreen
  render/readback harness with a byte-exact parity oracle (GP-3,
  measured deltas ≤ 0.02 mean on Vulkan), and the window-kit wgpu
  present path (integer-math NN upscale, byte-exact with the CPU
  blit; `FRESCO_GPU_PRESENT=1`, softbuffer fallback).
- **GP-5 effects**: `paint_kit::effects` - deterministic gaussian
  kernel + region-clamped backdrop blur (corpus FNV-pinned
  0x3a13f737) and the `glass_card` composite; the GPU pass consumes
  the same kernel taps and the same integer blend formula
  (`blend_rect_solid`), pixel-identical in the tolerance oracle.
- **Accessibility**: Label-role nodes carry their text via the
  AccessKit `value` field per contract - the live ATSPI walk shows
  label Name populated (was empty). AK-3's machine verification is
  complete; the ORCA-audible demo remains the human step.
- **Menu safe-area insets**: fresco-game + kestrel-gui render with
  proper margins on tall aspect ratios (was flush to the corner).
- **Android**: fresh APK builds verified installed and launching on
  a Pixel 10 Pro and a Galaxy A53 (Android 16).
- 19 crates remain published at 0.8.7; the 0.9.0 line publishes at
  1.0.0 (corpus clock ~2026-12-24).

## 0.8.7 (2026-11-26)

Consolidates the 0.8.7 cycle (2026-11-15 through 2026-11-26): the game,
fluid, animation, audio, video, and consumer-shell arcs, four new
crates, and two new ADRs. 510 workspace tests; verified on device at
60 fps on a Pixel 10 Pro, an A53, and a Galaxy S7 (API 26).

- New crate `fresco-game`: the deterministic 2D game (sprite atlas,
  grab-and-fling input, targets and score, combo chains, drift,
  widget-kit menu, pause and menu navigation, persisted high score,
  SFX through audio-kit, glTF-imported skinned-and-animated dancer,
  SPH water pool with two-way coupling, HUD below the status bar
  inset).
- New crate `fluid-kit`: SPH particle fluid solver (CFL stepping,
  XSPH smoothing, velocity and acceleration ceilings).
- New crate `three-kit`: animation clip text importer, a
  depth-capped JSON parser, and a glTF 2.0 subset loader (mesh,
  skin, animation samplers; base64 data URIs; component-size-aware
  accessor reads).
- New crate `audio-kit`: deterministic synth core (oscillator,
  envelope, clip render, mix), the SilentSink output backend, and
  WAV export.
- New crate `video-kit`: deterministic video export (ADR-0005) - a
  timed frame loop over paint-kit surfaces, a BMP-sequence oracle
  sink, an ffmpeg mp4 pipe backend with audio muxing behind a
  default-off feature, and a renderer corpus (per-frame FNV golden
  keys across shapes, shadows, paths, gradients, widgets, clipped
  layers, and damage-planned widget timelines) with a stress bench.
- New crate `kestrel-gui`: the consumer application shell (desktop
  windowed shell, Android packaging, the fresco game integrated,
  persisted-best display, button click audio, the game-to-menu
  loop).
- text-kit: realfont, embedded DejaVu Sans glyph rendering with
  notdef semantics.
- fresco-android: logical-resolution rendering (raw physical pixels
  land 3x off on 3x screens).
- widget-kit: buttons render their label text (the label string was
  previously never drawn), region clips fixed.
- paint-kit: band-span clamp plus a solid-fill fast path, and the
  shared blit gained an integer-scale row-repeat path (A53 33 fps
  bottleneck).
- Decisions: ADR-0005 (deterministic video export; the CPU render is
  the corpus), ADR-0006 (GPU paint backend placement in
  `paint-gpu-kit` and its measurable start triggers), and the
  approved decision queue (persist storage relocation, SPH CFL+XSPH
  hardening, ball-pool impulse exchange, menu keyboard
  accessibility).

## 0.5.1 (2026-11-07)

Gate A evidence, collected on a live display.

- Fix: the winit backend created each softbuffer surface without an
  initial resize - softbuffer 0.4 requires one resize before the
  first buffer_mut, and because the recorded size already matched
  the window, the first present skipped it and panicked. Found by
  the new Gate A pacing example on its first real-window run (the
  fake-backend tests never exercise the platform surface).
- New example `gate_a_pacing` (window-kit): opens a real window,
  renders the phone settings screen every frame through the CPU
  reference, presents via softbuffer, measures present-to-present
  intervals and paint+present cost over 300 frames, prints stats,
  exits.
- Measured (X11/Wayland session, 360x640): paint+present mean
  2.6 ms, p50 1.8 ms, p99 10.7 ms; present-to-present mean 2.6 ms;
  297/299 frames (99.3%) within the 16.7 ms 60 Hz budget. Provisional
  Gate A verdict: winit pacing is sufficient for kestrel; the outlier
  tail (54 ms max, first frames) needs a longer soak.

## 0.5.1 (2026-11-07)

Gate A soak: the verdict is definitive.

- `gate_a_pacing` gained a `GATE_A_FRAMES` env override; a 3000-frame
  soak (release build, ~90 s continuous rendering on the live
  display) measured paint p50 0.27 ms, mean 0.44 ms, p99 1.7 ms, one
  86 ms compositor hiccup (0.03% of intervals), 100.0% of frames
  within the 16.7 ms budget. Full paint uses ~1.6% of a 60 Hz frame.
- Gate A verdict: definitively sufficient for kestrel. The earlier
  2.6 ms means were a debug-profile binary; release is ~10x faster.

## 0.5.0 (2026-11-07)

Gate C milestone: the backend swap is instrumented and measured.

- `paint_tree_plan_with`: the damage-plan path drives any renderer,
  so the strip backend serves damaged frames with the real widget
  renderer (proof test: region repaints over the previous frame are
  byte-identical to full strip renders).
- Gate C measurement test: the 360x640 settings tree painted 60
  frames per backend. CPU reference: mean 5.7 ms, p99 8.1 ms.
  Sparse-strip: mean 60.5 ms, p99 103.8 ms - the strip path's cost
  is dominated by the micro-font rendered as hundreds of 1x1 rect
  fills; native glyph runs (vello text) are the obvious next lever
  before any swap decision. Numbers reported, never asserted.
- Workspace versions synced at 0.5.0.

## 0.5.1 (2026-11-07)

Docs-gate hygiene: estate doc-lint and spec-audit now PASS at tier k.

- Em-dashes removed from AGENTS.md and the 0.4.x CHANGELOG entries
  (DOC-STYLE section 1).
- AGENTS.md gains the "Where the truth lives" table (SPEC-CORE
  section 3); ARCHITECTURE.md fence gets a language and its table
  matches the compact style.
- llms.txt regenerated: crate list includes widget-kit (and the
  strip-renderer + sparse-strip features), REQ families current
  through REQ-K/T/W, backends section documents the Gate C
  measurement, commands and rules current.

## 0.4.12 (2026-11-07)

Phase 4.1 completion: widget-level rendering on the strip backend.

- `widget-kit` (feature `strip-renderer`): `StripListPainter`, a
  `WidgetRenderer` over `StripTarget` mirroring every CPU chrome
  method's geometry (labels as 1x1 micro-font rect fills, buttons and
  select headers with native strip shadows and ring-inside focus,
  checkbox, text field, tabs, tree rows, clips).
- `paint_tree_with`: drive the tree through any `WidgetRenderer`.
- Widget-level parity test: the 360x640 settings tree through both
  backends - all crisp geometry holds the one-step oracle; the only
  divergences (2478 px = 1.07%, budget 2%) are the shadow falloff
  bands around the button, the documented CPU-SDF-vs-vello-gaussian
  exception. Tree rows and labels byte-exact.
- The damage-plan path can now drive the strip backend with the real
  widget renderer.

## 0.5.5 (2026-11-08)

Backgrounds family expansion: 5 new procedural backgrounds - Waves
(layered translucent sine bands), GradientMesh (per-pixel soft
radial blob blend), Particles (drifting hashed field with wrap),
NoiseField (per-cell hashed static), Beams (rotated translucent
strips). Backgrounds family now 9 components; visual review of the
contact sheet softened NoiseField defaults (density 0.4 -> 0.25,
dimmer color) after seeing it dominate the sheet.

## 0.5.4 (2026-11-07)

Charts expansion: 12 of 22 plychart types ported, all visually
verified through the exact-coverage rasterizer.

- New charts: AreaChart, Multiline, Histogram, StackedBar,
  Candlestick (OHLC body + wick), Heatmap (two-stop ramp),
  Correlation (diverging red/green), Treemap (slice-and-dice),
  Waterfall (floating bars + connectors), Gauge (polar arc segments +
  needle - first polar rendering, no rotation transforms needed),
  Pie (triangle-fan wedges), Radar (polygon web + data polygon).
- Chart catalog page v2 (5x4 grid of 21 charts), deterministic,
  FNV-golden; visually inspected - no stack defects found, minor
  cosmetic only (8-segment wedge approximation).

## 0.5.3 (2026-11-07)

New crate `fx`: the solid-fx + plychart capability catalog lands in
fresco.

- First nine components across three families: backgrounds
  (GridPattern, DotPattern, FlickeringGrid, StarField), text effects
  (CountUp, ScrambledText, ShimmerText), charts (Sparkline, BarChart,
  LineChart - geometry ported from plychart's conventions).
- Architecture: parameter structs + deterministic
  `draw(Fx, t)` methods; randomness from a seeded splitmix64 PRNG
  (`FxRand`, `cell_hash`); text through the 3x5 micro-font; charts
  via path-kit polygon fills. No OS randomness, no wall clock -
  golden-galleried.
- fx gallery: 9-component catalog grid, determinism-asserted,
  FNV-golden-hashed (alpha + RGB), time-varying-output asserted,
  BMP artifact written for device review.
- Catalog target: solid-fx 218 components (TextAnimations 33,
  Animations 38, Backgrounds 64, Components 48, Micro 35) + plychart
  22 chart types. 9/240 shipped; families follow the same pattern in
  subsequent releases.

## 0.5.2 (2026-11-07)

Fresco inspector: tracing, frame capture, recording, and analysis.

- `window-kit::inspector`: `Inspector` attaches to any render loop -
  per-frame pixel-diff analysis (what changed vs the previous frame),
  BMP frame recording at a configurable cadence, platform screen
  captures via scrot/grim/import, a `trace.json` manifest (per-frame
  cost, interval, changed pixels, hash), and an `analysis.txt`
  report (paint percentiles, change ratios, identical-frame count,
  change hotspot). Optional video encoding via ffmpeg. Artifacts land
  on disk as frames complete, so review can happen mid-run.
- Env-driven config: `GATE_A_RECORD`, `GATE_A_RECORD_EVERY`,
  `GATE_A_SCREEN_EVERY`, `GATE_A_DIR`; explicit
  `Inspector::with_dir` for non-env callers.
- The gate_a_pacing example records when `GATE_A_RECORD=1` and
  writes the full artifact set at exit.
- Inspector unit tests: BMP header/content validity, per-pixel
  changed counting, disabled-recording no-op.

## 0.4.11 (2026-11-07)

Phase 4.4 scaffolding: pacing instrumentation.

- `widget-kit` gains a pacing harness: render a phone-proportioned
  settings screen (360x640, every 3.2 control except the text field)
  120 times through the CPU reference, assert all frames
  byte-identical, and report mean/p50/p99/max wall-clock per frame
  (printed, not asserted - the machine is shared and the present
  path is out of scope until kestrel). Measured on the dev machine:
  mean 6.5 ms, p50 5.2 ms, p99 24.8 ms.
- The rendered screen doubles as the device showcase artifact: the
  settings screen was pushed to a phone and visually verified
  (micro-font labels legible on screen).

## 0.4.10 (2026-11-07)

Phase 4.3: sweep gradients on both backends - gradient-kind oracle
coverage complete.

- `paint-kit`: `SweepGradient` (center, start/end angles in radians
  from +X, clockwise in Y-down - the vello convention) with device
  space angle evaluation; `Paint::Sweep` +
  `From<SweepGradient>`. `StripTarget::fill_sweep` mirrors it via
  vello's `SweepGradientPosition`.
- Parity: sweep joins the fixture suite with the strict one-step
  oracle, zero budget (probe-verified convention match:
  t = ((atan2 - start) mod 2pi) / ((end - start) mod 2pi), pad
  beyond). `SweepGradient` unit test covers interpolation, span-end,
  pad, and wrap semantics.

## 0.4.9 (2026-11-06)

Phase 4.3 completion: shadows reach the widget chrome, with the
damage story extended to carry them.

- `button_frame` and the `select` header draw a soft drop shadow
  (sigma 3, near-black, luminance-only so CVD-neutral - no palette
  field) before their rounded fills.
- `paint_tree_plan` inflates every damage region by
  `SHADOW_MARGIN` (10 px) before pixel-aligning: shadowed widgets
  paint up to the margin beyond their rect, and uninflated regions
  leave stale shadow bytes. Load-bearing, verified by falsification:
  removing the inflation fails the appearance proof on 389 stale
  falloff bytes.
- Gallery hashes re-bootstrapped for the shadowed chrome.

## 0.4.8 (2026-11-06)

Phase 4.3: shadow stage 2 - the strip backend.

- `StripTarget::fill_shadow_round_rect`: vello's native analytic
  gaussian (`fill_blurred_rounded_rect`) with the same extent and
  sigma conventions as the CPU reference; respects the clip stack
  (contained draws run directly, corner-cutting draws under a clip
  layer, disjoint suppressed).
- Shadows remain excluded from the per-pixel parity gate by
  documented design: vello's convolution gives 50% coverage at the
  silhouette edge while the CPU SDF starts at 100% - structurally
  verified instead (falloff present near the edge, monotonic outward,
  transparent beyond the cutoff, opaque center).

## 0.4.7 (2026-11-06)

Phase 4.3: SDF shadow primitive (CPU reference).

- `Painter::fill_shadow_round_rect`: per-pixel signed distance to the
  rounded-rect silhouette, alpha = exp(-d²/2σ²), composited as
  premultiplied color. Extends 3σ beyond the rect; callers that clip
  or damage-track must account for the extent. Three unit tests:
  monotonic falloff, interior exactness, surface-bounds safety.
- Showcase artifact rendered for device inspection. Widget-chrome
  integration is deferred until shadowed widgets carry an inflated
  damage extent (a shadow by definition paints outside the widget
  rect); the sparse-strip side wires vello's native
  `fill_blurred_rounded_rect` in a later slice.

## 0.4.6 (2026-11-06)

Phase 4.1 close: damage-plan rendering on the strip backend.

- Proof test: a two-card scene rendered with the compositor model
  (previous frame + clip-confined region repaints, regions from
  scene-kit's `DamageTracker`) is byte-identical to a full
  re-render - the damage story is now backend-complete. `None`
  passes the previous frame through untouched.
- Frame A / damaged B / full B artifacts written per run for device
  inspection.

## 0.4.5 (2026-11-06)

Phase 4.1: clip support on the sparse-strip backend.

- `StripTarget::push_clip`/`pop_clip`: an intersecting clip stack.
  Axis-aligned rect draws (solids and gradients) scissor exactly by
  rect intersection - the paint stays in device space and coverage is
  identical to a clip layer; rounded rects draw under a vello clip
  layer when the clip cuts corners, directly when the clip contains
  the shape, and not at all when disjoint. This is the machinery the
  damage-plan path needs to drive the alternative backend.
- Parity: clipped sequences (solid band, gradient window, nested
  intersection) hold the one-step oracle with zero budget; clip BMP
  artifacts written per run.
- Unit tests: clip confinement, disjoint-clip suppression (an empty
  clip entry is distinct from no clip - the first cut got this
  backwards and the test caught it).

## 0.4.4 (2026-11-06)

Phase 4.3: rounded corners reach the stock widget chrome.

- `button_frame` and the `select` header draw rounded (r = 6) with a
  ring-inside-the-rect focus style: the fill insets 1.5 px and the
  focus-ring color shows as a border within the widget rect. This
  preserves the damage invariant that a widget paints strictly inside
  its rect (nothing bleeds into neighbors).
- Checkbox, tabs, tree rows, and select option rows stay sharp-corner
  (they tile or are too small for corners to read); borders on sharp
  widgets unchanged.
- Gallery golden hashes re-bootstrapped (button/select chrome
  changed). CVD per-widget and damage proof tests pass unchanged -
  focus distinctness and damage correctness survive the restyle.
- Parity fixture + gallery BMP/PNG artifacts pushed to a phone
  screen: rounded corners, gradient ramps, and blends visually
  confirmed end to end.

## 0.4.3 (2026-11-05)

Phase 4.1: damage-plan rendering (headless form of damage-region
re-encode).

- `widget-kit`: `paint_tree_plan` - paint the tree constrained to a
  scene-kit `FramePlan`. `Full` delegates to `paint_tree`; `None` is
  a no-op; `Regions` paints once per non-overlapping region with the
  painter clipped to it (scene-kit `take_plan` guarantees
  non-overlap, so every pixel is drawn exactly once).
- Rendering-boundary correctness detail the proof test caught: damage
  clips are pixel-aligned (floor leading edges, ceil trailing edges) -
  a widget edge at a fractional pixel blends into that pixel on a full
  render, and a sub-pixel scissor would leave stale bytes behind.
- Proof tests: a checkbox toggle and a tree-selection move repaint
  byte-identical to full renders; a `None` plan provably leaves the
  frame untouched; region mode produces at most two regions for a
  one-widget change (no full-repaint fallback).
- `Rect2D` is now re-exported from widget-kit (widget rects are
  layout geometry).

## 0.4.2 (2026-11-05)

Phase 4.3 groundwork: rounded-rect fills on both backends.

- `paint-kit`: `Painter::fill_round_rect` (CPU reference: kappa
  quarter-circle cubics through the winding raster) and
  `StripTarget::fill_round_rect` (kurbo RoundedRect on the sparse-strip
  pipeline), radius clamped to half the shorter side on both.
- Parity: rounded-rect draws join the shared fixture. Interior pixels
  hold the one-step oracle; corner arcs carry an explicit 2% pixel
  budget (measured 0.72%): independent curve flattening parameterizes
  the same quarter-circle cubics differently, so a thin corner-edge
  band diverges. Budget and measurement are documented in the test.
- Strip unit test: rounded rect covers its center exactly and leaves
  the square corner empty.

## 0.4.1 (2026-11-05)

Phase 4.1: gradient parity.

- `paint-kit` `sparse-strip`: `StripTarget::fill_linear` and
  `fill_radial` (device-space axes, straight opaque stops, pad
  clamping); `Paint` gains `From<LinearGradient>`/`From<RadialGradient>`.
- `render-conformance` parity fixture extended with linear and radial
  gradient draws. The strict oracle holds unchanged: every pixel
  within one channel step, zero mismatch budget (sRGB premultiplied
  interpolation on both sides; stops must be opaque so premultiplied
  and straight bytes coincide).
- Parity BMP artifacts (cpu + strip) written per run to
  /tmp/opencode for visual inspection.

## 0.4.0 (2026-11-05)

Phase 4.1 groundwork: sparse-strip backend + Gate C parity harness.

- `paint-kit` gains the default-off `sparse-strip` feature:
  `StripTarget` delegates the same fill-rect draw calls to vello_cpu
  0.2's sparse-strip pipeline (single-threaded dispatch, quality-first
  f32 rasterization), with `strip_into_surface` for engine consumers.
- `render-conformance` gains the `parity` feature: a shared rect
  fixture (opaque, semi-transparent, overlapping, edge-adjacent, and
  boundary-clipped draws) rasterized through both backends and
  compared with a strict oracle - every pixel within one channel step,
  zero mismatch budget, plus a vacuity check that a deliberately wrong
  buffer fails. Measured: mismatch_frac=0.00000, max_delta=1.
- This is Gate C's second option (hybrid CPU sparse-strip) made
  swappable by construction: the CPU reference stays primary until a
  measured decision says otherwise (ADR-0004). CI runs the parity gate
  through --all-features.
- Latent convention quirk surfaced by the harness and left documented:
  widget-kit's stock renderer calls `Solid::premul` with straight
  palette bytes - exact for the opaque palettes it uses, wrong for
  future semi-transparent ones (goldens bake the current convention).

## 0.3.7 (2026-11-04)

Phase 3.2 close: select widget.

- `widget-kit`: `Select` dropdown - closed shows the selected option
  with a caret; click opens, click on an option commits + closes,
  header click closes, empty space is ignored. Up/Down (focused) open
  and step with immediate commit; Enter closes. Layout height grows
  with the open state (header + one row per option). A11y emits
  ComboBox with the selected name; AccessKit bridge emits
  Role::ComboBox.
- Gallery gains the select (every 3.2 widget now has a golden entry);
  hashes re-bootstrapped. CVD per-widget suite covers the open
  dropdown's visibility.

## 0.3.6 (2026-11-04)

Phase 3.4 close: per-widget CVD verification.

- `theme_gallery`: widget_states_stay_distinct_under_cvd_variants -
  checkbox checked/unchecked, button focus ring, tree selection, and
  the active-tab marker each stay pixel-distinct under protanopia,
  deuteranopia, and tritanopia simulations. This is the roadmap 3.4
  claim: CVD variants verified per widget, not just per palette.
- `DrawListPainter::tab_strip` implemented (strip fill, per-tab boxes,
  active-tab fill + text-color underline marker, focus border); TabList
  previously rendered nothing through the stock painter.

## 0.3.5 (2026-11-04)

Phase 3: tree-lite widget.

- `widget-kit`: `TreeList` (flat rows with depth and expand state);
  visibility derived (a row shows only when every ancestor is
  expanded), so collapsed subtrees vanish from rendering, hit testing,
  and keyboard selection alike. Click selects + toggles (empty space
  does nothing); Up/Down step visible rows, Left/Right collapse/expand
  (Left on a leaf climbs to the ancestor). `NavKey::Up`/`Down` added in
  `window-kit`. A11y emits `List` with the selected row name. Gallery
  includes the tree; golden hashes re-bootstrapped. 8 tree tests.

## 0.3.4 (2026-11-03)

Phase 3: text rendering path.

- `text-kit`: 3×5 micro-font covering all printable ASCII:
  deterministic per-character coverage bitmaps, integer scaling, glyph
  ids aligned with the FakeEngine shaper.
- `widget-kit`: `WidgetRenderer::label_text` blits micro-font glyphs
  per pixel (premultiplied coverage blend); labels now show
  distinguishable characters instead of solid placeholder boxes.
  Gallery gains a per-character distinctness test.

## 0.3.3 (2026-11-03)

Phase 3 continued: ScrollPane and TabList.

- `widget-kit`: ScrollPane (clipped viewport, wheel clamped to content
  bounds, children translated by scroll offset, flex-shrink-0 overflow
  semantics in layout-kit so scroll content keeps its natural height);
  TabList (click cycles, focused Left/Right steps, active tab rendered
  in the focus color). Both emit audited a11y roles (List, TabList) and
  render through the stock renderer with clip support.
- `layout-kit`: flex overflow now follows CSS flex-shrink-0 semantics
  (zero-shrink children keep their basis and overflow the container, so
  the scroll-pane case) instead of the old even-reduction fallback.
- `paint-kit`: Surface implements Default (1x1 transparent) for
  panic-free test fallbacks.
- Facade: hit testing applies ScrollPane offsets while descending, so
  pointer coordinates are viewport-correct at any scroll position.

## 0.3.2 (2026-11-03)

Phase 3.4: theme-driven styling.

- `widget-kit` theme adapter: `seed_graph()` (WCAG-audited dark seed),
  `variant_graph()` / `variant_colors()` (Light, HighContrast,
  Monochrome, CVD-deuteranopia via theme-kit's Oklab retinting),
  `colors_from_graph()` (roles to widget palette). Theme gallery test:
  every variant audits clean through theme-kit's gate, renders
  deterministically, and has distinct pixels.
- Deps: theme-kit 0.1.1, color-kit 0.1.

## 0.3.1 (2026-11-03)

Phase 3 continuation.

- `widget-kit`: TextField over ui-text-edit (caret-accurate insert,
  backspace, delete, Home/End/Left/Right); AccessKit bridge behind the
  default-off `accesskit` feature (roles, toggled state, text-entry
  values, update-level focus); widget gallery golden-hash suite (dark,
  light, high-contrast palettes; alpha and RGB checked apart; strict
  determinism compare).
- Facade: `Event::KeyNav` with `NavKey` (Backspace, Delete, arrows,
  Home, End, Tab, BackTab); winit maps named keys. `NavKey` re-exported
  through widget-kit.
- window-kit is now a default-features-off dependency at the workspace
  level (winit becomes opt-in per consumer).

## 0.3.0 (2026-11-01)

Phase 3 scaffolding (controls).

- `layout-kit` v2: the `LayoutEngine` contract (`NodeStyle` subset, add
  leaf/container, compute, read rects). New estate flow engine: rows and
  columns with gaps, grow distribution through the flex solver, recursive
  main/cross content sizing. Taffy 0.9 backend behind the default-off
  `taffy` feature (Gate B: adoption measured on kestrel screens).
- `widget-kit` (new): retained widget model (Label, Button, Checkbox,
  Row, Column, Spacer), pointer hit testing with click pairing,
  wrapping Tab focus chain (876), Enter/Space activation (875),
  a11y-kit tree emission with clean audits and tri-state checkbox
  values, `WidgetRenderer` contract plus a paint-kit stock renderer
  (label text pixels are a placeholder box until the consumer wires the
  text-kit glyph path). Gate D spike: retained-props API shape.
- Workspace: version 0.3.0; layering extended (L3 controls).

## 0.2.0 (2026-11-01)
## 0.9.0-rc.1 (2026-11-29)

First release candidate: the 0.8.7 cycle plus the parity arcs.

- Text parity: shaped labels through Parley (opt-in, dlopen
  fontconfig), IME composition (preedit/commit/cancel), 4-script
  font-fallback verification (Latin, Hebrew, Arabic, CJK).
- A11y parity: AccessKit bridge audit extensions, keyboard parity
  over the full widget set, ATSPI delivery adapter (a11y_server)
  verified live on the Linux accessibility bus.
- Audio: CPAL real-device output backend (first audible sound).
- Science stack: wave-kit (ngspice/CSV), image-fx (ImageMagick-class
  ops), mesh-kit (STL/OFF + projection) - all corpus-pinned.
- Web: every crate compiles clean for wasm32-unknown-unknown;
  fresco-webdemo renders the widget panel byte-exactly vs native
  (three-way key equality: wasm == JS hash == native x86_64).
- Publish: 19 crates live on crates.io at 0.8.7 (fresco-* namespace);
  the science crates follow at 0.9.0-rc.1.
- GPU ladder opened: GP-1 paint backend contract (trait PaintBackend)
  shipped; GP-2 paint-gpu-kit Vello backend is the next increment
  (ADR-0006).
