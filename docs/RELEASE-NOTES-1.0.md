# fresco 1.0

**A modular retained-mode UI engine for Rust — deterministic by contract, verified to the byte.**

fresco is the estate's "modular Qt": Qt's architecture (retained scene graph,
damage-tracked compositing, widget layer over a paint core), rebuilt with Rust's
ownership rules, no C++ runtime, and a verification story that most rendering
engines never attempt — *every rendered frame is pinned, hashed, and
diffable*.

---

## What 1.0 means

fresco 1.0 is a corpus-pinned, oracle-verified UI engine with a split CPU/GPU
paint stack:

- The **CPU raster is the reference**: an exact-coverage analytic rasterizer
  whose output is byte-deterministic on every platform — x86_64, aarch64,
  wasm32. Every rendered frame in the corpus carries an FNV golden key; any
  change that shifts a pixel fails CI with the exact frame named.
- The **GPU path is verified against that reference, to the byte**: the Vello
  recording backend renders through wgpu-30 and its output is compared with
  the CPU blit by instruction-exact oracles — the present-path upscale and
  the blur/glass composite are pixel-identical with their CPU counterparts
  (measured deltas 0.00 block-mean on Vulkan).
- **Accessibility is delivered at the contract level**: the AccessKit bridge
  emits roles, labels, and states; the ATSPI delivery was verified with a
  live walk under a running screen reader — including the Label-role `value`
  contract fix that makes text announce correctly.
- **Text is shaped**: bidi-correct shaping through Parley with embedded
  fonts, IME preedit inline in the field, RTL corpus coverage, CJK fallback.
- **Everything runs on-device**: the same workspace builds the Android
  showcase apps (NativeActivity + winit + softbuffer), verified on a Pixel
  10 Pro, a Galaxy A53 (Android 16), and a 2016 Galaxy S7 (API 26) at 60 fps.

555 workspace tests. Every crate carries the estate's Tier-A lint profile:
`#![forbid(unsafe_code)]` in every lib (the one sanctioned exception is the
Android FFI shell), `missing_docs = deny`, `unwrap/expect/panic/indexing =
deny`.

## The numbers

Measured on the devices, not claimed:

| Metric | Value | Where |
|---|---|---|
| Workspace tests | 555, all green | CI on every commit |
| CPU↔GPU present parity | byte-exact (0 differing bytes) | offscreen oracle, Vulkan |
| Blur/glass parity | 0 / 0 / 0.00 block-mean | two-vendor GPUs |
| Softbuffer present cost | 7.86 ms (Pixel 10 Pro) / 7.84 ms (A53) median | on-device pacing rows |
| Widget paint cost | 1.0–2.7 ms median per frame | on-device pacing rows |
| Frame rate | 33 fps in-game / 70+ fps menu-heavy (60 Hz panel) | on-device pacing rows |
| Render instruction counts | pinned by iai benchmarks (ADR-0022) | `cargo bench --bench iai` |
| wasm target | compiles clean, three-way runtime byte-proof | verified 2026-11-28 |

## What's in the box

Nineteen published crates (all on crates.io), one dependency-ordered family:

| Layer | Crates |
|---|---|
| Foundations | `fresco-path-kit`, `fresco-layout-kit`, `fresco-scene-kit`, `fresco-anim-kit` |
| Paint | `fresco-paint-kit` (CPU reference raster), `fresco-window-kit` (winit facade + software present + self-healing GPU present) |
| Widgets & text | `fresco-widget-kit` (retained widgets, AccessKit bridge), `fresco-text-kit` (shaping, IME) |
| Content | `fresco-charts` (21 chart types), `fresco-image-fx`, `fresco-fx` (backgrounds/effects) |
| Simulation | `fresco-phys-kit`, `fresco-fluid-kit` (SPH), `fresco-ecs-kit` |
| 3D & media | `fresco-three-kit` (glTF 2.0 subset), `fresco-wave-kit`, `fresco-mesh-kit`, `fresco-audio-kit` (deterministic synth + CPAL output), `fresco-video-kit` (deterministic export) |
| Applications | `fresco-game` (the showcase game), `kestrel-gui` (the consumer shell) |

In the workspace but unpublished by design: `fresco-paint-gpu-kit` (the Vello
recording backend + wgpu harness — publishes when the on-device trigger
fires), `fresco-android`, `render-conformance`, and the platform demos.

## The verification doctrine

fresco's central claim is not "it renders" — every engine claims that. It is:

> **The same op list renders byte-identically on every platform, and the GPU
> path is pixel-identical with the CPU reference.**

That claim is enforced by four independent mechanisms:

1. **Corpus golden keys** — every corpus frame carries an FNV hash; drift
   names the exact frame.
2. **Byte-exact CPU↔GPU oracles** — the GPU present upscale and the
   blur/glass composite use the same integer math as the CPU paths, and the
   oracles demand equality (not tolerance).
3. **Deterministic cores** — the synth, the video export, the fluid solver,
   and the animation sampler all produce reproducible output (WAV/MP4/BMP
   artifacts are diffable).
4. **Device evidence** — pacing rows, screenshots, and ATSPI walks captured
   from real hardware, pulled and archived.

## Honest boundaries

Stated plainly, because a 1.0 contract is only as good as its fences:

- **Android ships the software present path.** The GPU present path is
  desktop-opt-in; on-device it needs surface-lifecycle handling (the
  failure mode is diagnosed to the mechanism, instrumented, and tracked).
  The screen can never go black: the present path self-heals to software on
  starvation, verified on two GPU vendors.
- **Blur/glass on GPU requires opting in** (`FRESCO_GPU_PRESENT=1` on
  desktop); the CPU reference renders the identical result everywhere.
- **No native controls, no designer, no iOS** — recorded as deliberate
  non-goals (iOS decision-gated; native controls are a doctrine refusal,
  see `docs/comparison.md`).
- **The GPU backend is unpublishable until the on-device trigger fires**
  (ADR-0006): a backend that has never presented on real hardware does not
  carry a 1.0 badge.

## Links

- Architecture and honest landscape comparison: `docs/comparison.md`
- The parity roadmap with per-arc evidence: `docs/ROADMAP.md`
- Agent primer: `llms.txt`
- Changelog: `CHANGELOG.md`
- ADRs: `docs/adr/` (0004 GPU strategy, 0005 video, 0006 triggers)

---

*fresco 1.0 — Qt's architecture, Rust's ownership rules, and a render
contract you can diff.*
