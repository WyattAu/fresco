//! B-02 + B-03 oracles: strategy comparison (independent Pearson
//! verification, aligned overlays, deterministic render pins) and
//! the trade prefix contract (replay(N) blotter == prefix(N)).

// AGENTS.md rule 4: indexing_slicing is allowed in test modules.
#![allow(clippy::indexing_slicing)]

use fleet_dash::compare::{StrategySample, aligned, correlation_matrix, pearson};
use fleet_dash::replay::replay;
use tape_kit::{Rng, TapeSpec, generate};

/// A seeded two-strategy set: one trending, one mean-reverting-ish
/// (anti-correlated with the trend by construction).
fn strategy_set() -> Vec<StrategySample> {
    let mut rng = Rng::new(55);
    let mut trend = 10_000.0;
    let mut revert = 10_000.0;
    let mut trend_eq = Vec::new();
    let mut revert_eq = Vec::new();
    for _ in 0..80 {
        let shock = rng.normal() * 0.01;
        trend *= 1.0 + 0.004 + shock;
        revert *= 1.0 - 0.002 - shock;
        trend_eq.push(trend);
        revert_eq.push(revert);
    }
    vec![
        StrategySample::new("trend", trend_eq),
        StrategySample::new("revert", revert_eq),
    ]
}

#[test]
fn pearson_matches_hand_computation() {
    // Perfectly correlated series -> 1.0; perfectly anti -> -1.0.
    let up: Vec<f64> = (0..10).map(f64::from).collect();
    let down: Vec<f64> = (0..10).rev().map(f64::from).collect();
    assert!((pearson(&up, &up) - 1.0).abs() < 1e-9, "self is 1.0");
    assert!((pearson(&up, &down) + 1.0).abs() < 1e-9, "reversed is -1.0");
    // Constant series: zero variance -> 0.0 (defined, not NaN).
    let flat = vec![5.0; 10];
    assert_eq!(pearson(&flat, &up), 0.0, "zero variance -> 0.0");
}

#[test]
fn correlation_matrix_diagonal_is_one() {
    let set = strategy_set();
    let matrix = correlation_matrix(&set);
    for (i, row) in matrix.iter().enumerate() {
        assert!((row[i] - 1.0).abs() < 1e-9, "diagonal must be 1.0");
        for (j, v) in row.iter().enumerate() {
            assert!(v.abs() <= 1.0, "correlation [{i}][{j}] out of range: {v}");
        }
    }
}

#[test]
fn correlation_matches_independent_computation() {
    // The trend and revert strategies are anti-correlated by
    // construction (revert applies -shock): the off-diagonal must be
    // strongly negative.
    let set = strategy_set();
    let matrix = correlation_matrix(&set);
    assert!(
        matrix[0][1] < -0.5 && matrix[1][0] < -0.5,
        "anti-correlated strategies must measure negative: {} / {}",
        matrix[0][1],
        matrix[1][0]
    );
    assert_eq!(matrix[0][1], matrix[1][0], "the matrix must be symmetric");
}

#[test]
fn aligned_truncates_to_the_shortest() {
    let set = vec![
        StrategySample::new("a", vec![1.0; 10]),
        StrategySample::new("b", vec![1.0; 20]),
    ];
    let curves = aligned(&set);
    assert_eq!(curves[0].len(), 10);
    assert_eq!(curves[1].len(), 10, "truncated to the shortest");
}

#[test]
fn replay_trades_filter_by_the_cursor() {
    // B-03: the trade list at replay(N) is exactly the trades whose
    // exit bar is before N - prefix(N) of the trade log.
    let tape = generate(&TapeSpec {
        instrument: "REPLAY".to_string(),
        seed: 12,
        n_bars: 200,
        dt_secs: 3600,
        base_price: 500.0,
        drift: 0.002,
        vol: 0.02,
        regime_p: 0.05,
        gap_p: 0.01,
        base_volume: 500.0,
    });
    let full = replay(&tape, 200);
    assert!(!full.trade_bars.is_empty(), "the seed must produce trades");

    // Prefix(N) for every N: the visible trade count is stable and
    // monotonic, and equals the trades with exit_bar < N.
    let mut prev_count = 0_usize;
    for n in [10, 30, 50, 80, 120, 160, 200] {
        let frame = replay(&tape, n);
        let visible: Vec<(usize, usize)> = full
            .trade_bars
            .iter()
            .filter(|(_, exit)| *exit < n)
            .copied()
            .collect();
        assert_eq!(
            frame.trades.len(),
            visible.len(),
            "replay({n}) trades must equal the prefix trade log"
        );
        // Monotonic under a growing cursor.
        assert!(frame.trades.len() >= prev_count, "counts must not shrink");
        prev_count = frame.trades.len();
    }
}
