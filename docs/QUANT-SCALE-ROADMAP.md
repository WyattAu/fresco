# QUANT-SCALE ROADMAP — the no-time-gate work catalog

Every piece of work fresco can absorb **right now**, end to end, in
agent sessions — no device dependencies, no upstream-release waits,
no mid-stream owner decisions, no external data required. The goal
line: a **massive quant workshop at scale**, built on the
determinism identity.

Companion to `ROADMAP.md` (the five-year plan). Items here fold into
its sprints; this file sequences by **dependency, not calendar**.

## What "no time gate" means

An item qualifies when every input is local:

1. **No device.** Nothing that needs the A53, the Pixel, or any
   phone to be attached, unlocked, or free.
2. **No upstream.** Nothing blocked by a third-party release
   (wgpu 31 waits for vello — documented, not here).
3. **No mid-stream owner decision.** Decision points are
   front-loaded below with standing defaults; the owner can
   override any of them retroactively and the work re-routes.
4. **No external data.** Synthetic deterministic generators are the
   oracle corpus. Real tapes (hl_fetch output) are accepted when
   present and never required.

## Front-loaded decisions (standing defaults)

| # | Decision | Default |
|---|---|---|
| D1 | Damage-aware presents ADR | Drafted by the agent, work proceeds on the default design; owner override re-routes |
| D2 | Workshop target stack | fresco desktop + fresco web; the QuestHive web stack is the migration source, not the destination |
| D3 | Oracle corpus | Seeded synthetic tapes (documented generators); real tapes add pins when available |
| D4 | Publishing | Out of scope (owner-called) |
| D5 | Layout engine | taffy 0.16 stays; workshop layout is panel-level, not taffy-level |

## Scale targets (the definition of "massive")

| Target | Number |
|---|---|
| Streaming instruments | 100+ concurrent |
| Order blotter | 100,000 rows, paint < 16 ms |
| Multi-panel workspace | 12+ panels at 60 fps |
| Backtest replay | 1-year tape, frame-exact scrubbing |
| Determinism | every panel corpus-pinned; same tape in, same pixels out |
| Agent operation | the workshop drivable and verifiable through MCP |

---

## The work catalog

Dependency-ordered. Size: S (one session), M (2-3), L (multi).
Oracle: the proof that ships with it. "Dep" lists hard prerequisites.

### Phase 0 — Foundations (nothing depends on devices)

**F-01 · Synthetic tape generator** · S
Seeded, documented market-data generators: geometric walks, regime
switches, gaps, volume profiles. Output: the estate tape format.
Oracle: same seed → byte-identical tape (a corpus of tapes is born
here). No deps.

**F-02 · Tape format versioning** · S
Version header + reader tolerance rules (the corpus archive
pattern). Oracle: round-trip byte-exact; version rejection is
loud. Dep: F-01.

**F-03 · Replay cursor** · M
Deterministic frame-by-frame replay over a tape: state at index N
is pure function of the tape prefix. Oracle: replay(N) ==
replay(N) forever, across runs and machines. Dep: F-01, F-02.

**F-04 · Damage-aware presents (ADR + impl)** · L · Dep: none
The perf foundation for everything at scale. Per D1 the agent
drafts the ADR and proceeds. Oracle: damage-plan output byte-exact
with full-frame output; pacing rows show the paint reduction.
Deliverable: partial uploads on the upload path; scene re-record
policy on the scene path.

**F-05 · Scene-path effects** · M · Dep: none
Blur, glass, shadow round rects, gradients recorded into scenes
(GP-5 generalized). Oracle: scene-rendered effects vs upload-path
effects, block-mean within the effects tolerance; glass tint
pixel-identical. Unblocks every panel aesthetic in later phases.

**F-06 · GPU chart recorders** · M · Dep: F-05 (aesthetics), none
(logic)
fresco-charts recorders on the scene path: line, area, bar.
Oracle: CPU chart raster vs scene recording, block-mean.
Deterministic data in, pinned pixels out.

### Phase 1 — Quant chart kit (the workshop's visual vocabulary)

**Q-01 · Candlestick chart** · M · Dep: F-01, F-06
OHLC bars + wicks + volume subchart, crosshair with coordinate
readout, shared x-axis across panes. Oracle: corpus tape in,
pinned pixels out; crosshair state is pure function of cursor.

**Q-02 · Equity / drawdown curves** · S · Dep: F-06
Line/area with log-scale option, drawdown shading, high-water
marks. Oracle: pinned on synthetic strategy curves.

**Q-03 · Depth ladder / order-book chart** · M · Dep: F-06
Bid/ask ladders as horizontal depth bars; book snapshots are
replay-frames. Oracle: snapshot in, pinned pixels out.

**Q-04 · Heatmap (correlation matrix)** · S · Dep: F-06
NxN correlation grid, deterministic color mapping. Oracle: matrix
in, pinned pixels out.

**Q-05 · Trade markers on candles** · S · Dep: Q-01, F-03
Entries/exits as annotated markers driven by the replay cursor.
Oracle: replay(N) renders markers for trades before N — frame-exact.

**Q-06 · Chart interaction contract** · M · Dep: Q-01..Q-05
Zoom/pan state as pure data (deterministic under replay);
crosshair/selection events corpus-pinned. Oracle: same interactions,
same state, same pixels.

### Phase 2 — Data widgets (the workshop's working surface)

**D-01 · Virtualized table** · L · Dep: none
Windowed paint over 100k+ rows: stable sort, filter, scroll
anchoring, per-cell update without repaint storms (pairs with
F-04 damage). Oracle: paint cost independent of total rows
(pacing-proven); row N renders identically at any scroll.

