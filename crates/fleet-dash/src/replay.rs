//! B-01: the backtest replay. A deterministic SMA-crossover strategy
//! over a tape-kit tape, with state at bar N as a pure function of
//! the tape prefix - scrubbing is deterministic by construction.
//!
//! The strategy: hold long one unit while the close is above the
//! 20-bar SMA, flat while below. Equity per bar is cash plus the
//! marked position. Nothing here is time-based: the same prefix
//! always produces the same [`ReplayFrame`].

use tape_kit::Tape;

/// The SMA lookback.
pub const SMA_LEN: usize = 20;
/// Starting cash.
pub const START_CASH: f64 = 10_000.0;

/// State at replay position `n` (the first `n` bars).
#[derive(Debug, Clone, PartialEq)]
pub struct ReplayFrame {
    /// Bars consumed.
    pub n: usize,
    /// Prefix closes (one per consumed bar).
    pub closes: Vec<f64>,
    /// Mark-to-market account value per bar (same length as closes).
    pub equity: Vec<f64>,
    /// Current position: 1 long, 0 flat.
    pub position: i64,
    /// The last close (0.0 when empty).
    pub last_close: f64,
    /// Realized PnL from closed trades.
    pub realized: f64,
    /// The trade log: (entry close, exit close) per round trip.
    pub trades: Vec<(f64, f64)>,
    /// Trade bar indices: (entry bar, exit bar) per round trip,
    /// aligned with `trades`.
    pub trade_bars: Vec<(usize, usize)>,
}

impl ReplayFrame {
    /// Total return over the start cash (fraction).
    #[must_use]
    pub fn total_return(&self) -> f64 {
        (self.equity.last().copied().unwrap_or(START_CASH) - START_CASH) / START_CASH
    }
}

/// The simple moving average of the last `SMA_LEN` closes ending at
/// index `i` (inclusive). `None` before enough history.
#[must_use]
pub fn sma(closes: &[f64], i: usize) -> Option<f64> {
    if i + 1 < SMA_LEN {
        return None;
    }
    let start = i + 1 - SMA_LEN;
    let slice = closes.get(start..=i)?;
    let sum: f64 = slice.iter().sum();
    Some(sum / SMA_LEN as f64)
}

/// Replay the first `n` bars of `tape` through the strategy. Pure:
/// the same tape and `n` produce the same frame, always.
#[must_use]
pub fn replay(tape: &Tape, n: usize) -> ReplayFrame {
    let n = n.min(tape.bars.len());
    let mut closes = Vec::with_capacity(n);
    let mut equity = Vec::with_capacity(n);
    let mut cash = START_CASH;
    let mut position = 0_i64;
    let mut entry = 0.0_f64;
    let mut entry_bar = 0_usize;
    let mut realized = 0.0_f64;
    let mut trades = Vec::new();
    let mut trade_bars = Vec::new();
    let mut last_close = 0.0_f64;
    for (i, bar) in tape.bars.iter().take(n).enumerate() {
        closes.push(bar.c);
        last_close = bar.c;
        // Trade on the SMA cross at the bar's close.
        if let Some(avg) = sma(&closes, i) {
            if position == 0 && bar.c > avg {
                position = 1;
                entry = bar.c;
                entry_bar = i;
            } else if position == 1 && bar.c < avg {
                // Credit the realized PnL into cash: the equity curve
                // is cash plus the marked position, so closed results
                // MUST land in cash (the fold oracle caught the
                // original omission - equity disagreed with the trade
                // log).
                cash += bar.c - entry;
                realized += bar.c - entry;
                trades.push((entry, bar.c));
                trade_bars.push((entry_bar, i));
                position = 0;
            }
        }
        let marked = cash + position as f64 * bar.c;
        equity.push(marked);
    }
    // An open position marks to the last close.
    let _ = entry;
    ReplayFrame {
        n,
        closes,
        equity,
        position,
        last_close,
        realized,
        trades,
        trade_bars,
    }
}
