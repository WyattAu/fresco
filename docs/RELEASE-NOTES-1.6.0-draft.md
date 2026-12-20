# fresco 1.6.0 (draft - owner ratification pending)

The year's arcs: the 2027 roadmap's S1-S6 (GPU present contract,
damage depth, text depth, widget breadth, accessibility depth), on top
of the quant-scale catalog. Every line oracle-pinned.

**Not yet released.** The version is owner-called: the workspace stays
at 1.2.0 until ratification, and the release chain (1.3.0 first, then
1.6) is the owner's call. Ratification renames the CHANGELOG's
Unreleased section, stamps the date, and bumps the workspace version.

## What lands

- **GPU present contract** (S1): the GP-5 effect set composes in
  `present_scene` with byte-level parity against the CPU raster
  (0/0.00). On-device pacing evidence for both Android devices; the
  browser glass card build-verified across all four wasm gates.
- **Scene-path paint breadth** (S2): premultiplied gradient brushes,
  onion-stack shadows, charts through the scene encode - each
  corpus-pinned, plus the premul double-premultiply fix the corpus
  caught.
- **Damage depth** (S3): L1 partial uploads with a device-space oracle
  and a stale-region contract; the workshop damage-plan derivation;
  the L2 decision closed by measurement (the scene encode at 54 ms
  p50 - full re-record wins, no incremental cache wall owed).
- **Text depth** (S4): the shaping cache (repeat layouts hit cache
  cold-equals-warm), run-aware caret geometry (RTL lines lead at the
  right edge; hit tests invert; mixed-direction labels render with no
  direction bail), registered font chains and honored letter spacing.
- **Widget breadth** (S5): the Menu widget (REQ-W5) with the kestrel
  menu surface migrated; tooltips (REQ-W6); the ScrollPane clip-layer
  rebuild (clips are required trait methods - the no-op-default trap
  is gone - plus the overlay-pass and nested-pane oracles); list
  virtualization-lite with a cost oracle independent of row count,
  proven on the kestrel session feed (240 rows, where the migration
  caught the pane-absolute window bug); the kestrel context-menu
  popup layer.
- **Accessibility depth** (S6): the a11y tree snapshot oracle (the
  tree a screen reader sees, pinned as verbatim text), focus-order
  pins, and the incremental accesskit bridge (REQ-K18: only changed
  nodes re-announced).
- **Android evidence**: boot-game automation (adb input cannot reach
  NativeActivity apps), the GPU-path capture feature, and the
  softbuffer-vs-GPU decision package
  (docs/decision-android-gpu-present-default.md).

## Compatibility

- New crates are additive; no published-crate signatures changed in
  this arc except the widget-kit trait surface at the semver window
  (the ScrollPane rebuild made `push_clip`/`pop_clip` required, and
  `tooltip_box` is new - a custom `WidgetRenderer` implementation
  must add both). The estate consumers are lockstep in this repo.
- `widget_kit::render::shaped_label` behavior change: mixed-direction
  labels now render through the shaped path. Corpus-visible in
  video-kit's `text_rtl` scene, which moved to structural pinning
  under the shaped-corpus feature.
- The semver gate widens to feed-kit, tape-kit, charts, paint-kit,
  widget-kit at the 1.3.0 ratification (the v1.2.0-representable
  surface scope expires with the release).

## The publish drip at this release

| Crate | Candidate reason |
| --- | --- |
| fresco-tape-kit | library, layout-only today |
| fresco-feed-kit | library (R-01..R-03 landed) |

The apps (fresco-game, fresco-android, fresco-webdemo, kestrel-gui,
fleet-dash) stay unpublished; render-conformance keeps `publish =
false` (hard rule 8). Each publish adds its estate.yml `crates:`
entry in the same commit (hard rule 10).

## The gates after this release

- The Android GPU-default flip (evidence complete for both devices;
  recommendation C: after the Pixel GPU capture - the memo in
  docs/decision-android-gpu-present-default.md).
- The GPU-oracle drift policy (ADR-0009, proposed) - the equity
  parity oracle is red-by-diagnosis under it until the mesa
  26.3.2-2 shift is recalibrated or diagnosed upstream.
- The iOS go/no-go spike (S7, 2028's first owner decision).
