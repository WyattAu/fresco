# Frequently asked questions

## Is fresco production-ready?

DRAFT (0.1.0): phase 1 of the UI-engine plan. The L0–L3 ladder is implemented with conformance harnesses; L4 export crates ship; the GPU backend and Windows platform are recorded deferrals behind ADRs. The estate treats it as the UI-engine plan of record — see SPEC.md and docs/adr/ in the repository.

## How is this different from just using Qt?

Qt's architecture, Rust's ownership rules, no C++ runtime: the retained scene graph and layer ladder follow Qt's proven shape, but ownership is Rust-native, every crate forbids unsafe, and L0s carry no dependencies at all. The estate's semantic crates (color, theme, a11y, input, text) replace Qt's equivalents.

## Which crates publish to crates.io?

The L0–L2 implementation crates publish individually (`path-kit`, `anim-kit`, `layout-kit`, `scene-kit`, `paint-kit`, `window-kit`, `text-kit`, `widget-kit`, plus the semantic layers, which are separate estate crates). `render-conformance`, `video-kit`, `wave-kit`, `image-fx`, and `mesh-kit` are `publish = false` estate tooling by declaration.

## When does the GPU backend arrive?

Deferred by ADR-0004 with placement and start triggers in ADR-0006. The trigger condition is render-conformance parity: the GPU path must match the CPU rasterizer's golden images before it ships.

## Where is the source?

[github.com/WyattAu/fresco](https://github.com/WyattAu/fresco). The estate's semantic-layer crates it builds on are linked from the [crates page](/docs/crates.html).
