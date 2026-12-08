# fresco documentation

 fresco is a modular retained-mode UI engine for Rust: an owned scene graph, damage-tracked compositing, and a split CPU/GPU paint stack. The estate's "modular Qt" — Qt's architecture, Rust's ownership rules, no C++ runtime.

## Status

DRAFT (0.1.0) — phase 1 of the estate UI-engine plan. The semantic layers it builds on (`color-kit`, `theme-kit`, `a11y-kit`, `input-kit`, `ui-text-edit`, `font-model`, `font-shape`) already exist in the estate; fresco owns the middle of the stack between semantics and pixels.

## The crate ladder

fresco is organized as a layer ladder, L0 (geometry) through L4 (export), where every layer depends only on the ones below it. Twenty-plus crates ship in the workspace, from `path-kit`'s robust bézier geometry to `mesh-kit`'s STL/OFF rendering — the full table with per-layer status is on the [crates page](/docs/crates.html).

## Where to start

- [Quickstart](/docs/quickstart.html): build the workspace, clippy gate, and a first `paint-kit` fill.
- [Crates](/docs/crates.html): every crate, its layer, and what it owns.
- [Architecture](/docs/architecture.html): the design invariants — `forbid(unsafe_code)`, zero-dependency L0s, caller-owned buffers, exact-coverage AA.
- [FAQ](/docs/faq.html): DRAFT status, the Windows exception, GPU backend timing, and which crates publish.

## Install

Workspace crates publish individually to crates.io (L0s first). Source: [github.com/WyattAu/fresco](https://github.com/WyattAu/fresco).
