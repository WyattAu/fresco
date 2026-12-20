# fresco SPEC

Status stamp: DRAFT

## 1. Purpose

fresco is the estate's modular retained-mode UI engine: the layers between
UI semantics (theme, a11y, input, text) and pixels (scene graph, compositing,
paint). It exists to give Rust a Qt-shaped stack that the estate owns, with
damage-tracked partial redraw as the core performance contract.

## 2. Truth table (where the truth lives)

| Subject | Truth |
|---|---|
| Crate inventory and layer assignments | `README.md` crates table |
| Normative requirements | This file, section 4 |
| Architecture rationale and own-vs-consume calls | `ARCHITECTURE.md` + `docs/adr/` |
| Paradigm cross-references (651 to 950) | `docs/paradigms.md` |
| Coverage tier and CI gates | `.github/workflows/ci.yml` (tier B, 80 percent) |
| Rendered-output correctness | `render-conformance` tests; golden images in `crates/render-conformance/tests/` |
| Publication status | `Cargo.toml` per crate; `render-conformance` is `publish = false` |
| Competitive position vs Qt/ImGui/egui/iced/Slint | `docs/competitive-analysis.md` (audited 2026-11-01) |
| Forward plan, phases, decision gates | `ROADMAP.md` (CURRENT) |

## 3. Layering (normative)

- L0 (`path-kit`, `anim-kit`): std, **zero external dependencies**, `f64`,
  `#![forbid(unsafe_code)]`. std-only by decision: float transcendentals
  (`sqrt`, `sin`, `exp`) are std methods, and a `libm` dependency would
  break the zero-dep claim; a `no_std` resurrection via an optional `libm`
  feature is recorded as future work.
- L0-embedded (`layout-kit`): the one `no_std + alloc` crate: pure
  arithmetic, no transcendentals, zero dependencies.
- L1 (`scene-kit`): std, depends on L0 only. No pixel types.
- L2 (`paint-kit`): std; depends on L0 only. Owns rasterization.
- L2 platform (`window-kit`): std; estate traits first (ADR-0003), winit
  and softbuffer behind the default `winit` feature, never in core.
- L2 text (`text-kit`): std; zero-dep core, Parley behind the `parley`
  feature per ADR-0002.
- L3 controls (`widget-kit`): std; internal deps only (layout-kit,
  paint-kit, text-kit, a11y-kit via git). Emits audited a11y trees.
- L3 (`render-conformance`): dev-only, `publish = false`, may depend on
  anything in the workspace.
- L4 (`video-kit`): app-support export layer above paint-kit,
  `publish = false` by declaration (ADR-0005): the timed frame loop
  and the BMP-sequence oracle sink; real output backends behind
  default-off features.
- L4 (`feed-kit`): app-support feed layer above nothing (std only,
  zero workspace deps), `publish = false` by declaration (ADR-0008):
  named text/row feeds under the empty-is-not-error contract,
  bounded round-robin composition, and the tick-based 1 Hz poll
  cadence; `HistoryFeed` replays recordings through the same
  pipeline as live feeds.

A lower layer must never name a higher layer's types.

## 4. Requirements

- REQ-P1 (path fidelity): flattening error of any curve segment must not
  exceed the caller tolerance against the true curve.
  Oracle: `cargo test -p path-kit flatten_tolerance`.
- REQ-P2 (predicate robustness): orientation predicates must return the
  correct sign where naive `f64` evaluation returns zero or a wrong sign,
  for determinants up to 1e17 in magnitude.
  Oracle: `cargo test -p path-kit robust_orientation`.
- REQ-P3 (arc length): Legendre-Gauss arc length is exact on lines and
  within 1e-3 relative on the bezier circle approximation.
  Oracle: `cargo test -p path-kit arclen`.
- REQ-A1 (spring exactness): closed-form spring samples match numeric
  integration to 1e-6 and satisfy `u(0) = u0`, `u'(0) = v0`.
  Oracle: `cargo test -p anim-kit`.
- REQ-A2 (settle bound): `settle_time(e)` returns t with `|u(t)| <= e * scale`.
  Oracle: `cargo test -p anim-kit settle_bound`.
