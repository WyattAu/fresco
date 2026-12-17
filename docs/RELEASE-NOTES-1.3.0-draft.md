# fresco 1.3.0 (draft - owner ratification pending)

The verification-first release: the quant catalog's GPU present
contract, damage depth, and text depth, every line oracle-pinned.

**Not yet released.** Ratification renames the CHANGELOG's
Unreleased section and stamps the date; the version bump across
workspace manifests is the ratification act (owner-called per
estate rule).

## What lands

- **GPU present contract** (S1): the GP-5 effect set composes in
  `present_scene` with byte-level parity against the CPU raster
  (0/0.00). On-device pacing evidence for both Android devices;
  the browser glass card is build-verified across all four wasm
  gates.
- **Scene-path paint breadth** (S2): premultiplied gradient
  brushes, onion-stack shadows, charts through the scene encode -
  each corpus-pinned, plus the premul double-premultiply fix the
  corpus caught (the GPU path rendered translucent fills darker
  than the CPU raster; opaque-only corpora had masked it).
- **Damage depth** (S3): L1 partial uploads with a device-space
  oracle and a stale-region contract; the workshop damage-plan
  derivation (per-window comp_sigs, semantic panel-component
  pairing, the touching-rect merge fix); the L2 decision closed by
  measurement - the scene encode at 54 ms p50 means full re-record
  wins and no incremental cache wall is owed.
- **Text depth** (S4): the shaping cache (repeat layouts hit cache
  cold-equals-warm), run-aware caret geometry (RTL lines lead at
  the right edge; hit tests invert; mixed-direction labels render
  with no direction bail), registered font chains (`register_font`
  with CSS fallback lists) and honored letter spacing.
- **Android evidence**: boot-game automation (adb input cannot
  reach NativeActivity apps), the GPU-path capture feature, and
  the softbuffer-vs-GPU decision package
  (docs/decision-android-gpu-present-default.md).

## Compatibility

- New crates are additive; no published-crate signatures changed
  in this arc (the semver gate widens to feed-kit, tape-kit,
  charts, paint-kit, widget-kit at this release per the 1.3.0
  scoping decision).
- `widget_kit::render::shaped_label` behavior change: mixed-
  direction labels now render through the shaped path (the former
  mixed-direction bail fell back to per-char). Corpus-visible in
  video-kit's `text_rtl` scene, which moved to structural pinning
  under the shaped-corpus feature.

## The publish drip at this release

| Crate | Candidate reason |
| --- | --- |
| fresco-tape-kit | library, layout-only today; the 1.3.0 semver gate excludes it until publish |
| fresco-feed-kit | library (R-01..R-03 landed), same exclusion |

The apps (fresco-game, fresco-android, fresco-webdemo, kestrel-gui,
fleet-dash) stay unpublished; render-conformance keeps `publish =
false` (hard rule 8). Each publish adds its estate.yml `crates:`
entry in the same commit (hard rule 10).

## The gates after this release

- The Android GPU-default flip decision (evidence complete, memo
  in docs/decision-android-gpu-present-default.md).
- The GPU-oracle drift policy (ADR-0009, proposed) - the equity
  parity oracle is red-by-diagnosis under it until the mesa
  26.3.2-2 shift is either recalibrated or diagnosed upstream.
