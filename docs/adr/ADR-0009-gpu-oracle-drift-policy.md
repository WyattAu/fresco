# ADR-0009: GPU-oracle drift policy (driver changes vs renderer regressions)

Status: PROPOSED (owner decision pending), 2026-12-17
Relates to: ADR-0002 (CPU/GPU paint split), REQ-G* corpus oracles, the
equity parity incident (2026-12-17, mesa 26.3.2-2)

## Context

The GPU parity oracles (GPU scene vs CPU raster, tolerance-bounded
block diffs) exist to catch renderer regressions: the premul
double-premultiply bug (GP-2 era) was caught exactly this way. On
2026-12-17 the equity oracle failed deterministically (bad 644 blocks,
worst 120, mean 41.09 vs tolerance mean 20 / worst 60) with:

- zero code deltas in the paint path since the last green run
  (verified: `git diff` across paint-gpu-kit, paint-kit, charts,
  widget-kit, text-kit empty),
- zero lockfile deltas for GPU-relevant dependencies (only
  atomic-write-kit was added),
- a system upgrade in the window: mesa 3:26.3.2-1 -> 3:26.3.2-2 and
  libglvnd 1.7.0 -> 1.7.1 (2026-12-14, pacman log).

The corpus did its job: it caught real pixel drift. But the drift's
cause was the driver, not the renderer, and the debugging cost was a
full session of diffing before the environment was ruled out.

This will recur: every workstation driver bump can shift vello's GPU
blending (or any future backend's), and every such shift breaks oracles
that are load-bearing for real regressions.

## Decision (proposed)

1. **Classification first, always.** A failing GPU oracle is diagnosed
   in this order before any code or tolerance changes:
   a. `git diff <last-green>..HEAD -- crates/<paint-path>/` empty?
   b. `git diff <last-green>..HEAD -- Cargo.lock` GPU-relevant empty?
   c. System log: did mesa/vulkan/libglvnd/llvm change since the last
      green run?
   Only when all three are empty is it a code regression. A yes on (c)
   classifies it as **environment drift**.
2. **Environment drift is recorded, then recalibrated deliberately.**
   The failing oracle's numbers go into the ledger (exact bad/worst/
   mean, the driver versions before and after), and the tolerance is
   recalibrated in the same commit that cites the evidence. Tolerances
   are never loosened to make a code regression pass.
3. **Driver-pinned canary lane (deferred until the second occurrence).**
   If drift recurrences exceed one per quarter, add a machine-canary:
   record the driver version alongside every GPU-corpus baseline, and
   have the corpus test skip with an explicit "driver moved from X to
   Y, baselines stale" message instead of failing. Not built now: one
   occurrence is too few to justify the machinery.
4. **The oracle's authority is unchanged.** Code-side pixel changes
   still fail the gate exactly as before; this policy only separates
   the diagnosis order, it does not weaken any assertion.

## Consequences

- The next drift costs minutes (the checklist) instead of a session.
- The equity tolerance recalibration itself is pending owner
  ratification: either recalibrate to the measured drift (mean ~41)
  or accept a red oracle until the Mesa/vello interaction is
  diagnosed upstream. Both are recorded; the default is red-until-
  diagnosed, because a silently recalibrated gate is a gate that no
  longer catches regressions.
- Corpus commits that carry recalibrations cite the incident, so the
  history shows why a tolerance moved.
