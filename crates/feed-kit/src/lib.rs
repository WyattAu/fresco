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
    /// per pass.
    pub rows: Vec<Row>,
    /// Rows left behind by the bound this poll (the feeds still hold
    /// them; nothing is lost, only deferred).
    pub deferred: usize,
}

impl Composition {
    /// True when nothing was composed this poll. Normal, not an
    /// error: the empty-is-not-error contract.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// A set of named feeds polled together under the three contracts.
#[derive(Default)]
pub struct FeedSet {
    feeds: Vec<Box<dyn TextFeed>>,
    /// The composition bound per poll.
    pub max_rows: usize,
}

impl FeedSet {
    /// An empty set with the given composition bound.
    #[must_use]
    pub fn new(max_rows: usize) -> Self {
        FeedSet {
            feeds: Vec::new(),
            max_rows: max_rows.max(1),
        }
    }

    /// Register a feed (composition order follows registration).
    pub fn push(&mut self, feed: Box<dyn TextFeed>) {
        self.feeds.push(feed);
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

    /// Poll every feed in registration order and compose under the
    /// bound: round-robin, one row per feed per pass, earliest
    /// registration first. Deterministic: the same feed states in,
    /// the same composition out.
    pub fn poll_all(&mut self) -> Composition {
        let batches: Vec<Vec<Row>> = self.feeds.iter_mut().map(|f| f.poll()).collect();
        let total: usize = batches.iter().map(Vec::len).sum();
        let max_len = batches.iter().map(Vec::len).max().unwrap_or(0);
        let mut rows = Vec::new();
        'passes: for pass in 0..max_len {
            for batch in &batches {
                if rows.len() >= self.max_rows {
                    break 'passes;
                }
                if let Some(row) = batch.get(pass) {
                    rows.push(row.clone());
                }
            }
        }
        let composed: usize = rows.len();
        Composition {
            rows,
            deferred: total.saturating_sub(composed),
        }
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
