# Parity roadmap

Closes the gaps recorded in [comparison.md](comparison.md). Each track
maps to one recorded gap, lists concrete increments with oracles and
effort, and states what we deliberately do not chase. Sequencing
follows the estate doctrine: every increment is oracle-tested, corpus
covered where it touches rendering, and estate-recorded in its
closing commit.

## Verdict first

Three parities are closable now with no new dependencies: **text**
(Parley default-on, IME, RTL corpus), **accessibility** (AccessKit
audit to egui-grade coverage), and **ecosystem** (publish the
layer crates to crates.io, ship an llms.txt). One parity is
ladder-designed and waiting on its recorded trigger: **GPU rendering**
(ADR-0006; the nearest trigger is per-pixel effects). Two are
verification tasks, not feature work: **web** and **iOS**. Two we
deliberately do not chase: full framework breadth (Qt's non-UI stack)
and a designer tool. Widget breadth stays consumer-driven by policy.

## Track TX: text parity (the largest real gap)

Gap: complex scripts, RTL, and IME are unproven; Parley is behind a
default-off feature. egui and Slint both ship system-grade text.

| Inc | Deliverable | Oracle | Effort |
| --- | --- | --- | --- |
| TX-1 | Parley becomes the default text engine (feature flips to default-on); micro-font stays the zero-dep fallback | all widget galleries re-baselined; shaping output stable across two runs | 1-2 sessions |
| TX-2 | IME composition: winit `Ime` events (preedit, commit) flow into text-kit's editing state; in-composition preview renders | scripted composition oracle: preedit string visible, commit lands, backspace during preedit cancels | 2-3 sessions |
| TX-3 | RTL and complex-script corpus scenes (Arabic, Hebrew, Devanagari sample strings through the realfont/Parley path) with per-frame golden keys | corpus scene `text_scripts` matches baselines; runs render right-to-left | 1 session |
| TX-4 | Font fallback chain: DONE - Fontique's system collection verified for Latin, Hebrew, Arabic, and CJK (fallback + determinism), mixed-script runs produce distinct glyph ids. Full enumeration is Fontique's job, not ours | shape oracles probe-gated for fontless runners | done |

Dependency: TX-1 first (TX-3's corpus keys depend on the shaping
engine). Gallery golden hashes regenerate once (TX-1) and again per
shaking-out change; the corpus pins the settled result.

## Track AK: accessibility parity

Gap: AccessKit bridge young; Qt/egui/Flutter are years ahead.

| Inc | Deliverable | Oracle | Effort |
| --- | --- | --- | --- |
| AK-1 | AccessKit coverage audit: every widget emits the roles egui emits (same audit list from egui's 2026 release notes: popups, menus, modals, panels, resize handles, invisible-widget hiding) | a11y_render oracle extended per role | 1-2 sessions |
| AK-2 | Full keyboard parity: focus ring visibility, tab chain over every focusable widget, Enter/Space activation everywhere | focus_chain oracle extended to the full widget set | 1 session |
| AK-3 | DONE (2026-11-29): pyatspi deep walk under live ORCA — the smoke app exposes application → panel → label/button/check box/entry with correct roles, names, and states (checked/editable). One nuance: Label nodes expose their text via the AccessKit label field, which pyatspi's get_name() doesn't surface — noted, not a defect | walk output in the estate record | done |
| AK-5 | ATSPI delivery adapter - SHIPPED opt-in (accesskit_unix 0.24.1 pairs with accesskit 0.25.2; requires a newer toolchain than the 1.92 MSRV, so the MSRV gate covers default features): dbus event loop self-hosted, action handler, tree push via `update_if_active` (no-op without assistive tech). Verified: the smoke app registers as an application peer on the a11y bus; the deep role-tree walk needs an active screen reader (ORCA) - user action | a11y bus introspection shows the app as an application peer | done |
| AK-4 | Text field a11y: value announcements, placeholder role, selection state | a11y tree assertions | 1 session |

## Track GP: GPU rendering (ADR-0006 ladder, restated for parity)

Gap: blur and per-pixel effects have no fast path; every competitor
with a GPU renderer ships them.

The ladder is already designed and doctrine-gated; closing this
parity means deciding to start it. The concrete effect demand is
shadow quality today and backdrop blur tomorrow (the recorded T1).

| Inc | Deliverable | Oracle | Effort |
| --- | --- | --- | --- |
| GP-1 | Extract the paint backend contract (trait) from paint-kit; the CPU backend becomes the reference implementation | video-kit corpus keys byte-identical (zero behavior change) | 1-2 sessions |
| GP-2 | `paint-gpu-kit`: Vello backend for the corpus subset (solid, round rect, rects, slices, clips) | render-conformance parity within the calibrated tolerance | DONE 2026-11-30 (eeafb1e, CI green): GP-2.1 recording + GP-2.2 wgpu-30 offscreen render/readback + GP-3 block-mean parity oracle (max-channel block-mean ≤ 16, ≤1 edge block, global mean ≤ 8; probe-gated on device creation). Measured deltas on Vulkan llvmpipe: rects 0.02, slices 0.00, clips 0.00 mean. Adapter ladder handles hosts where hardware device creation fails (RTX 2060 + wgpu 30 quirk → llvmpipe renders). The prior "GP-2.2 shipped" was a dead file — committed but never linked; the module declaration was the missing line |
| GP-3 | Parity tolerance calibration: one number, one gate | conformance gate green on CPU-only CI; GPU lane green on the discrete-GPU machine | 1 session |
| GP-4 | `window-kit::gpu_present`: wgpu present path (kills the CPU present copy) | pacing evidence: present cost collapses vs softbuffer | IMPLEMENTED 2026-11-30 (e52d34f, CI green): the design as scoped - widgets stay CPU-painted; GPU pass uploads the logical scene and upscales with integer NN math identical to blit_upscaled (textureLoad, no sampler); parity oracle is BYTE-EXACT and passed on Vulkan llvmpipe (97x211 -> 259x523); FRESCO_GPU_PRESENT=1 opts in, softbuffer is the permanent fallback. Acceptance (present cost collapses vs softbuffer) lands with the A53 pacing comparison on the next device sweep | acceptance pending device sweep |
| GP-5 | Effects: backdrop blur, glass; the parity-closing deliverable | corpus gains an effects scene with keys (CPU reference renders the same scene via a defined fallback) | DONE 2026-12-01 (338a7f3): session 1 - paint_kit::effects CPU reference (blur FNV-pinned 0x3a13f737) + GPU pass, shared taps, oracle 0/0/0.00; session 2 - glass_card composite (blur + premultiplied tint), set_glass_card with the exact blend_rect_solid integer formula in-shader, oracle PIXEL-IDENTICAL (0/0/0.00). Parity-closing deliverable complete; on-device verification rides the device sweep | done |

Total: five to eight sessions, matching ADR-0006's estimate. Starting
GP-1 flips the ADR-0006 trigger status: record which trigger fired
(recommended: declare T1 by product decision, since the demand is
known) before writing code.

## Track EC: ecosystem parity

Gap: one vendor, no external consumers, no public registry presence.

| Inc | Deliverable | Oracle | Effort |
| --- | --- | --- | --- |
| EC-1 | Publish the layer crates to crates.io as `fresco-*` (path, anim, layout, scene, paint, text, widget, window, audio; publish=false crates stay unpublished: render-conformance, video-kit, fresco-game, kestrel-gui, fresco-android) | `cargo publish --dry-run` per crate; estate-audit green after the manifest rows land in the same commits | 2-3 sessions |
| EC-2 | `llms.txt` for the repo (the ManimGX pattern: agent primer linking SPEC, ADRs, examples as Markdown) | file exists, links resolve | 1 session |
| EC-3 | Examples gallery crate: one runnable example per layer (the corpus scenes as `cargo run` examples) | examples build in CI | 1 session |

EC-1 is a public-release decision for the estate owner: once
published, versions are permanent. The CHANGELOG 0.8.7 consolidation
and the comparison doc are the prerequisites, and both are done.

## Track WEB: web verification

Gap: not a verified target.

| Inc | Deliverable | Oracle | Effort |
| --- | --- | --- | --- |
| WEB-1 | Compile + runtime verification DONE (2026-11-28): every workspace crate compiles clean for wasm32-unknown-unknown; `fresco-webdemo` (raw-ABI cdylib, zero glue) renders the widget panel into a static frame buffer and Bun verifies the JS-computed frame hash == the wasm key == the native x86_64 key (4521563516370899387) - byte-exact rendering across x86_64 native and wasm32. Browser page with canvas draw ships in crates/fresco-webdemo/web/ (wasm committed so any static server serves the demo) | verify.mjs in crates/fresco-webdemo/web/ | done |

Decision point after WEB-1: if softbuffer-web works, the zero-GPU
story extends to the browser for free; if not, web waits for the GPU
backend (wasm wgpu).

## Track IP: iOS (decision-gated)

Requires Apple developer infrastructure and a device; the Android
milestones (M5, x packaging, S7 verification) are the template.
Recommendation: defer until a product needs it. Not scheduled.

## Deliberately not chased

- Full framework breadth (Qt's networking/multimedia/WebEngine
  stack): the estate composes specialized crates instead.
- Native platform controls (wxWidgets/Toga model): fresco is a
  custom-rendered engine by identity.
- Designer/hot-reload tooling: deferred until a product's iteration
  speed demands it; the inspector and the corpus cover correctness
  today.
- Widget breadth for its own sake: stays consumer-driven (kestrel and
  fresco-game are the demand signal).

## Sequencing

1. **Now**: TX-1, AK-1, AK-2 (biggest real parity per session).
2. **Then**: TX-2..TX-4, AK-3..AK-4, EC-2, EC-3.
3. **Decision point**: EC-1 (public crates.io release) and GP-1
   (declare the T1 trigger) - both are estate-owner calls.
4. **After**: GP ladder to GP-5, WEB-1, IP decision.
5. **1.0 gate (decided 2026-11-30, refined 2026-12-01)**: 1.0
   ships WITH GP-4 (wgpu present) and GP-5 (blur/glass) - the
   ADR-0006 trigger gate is superseded by owner decision for this
   scope; rc.2 landed (v0.9.0-rc.2); Android ships the proven
   softbuffer present - the Android GPU surface-lifecycle feature
   (making GPU present viable on-device) is POST-1.0 (owner
   confirmed 2026-12-01); the ledger restructure lands before 1.0;
   release notes are announcement-grade; performance/allocation
   evidence adopts the estate's iai benches (ADR-0022, algo-kit
   pattern) + alloc-kit budget gates; iOS parked past 1.0.
   **Post-1.0 (2026-12-07)**: the GPU present path VERIFIED ON DEVICE
   - 1221 frames presented through wgpu on Mali-G57 (A53), menu on
   screen, insets intact; historical "starvation" sessions
   root-caused to the lock screen withholding composition (both GPU
   vendors; the shipped self-heal handles it). Acceptance measured:
   present 7.3ms GPU vs 7.8ms softbuffer at the upscale workload
   (parity - the collapse requires GPU-side scene painting, pulled
   by evidence for 1.1+).

   **Post-1.0 roadmap (2026-12-08, owner decisions)**: the sequence is
   fleet-dash completion -> fresco-mcp (an MCP server exposing render/
   corpus/verify tools to agents - the agent-native form of the
   determinism identity) -> 1.1 GPU-side scene painting. Browser
   present (wasm32 windowed) is a confirmed want and stays on the
   roadmap behind those. Widget breadth follows the dogfood consumer;
   dependency migrations (taffy 0.16, pollster 1.0) run one per cycle.

   **1.1 cycle CLOSED (2026-12-09)**: all four owner-ordered items
   shipped - 1.1.0 cut (tag v1.1.0), fleet-dash session 4 (all estate
   text feeds as panels), 1.1 GPU scene painting (increments 1-4:
   GpuWidgetRenderer, glyph outlines, present_scene, game wiring),
   and browser present (b5def33): `GpuPresent::from_canvas` on
   wgpu's BROWSER_WEBGPU backend, verified in a headed browser on
   the real compositor. The arc found three real bugs (Queue::present
   never called; overlay trees never computed; glyph contours
   shattered per-segment - the text-parity tolerance certified it as
   AA math, now tightened 30 -> 8). Dependency cycle: taffy 0.16.1,
   pollster 1.0.3, vello 0.12.1; wgpu 31 upstream-blocked by vello's
   wgpu ^30 pin. Next-cycle candidates: Android GPU pacing re-measure
   on the scene path, wgpu 31 when vello unpins, Play-screen GPU
   wiring.
6. Continuous: every increment above extends the corpus; the estate
   notes record each closing commit.

Progress against this file is reviewed the same way as everything
else: an increment ships with its oracle, the corpus pins any render
change, and the estate ledger carries the closing commit.
