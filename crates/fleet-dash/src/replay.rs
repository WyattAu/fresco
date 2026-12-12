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
    sma_with(closes, i, SMA_LEN)
}

/// The simple moving average of the last `len` closes ending at
/// index `i` (inclusive). `None` before enough history or when
/// `len` is zero.
#[must_use]
pub fn sma_with(closes: &[f64], i: usize, len: usize) -> Option<f64> {
    if len == 0 || i + 1 < len {
        return None;
    }
    let start = i + 1 - len;
    let slice = closes.get(start..=i)?;
    let sum: f64 = slice.iter().sum();
    Some(sum / len as f64)
}

/// Replay the first `n` bars of `tape` through the strategy. Pure:
/// the same tape and `n` produce the same frame, always.
#[must_use]
pub fn replay(tape: &Tape, n: usize) -> ReplayFrame {
    replay_with(tape, n, SMA_LEN)
}

/// Replay the first `n` bars through the SMA strategy with a
/// custom lookback (the B-02 comparison set drives this). Pure:
/// the same tape, `n`, and lookback produce the same frame.
#[must_use]
pub fn replay_with(tape: &Tape, n: usize, lookback: usize) -> ReplayFrame {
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
        if let Some(avg) = sma_with(&closes, i, lookback) {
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

/// One named strategy curve in the B-02 comparison set.
#[derive(Debug, Clone, PartialEq)]
pub struct StrategyCurve {
    /// The strategy name (the overlay legend key, `sma<lookback>`).
    pub name: String,
    /// The full strategy frame (equity per bar is the curve).
    pub frame: ReplayFrame,
}

/// The lookbacks of the comparison set: fast, canonical, slow.
pub const LOOKBACKS: [usize; 3] = [10, 20, 50];

/// The B-02 comparison set: the same SMA-crossover strategy at three
/// deterministic lookbacks, replayed over the same prefix. Pure: the
/// same tape and `n` produce the same set, always.
#[must_use]
pub fn replay_set(tape: &Tape, n: usize) -> Vec<StrategyCurve> {
    LOOKBACKS
        .iter()
        .map(|&lb| StrategyCurve {
            name: format!("sma{lb}"),
            frame: replay_with(tape, n, lb),
        })
        .collect()
}

/// Q-05: draw the close-price polyline with trade markers and the
/// replay cursor. Entries render as green up-triangles at the entry
/// bar, exits as red down-triangles at the exit bar, and the cursor
/// as a vertical line - all deterministic geometry (same inputs,
/// same pixels).
///
/// `trade_bars` are the (entry, exit) bar indices from a
/// [`ReplayFrame`] (`trade_bars` field); `cursor` clamps to the bar
/// count.
#[allow(clippy::too_many_arguments)]
pub fn draw_price_with_trades(
    fx: &mut fresco_charts::ChartFx,
    rect: paint_kit::Rect,
    closes: &[f64],
    trade_bars: &[(usize, usize)],
    cursor: usize,
) {
    let n = closes.len();
    if n < 2 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for c in closes {
        lo = lo.min(*c);
        hi = hi.max(*c);
    }
    let span = (hi - lo).abs().max(f64::EPSILON) * 1.08;
    let mid = (hi + lo) * 0.5;
    let y_lo = mid - span * 0.5;
    let step = rect.width() / (n - 1) as f64;
    let x_of = |i: usize| rect.x0 + step * i as f64;
    let y_of = |v: f64| rect.y1 - ((v - y_lo) / span) * rect.height();

    // The close-price polyline.
    let mut line = paint_kit::Path::new();
    for (i, c) in closes.iter().enumerate() {
        let p = paint_kit::Vec2::new(x_of(i), y_of(*c));
        if i == 0 {
            line.move_to(p);
        } else {
            line.line_to(p);
        }
    }
    fx.painter.fill_path(
        fx.surface,
        &line,
        paint_kit::Affine::IDENTITY,
        paint_kit::FillRule::NonZero,
        &Paint::from(Solid::new([140, 170, 220, 255])),
    );
    // Trade markers: entry = green up-triangle, exit = red
    // down-triangle, both centered at the bar's close.
    let marker =
        |fx: &mut fresco_charts::ChartFx, cx: f64, cy: f64, s: f64, color: [u8; 4], up: bool| {
            let mut tri = paint_kit::Path::new();
            let (a, b, c) = if up {
                (
                    paint_kit::Vec2::new(cx, cy - s * 0.5),
                    paint_kit::Vec2::new(cx - s * 0.5, cy + s * 0.5),
                    paint_kit::Vec2::new(cx + s * 0.5, cy + s * 0.5),
                )
            } else {
                (
                    paint_kit::Vec2::new(cx, cy + s * 0.5),
                    paint_kit::Vec2::new(cx - s * 0.5, cy - s * 0.5),
                    paint_kit::Vec2::new(cx + s * 0.5, cy - s * 0.5),
                )
            };
            tri.move_to(a);
            tri.line_to(b);
            tri.line_to(c);
            tri.close();
            fx.painter.fill_path(
                fx.surface,
                &tri,
                paint_kit::Affine::IDENTITY,
                paint_kit::FillRule::NonZero,
                &Paint::from(Solid::new(color)),
            );
        };
    let s = rect.height() * 0.06;
    for (entry, exit) in trade_bars {
        if let (Some(c_entry), Some(c_exit)) = (closes.get(*entry), closes.get(*exit)) {
            marker(
                fx,
                x_of(*entry),
                y_of(*c_entry),
                s,
                [80, 200, 120, 255],
                true,
            );
            marker(fx, x_of(*exit), y_of(*c_exit), s, [220, 80, 80, 255], false);
        }
    }

    // The replay cursor: a vertical line at the scrub position.
    let cursor_x = rect.x0 + step * cursor.min(n.saturating_sub(1)) as f64;
    fx.painter.fill_rect(
        fx.surface,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::new(cursor_x, rect.y0),
            paint_kit::Vec2::new(1.5, rect.height()),
        ),
        &Paint::from(Solid::new([220, 200, 90, 255])),
    );
}

use paint_kit::{Paint, Solid};
