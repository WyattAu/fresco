# S5 kestrel needs: the screen inventory and the ScrollPane evidence

Status: the S5 slice-1 requirements doc (the roadmap's "kestrel's
screens are the requirements doc" line, made concrete), 2026-12-17.

## What kestrel is today

kestrel-gui is a two-screen shell (`app.rs`, 391 lines):

| Screen | Surface | Widgets in use today |
| --- | --- | --- |
| `AppState::Menu` (default) | the kestrel panel surface (`panel_surface`, `panel_painter`) | the main-menu widget tree |
| `AppState::Game` | the fresco-game ECS loop (SPH pool, targets) | the HUD/tree over the game |

The shell already composes widget trees over non-widget content - the
exact composition S5's widgets must survive.

## Widget needs by S5 deliverable (each: the consumer that wants it)

| S5 deliverable | Consumer evidence | Status |
| --- | --- | --- |
| Tabs | `WidgetKind::TabList` exists (widget-kit lib.rs 122): strip chrome + Left/Right + click | has chrome; needs a corpus pin + interaction test to count as S5-shipped |
| ScrollPane | `WidgetKind::ScrollPane` exists (lib.rs 117) with the clip+offset paint path; **the rebuild is still owed** (evidence below) | rebuild target |
| List virtualization-lite | the game HUD and the blotter-style feeds window rows | not built; the windowed-paint design follows ScrollPane's clip model once rebuilt |
| Menus | the menu surface is the shell's whole reason to exist | not built |
| Tooltips | hover affordances across the panel | not built |

S5 slices follow the consumer: the menu surface names the first
concrete widget (menu chrome), the game HUD names ScrollPane +
virtualization (row feeds).

## ScrollPane evidence (the rebuild's requirements, from code)

The roadmap owes a ScrollPane rebuild "on the clip layer model (the
nested-clip overlay drop from session 3b)". Evidence gathered from the
tree, 2026-12-17:

1. **The paint path is clip-correct today** (render.rs 971-978):
   `push_clip(rect)` -> `paint_children(offset - scroll_y)` ->
   `pop_clip()`, and non-scroll containers paint children exactly once
   (the `if !is_scroll` guard at 1008).
2. **Clip support per renderer is uneven**:
   - `DrawListPainter` (CPU): delegates to the painter's clip stack,
     nested regions compose (render.rs 389).
   - `GpuWidgetRenderer` (paint-gpu-kit 234/238): overrides present.
   - `StripListPainter` (strip_renderer.rs 64): overrides present.
   - **The trait default is a silent no-op** (render.rs 44-48): any
     future renderer that skips `push_clip`/`pop_clip` compiles clean
     and paints unclipped - the trap that likely produced the session-3b
     overlay drop (content either leaking or clipped away by a stale
     stack in the composing painter).
3. **The rebuild contract** (what S5 must land):
   a. Remove the trait defaults: a `WidgetRenderer` that cannot compose
      clips must fail to compile, not silently leak.
   b. The overlay pass must preserve the enclosing clip stack across
      panel composition (the composing painter owns the outer clip;
      panel-painted ScrollPanes intersect with it).
   c. The oracle is the roadmap's own line: a ScrollPane painted
      inside an overlay panel paints its clipped children where the
      old one painted nothing; plus a nested-ScrollPane corpus pin
      (two ScrollPanes, inner offset, byte-exact).
4. **The behavior test**: wheel input moves `WidgetTree::scroll_offset`
   (lib.rs 1073 already routes it); the corpus pins the resulting
   pixels.

## The first S5 slice

Menu chrome on the `Menu` surface: the smallest widget with a corpus
pin (render) + a behavior test (interaction), per the S5 oracle line.
The widget follows kestrel's menu surface - not a generic menu kit.
