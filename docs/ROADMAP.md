# fresco ROADMAP — 2027 through 2031

The five-year plan, in sprints, with the workflows that make each
sprint repeatable. Reviewed every quarter; reality wins over this
file (a sprint that ships something better than planned is a win,
not a deviation).

## Mission

The estate's modular UI engine with the determinism identity: **same
corpus in, same pixels out** — a byte-exact CPU reference raster, a
GPU path verified against it, on every platform fresco targets, for
every consumer in the estate.

## The contracts that never change

Every sprint, every year, regardless of theme:

1. **Corpus-pinned determinism.** Golden keys and FNV pins; any pin
   move is a reviewed change, never a silent re-baseline.
2. **Oracle first.** The test that would fail is designed before the
   code exists. Tolerances are justified numbers, not convenience
   (the 30→8 tightening exists because a loose tolerance certified
   broken geometry as AA math).
3. **Probe contracts, no silent skips.** Backends declare capability
   (`has_image_support`-style); callers route on the probe. A
   backend that cannot express an op says so.
4. **Tests skip only on device-creation failure.** Any later error
   is a break and fails the test. (The vacuous skip that certified
   the dead GPU present path green is the canonical counterexample.)
5. **Gates**: fmt, clippy `-D warnings` on every touched crate AND
   the workspace, the full sweep, the wasm32 workspace check, and
   platform checks when platform code moves.
6. **Ledger + changelog.** Every closing commit lands in
   `engineering-standards/estate.yml` and the changelog.
7. **Dogfood first.** fleet-dash (and kestrel when it migrates)
   consume every capability within one sprint of landing.
8. **Dependencies**: deliberate, one migration per cycle, corpus
   re-verified; upstream-blocked bumps are documented as blocked.
9. **Versions are owner-called.** Agents propose minor bumps only
   (1.x). Majors do not exist in agent vocabulary.

## The standard sprint workflow (SOP)

Each sprint is roughly two months. The SOP inside every sprint:

| Day | Step | Detail |
|---|---|---|
| 1 | **Scope** | One capability. Write the oracle design (the failing test) before any implementation code. |
| 1-2 | **Research** | context7 for API surfaces, gh-grep for real-world usage, estate-first check — dogfood existing crates before writing new ones. |
| 3-8 | **Implement** | Smallest slice that makes the oracle run. Commit per green gate. |
| 6-9 | **Oracle + corpus** | New oracle green; full sweep green; any corpus re-pin reviewed and justified in the commit. |
| 9 | **Gates** | fmt, clippy `-D warnings` (every touched crate + workspace), sweep, wasm32 workspace check, platform checks when touched. |
| 10 | **Dogfood wire** | fleet-dash (or kestrel) consumes the capability; evidence screenshot or pacing row. |
| 10-11 | **Evidence** | On-device claims get on-device evidence (headed browser for web, device for Android). Screenshot-oracle doctrine: headless capture of accelerated canvases reads black — headed or readback only. |
| 11-12 | **Record** | Ledger entry + changelog entry. Release train batches minor bumps at quarter end. |

Sprint hygiene: detach long verifications (never block a turn on a
run); restarts and tree flaps mean commit-early-commit-often; shared
target cache contention → private target dir for one-off builds,
never /tmp.

---

## 2027 — Product depth: effects, damage, text, widgets

Theme: make what exists complete. The GPU scene path gets the
effects and the damage awareness; text and widgets reach kestrel
quality. Releases 1.3 → 1.6.

### S1 · Jan-Feb — Close 1.2 evidence; scene-path effects I

- **Deliverables**: GP-5 blur/glass wired into `present_scene`
  (the effects pass runs post-scene, pre-upscale); Android post-fix
  screencap + Play-screen on-device pacing (device-held items).
- **Oracle**: scene-blur output vs upload-path blur output,
  block-mean within the effects tolerance; glass tint composite
  pixel-identical (the existing GP-5 pins).