- REQ-R1 (coverage correctness): rasterized area of an axis-aligned rect is
  exact; a triangle's total coverage matches analytic area within 1 percent.
  Oracle: `cargo test -p paint-kit coverage_area`.
- REQ-R2 (fill rules): opposite-oriented holes are empty under NonZero;
  same-orientation nested outlines are solid under EvenOdd after parity
  reduction.
  Oracle: `cargo test -p paint-kit fill_rules`.
- REQ-R3 (backend parity, Gate C): the sparse-strip backend
  (vello_cpu 0.2, paint-kit `sparse-strip` feature) matches the CPU
  reference on a shared fixture of solid, linear/radial-gradient, and
  rounded-rect draws: interior pixels within one channel step, and a
  corner-arc band (measured 0.72%, budget 2%) where independent curve
  flattening may diverge. Clipped sequences (band, gradient window,
  nested intersection) hold the one-step oracle with zero budget. The
  harness rejects a deliberately wrong buffer. Damage-plan rendering
  on the strip backend (regions blitted over the previous frame) is
  byte-identical to a full re-render.
  Oracle: `cargo test -p render-conformance --features parity` and
  `cargo test -p paint-kit --features sparse-strip --test strip_damage`.
- REQ-S1 (arena safety): stale generation handles return `None`; slots are
  reused with a bumped generation.
  Oracle: `cargo test -p scene-kit arena_generations`.
- REQ-S2 (damage math): `FramePlan` covers every invalidated rect; regions
  are chosen over full repaint only when the coalescing threshold holds.
  Oracle: `cargo test -p scene-kit damage_plans`.
- REQ-S3 (flatten order): the draw list is sorted by (layer, depth, seq);
  transforms compose parent-to-child.
  Oracle: `cargo test -p scene-kit flatten_order`.
- REQ-L1 (measure cache): repeated identical queries hit the cache; a
  generation bump or changed input hash forces recompute.
  Oracle: `cargo test -p layout-kit cache::tests`.
- REQ-L2 (flex solver): grow, shrink, gap, and min/max clamps follow the
  single-axis flex distribution rules.
  Oracle: `cargo test -p layout-kit flex::tests`.
- REQ-C1 (golden compare): byte-identical surfaces pass; surfaces differing
  beyond the channel delta or the mismatch budget fail with a report; a
  viewable BMP diff is emitted on failure.
  Oracle: `cargo test -p render-conformance`.
- REQ-W1 (facade): the fake runner delivers scripted events in script
  order through the sink, with a present path in scope.
  Oracle: `cargo test -p window-kit fake_runner`.
- REQ-W2 (DPI): physical = logical * scale, and to_logical inverts it.
  Oracle: `cargo test -p window-kit fake_window_dpi`.
- REQ-W3 (present contract): a correctly sized buffer is captured; a
  mismatched buffer is a SizeMismatch error.
  Oracle: `cargo test -p window-kit fake_present`.
- REQ-W4 (frame clock): end without begin is zero duration; statistics
  accumulate per frame.
  Oracle: `cargo test -p window-kit frame_clock`.
- REQ-W5 (menu): Up/Down step the selection with wrapping; Enter and
  click queue the selected item's action id (the Button plumbing); the
  chrome pin is stable and the selection changes pixels; a11y emits a
  MenuItem child per item with the selected state.
  Oracle: `cargo test -p widget-kit --test menu`.
- REQ-W6 (tooltips): the hover hint resolves the hit widget's own
  hint first, then the nearest ancestor's; off-hint points resolve
  None; the hint box paints deterministically near the cursor and
  the hint text changes pixels.
  Oracle: `cargo test -p widget-kit --test tooltips`.
- REQ-T1 (deterministic shaping): the fake engine's shape output is a pure
  function of the query; glyph ids are scalar values, advances are
  0.6 em.
  Oracle: `cargo test -p text-kit shape_is_deterministic`.
- REQ-T2 (wrapping): greedy wrap on spaces keeps every line within the
  wrap width, trailing spaces trimmed.
  Oracle: `cargo test -p text-kit layout_wraps`.