**D-02 · Real-time cell updates** · M · Dep: D-01, F-04
Streaming cell patches (prices, fills) at 1 Hz+ with damage-bounded
repaints. Oracle: recorded update sequence in, pinned pixel
sequence out.

**D-03 · Form widgets** · M · Dep: none
Order ticket surface: validated inputs, steppers, toggles,
submit/cancel buttons, focus traversal. Oracle: input sequence in,
state out, pinned render.

**D-04 · Tabs, menus, status bar** · M · Dep: none
The chrome of a multi-panel app. Oracle: corpus pins per widget.

**D-05 · Panel framework** · L · Dep: D-04, F-05
Dockable panels, splitters, saved layouts (deterministic
serialization — the workspace layout is a corpus artifact).
Oracle: layout save/load round-trip byte-exact.

### Phase 3 — Real-time architecture

**R-01 · Feed framework generalization** · M · Dep: none
The fleet-dash feed pattern (session 4) as a library feature: any
fresco app consumes named text/row feeds with the empty-is-not-
error contract, bounded composition, and 1 Hz polling.
Oracle: feed sequence in, pinned composition out.

**R-02 · Feed multiplexing + staleness markers** · M · Dep: R-01
Many feeds, backpressure policy, staleness badges (a panel shows
its data age deterministically). Oracle: stale feed renders the
staleness marker, never stale data.

**R-03 · Recorded-feed playback** · S · Dep: R-01, F-03
A recorded feed replays through the same pipeline as a live one —
the determinism identity for live data. Oracle: live and replayed
sequences render identically.

### Phase 4 — The workshop app shell

**A-01 · Multi-panel workspace shell** · L · Dep: D-05, Q-01..Q-05,
D-01
The QuestHive-equivalent in fresco: market list, chart panels,
blotter, order ticket, strategy monitor — dockable, savable.
Oracle: the default workshop layout is a corpus pin.

**A-02 · Multi-window** · M · Dep: A-01
Independent windows over one workspace state (the 2029 multi-window
item pulled forward where window-kit already supports it).
Oracle: per-window corpus pins.

**A-03 · Command palette** · S · Dep: A-01
Keyboard-driven commands (fuzzy list over registered actions) —
the operator surface, and the agent surface later.
Oracle: query in, ranked list out, deterministic.

**A-04 · Strategy monitor panel** · M · Dep: Q-02, D-01, R-02
Per-strategy equity, positions, fills, status — the quant
operator's home screen. Oracle: synthetic strategy feeds in,
pinned panel out.

### Phase 5 — Backtest visualization and replay

**B-01 · Backtest replay UI** · L · Dep: F-03, Q-05, A-01
Scrub a backtest frame-by-frame: the tape state, the strategy's
positions/fills/equity at N — all pure functions of N. Oracle:
replay(N) pixel-pinned; scrubbing is deterministic.

**B-02 · Strategy comparison views** · M · Dep: B-01, Q-02, Q-04
Side-by-side equity, correlation heatmap across strategies,
overlay candles. Oracle: synthetic strategy set in, pinned
comparison out.

**B-03 · Trade list + blotter integration** · S · Dep: B-01, D-01
Traces of a replay populate the blotter with replay-cursor
filtering. Oracle: replay(N) blotter == prefix(N) of the trade log.

### Phase 6 — Scale lab

**S-01 · The 100-instrument bench** · M · Dep: A-01, R-02, F-04
100+ synthetic instruments streaming into a 12-panel workspace at
60 fps. Oracle: pacing rows per panel; alloc budgets; frame
budget held.

**S-02 · The 100k-row blotter bench** · M · Dep: D-01, D-02
The blotter target, measured: paint < 16 ms with streaming
updates. Oracle: the pacing row is the gate.

**S-03 · Memory budgets** · S · Dep: S-01, S-02
Alloc/bytes budgets per panel and per frame (the alloc-kit
pattern), wired as CI gates.

**S-04 · Startup budget** · S · Dep: A-01
Cold start to first present, pinned and gated.

### Phase 7 — Agent-native operations

**M-01 · Workshop MCP tools** · M · Dep: A-01
Screenshot oracles, panel queries, interaction drivers, corpus
verification — the workshop drivable and verifiable by agents
(fresco-mcp v2 scope, quant-first).

**M-02 · Deterministic scenario tests** · M · Dep: M-01, B-01
Scenario scripts (open panels, replay to N, assert pixels) as
agent-runnable corpus artifacts.

**M-03 · Live ops console** · S · Dep: R-02, M-01
The operator view the fleet-dash pattern implies: workshop health,
feed ages, frame budgets — rendered in fresco, consumed by agents.

---

## Explicitly excluded here (time-gated, tracked in ROADMAP.md)

- iOS (needs hardware; S7-S8 there)
- On-device Android evidence (device-held)
- wgpu 31 (vello pin)
- crates.io publishing (owner-called)

## Sequencing rule

Within a phase, items are independent (any order). Across phases,
respect `Dep`. The default session order — highest leverage first:

F-01 → F-02 → F-03 → F-06 → Q-01 → D-01 → F-04 → F-05 → Q-02..Q-06
→ Phase 2 remainder → R-01..R-03 → A-01 → Phase 5 → Phase 6 →
Phase 7.

Every item ships with its oracle, its fleet-dash/quant dogfood
wire-up, and a ledger record — the SOP from ROADMAP.md applies to
every line above.
