# Crates

## Which crates ship, and what does each own?

| Crate | Layer | Status | What it owns |
|---|---|---|---|
| `path-kit` | L0 | implemented | 2D geometry: béziers, adaptive flattening, Legendre-Gauss arc length, stroking, dashing, robust orientation predicates, hit testing |
| `anim-kit` | L0 | implemented | Exact closed-form damped-spring animation (no per-frame integration), easing curves |
| `layout-kit` | L1 | implemented (core) | Memoized incremental measure cache (dirty-bit DAG semantics), single-axis flex solver — `no_std + alloc` |
| `scene-kit` | L1 | implemented (core) | Generational-arena retained scene graph, damage region algebra, frame plans, sorted `DrawList` flattening |
| `paint-kit` | L2 | implemented (CPU) | Exact-coverage scanline rasterizer, premultiplied RGBA8 surfaces, solid fills, winding-integral AA |
| `window-kit` | L2 platform | implemented (facade + fake) | Estate window/event/present/frame-clock traits, winit + softbuffer software present, headless fake runner |
| `text-kit` | L2 | implemented (core + Parley) | `TextEngine` trait (ADR-0002), deterministic fake engine, shelf-packed glyph atlas with LRU, Parley 0.12 backend |
| `widget-kit` | L3 controls | implemented (Gate D spike) | Retained widget model, hit testing, wrapping focus chain, keyboard activation, a11y-kit emission, TextField over ui-text-edit, ScrollPane and TabList |
| `render-conformance` | L3 | implemented | Golden-image differential harness, BMP diff output, buffer hashing. `publish = false` |
| `video-kit` | L4 export | implemented | Deterministic frame loop over paint-kit surfaces, BMP-sequence oracle sink. `publish = false` |
| `wave-kit` | L4 numerics | implemented | ngspice raw + CSV waveform import, chart-catalog render, animated sweeps. `publish = false` |
| `image-fx` | L4 image ops | implemented | ImageMagick-class ops on paint-kit surfaces, corpus-pinned per op. `publish = false` |
| `mesh-kit` | L4 mesh | implemented | STL (ascii + binary) and OFF import, orthographic projected render. `publish = false` |

Additional workspace members (apps, GPU experiments, platform experiments — `fresco-android`, `paint-gpu-kit`, `fresco-mcp`, demo bins) track the phase plan in SPEC.md.

## Why does the layer ladder matter?

Every crate depends only on the layers below it: L0 crates have zero external dependencies, L1 stays `no_std + alloc`, and higher layers compose without cyclic reachability. The ladder is what makes "modular Qt" modular rather than a monolith with a namespace.
