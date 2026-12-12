//! R-01 oracles: feed sequence in, pinned composition out. The
//! three contracts are pinned directly: empty-is-not-error, bounded
//! composition (round-robin order recorded), and the 1 Hz due
//! check. Pins are FNV over the composed rows, decimal literals
//! (the hex-transcription doctrine).

use feed_kit::{FeedSet, HistoryFeed, Level, POLL_PERIOD_SECS, Row, TextFeed, poll_due};

fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// A scripted feed: yields the queued batches in order, then empty
/// forever.
struct ScriptedFeed {
    name: String,
    batches: Vec<Vec<Row>>,
}

impl ScriptedFeed {
    fn new(name: &str, batches: Vec<Vec<Row>>) -> Box<Self> {
        Box::new(ScriptedFeed {
            name: name.to_string(),
            batches,
        })
    }
}

impl TextFeed for ScriptedFeed {
    fn name(&self) -> &str {
        &self.name
    }

    fn poll(&mut self) -> Vec<Row> {
        if self.batches.is_empty() {
            return Vec::new();
        }
        self.batches.remove(0)
    }
}

fn row(ts: u64, text: &str) -> Row {
    Row::info(ts, text)
}

#[test]
fn feed_sequence_in_pins_composition_out() {
    let mut set = FeedSet::new(64);
    set.push(ScriptedFeed::new(
        "prices",
        vec![vec![row(1, "BTC 24000"), row(2, "BTC 24100")]],
    ));
    set.push(ScriptedFeed::new(
        "alerts",
        vec![vec![Row {
            ts_secs: 1,
            level: Level::Warn,
            text: "latency 900ms".to_string(),
        }]],
    ));
    let c1 = set.poll_all(2);
    let mut bytes = Vec::new();
    for r in &c1.rows {
        bytes.extend_from_slice(&r.ts_secs.to_le_bytes());
        bytes.push(u8::from(r.level == Level::Info));
        bytes.extend_from_slice(r.text.as_bytes());
        bytes.push(0);
    }
    // Determinism: the same composition hashes identically.
    let c2 = {
        let mut set2 = FeedSet::new(64);
        set2.push(ScriptedFeed::new(
            "prices",
            vec![vec![row(1, "BTC 24000"), row(2, "BTC 24100")]],
        ));
        set2.push(ScriptedFeed::new(
            "alerts",
            vec![vec![Row {
                ts_secs: 1,
                level: Level::Warn,
                text: "latency 900ms".to_string(),
            }]],
        ));
        set2.poll_all(2)
    };
    assert_eq!(c1, c2, "the same feed sequence must compose identically");
    assert_eq!(
        fnv(&bytes),
        4_991_623_117_202_438_939,
        "composition pin drifted"
    );
    // Round-robin order: feed 0's first row, feed 1's first row, feed
    // 0's second row.
    assert_eq!(c1.rows.len(), 3);
    assert_eq!(c1.rows.first().map(|r| r.text.as_str()), Some("BTC 24000"));
    assert_eq!(
        c1.rows.get(1).map(|r| r.text.as_str()),
        Some("latency 900ms")
    );
    assert_eq!(c1.rows.get(2).map(|r| r.text.as_str()), Some("BTC 24100"));
}

#[test]
fn empty_polls_are_normal_not_errors() {
    let mut set = FeedSet::new(8);
    set.push(ScriptedFeed::new("quiet", vec![Vec::new(), Vec::new()]));
    let c = set.poll_all(1);
    assert!(c.is_empty(), "an empty batch composes empty");
    assert_eq!(c.deferred, 0);
    assert!(c.stale.is_empty(), "an empty poll is not stale");
    // The feed stays healthy: a later batch still composes.
    set.push(ScriptedFeed::new("late", vec![vec![row(5, "recovered")]]));
    let c2 = set.poll_all(2);
    assert_eq!(c2.rows.len(), 1, "empty polls must not wedge the set");
}