- **Workflow delta**: effects share the gaussian kernel taps
  verbatim (the shared-kernel contract from 1.0).
- **Exit**: a glass card renders through `present_scene` on desktop
  and in the browser; the Android pending list is empty.
- **Decision gate (owner)**: Android GPU-present default — flip the
  shipped default only with this evidence in hand.

### S2 · Mar-Apr — Scene-path effects II; charts on GPU

- **Deliverables**: shadow round rects and gradient fills recorded
  in scenes; fresco-charts sparkline/bar recorders on the scene
  path (fleet-dash stops needing the CPU raster for charts).
- **Oracle**: charts recorded on GPU vs the CPU chart raster,
  block-mean per the effects tolerance; deterministic data feeds.
- **Workflow delta**: charts keep their data→pixels determinism —
  same rows in, same pixels out on both paths.
- **Exit**: fleet-dash desktop + web render charts through the
  scene path; the CPU chart raster remains the oracle.

### S3 · May-Jun — Damage-aware presents

- **Deliverables**: ADR first (region invalidation → partial
  uploads for the upload path; scene patches or full re-record for
  the scene path — the ADR decides); implementation behind the
  existing present switch.
- **Oracle**: damage-plan output byte-exact with full-frame
  output (damage is an optimization, never a visible change);
  pacing rows show the paint delta.
- **Workflow delta**: the damage plan is corpus-pinned (same
  widget mutations in, same damage regions out).
- **Exit**: desktop pacing improves on the 34-42 fps full-frame
  baseline; no visual diff under the corpus.
- **Decision gate (owner)**: ADR approval before implementation.

### S4 · Jul-Aug — Text depth

- **Deliverables**: shaping cache (repeat layouts cache glyph
  runs), emoji/fallback font chains, per-cluster access for
  cursors/selection over complex scripts.
- **Oracle**: shaping cache hit produces glyph-identical runs
  (cache is invisible); fallback chains match the CPU raster;
  bidi corpus extended with RTL + mixed-direction pins.
- **Workflow delta**: the text parity tolerance stays 8 (the
  contour-fix number); cache correctness is proven by
  cache-cold vs cache-warm byte equality.
- **Exit**: kestrel-grade text in the widget kit.

### S5 · Sep-Oct — Widget breadth via kestrel; ScrollPane rebuilt

- **Deliverables**: menus, tabs, list virtualization-lite (windowed
  paint of visible rows), tooltips; ScrollPane rebuilt on the clip
  layer model (the nested-clip overlay drop from session 3b is the
  lesson — rebuild with evidence, not assumptions).
- **Oracle**: each widget lands with a corpus pin (render) + a
  behavior test (interaction); ScrollPane paints under the overlay
  pass where the old one painted nothing.
- **Workflow delta**: widget breadth follows the consumer — no
  speculative widgets; kestrel's screens are the requirements doc.
- **Exit**: kestrel migrates a real screen onto fresco widgets.

### S6 · Nov-Dec — Accessibility depth; 1.6 release

- **Deliverables**: ATSPI round-trip tests (assert the tree a
  screen reader sees), incremental tree updates (only changed
  nodes re-announced), focus order pins.
- **Oracle**: the ATSPI tree snapshot is corpus-pinned like pixels.
- **Exit**: **release 1.6** with the year's arcs; publish drip on
  owner ask.

---

## 2028 — Platform breadth: iOS, input, media

Theme: the same determinism identity on more surfaces.
Releases 1.7 → 1.10.

### S7 · Jan-Feb — iOS spike

- **Deliverables**: wgpu/Metal surface via UIKit, a NativeActivity-
  equivalent lifecycle, the Android surface-lifecycle lessons
  (zero-IN_USE constraint, staleness self-heal) applied.
- **Oracle**: offscreen parity on Metal vs the CPU raster (the
  GP-2 harness pattern, third backend).