- REQ-T3 (atlas placement): shelf packing places glyphs without overlap,
  round-trips coverage bytes, and serves repeat lookups from the same
  rect.
  Oracle: `cargo test -p text-kit atlas`.
- REQ-T4 (atlas eviction): a full atlas evicts least-recently-used glyphs
  and accepts new placements afterwards.
  Oracle: `cargo test -p text-kit atlas_lru_eviction`.
- REQ-T6 (shaping cache): a cached engine answers repeat queries
  byte-identically to the bare engine (cache-cold equals cache-warm);
  the bound evicts least-recently-used entries without changing
  answers; distinct parameters never collide across the layout and
  shape paths, which cache independently.
  Oracle: `cargo test -p text-kit cache_is_invisible_cold_vs_warm`.
- REQ-T7 (caret geometry): per-cluster visual edges are run-aware
  (LTR runs read left to right, RTL runs right to left within their
  slice); the caret before a cluster sits at its logical leading
  edge (pure-RTL lines lead at the right edge); hit tests invert the
  carets; mixed-direction lines need no direction bail.
  Oracle: `cargo test -p text-kit rtl_caret_leads_at_the_right_edge`
  and `cargo test -p text-kit mixed_direction_caret_pins`.
- REQ-T8 (font chains and spacing): a registered CSS family source
  (single family or an ordered chain) overrides the sans-serif
  default; a chain whose first family is missing falls through with
  byte-identical cluster coverage; non-zero letter spacing widens
  advances (no longer silently dropped).
  Oracle: `cargo test -p text-kit chain_falls_through_to_next_family`
  and `cargo test -p text-kit letter_spacing_widens_advances`.
- REQ-G1 (linear gradient): stop interpolation is premultiplied lerp with
  clamped t; projection uses only the axis component.
  Oracle: `cargo test -p paint-kit gradient`.
- REQ-G2 (radial gradient): t is euclidean distance over radius; zero
  radius clamps to the first stop.
  Oracle: `cargo test -p paint-kit radial_gradient`.
- REQ-G3 (clip): pushed clips are intersecting scissors over fills and
  images; pop restores.
  Oracle: `cargo test -p paint-kit clip_scissor`.
- REQ-I1 (images): nearest-neighbor sampling; premultiplied over
  compositing per pixel.
  Oracle: `cargo test -p paint-kit image_blit`.
- REQ-L3 (engine contract): layout engines implement one trait; the estate
  flow engine is the dependency-free reference, Taffy (feature `taffy`)
  the flexbox/grid backend (Gate B).
  Oracle: `cargo test -p layout-kit`.
- REQ-K1 (widget model): retained widgets compose rows and columns; a
  kestrel-shaped screen computes nested rects.
  Oracle: `cargo test -p widget-kit compute_assigns_nested_rects`.
- REQ-K2 (input): paired press/release inside a widget activates once;
  release outside cancels.
  Oracle: `cargo test -p widget-kit click_button`.
- REQ-K3 (focus): wrapping Tab traversal over focusable widgets; Enter and
  Space activate the focused widget.
  Oracle: `cargo test -p widget-kit focus_chain`.
- REQ-K4 (a11y): every widget emits an audited a11y-kit node with correct
  roles, tri-state checkbox values, and single focus; the root is the
  a11y Window.
  Oracle: `cargo test -p widget-kit --test a11y_render a11y_tree_has_roles`.
- REQ-K5 (render): the stock renderer covers every widget kind with
  opaque pixels (paint-kit path).
  Oracle: `cargo test -p widget-kit --test a11y_render paint_tree`.
- REQ-K6 (text field): single-line entry over ui-text-edit; printable
  characters insert at the caret, Backspace/Delete/Home/End/Left/Right
  navigate per the caret model.
  Oracle: `cargo test -p widget-kit text_field_edits`.
- REQ-K7 (accesskit bridge, feature `accesskit`): the widget tree lowers
  to an AccessKit `TreeUpdate` with roles, toggled state, text-entry
  values, and the focused node id.
  Oracle: `cargo test -p widget-kit --features accesskit`.
