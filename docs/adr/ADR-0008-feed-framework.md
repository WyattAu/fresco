# ADR-0008: feed-kit generalizes the fleet-dash feed pattern

Status: ACCEPTED, 2026-12-12

## Context

Every fresco app that shows live data re-derives the same loop:
poll a named source at 1 Hz, tolerate empty polls, compose a
bounded batch into the UI. fleet-dash's `BlotterFeed` (session 4)
is the working pattern but lives inside one app. The quant-scale
catalog (R-01..R-03) needs the pattern as a library so recorded
feeds (R-03) replay through the same pipeline as live ones - the
determinism identity for live data.

## Decision

`feed-kit` (app-support layer, unpublished like video-kit and
wave-kit) owns the pattern as three contracts, not a transport:

1. Empty-is-not-error: `TextFeed::poll` returning an empty batch is
   a normal event; a quiet feed never wedges the set.
2. Bounded composition: `FeedSet::poll_all` composes at most
   `max_rows` rows per call, round-robin across feeds in
   registration order (fair and reproducible); the remainder is
   reported as `deferred`, not dropped.
3. 1 Hz polling: `POLL_PERIOD_SECS` is the cadence constant and
   `poll_due` takes the caller's tick. Wall-clock is unreachable by
   construction - determinism by the same argument as ADR-0005.

The reference feed is `HistoryFeed` (a recorded row list replayed
in batch order), the seed for R-03 recorded-feed playback.
Transports (sockets, files, process pipes) sit behind future
default-off features and are additive, never on the oracle path.

## Consequences

- Determinism contract: the same feed sequence in, the same
  composition out, pinned by FNV over the composed rows.
- R-02 multiplexing lives here as state, not pixels: stale feeds are
  named in `Composition::stale` and excluded from composition (a
  panel renders the marker, never stale data); per-feed data age is
  a pure function of the caller's ticks. The badge PIXELS land with
  the first panel that consumes feed-kit (D-05/A-04), not in this
  crate - feed-kit stays std-only with no render dependency.
- fleet-dash keeps its `BlotterFeed` (a synthetic price generator,
  not a text/row feed); apps adopt feed-kit when they consume
  external named feeds. No forced migration.
- A lower layer never names feed-kit's types: feed-kit depends on
  nothing in the workspace (std only).
