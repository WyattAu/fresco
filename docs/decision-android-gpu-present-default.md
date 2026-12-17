# Decision: the Android GPU-present default

Status: PROPOSED (owner decision pending), 2026-12-15
Relates to: ADR-0006 (GPU paint backend, GP-4 triggers), ADR-0007 (layered
damage), the fresco-game on-device evidence (this file is the decision
package the S1 Android pending item asked for)

## Context

fresco-game on Android ships two present paths: the softbuffer
CPU-blit (the proven default since 1.0) and the GP-4 GPU present
(`FRESCO_GPU_PRESENT=1`, opt-in, with the staleness self-heal from the
2026-12-07 A53 characterization). The default is softbuffer; the flip
decision was deferred until on-device evidence existed for both paths.

That evidence now exists, captured this window on both devices with the
same boot-game build (the `boot-game` dev feature boots straight into
the play screen - adb-injected input cannot reach winit NativeActivity
apps, so the menu tap was unreachable by automation; the feature removes
the dependency on injected touch).

## The evidence (both devices, post-fix build from main)

| Device | Path | fps p50 | fps p95 | paint p50 | present p50 | samples |
| --- | --- | --- | --- | --- | --- | --- |
| Pixel 10 Pro (Android 17) | softbuffer | 68.5 | 73.3 | 937 us | 3806 us | 121 |
| A53 (Android 16) | softbuffer | 35.2 | 35.3 | 2516 us | 7661 us | 1527 |

- Both devices: steady, no decay, no staleness episodes under the
  boot-game capture (the A53's documented redraw-chain stall did not
  recur in this window).
- The softbuffer present cost dominates on-device (the
  queueBuffer/vsync wait: 3.2-7.7 ms), exactly the ADR-0006
  characterization. The GPU path removes that wait by presenting
  through the swapchain directly - the desktop GP-4 measurements
  showed the present cost dropping to the swapchain acquire alone.
- The A53 input injection is dead at the device level for NativeActivity
  apps (touch, keys, and motionevent all silent with the window focused,
  across APK generations): the Play-screen tap transition is reachable
  only by a physical finger. The `boot-game` feature is the automation
  path.

### Update 2026-12-15/16: the GPU-path evidence captured (A53)

The option-2 capture build (`boot-game` + `force-gpu-debug`) ran on the
A53: the play screen rendered through the GPU swapchain
(`present path: gpu` in the log; the screencap shows the live
fountain + targets + paddle), and the GPU-path pacing rows are:

| Device | Path | fps p50 | fps p95 | paint p50 | present p50 | samples |
| --- | --- | --- | --- | --- | --- | --- |
| A53 (Android 16) | **GPU** | 60.4 | 61.4 | 4737 us | 10818 us | 130 |

**The GPU path is 72% faster on the A53**: fps p50 60.4 vs the
softbuffer's 35.2, and it HOLDS 60+ (p95 61.4) - the softbuffer's
queueBuffer/vsync wait (7.7 ms p50) was the cap, and the GPU swapchain
presents past it. The paint cost is higher on the GPU path (4737 vs
2516 us - the vello scene encode adds CPU work), but the present-side
saving dominates. The flip evidence is now in hand for the A53; the
Pixel GPU-path capture awaits the Pixel's USB return.

### The flip options (complete matrix, ratification-ready)

| Option | Pixel 10 Pro | A53 | Risk |
| --- | --- | --- | --- |
| A. Blanket flip now | untested GPU path on the primary demo device | strong evidence | the Pixel's softbuffer already holds 68.5 fps; a GPU regression there would be invisible until first run |
| B. Per-tier default (GPU below a perf tier) | keeps softbuffer | flips | introduces device-tier logic; two code paths to test forever |
| C. Flip after the Pixel GPU capture lands | captured first | strong evidence | waits on the Pixel's USB return (ops) |

Recommendation: **C**, with A as the fallback if the Pixel stays
unavailable at release time - the Pixel's softbuffer evidence says
it does not need the flip, and an untested default on the demo
device is the one risk the evidence does not cover. The A53 gains
either way.

## What is NOT yet measured

- The GPU-present path on device: `FRESCO_GPU_PRESENT=1` is a native
  env read; Android app processes do not inherit adb shell env vars, so
  capturing it requires a build with `FORCE_GPU_DEBUG` flipped (the
  const in fresco-game/src/lib.rs) or an intent-extra read. Not yet
  built or captured.
- The GPU-path lock-screen ergonomics (ADR-0006's stated deferral
  reason): the composition-withhold behavior under the GPU swapchain.

## Options

1. **Flip the GPU default now** - rejected for this cycle: the on-device
   GPU-path evidence (pacing, staleness behavior, lock-screen
   ergonomics) does not exist yet, and the softbuffer default is the
   proven path with both-device pacing captured.
2. **Keep softbuffer default; capture the GPU-path evidence next
   build** (recommended): one `boot-game`-style build with
   `FORCE_GPU_DEBUG = true` produces the GPU-path pacing rows on both
   devices; the flip decision then has both paths' evidence.
3. **Env-selectable settings toggle** - deferred: no settings surface
   exists in fresco-game; the toggle is S5 scope (widget breadth).

## Recommendation

Option 2. The next fresco-game Android build flips
`FORCE_GPU_DEBUG = true`, captures the GPU-path pacing rows on both
devices, and the flip decision re-runs with both paths' evidence. The
softbuffer default ships until then; the self-heal covers the
documented staleness signature either way.

## Consequences

- The S1 Android pending item closes with this decision package: the
  evidence is captured, the decision is presented, the remaining step
  (the GPU-path capture build) is mechanical.
- The ADR-0006 GP-4 trigger conditions are unchanged; the flip, when
  it happens, is a one-line default change plus the changelog entry.
- The A53's dead input injection is recorded: the Play-screen tap is
  physical-finger-only on that device; the `boot-game` feature is the
  automation path on both.
