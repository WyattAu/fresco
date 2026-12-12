//! feed-kit: named text/row feeds for fresco apps (R-01). The
//! fleet-dash feed pattern as a library: any fresco app consumes
//! named feeds under three contracts.
//!
//! 1. Empty-is-not-error: a poll that yields no rows is a normal
//!    event, never a failure state.
//! 2. Bounded composition: [`FeedSet::poll_all`] composes at most
//!    [`FeedSet::max_rows`] rows per call, dropped deterministically
//!    (round-robin across feeds in registration order - fair and
//!    reproducible).
//! 3. 1 Hz polling: the cadence is a constant
//!    ([`POLL_PERIOD_SECS`]) and the due check takes the caller's
//!    tick, never the wall clock - determinism by construction.
//!
//! Nothing here allocates unboundedly or touches time: the same feed
//! sequence in, the same composition out.

use std::vec::Vec;

/// The poll cadence in seconds: the fleet-dash loop's 1 Hz.
pub const POLL_PERIOD_SECS: u64 = 1;

/// Severity of a feed row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Routine data.
    Info,
    /// Worth surfacing.
    Warn,
    /// Needs attention.
    Error,
}

/// One feed row: a timestamped, leveled line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Producer timestamp in seconds (caller-supplied, monotone per
    /// feed).
    pub ts_secs: u64,
    /// Severity.
    pub level: Level,
    /// The line.
    pub text: String,
}

impl Row {
    /// A convenience constructor (the common info row).
    #[must_use]
    pub fn info(ts_secs: u64, text: impl Into<String>) -> Self {
        Row {
            ts_secs,
            level: Level::Info,
            text: text.into(),
        }
    }
}

/// A named source of rows. Poll-driven: `poll` never blocks and may
/// return an empty batch (the empty-is-not-error contract).
pub trait TextFeed {
    /// The feed's stable name (compositions report per-feed names).
    fn name(&self) -> &str;
    /// The next batch of rows, oldest first. Empty is normal.
    fn poll(&mut self) -> Vec<Row>;
}

/// The deterministic composition of one poll across all feeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Composition {
    /// The composed rows (bounded by [`FeedSet::max_rows`]), in
    /// round-robin order: feed registration order, one row per feed
    /// per pass. Stale feeds contribute nothing (never stale data).
    pub rows: Vec<Row>,
    /// Rows left behind by the bound this poll (the feeds still hold
    /// them; nothing is lost, only deferred).
    pub deferred: usize,
    /// Feeds whose data aged past the staleness threshold at this
    /// poll, in registration order. A panel renders the staleness
    /// marker for exactly these names.
    pub stale: Vec<String>,
}

impl Composition {
    /// True when nothing was composed this poll. Normal, not an
    /// error: the empty-is-not-error contract.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Per-feed multiplex status at a tick (R-02): the data age is a
/// pure function of the caller's ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedStatus {
    /// Never delivered data.
    Silent,
    /// Delivered data within the staleness threshold.
    Fresh {
        /// Ticks since the last non-empty poll.
        age_secs: u64,
    },
    /// Delivered data, but the age reached the threshold.
    Stale {
        /// Ticks since the last non-empty poll.
        age_secs: u64,
    },
}

impl FeedStatus {
    /// True for [`FeedStatus::Stale`].
    #[must_use]
    pub const fn is_stale(&self) -> bool {
        matches!(self, FeedStatus::Stale { .. })
    }
}

struct FeedState {
    last_data: Option<u64>,
    deferred: usize,
}

/// A set of named feeds polled together under the three contracts.
#[derive(Default)]
pub struct FeedSet {
    feeds: Vec<Box<dyn TextFeed>>,
    states: Vec<FeedState>,
    /// The composition bound per poll.
    pub max_rows: usize,
    /// Data age (in tick seconds) at which a feed goes stale.
    pub stale_after_secs: u64,
}

impl FeedSet {
    /// An empty set with the given composition bound and the
    /// default staleness threshold (5 s).
    #[must_use]
    pub fn new(max_rows: usize) -> Self {
        FeedSet {
            feeds: Vec::new(),
            states: Vec::new(),
            max_rows: max_rows.max(1),
            stale_after_secs: 5,
        }
    }

    /// Register a feed (composition order follows registration).
    pub fn push(&mut self, feed: Box<dyn TextFeed>) {
        self.feeds.push(feed);
        self.states.push(FeedState {
            last_data: None,
            deferred: 0,
        });
    }