- REQ-K18 (incremental a11y updates): the accesskit bridge diffs each
  tree against the previous emission - the first update carries the
  full tree plus the restructure, an unchanged tree re-announces
  nothing, and a single-widget change re-announces exactly that
  node; focus rides every update.
  Oracle: `cargo test -p widget-kit --features accesskit
  incremental_first_full_then_silent`.
- REQ-K8 (gallery): every widget kind x palette renders deterministically
  and matches checked-in FNV baselines (alpha and RGB checked apart).
  Oracle: `cargo test -p widget-kit --test gallery`.
- REQ-K9 (theme): the seed token graph audits clean through theme-kit's
  WCAG gate; every derived variant (Light, HighContrast, Monochrome,
  CVD-deuteranopia) audits clean, renders deterministically, and pixels
  differ per variant.
  Oracle: `cargo test -p widget-kit --test theme_gallery`.
- REQ-K10 (scroll): ScrollPane wheel offsets clamp to content bounds;
  scrolling changes rendered pixels; hit testing applies scroll offsets
  while descending.
  Oracle: `cargo test -p widget-kit --test scroll_tabs`.
- REQ-K11 (tabs): TabList click cycles the active tab; focused
  Left/Right steps with wrap; the active tab name surfaces in a11y.
  Oracle: `cargo test -p widget-kit --test scroll_tabs tab_list`.
- REQ-K12 (text): labels render per-character micro-font glyphs, not
  placeholder boxes; distinct characters produce distinct pixels.
  Oracle: `cargo test -p widget-kit --test gallery label_text_pixels`.
- REQ-T5 (micro-font): the 3×5 micro-font covers all printable ASCII,
  is deterministic, and scales by integer factors.
  Oracle: `cargo test -p text-kit microfont`.
- REQ-K13 (tree): TreeList visibility is derived (collapsed subtrees
  vanish from render, hit test, and keyboard selection); click selects
  and toggles, empty space does nothing; Up/Down step visible rows,
  Left/Right collapse/expand; the a11y name follows the selection.
  Oracle: `cargo test -p widget-kit --test tree`.
- REQ-K14 (select): Select opens on header click, commits + closes on
  an option click, ignores empty space; Up/Down open and step with
  immediate commit, Enter closes; the a11y name follows the selection.
  Oracle: `cargo test -p widget-kit --test select`.
- REQ-K15 (damage): `paint_tree_plan` driven by a scene-kit
  `FramePlan` reproduces a full re-render byte-identically (regions
  are pixel-aligned and inflated by `SHADOW_MARGIN` at the rendering
  boundary - shadowed widgets paint beyond their rect), `None` leaves
  the previous frame untouched, and `Full` equals `paint_tree`.
  Oracle: `cargo test -p widget-kit --test damage`.
- REQ-K16 (button label): a button paints its `label` inside the frame
  with the text color - the string is rendered, not dead data.
  Oracle: `cargo test -p widget-kit --test a11y_render button_label_paints_inside_frame`.
- REQ-K17 (ime composition): the focused text field renders the IME
  preedit appended inline; commit inserts at the caret and clears the
  preedit; cancel discards; non-text-field focus ignores IME events.
  Oracles: `cargo test -p widget-kit ime_commit_inserts_at_caret`,
  `ime_preedit_renders_inline`, `ime_cancel_discards`.
- REQ-V1 (deterministic export): exporting the same draw closure twice
  yields byte-identical frames and identical stats; the frame
  timestamp is the only input to a draw call, and each frame starts
  from a zeroed canvas.
  Oracle: `cargo test -p video-kit export_is_deterministic`.
- REQ-V2 (BMP sequence sink): the oracle sink writes numbered 24-bit
  BMPs (`{prefix}_{index:05}.bmp`) whose headers carry the exported
  dimensions and bit depth, counts frames and bytes, and every
  written frame parses as a well-formed BMP.
  Oracle: `cargo test -p video-kit frame_files_parse_as_bmp`.
- REQ-V3 (timeline reaches pixels): frames taken at different
  timestamps differ - time drives rendering, not just file naming.
  Oracle: `cargo test -p video-kit timeline_drives_pixels`.
