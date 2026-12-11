//! The quant workshop's live blotter (D-02 wiring): a deterministic
//! synthetic tick engine driving a [`VecModel`] through
//! change-gated `set_cell`. The feed is the streaming source; the
//! table renders it windowed; DashFrame skips paint+present on
//! unchanged frames.
//!
//! Determinism: the same constructor seed and tick count produce
//! the same cell contents, always.

use tape_kit::Rng;
use widget_kit::table::VecModel;

/// Columns of the blotter, in order.
pub const COLS: [&str; 4] = ["sym", "last", "chg", "vol"];

/// A streaming synthetic blotter over `n` instruments.
///
/// Round-robin ticks: tick `t` moves instrument `t % n` by a seeded
/// multiplicative walk step. The changed cells (last, chg, vol for
/// that instrument) flow into the model through `set_cell`, so the
/// change-detection contract gates every repaint.
pub struct BlotterFeed {
    model: VecModel,
    symbols: Vec<String>,
    prices: Vec<f64>,
    opens: Vec<f64>,
    volumes: Vec<f64>,
    vol: f64,
    ticks: u64,
    next: Rng,
}

impl BlotterFeed {
    /// A blotter over `symbols` with `base_price` for each, driven by
    /// `seed` at per-tick volatility `vol`.
    #[must_use]
    pub fn new(symbols: Vec<String>, seed: u64, base_price: f64, vol: f64) -> Self {
        let n = symbols.len();
        let rng = Rng::new(seed);
        let prices = vec![base_price; n.max(1)];
        let opens = prices.clone();
        let volumes = vec![0.0; n.max(1)];
        let rows: Vec<Vec<String>> = (0..n)
            .map(|i| {
                vec![
                    symbols.get(i).cloned().unwrap_or_default(),
                    format!("{:.2}", base_price),
                    "0.00".to_string(),
                    "0".to_string(),
                ]
            })
            .collect();
        Self {
            model: VecModel::new(COLS.iter().map(|c| (*c).to_string()).collect(), rows),
            symbols,
            prices,
            opens,
            volumes,
            vol,
            ticks: 0,
            next: rng,
        }
    }

    /// Advance one tick: exactly one instrument moves; the model's
    /// cells update through `set_cell`. Returns the number of cells
    /// that actually changed (3 per moving tick: last, chg, vol).
    pub fn tick(&mut self) -> usize {
        let n = self.symbols.len();
        if n == 0 {
            return 0;
        }
        let i = (self.ticks % n as u64) as usize;
        self.ticks += 1;
        let (Some(price_slot), Some(volume_slot), Some(open)) = (
            self.prices.get_mut(i),
            self.volumes.get_mut(i),
            self.opens.get(i),
        ) else {
            return 0;
        };
        let step = self.next.normal() * self.vol;
        *price_slot *= 1.0 + step;
        *volume_slot += 10.0 + self.next.unit() * 40.0;
        let last = format!("{:.2}", *price_slot);
        let chg = format!("{:.2}", *price_slot - *open);
        let vol = format!("{}", *volume_slot as u64);
        let mut moved = 0;
        if self.model.set_cell(i, 1, &last) {
            moved += 1;
        }
        if self.model.set_cell(i, 2, &chg) {
            moved += 1;
        }
        if self.model.set_cell(i, 3, &vol) {
            moved += 1;
        }
        moved
    }

    /// Advance `k` ticks.
    pub fn tick_n(&mut self, k: usize) -> usize {
        let mut moved = 0;
        for _ in 0..k {
            moved += self.tick();
        }
        moved
    }

    /// The model backing the blotter.
    #[must_use]
    pub const fn model(&self) -> &VecModel {
        &self.model
    }

    /// Ticks advanced so far.
    #[must_use]
    pub const fn ticks(&self) -> u64 {
        self.ticks
    }

    /// The symbol list.
    #[must_use]
    pub fn symbols(&self) -> &[String] {
        &self.symbols
    }
}
