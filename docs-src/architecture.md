# Architecture

## What are the design invariants?

1. `#![forbid(unsafe_code)]` in every crate. The Windows platform layer will be the single reviewed exception, in a future `window-kit`, never in the core crates.
2. L0 crates have zero external dependencies (`path-kit`, `anim-kit`); they are std-only because float transcendentals are std methods. `layout-kit` is `no_std + alloc` (pure arithmetic).
3. The frame path reuses caller-owned buffers in steady state: damage trackers, `DrawList`, painter scratch. Setup-time work (flattening a changed shape) allocates per call in v0.
4. Anti-aliasing is exact coverage (winding integral), not supersampling, on the CPU backend; GPU coverage parity is a render-conformance gate.
5. Every published claim has a consumer in the workspace's tests or benches — `render-conformance` is unpublished dev tooling by declaration.

## How do the layers compose?

The semantic layers below fresco (`color-kit`, `theme-kit`, `a11y-kit`, `input-kit`, `ui-text-edit`, `font-model`, `font-shape`) already exist as estate crates. fresco owns the middle: L0 geometry and animation feed L1 scene/layout, L2 paints and presents through the window facade, L3 adds widgets and conformance, L4 exports (video, waveforms, images, meshes). Damage tracking means a changed subtree repaints its regions, not the frame.

## What is deferred, and where is it recorded?

Text shaping (ADR-0002), windowing (ADR-0003), the GPU backend (ADR-0004; placement and start triggers in ADR-0006), and the reactive/widget layer roadmap (ADR-0001) are deferred by recorded ADR — each with its start trigger, so deferral is a plan, not a gap. The GPU backend's correctness bar is render-conformance parity with the CPU rasterizer.