- **Decision gate (owner)**: iOS go/no-go after the spike (iOS was
  parked past 1.0; this is the revisit).

### S8 · Mar-Apr — iOS hardened

- **Deliverables**: safe areas/notches/keyboard insets, surface
  lifecycle under app suspension, three-vendor evidence matrix
  (Tensor, Mali, Apple GPU).
- **Oracle**: the corpus runs on-device; pacing rows land in the
  same CSV format.
- **Exit**: fresco-game runs on iOS with the determinism identity
  intact.

### S9 · May-Jun — Input depth

- **Deliverables**: clipboard (paste into TextField), drag-drop,
  winit 0.31 migration (one migration per cycle), IME audit across
  desktop platforms.
- **Oracle**: input events are corpus-pinned (event sequence in,
  widget state out, deterministic).
- **Exit**: kestrel forms work end to end without platform skips.

### S10 · Jul-Aug — Media in scenes

- **Deliverables**: video frames into the scene (the atlas image
  path at frame rate), deterministic audio-video sync against the
  media cores.
- **Oracle**: N video frames produce N corpus-pinned scene
  renders; A/V drift measured, bounded.
- **Exit**: a fresco app plays video through the scene path.

### S11 · Sep-Oct — Performance lab

- **Deliverables**: iai instruction baselines per widget (the ADR-
  0022 pattern expanded), alloc budgets per screen paint, a startup-
  time budget with a pinned measurement.
- **Oracle**: baselines are regression gates (fail on drift beyond
  a stated percentage).
- **Exit**: the perf lab runs in CI nightly; drift pages the ledger.

### S12 · Nov-Dec — Virtualized lists; 1.10 release

- **Deliverables**: 10k+ row lists with windowed paint and stable
  scroll anchoring.
- **Oracle**: paint cost independent of total row count (the
  pacing row proves it); scroll position deterministic.
- **Exit**: **release 1.10**.

---

## 2029 — Performance and scale: GPU-driven UI

Theme: the engine earns its GPU. Releases 1.11 → 1.14.

### S13 · Jan-Feb — Dependency chase

- **Deliverables**: wgpu 31/32 migration when vello unpins (the
  documented blocker); vello classic-vs-new architecture decision
  with data (the new arch's CPU renderer changes the flattening
  trade-offs we own).
- **Oracle**: corpus unchanged; the browser console stays clean.
- **Workflow delta**: upstream blockers tracked in the ledger with
  the pin that blocks them.

### S14 · Mar-Apr — GPU text atlas revisit

- **Deliverables**: with the contour-flatten proven, prototype a
  GPU glyph cache against the CPU-flatten path; keep whichever the
  oracles favor (quality: tolerance 8; perf: the paint row).
- **Decision gate (owner)**: keep-or-revert on evidence.

### S15 · May-Jun — Multi-window and embedding

- **Deliverables**: multi-window fresco apps; external textures
  (compositing non-fresco content into a scene).
- **Oracle**: per-window corpus pins; external textures
  byte-exact through the sampler path.

### S16 · Jul-Aug — Effects generalization

- **Deliverables**: the blur/glass pass generalizes to a filter
  stack on the scene path (arbitrary layer filters).
- **Oracle**: each filter has a pixel pin; stacks compose
  associatively under the corpus.

### S17 · Sep-Oct — Constrained hardware

- **Deliverables**: 60 fps on Raspberry Pi-class GPUs via the
  softbuffer fallback discipline; a low-power mode (frame cap,
  effect degradation) with a deterministic profile.
- **Oracle**: the corpus still pins on constrained hardware;
  degradation is a profile, not a silent skip.

### S18 · Nov-Dec — Scale release

- **Exit**: **release 1.14** with the scale evidence matrix
  (desktop, web, Android, iOS, Pi).

---

## 2030 — Ecosystem and tooling

Theme: fresco builds fresco. Releases 1.15 → 1.18.

