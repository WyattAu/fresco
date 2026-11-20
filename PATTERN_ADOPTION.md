# PATTERN_ADOPTION: fresco-phase3

Relationship to the WyattAu pattern canon
(`github.com/WyattAu/pattern-standards`), validated by
`scripts/adoption-check.py` per `references/adoption-format.md`.

fresco-phase3 holds the phase 1 through 3 core of the fresco UI engine: 9
crates covering geometry, animation, rasterization, scene graph, layout,
text, widgets, windowing and the conformance harness. The fresco main line
continues past this snapshot with game, charts and 3D crates. This is not
a spike: the crates carry their own tests and ADRs.

| Pattern | Status | Evidence |
|---|---|---|
| T13 | adopted | crates/window-kit/src/lib.rs:12 (engine never links a display server; logic fully tested headless via the fake backend) plus crates/window-kit/src/lib.rs:37 (the imperative shell is a backend behind pub trait Runner) |
| T17 | partial | crates/layout-kit/src/cache.rs:1 (memoized measurement cache with generation-based invalidation) |
| T15 | planned | docs/adr/ADR-0001-scene-model.md and README.md (reactive layer deferred to the phase roadmap; tracking reference per adoption rule 4) |
| P83 | n/a | (golden hashes in render-conformance are conformance fixtures, not audit chains; a UI engine has no audit surface) |