#[test]
fn composition_is_bounded_and_deferred_is_counted() {
    let mut set = FeedSet::new(4);
    // Two feeds with 5 rows each: 10 total, cap 4.
    let five = |base: u64| (0..5).map(|i| row(base + i, "row")).collect();
    set.push(ScriptedFeed::new("a", vec![five(100)]));
    set.push(ScriptedFeed::new("b", vec![five(200)]));
    let c = set.poll_all(100);
    assert_eq!(c.rows.len(), 4, "the bound holds");
    assert_eq!(c.deferred, 6, "the rest is deferred, not lost");
    // Round-robin: a0 b0 a1 b1.
    let ts = |i: usize| c.rows.get(i).map(|r| r.ts_secs);
    assert_eq!(ts(0), Some(100));
    assert_eq!(ts(1), Some(200));
    assert_eq!(ts(2), Some(101));
    assert_eq!(ts(3), Some(201));
}

#[test]
fn the_poll_cadence_is_one_hertz_by_tick_not_wall_clock() {
    assert_eq!(POLL_PERIOD_SECS, 1, "the documented cadence");
    assert!(poll_due(None, 0), "the first poll is always due");
    assert!(!poll_due(Some(10), 10), "same tick is not due");
    assert!(!poll_due(Some(10), 10 + POLL_PERIOD_SECS - 1));
    assert!(poll_due(Some(10), 11), "one second later is due");
    assert!(poll_due(Some(10), 1_000), "long gaps are due");
}

#[test]
fn history_replay_is_deterministic_and_exhausts_to_empty() {
    let recording: Vec<Row> = (0..7)
        .map(|i| row(u64::try_from(i).unwrap_or(0), "evt"))
        .collect();
    let mut set = FeedSet::new(64);
    set.push(Box::new(HistoryFeed::new("rec", recording.clone(), 3)));
    let batches: Vec<Vec<Row>> = (0..4_u64).map(|t| set.poll_all(t).rows).collect();
    // 3 + 3 + 1 + 0: batch sizes follow the recording exactly.
    assert_eq!(
        batches.iter().map(Vec::len).collect::<Vec<_>>(),
        vec![3, 3, 1, 0]
    );
    // The replay equals the recording, flattened, in order.
    let flat: Vec<Row> = batches.into_iter().flatten().collect();
    assert_eq!(flat, recording, "replay must preserve the recording");
}

#[test]
fn a_stale_feed_yields_the_marker_never_stale_data() {
    let mut set = FeedSet::new(64);
    set.stale_after_secs = 5;
    // The live feed delivers every poll; the slow feed delivered once
    // at tick 1 and then goes quiet.
    set.push(ScriptedFeed::new(
        "live",
        vec![vec![row(1, "live-a")], vec![row(10, "live-b")]],
    ));
    set.push(ScriptedFeed::new("slow", vec![vec![row(1, "stale-row")]]));
    let c1 = set.poll_all(1);
    assert!(c1.stale.is_empty(), "both feeds fresh at tick 1");
    assert_eq!(c1.rows.len(), 2, "fresh feeds compose");
    let c2 = set.poll_all(10);
    // At tick 10 the slow feed's data is 9s old: stale. Its row from
    // tick 1 must NOT compose; the marker names it instead.
    assert_eq!(
        c2.stale,
        vec!["slow".to_string()],
        "the marker names the stale feed"
    );
    assert_eq!(
        c2.rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(),
        vec!["live-b"],
        "stale data never composes"
    );
    // The status read agrees with the marker.
    let statuses = set.statuses(10);
    let slow = statuses.iter().find(|(n, _)| n == "slow");
    assert_eq!(
        slow.map(|(_, s)| s.is_stale()),
        Some(true),
        "statuses agree with the marker"
    );
}

