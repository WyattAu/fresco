# Quickstart

## How do I build the workspace?

```bash
cargo test --workspace --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

The clippy gate is deny-warnings across every crate, target, and feature — the estate bar, not a suggestion.

## What does a first paint look like?

`paint-kit`'s exact-coverage scanline rasterizer takes a `path-kit` path, a transform, a fill rule, and a solid color:

```rust
use path_kit::{Affine, Path, Vec2};
use paint_kit::{FillRule, Painter, Solid, Surface};

let mut surface = Surface::new(64, 64);
let mut path = Path::new();
path.move_to(Vec2::new(8.0, 8.0));
path.line_to(Vec2::new(56.0, 8.0));
path.line_to(Vec2::new(32.0, 56.0));
path.close();
Painter::default().fill_path(
    &mut surface,
    &path,
    Affine::IDENTITY,
    FillRule::NonZero,
    0.1,
    &Solid::new([200, 40, 40, 255]),
);
```

## Where are working examples?

Each crate's tests and benches double as usage documentation; `render-conformance` holds the golden-image differential harness that proves the rasterizer's output byte-for-byte, and `fleet-dash`/`kestrel-gui`/`fresco-webdemo` are real consumers in the workspace.
