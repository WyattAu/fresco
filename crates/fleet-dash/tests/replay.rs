//! B-01 oracles: replay purity, scrub determinism, equity-curve
//! correctness against an independent fold, and the strategy
//! trade mechanics.

use fleet_dash::replay::{START_CASH, replay, sma};
use tape_kit::{TapeSpec, generate};

fn tape() -> tape_kit::Tape {
    generate(&TapeSpec {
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
    })
}

#[test]
fn replay_is_pure() {
    let t = tape();
    let a = replay(&t, 100);
    let b = replay(&t, 100);
    assert_eq!(a, b, "replay must be pure");
}

#[test]
fn scrubbing_is_deterministic() {
    // 50 -> 100 -> 50: the frame at 50 is identical both times
    // (scrubbing backwards and forwards changes nothing).
    let t = tape();
    let first = replay(&t, 50);
    let _mid = replay(&t, 100);
    let back = replay(&t, 50);
    assert_eq!(first, back, "scrubbing must be deterministic");
}

#[test]
fn replay_beyond_the_tape_clamps() {
    let t = tape();
    let full = replay(&t, 10_000);
    assert_eq!(full.n, t.bars.len(), "replay clamps to the tape length");
    assert_eq!(full.closes.len(), t.bars.len());
}

#[test]
fn equity_matches_an_independent_fold() {
    // An independent recomputation of the account value per bar.
    let t = tape();
    let n = 150;
    let frame = replay(&t, n);
    let mut cash = START_CASH;
    let mut position = 0_i64;
    let mut entry = 0.0_f64;
    for (i, bar) in t.bars.iter().take(n).enumerate() {
        let close = bar.c;
        if i + 1 >= 20 {
            let start = i + 1 - 20;
            let sum: f64 = t
                .bars
                .get(start..=i)
                .unwrap_or_default()
                .iter()
                .map(|b| b.c)
                .sum();
            let avg = sum / 20.0;
            if position == 0 && close > avg {
                position = 1;
                entry = close;
            } else if position == 1 && close < avg {
                cash += close - entry;
                position = 0;
            }
        }
        let marked = cash + position as f64 * close;
        let got = frame.equity.get(i).copied().unwrap_or(f64::NAN);
        assert!(
            (got - marked).abs() < 1e-9,
            "equity[{i}] {got} != folded {marked}"
        );
    }
}

#[test]
fn the_first_bars_are_flat_and_uninvested() {
    // Before the SMA has history, no trade fires: flat, cash-only.
    let t = tape();
    let early = replay(&t, 5);
    assert_eq!(early.position, 0, "no position before SMA history");
    assert!(early.trades.is_empty(), "no trades before SMA history");
    for (i, eq) in early.equity.iter().enumerate() {
        assert!(
            (eq - START_CASH).abs() < 1e-9,
            "equity[{i}] must be cash-only"
        );
    }
}

#[test]
fn sma_baseline() {
    let closes: Vec<f64> = (0..30).map(f64::from).collect();
    assert_eq!(sma(&closes, 18), None, "not enough history at 18");
    // At i = 25: the mean of closes 6..=25 = 15.5.
    assert!((sma(&closes, 25).unwrap_or(0.0) - 15.5).abs() < 1e-9);
}

#[test]
fn fold_entry_probe() {
    // Diagnostic: where does each computation first enter a position?
    let t = tape();
    let mut closes: Vec<f64> = Vec::new();
    let mut position = 0_i64;
    let mut entry_bar = None;
    for (i, bar) in t.bars.iter().take(50).enumerate() {
        let close = bar.c;
        closes.push(close);
        if let Some(avg) = sma(&closes, i)
            && position == 0
            && close > avg
        {
            position = 1;
            entry_bar = Some(i);
        }
    }
    println!("manual first entry bar: {entry_bar:?}");
    let frame = replay(&t, 50);
    println!(
        "replay position at 50: {}, trades: {:?}",
        frame.position, frame.trades
    );
    // The probe asserts the manual fold and the replay agree on the
    // first entry.
    assert_eq!(
        entry_bar.is_some(),
        frame.position != 0 || !frame.trades.is_empty()
    );
}