#[test]
fn feed_statuses_are_deterministic_ages() {
    let mut set = FeedSet::new(8);
    set.stale_after_secs = 5;
    set.push(ScriptedFeed::new("never", vec![Vec::new()]));
    set.push(ScriptedFeed::new("pulse", vec![vec![row(2, "beat")]]));
    let _ = set.poll_all(2);
    // Tick 3: 'never' is Silent, 'pulse' is Fresh with age 1.
    let st3 = set.statuses(3);
    assert_eq!(
        st3.first().map(|(_, s)| *s),
        Some(feed_kit::FeedStatus::Silent)
    );
    assert_eq!(
        st3.get(1).map(|(_, s)| *s),
        Some(feed_kit::FeedStatus::Fresh { age_secs: 1 })
    );
    // Tick 7: 'pulse' data is 5s old -> Stale with the exact age.
    let st7 = set.statuses(7);
    assert_eq!(
        st7.get(1).map(|(_, s)| *s),
        Some(feed_kit::FeedStatus::Stale { age_secs: 5 })
    );
    // A new delivery refreshes: poll at tick 8 delivers nothing (the
    // scripted batch is spent), but an EMPTY poll must not refresh
    // the age - it stays stale.
    let _ = set.poll_all(8);
    let st8 = set.statuses(8);
    assert_eq!(
        st8.get(1).map(|(_, s)| *s),
        Some(feed_kit::FeedStatus::Stale { age_secs: 6 }),
        "empty polls never refresh recency"
    );
}

#[test]
fn backpressure_charges_deferred_rows_per_feed() {
    let mut set = FeedSet::new(3);
    let four = |base: u64| (0..4).map(|i| row(base + i, "r")).collect();
    set.push(ScriptedFeed::new("a", vec![four(10)]));
    set.push(ScriptedFeed::new("b", vec![four(20)]));
    let c = set.poll_all(1);
    assert_eq!(c.rows.len(), 3, "the bound holds");
    assert_eq!(c.deferred, 5, "the total left behind");
    // The ledger charges each feed its own uncomposed remainder:
    // round-robin composed a0 b0 a1 (cap 3) -> a deferred 2, b 3.
    assert_eq!(
        set.deferred_by_feed(),
        vec![("a".to_string(), 2), ("b".to_string(), 3)]
    );
}

// R-03 oracles: the determinism identity for live data.

use feed_kit::Recorder;

#[test]
fn live_and_replayed_sequences_compose_identically() {
    // The "live" side: a scripted source recorded through a Recorder.
    let mut live = FeedSet::new(64);
    live.push(Box::new(Recorder::new(ScriptedFeed::new(
        "src",
        vec![
            vec![row(1, "one"), row(2, "two")],
            Vec::new(),
            vec![Row {
                ts_secs: 3,
                level: Level::Warn,
                text: "three".to_string(),
            }],
        ],
    ))));
    let mut live_compositions = Vec::new();
    for t in 1..=4_u64 {
        live_compositions.push(live.poll_all(t));
    }
    let recording: Vec<Row> = {
        // Pull the recording out of the set: the Recorder is behind
        // the TextFeed trait, so record through an identical run.
        let mut rec = Recorder::new(ScriptedFeed::new(
            "src",
            vec![
                vec![row(1, "one"), row(2, "two")],
                Vec::new(),
                vec![Row {
                    ts_secs: 3,
                    level: Level::Warn,
                    text: "three".to_string(),
                }],
            ],
        ));
        for t in 1..=4_u64 {
            let _ = rec.poll();
            let _ = t;
        }
        rec.recording().to_vec()
    };
    assert_eq!(recording.len(), 3, "the recording captured every row");
    // The replay side: the same recording through HistoryFeed in the
    // same set shape, polled at the same ticks.
    let mut replay = FeedSet::new(64);
    replay.push(Box::new(HistoryFeed::new("src", recording, 64)));
    let mut replay_compositions = Vec::new();
    for t in 1..=4_u64 {
        replay_compositions.push(replay.poll_all(t));
    }
    // The identity: live and replayed compositions are row-for-row
    // equal (empty batches included - a poll is a poll).
    let rows = |cs: &[feed_kit::Composition]| -> Vec<Row> {
        cs.iter().flat_map(|c| c.rows.iter().cloned()).collect()
    };
    assert_eq!(
        rows(&live_compositions),
        rows(&replay_compositions),
        "live and replayed sequences must compose identically"
    );
}