- REQ-V4 (corpus): scene corpora across the renderer's paths (shapes,
  shadows, paths, gradients, widgets, clipped layers, damage-planned
  widget timelines) pin per-frame FNV keys; every rendered frame
  matches the checked-in keys.
  Oracle: `cargo test -p video-kit --test corpus corpus_matches_golden_frame_keys`.
- REQ-V5 (mp4 pipe): the default-off ffmpeg backend encodes the frame
  stream into an mp4 whose duration matches frames/fps; a missing
  binary skips the oracle instead of failing CI.
  Oracle: `cargo test -p video-kit --features ffmpeg ffmpeg_pipe_encodes_duration`.
- REQ-V6 (audio mux): a WAV track muxes into the export; the result
  carries video and audio streams, with `-shortest` ending the clip
  at the shorter stream.
  Oracle: `cargo test -p video-kit --features ffmpeg ffmpeg_pipe_muxes_audio`.
- REQ-A1 (wav): audio-kit writes mono 16-bit PCM WAV files with a
  parseable RIFF header carrying the sample rate, deterministically.
  Oracle: `cargo test -p audio-kit write_wav_emits_parseable_header`.
- REQ-N1 (ngspice import): wave-kit parses ngspice ASCII raw text into
  a sweep (independent variable plus named traces) with exact values.
  Oracle: `cargo test -p wave-kit ngspice_fixture_parses`.
- REQ-N2 (csv import): wave-kit parses CSV with a header row into the
  same sweep shape.
  Oracle: `cargo test -p wave-kit csv_fixture_parses`.
- REQ-N3 (waveform render): rendering a sweep through the chart
  catalog is deterministic and puts ink in the rect.
  Oracle: `cargo test -p wave-kit render_is_deterministic_with_ink`.
- REQ-N4 (sweep export): an animated sweep-window export through
  video-kit is deterministic; every frame carries ink. Malformed
  input is a Format error, never a panic.
  Oracle: `cargo test -p wave-kit sweep_export_is_deterministic_with_ink`.
- REQ-H1 (stl): mesh-kit parses STL ascii and binary into identical
  meshes (vertices plus indexed triangles); truncated binary is an
  error.
  Oracle: `cargo test -p mesh-kit stl_ascii_and_binary_agree`.
- REQ-H2 (off): OFF text parses with index validation; a face
  referencing a missing vertex is a BadIndex error.
  Oracle: `cargo test -p mesh-kit off_fixture_parses`.
- REQ-H3 (projection): the orthographic projected render is
  deterministic, puts ink in the rect, and rotation changes the
  projection.
  Oracle: `cargo test -p mesh-kit render_is_deterministic_and_rotation_varies`.
- REQ-M1 (determinism): every image-fx op is deterministic and
  changes the fixture.
  Oracle: `cargo test -p image-fx ops_are_deterministic_and_effectful`.
- REQ-M2 (corpus): per-op golden FNV keys over the fixture pin every
  op's output.
  Oracle: `cargo test -p image-fx corpus_matches_golden_keys`.
- REQ-M3 (properties): invert and flips are involutions; grayscale
  output is gray; threshold output is binary.
  Oracle: `cargo test -p image-fx structural_properties_hold`.
- REQ-M4 (rotate/resize): rotate90 swaps dimensions and maps corners
  clockwise; resize hits the requested dimensions.
  Oracle: `cargo test -p image-fx rotate_and_resize_shapes`.
- REQ-M5 (composite): composite respects alpha - opaque replaces,
  transparent preserves.
  Oracle: `cargo test -p image-fx composite_respects_alpha`.

## 5. Coverage tier

Tier B: `cargo llvm-cov` line coverage at or above 80 percent per published
crate. CI reports it; the gate number lives in `.github/workflows/ci.yml`.

## 6. Publication

`path-kit`, `anim-kit`, `paint-kit`, `scene-kit`, `layout-kit` publish after
estate-audit + semver-checks + SBOM. `render-conformance` never publishes.
No crate publishes before it has a consumer outside its own tests (estate
ADR-0005 rule), except where this SPEC records one.
