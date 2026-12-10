# ADR-0007: layered damage - no-damage skip, partial uploads, and the scene re-record question

Status: ACCEPTED (standing default per the quant-scale catalog D1), 2026-12-10

## Context

Every fresco surface repaints and re-presents the full frame every
frame, whether or not anything changed. The measured costs: the
softbuffer present is 7.5 ms p50, the GPU upload path ~10 ms p50
(includes swapchain backpressure), and the CPU paint itself is the
larger term on dense screens. Dashboards - the dogfood consumer and
the quant workshop's primary shape - change their data at ~1 Hz while
the frame loop runs at the display cadence: on a 60 Hz display, ~97
percent of frames are identical to their predecessor and cost their
full paint+present anyway.

Partial presents alone do not fix this: the compositor API surface
for dirty rects is unreliable across platforms (Android's ANativeWindow
dirty-rect hint is driver-optional; Wayland damage is advisory). The
reliable lever sits above the present: **do not paint or present
frames that would be identical to the last one.**

## Decision

Layered damage, each layer independently valuable:

**L0 - no-damage skip (this ADR's ship-now layer).** A frame carries
a signature: a 64-bit FNV over its render inputs (feed lines, pacing
rows, canvas dims) - not over its output bytes. If the signature
equals the previous frame's, paint and present are both skipped; the
compositor holds the last frame. The signature is over inputs, not
outputs, because hashing a full frame costs more than the skip saves.

- Rendering is memoized: the last painted frame's bytes are kept;
  a present that needs the bytes again (e.g. a resize that maps to
  the same signature) reuses them without re-painting.
- Canvas/window dimensions are part of the signature.
- The frame loop still runs: input events, animation clocks, and
  feed polls are unaffected. Only paint+present are skipped.
- Instrumentation: frames vs renders vs presents are counted and
  surfaced in the debug line, so the skip ratio is visible evidence,
  not an assumption.

**L1 - partial uploads (upload path only, later).** When the paint
layer can name damaged rects (retained-mode consumers know which
regions changed), the upload path writes only those regions
(`write_texture` per region) and keeps the full-frame upscale. The
paint still covers the full frame in L1; the win is upload bandwidth.

**L2 - incremental scene re-record (scene path, open question).**
Vello scenes are append-only encodings; a damaged-widget scene cache
(per-widget encodings spliced on rebuild) is the scene-path analog of
L1. Deferred: the encoding cost has not been measured as a wall yet
(the scene path's paint side is already cheaper than the upload it
replaced). Revisit with measurements from the quant workshop's dense
panels.

## Oracle

Damage is an optimization, never a visible change:

- The cache renders once per distinct signature; a repeat signature
  with equal dims performs zero paint invocations.
- Through-cache output bytes equal direct-render output bytes
  (byte-exact, the same contract as damage plans everywhere).
- The counting oracle (renders vs frames) is the acceptance metric;
  the live shells surface it in their debug line.

## Consequences

- Dashboards idling at 1 Hz data change drop from ~3600
  paint+present operations per minute to ~60 plus skips.
- Games (fresco-game's play screen) mark damage every frame by
  nature; the skip layer simply never triggers - no regression.
- Resizes re-render (dims in the signature). Compositor-evicted
  buffers after a skip are handled by re-presenting the cached bytes
  on the next present-required event (surface `RedrawNeeded` forces
  a sig-invalidated render).

## Status

L0 ships with this ADR (fleet-dash first, the dogfood consumer).
L1 lands when a retained consumer needs upload-bandwidth relief.
L2 waits for measurements.