### S19 · Jan-Feb — Inspector GUI

- **Deliverables**: the capture/oracle tooling becomes a fresco
  app: live tree inspection, damage visualization, corpus
  diffing, per-frame pacing.
- **Oracle**: the inspector's captures round-trip through the
  corpus format byte-exact.

### S20 · Mar-Apr — Hot reload

- **Deliverables**: live widget-tree editing (corpus-safe: the
  reloaded tree re-pins before present).
- **Oracle**: a hot reload produces byte-identical output to a
  cold start with the same tree.

### S21 · May-Jun — Declarative layer

- **Deliverables**: a compile-checked builder DSL over the widget
  kit; corpus-pinned (the DSL lowers to the same trees).
- **Decision gate (owner)**: DSL shape (macro vs builder) after a
  spike.

### S22 · Jul-Aug — Animation on the scene path

- **Deliverables**: the deterministic animation clocks compose
  with the frame clock; animated widget properties record into
  scenes.
- **Oracle**: frame-N animation output is corpus-pinned (time in,
  pixels out).

### S23 · Sep-Oct — Plugin boundaries

- **Deliverables**: documented semver boundaries for third-party
  widgets/backends; the probe contract productized as the plugin
  contract.
- **Oracle**: an out-of-tree example widget compiles against the
  published API in CI.

### S24 · Nov-Dec — 1.18 release; corpus regression sweep

- **Deliverables**: the full 2026-2030 corpus reruns byte-exact on
  current hardware; the corpus archive gets a format version for
  the decade.

---

## 2031 — Agent-native and longevity

Theme: the determinism identity pointed at agents and time.
Releases 1.19 → 1.22.

### S25 · Jan-Feb — fresco-mcp v2

- **Deliverables**: agents drive UIs end to end — screenshot
  oracles, a11y-tree queries, interaction tools, corpus
  verification — all through MCP (the estate's agent-native
  doctrine productized).

### S26 · Mar-Apr — Self-verifying dashboards

- **Deliverables**: any fresco app exposes its telemetry feed (the
  fleet-dash pattern as a library feature); the estate's
  dashboards all become fresco consumers by default.

### S27 · May-Jun — LTS mechanics

- **Deliverables**: 1.x support commitments (which minors get
  backports), corpus archive compatibility guarantees, MSRV policy.

### S28 · Jul-Aug — The decade test

- **Deliverables**: the 2026 corpus reruns byte-exact on 2031
  hardware and toolchains. This is the mission statement, tested.

### S29-S30 · Sep-Dec — Horizon planning with the owner

- The next five years are the owner's call; this roadmap ends by
  handing the next one over.

---

## Cross-cutting rails

| Rail | Cadence | Detail |
|---|---|---|
| Releases | Quarterly (1.x minor) | Batched at quarter end; publish drip on owner ask; majors owner-called only |
| Dependencies | One migration per sprint cycle | Upstream blockers documented; corpus re-verified each time |
| Accessibility | Continuous | Every widget lands with its tree pin; ATSPI round-trip from 2027 S6 |
| Docs | Living | ROADMAP reviewed quarterly; ADRs for damage, iOS, DSL, LTS |
| Dogfood | Every sprint | fleet-dash consumes within the sprint; kestrel from 2027 S5 |
| Evidence | Per claim | Headed browser for web; device for Android/iOS; readback for offscreen |
| Risks | Reviewed quarterly | vello direction (classic vs new arch), wgpu majors, Android OEM quirks, corpus growth (tier the corpus before it becomes unmaintainable), headless capture fidelity (headed-or-readback doctrine) |

## Success at five years

- The 2026 corpus runs byte-exact on 2031 hardware (S28).
- One engine, five platforms, one determinism identity.
- kestrel and every estate dashboard are fresco consumers.
- Agents build, verify, and operate fresco UIs through MCP.
- Zero silent skips in the codebase.
