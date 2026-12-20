# Decision: the iOS spike (S7 go/no-go)

Status: PROPOSED (owner decision pending), 2026-12-20
Relates to: ROADMAP.md S7 (the iOS spike, 2028's first arc), the
Android surface-lifecycle lessons (staleness self-heal, zero-IN_USE),
ADR-0006 (GPU backend placement)

## Context

iOS was parked past 1.0 and the roadmap schedules its spike for
2028 Jan-Feb with an owner go/no-go after it. The 2027 arcs (S1-S6)
are complete, so the spike could run ahead of schedule - its only
preconditions are hardware and the decision to spend the time.

## Current state (surveyed 2026-12-20)

- **No macOS host exists in the fleet** (checked the chezmoi
  host_vars: arch native, cachyos, MSI laptops, wsl-dev - all Linux).
  iOS builds require macOS + Xcode for signing, simulator, and
  device deployment; a Linux-only workstation cannot complete the
  spike's exit criterion (fresco-game on iOS with the determinism
  identity intact).
- **The window layer is the only platform-specific surface**:
  window-kit (winit behind a default feature) plus the softbuffer
  blit; the paint core, scene graph, and every oracle are platform-
  neutral. The Android port's lessons (surface staleness detection,
  the self-heal, the IN_USE retry) transfer directly to UIKit's
  lifecycle.
- **A GitHub-hosted macOS runner is available**: fresco is a public
  repo, and macos-latest runners are free for public repos - the
  spike's oracle (offscreen parity on Metal vs the CPU raster, the
  GP-2 harness pattern as the third backend) can execute there
  without owning a Mac. Signing and on-device deployment cannot, but
  the spike's technical question ("does the same determinism identity
  hold on Metal?") can.

## Options

1. **Run the spike now on a GH macOS runner** (recommended if the
   owner wants iOS pulled forward): a nightly-able workflow builds
   for aarch64-apple-ios-sim, runs the offscreen parity harness under
   Metal, and reports the first third-backend number. What it cannot
   prove: the app lifecycle on a real device (needs a Mac + device),
   signing, App Store paths.
2. **Defer to the scheduled slot (2028 Jan-Feb)**: no action; the
   roadmap's plan holds. The spike then runs when a Mac (or the cloud
   runner budget) exists as a deliberate decision.
3. **Skip iOS**: not recommended without evidence - the spike is cheap
   and the determinism identity is the estate's core claim; the only
   reason to skip would be the owner declining Apple development
   entirely.

## Recommendation

Option 1 only if the owner wants the answer early: it costs one
workflow and a runner, and produces the Metal parity number - the
spike's oracle - months ahead of schedule. Otherwise option 2: the
spike is not blocking anything (S9 input depth and the 2028 arcs
are independent), and the no-Mac constraint would cap it at the
runner-provable half anyway.

## Consequences

- The decision is recorded either way; the spike workflow exists only
  after an owner yes (it is platform work, not a gate package).
- The Android lifecycle lessons are the transferable asset: they are
  already written (staleness signature, self-heal cooldown), so the
  iOS port starts from evidence rather than from the UIKit docs.