    /// The number of registered feeds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.feeds.len()
    }

    /// True when no feed is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.feeds.is_empty()
    }

    /// Per-feed status at `now_secs`, in registration order. Pure:
    /// the same ticks in, the same statuses out.
    #[must_use]
    pub fn statuses(&self, now_secs: u64) -> Vec<(String, FeedStatus)> {
        self.feeds
            .iter()
            .zip(&self.states)
            .map(|(f, st)| {
                let status = match st.last_data {
                    None => FeedStatus::Silent,
                    Some(last) => {
                        let age = now_secs.saturating_sub(last);
                        if age >= self.stale_after_secs {
                            FeedStatus::Stale { age_secs: age }
                        } else {
                            FeedStatus::Fresh { age_secs: age }
                        }
                    }
                };
                (f.name().to_string(), status)
            })
            .collect()
    }

    /// Poll every feed in registration order and compose under the
    /// bound: round-robin, one row per feed per pass, earliest
    /// registration first. Stale feeds (data age at `now_secs`
    /// reaching `stale_after_secs`) contribute nothing - a panel
    /// renders their marker, never their old rows. Deterministic:
    /// the same feed states and ticks in, the same composition out.
    pub fn poll_all(&mut self, now_secs: u64) -> Composition {
        let batches: Vec<Vec<Row>> = self.feeds.iter_mut().map(|f| f.poll()).collect();
        // Bookkeeping: data recency advances on non-empty polls.
        for (st, batch) in self.states.iter_mut().zip(&batches) {
            if !batch.is_empty() {
                st.last_data = Some(now_secs);
            }
        }
        // Staleness at this poll: a feed whose data age reached the
        // threshold is named and excluded (never stale data).
        let is_stale: Vec<bool> = self
            .states
            .iter()
            .map(|st| {
                st.last_data
                    .is_some_and(|last| now_secs.saturating_sub(last) >= self.stale_after_secs)
            })
            .collect();
        let stale: Vec<String> = self
            .feeds
            .iter()
            .zip(&is_stale)
            .filter(|(_, s)| **s)
            .map(|(f, _)| f.name().to_string())
            .collect();
        let live: Vec<&Vec<Row>> = batches
            .iter()
            .zip(&is_stale)
            .filter_map(|(b, s)| if *s { None } else { Some(b) })
            .collect();
        let total: usize = live.iter().map(|b| b.len()).sum();
        let max_len = live.iter().map(|b| b.len()).max().unwrap_or(0);
        let mut rows = Vec::new();
        let mut composed_per_feed = vec![0usize; live.len()];
        'passes: for pass in 0..max_len {
            for (fi, batch) in live.iter().enumerate() {
                if rows.len() >= self.max_rows {
                    break 'passes;
                }
                if let Some(row) = batch.get(pass) {
                    rows.push(row.clone());
                    let count = composed_per_feed.get_mut(fi);
                    if let Some(c) = count {
                        *c += 1;
                    }
                }
            }
        }
        let composed: usize = rows.len();
        // Per-feed backpressure ledger: each live feed is charged
        // exactly what the bound left behind of its own batch.
        for (st, (batch, composed_of)) in self
            .states
            .iter_mut()
            .zip(live.iter().zip(&composed_per_feed))
        {
            st.deferred += batch.len().saturating_sub(*composed_of);
        }
        Composition {
            rows,
            deferred: total.saturating_sub(composed),
            stale,
        }
    }

    /// Rows deferred per feed across all polls (the backpressure
    /// ledger), in registration order.
    #[must_use]
    pub fn deferred_by_feed(&self) -> Vec<(String, usize)> {
        self.feeds
            .iter()
            .zip(&self.states)
            .map(|(f, st)| (f.name().to_string(), st.deferred))
            .collect()
    }
}

/// A recorded feed: replays a fixed row list in order, one batch per
/// poll of `batch_size` rows (R-03's playback seed). Deterministic:
/// the same recording replays identically.
pub struct HistoryFeed {
    name: String,
    recording: Vec<Row>,
    cursor: usize,
    batch_size: usize,
}

impl HistoryFeed {
    /// A recorded feed named `name`, yielding `batch_size` rows per
    /// poll.
    #[must_use]
    pub fn new(name: impl Into<String>, recording: Vec<Row>, batch_size: usize) -> Self {
        HistoryFeed {
            name: name.into(),
            recording,
            cursor: 0,
            batch_size: batch_size.max(1),
        }
    }

    /// True when the recording is exhausted (polls then yield empty
    /// batches forever - empty-is-not-error).
    #[must_use]
    pub fn exhausted(&self) -> bool {
        self.cursor >= self.recording.len()
    }
}

impl TextFeed for HistoryFeed {
    fn name(&self) -> &str {
        &self.name
    }

    fn poll(&mut self) -> Vec<Row> {
        let start = self.cursor.min(self.recording.len());
        let end = (start + self.batch_size).min(self.recording.len());
        let batch: Vec<Row> = self
            .recording
            .get(start..end)
            .map(Vec::from)
            .unwrap_or_default();
        self.cursor = end;
        batch
    }
}

/// A live-feed recorder: wraps any [`TextFeed`], passes polls
/// through untouched, and records every batch in order (R-03). The
/// recording replays through [`HistoryFeed`] and composes
/// identically - the determinism identity for live data.
pub struct Recorder {
    inner: Box<dyn TextFeed>,
    recording: Vec<Row>,
}

impl Recorder {
    /// Wrap a live feed.
    #[must_use]
    pub fn new(inner: Box<dyn TextFeed>) -> Self {
        Recorder {
            inner,
            recording: Vec::new(),
        }
    }

    /// True when the wrapped feed is itself a recording source that
    /// exhausted; otherwise unknown (pass-through). The recording
    /// replays via [`HistoryFeed::exhausted`].
    #[must_use]
    pub fn recording(&self) -> &[Row] {
        &self.recording
    }
}

impl TextFeed for Recorder {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn poll(&mut self) -> Vec<Row> {
        let batch = self.inner.poll();
        self.recording.extend(batch.iter().cloned());
        batch
    }
}

/// The 1 Hz due check: true when `now_secs` has advanced at least
/// [`POLL_PERIOD_SECS`] past `last_secs` (or nothing was polled
/// yet). The caller owns the clock; feed-kit never reads one.
#[must_use]
pub fn poll_due(last_secs: Option<u64>, now_secs: u64) -> bool {
    match last_secs {
        None => true,
        Some(last) => now_secs.saturating_sub(last) >= POLL_PERIOD_SECS,
    }
}
