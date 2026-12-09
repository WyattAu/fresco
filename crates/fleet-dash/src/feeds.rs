//! Feed readers for the fleet dashboard: estate telemetry file
//! formats parsed into plain rows. Deterministic, total parsing -
//! malformed lines are skipped, never panicked.

/// One row of a fresco pacing file (`frame,paint_us,present_us,fps_milli`;
/// the legacy three-column form without present_us parses with
/// `present_us = None`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PacingRow {
    /// Frame ordinal.
    pub frame: u64,
    /// Paint cost, microseconds.
    pub paint_us: u64,
    /// Present cost, microseconds (absent in legacy three-column rows).
    pub present_us: Option<u64>,
    /// Smoothed fps, scaled by 1000.
    pub fps_milli: u64,
}

fn parse_u64(s: &str) -> Option<u64> {
    s.trim().parse::<u64>().ok()
}

/// Parse pacing CSV text (headerless; three- or four-column rows;
/// malformed lines skipped). Deterministic.
#[must_use]
pub fn read_pacing_csv(text: &str) -> Vec<PacingRow> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let cols: Vec<&str> = line.split(',').collect();
        let get = |i: usize| cols.get(i).copied().and_then(parse_u64);
        let row = match cols.len() {
            3 => get(0).and_then(|frame| Some((frame, get(1)?, None, get(2)?))),
            4 => get(0).and_then(|frame| Some((frame, get(1)?, get(2), get(3)?))),
            _ => None,
        };
        if let Some((frame, paint_us, present_us, fps_milli)) = row {
            rows.push(PacingRow {
                frame,
                paint_us,
                present_us,
                fps_milli,
            });
        }
    }
    rows
}

/// The fps series in whole frames per second (fps_milli / 1000,
/// floored) - the dashboard's headline series.
#[must_use]
pub fn fps_series(rows: &[PacingRow]) -> Vec<f64> {
    rows.iter().map(|r| (r.fps_milli / 1000) as f64).collect()
}

/// The paint series in milliseconds.
#[must_use]
pub fn paint_series(rows: &[PacingRow]) -> Vec<f64> {
    rows.iter().map(|r| r.paint_us as f64 / 1000.0).collect()
}

/// The present series in milliseconds (legacy rows contribute 0 so
/// panel lengths stay aligned with the other series).
#[must_use]
pub fn present_series(rows: &[PacingRow]) -> Vec<f64> {
    rows.iter()
        .map(|r| r.present_us.unwrap_or(0) as f64 / 1000.0)
        .collect()
}

/// Append newly-seen rows to `existing` from a refreshed CSV read
/// (the streaming-feed contract: the dashboard polls the pacing file
/// periodically; rows with a frame ordinal greater than the last
/// known frame are appended, repeats and rewinds are skipped).
/// Deterministic.
pub fn append_new_rows(existing: &mut Vec<PacingRow>, csv_text: &str) {
    let mut last_frame = existing.last().map(|r| r.frame);
    for row in read_pacing_csv(csv_text) {
        if let Some(prev) = last_frame
            && row.frame <= prev
        {
            continue;
        }
        last_frame = Some(row.frame);
        existing.push(row);
    }
}

/// One estate text feed (session 4): a named file whose lines render
/// as a dashboard panel. A missing file is an empty feed, never an
/// error - the dashboard shows what exists.
#[derive(Debug, Clone, Default)]
pub struct TextFeed {
    /// Panel heading shown above the feed's lines.
    pub name: String,
    /// The file polled for this feed (None = the feed has no source
    /// configured on this host).
    pub path: Option<std::path::PathBuf>,
    /// The last read lines.
    pub lines: Vec<String>,
}

impl TextFeed {
    /// A feed reading `path` under `name`.
    #[must_use]
    pub fn new(name: &str, path: Option<std::path::PathBuf>) -> Self {
        Self {
            name: name.to_string(),
            path,
            lines: Vec::new(),
        }
    }

    /// Re-read the feed from disk. Missing or unreadable files leave
    /// the feed empty (deterministic: no stale lines survive a
    /// vanished file). Returns true when the line set changed.
    pub fn poll(&mut self) -> bool {
        let next: Vec<String> = self
            .path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|t| t.lines().map(str::to_string).collect())
            .unwrap_or_default();
        if next == self.lines {
            return false;
        }
        self.lines = next;
        true
    }
}

/// Compose feeds into display lines: an ASCII heading per feed, up to
/// `per_feed` content lines each, and `(no data)` for an empty feed.
/// The result is bounded so the overlay never overflows the frame.
#[must_use]
pub fn display_lines(feeds: &[TextFeed], per_feed: usize) -> Vec<String> {
    let mut out = Vec::new();
    for feed in feeds {
        out.push(format!("-- {} --", feed.name));
        if feed.lines.is_empty() {
            out.push("(no data)".to_string());
        } else {
            out.extend(feed.lines.iter().take(per_feed).cloned());
        }
    }
    out
}
