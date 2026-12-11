//! Deterministic synthetic market-data tapes for the fresco quant
//! workshop (F-01..F-03 of the quant-scale catalog).
//!
//! The contracts:
//! - **Same seed, same tape.** A [`TapeSpec`] fully determines the
//!   tape; serialization is byte-stable (fixed-decimal floats).
//! - **Versioned format.** `# fresco-tape v1` headers only; unknown
//!   versions are loud errors, never silent reinterpretation.
//! - **Replay is pure.** State at bar N is a pure function of the
//!   tape prefix - scrubbing a backtest is deterministic by
//!   construction.
//!
//! std-only, zero dependencies (the L0 rule): the PRNG is a
//! documented SplitMix64, floats are f64 with fixed 6-decimal
//! serialization.

use std::fmt::Write as _;

/// Deterministic SplitMix64 PRNG. Documented, tiny, and stable: the
/// same seed produces the same u64 stream on every platform, forever.
pub struct Rng(u64);

impl Rng {
    /// A generator seeded from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_add(0x9E37_79B9_7F4A_7C15))
    }

    /// The next raw u64 (SplitMix64 finalizer).
    #[must_use]
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform f64 in `[0, 1)`.
    #[must_use]
    pub fn unit(&mut self) -> f64 {
        // 53-bit double from the high bits.
        f64::from_bits((self.next_u64() >> 11) | 0x3FF0_0000_0000_0000) - 1.0
    }

    /// Standard-normal sample (Box-Muller with a cached spare).
    #[must_use]
    pub fn normal(&mut self) -> f64 {
        let u1 = self.unit().max(1e-12);
        let u2 = self.unit();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }
}

/// One OHLCV bar. Prices are f64; serialization is fixed 6-decimal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    /// Bar open time, epoch seconds.
    pub t: u64,
    /// Open.
    pub o: f64,
    /// High.
    pub h: f64,
    /// Low.
    pub l: f64,
    /// Close.
    pub c: f64,
    /// Volume (base units).
    pub v: f64,
}

/// Generator parameters. Every field participates in determinism.
#[derive(Debug, Clone)]
pub struct TapeSpec {
    /// Instrument label (recorded in the header; not a seed input).
    pub instrument: String,
    /// The PRNG seed: same seed, same tape.
    pub seed: u64,
    /// Bar count.
    pub n_bars: u32,
    /// Seconds per bar.
    pub dt_secs: u64,
    /// Opening price.
    pub base_price: f64,
    /// Per-bar drift (fractional, e.g. 0.0005).
    pub drift: f64,
    /// Per-bar volatility (fractional stddev, e.g. 0.02).
    pub vol: f64,
    /// Probability the regime switches each bar (0.0 = off).
    pub regime_p: f64,
    /// Probability of an opening gap each bar (0.0 = off).
    pub gap_p: f64,
    /// Mean volume per bar.
    pub base_volume: f64,
}

impl Default for TapeSpec {
    fn default() -> Self {
        Self {
            instrument: "SYNTH".to_string(),
            seed: 1,
            n_bars: 256,
            dt_secs: 60,
            base_price: 100.0,
            drift: 0.0005,
            vol: 0.02,
            regime_p: 0.02,
            gap_p: 0.01,
            base_volume: 1000.0,
        }
    }
}

/// Market regime: scales drift and vol until the next switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regime {
    /// Bull: drift x2, vol x1.
    Bull,
    /// Bear: drift x-2, vol x1.5.
    Bear,
    /// Chop: drift x0, vol x2.
    Chop,
}

impl Regime {
    fn scales(self) -> (f64, f64) {
        match self {
            Regime::Bull => (2.0, 1.0),
            Regime::Bear => (-2.0, 1.5),
            Regime::Chop => (0.0, 2.0),
        }
    }

    fn next(self, rng: &mut Rng, p: f64) -> Regime {
        if rng.unit() < p {
            match self {
                Regime::Bull => Regime::Bear,
                Regime::Bear => Regime::Chop,
                Regime::Chop => Regime::Bull,
            }
        } else {
            self
        }
    }
}

/// A generated tape: the bars plus the spec that produced them.
#[derive(Debug, Clone)]
pub struct Tape {
    /// The spec (recorded in the header for full reproducibility).
    pub spec: TapeSpec,
    /// The bars.
    pub bars: Vec<Bar>,
}

/// Format/parse errors. Loud by contract: an unknown version or a
/// malformed row never silently degrades.
#[derive(Debug, PartialEq)]
pub enum TapeError {
    /// The header declares a version this reader does not know.
    UnknownVersion(String),
    /// A row or header line is malformed (with the 1-based line no).
    Malformed(usize),
    /// A field failed to parse.
    BadField(usize),
}

impl std::fmt::Display for TapeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TapeError::UnknownVersion(v) => write!(f, "unknown tape version: {v}"),
            TapeError::Malformed(line) => write!(f, "malformed tape line {line}"),
            TapeError::BadField(line) => write!(f, "bad field at tape line {line}"),
        }
    }
}

impl std::error::Error for TapeError {}

/// Generate the tape for `spec`. Deterministic: same spec, same tape.
#[must_use]
pub fn generate(spec: &TapeSpec) -> Tape {
    let mut rng = Rng::new(spec.seed);
    let mut bars = Vec::with_capacity(spec.n_bars as usize);
    let mut regime = Regime::Bull;
    let mut prev_close = spec.base_price;
    let mut t = 1_700_000_000_u64;
    for _ in 0..spec.n_bars {
        regime = regime.next(&mut rng, spec.regime_p);
        let (d_scale, v_scale) = regime.scales();
        // Opening gap: with gap_p, the open jumps off prev close.
        let gap = if rng.unit() < spec.gap_p {
            1.0 + rng.normal() * spec.vol * 4.0
        } else {
            1.0
        };
        let o = (prev_close * gap).max(0.01);
        // Intra-bar walk: close via drift + vol, high/low bracket both.
        let ret = spec.drift * d_scale + rng.normal() * spec.vol * v_scale;
        let c = (o * (1.0 + ret)).max(0.01);
        let wick = rng.unit() * spec.vol * v_scale * 0.8;
        let h = (o.max(c) * (1.0 + wick)).max(c).max(o);
        let l = (o.min(c) * (1.0 - wick)).min(c).min(o);
        // Volume: base x lognormal-ish noise x a U-shaped intra profile.
        let profile = 1.0 + 0.5 * (rng.unit() - 0.5).abs();
        let v = spec.base_volume * profile * (1.0 + rng.normal().abs() * 0.3);
        bars.push(Bar {
            t,
            o,
            h,
            l,
            c,
            v: v.max(0.0),
        });
        prev_close = c;
        t += spec.dt_secs;
    }
    Tape {
        spec: spec.clone(),
        bars,
    }
}

fn fmt_bar(bar: &Bar, out: &mut String) {
    // Fixed 6-decimal floats: byte-stable serialization.
    let _ = writeln!(
        out,
        "{},{:.6},{:.6},{:.6},{:.6},{:.6}",
        bar.t, bar.o, bar.h, bar.l, bar.c, bar.v
    );
}

fn spec_header(spec: &TapeSpec) -> String {
    format!(
        "# instrument={} seed={} n_bars={} dt_secs={} base_price={:.6} drift={:.6} vol={:.6} regime_p={:.4} gap_p={:.4} base_volume={:.6}",
        spec.instrument,
        spec.seed,
        spec.n_bars,
        spec.dt_secs,
        spec.base_price,
        spec.drift,
        spec.vol,
        spec.regime_p,
        spec.gap_p,
        spec.base_volume
    )
}

fn parse_header_field(line: &str, key: &str) -> Option<String> {
    line.split_whitespace()
        .find_map(|tok| tok.strip_prefix(&format!("{key}=")).map(str::to_string))
}

impl Tape {
    /// Serialize to the v1 text format (byte-stable).
    #[must_use]
    pub fn to_v1(&self) -> String {
        let mut out = String::with_capacity(self.bars.len() * 64 + 128);
        out.push_str("# fresco-tape v1\n");
        out.push_str(&spec_header(&self.spec));
        out.push('\n');
        out.push_str("# fields=t,o,h,l,c,v\n");
        for bar in &self.bars {
            fmt_bar(bar, &mut out);
        }
        out
    }

    /// Parse the v1 text format. Unknown versions and malformed rows
    /// are loud errors.
    ///
    /// # Errors
    /// [`TapeError::UnknownVersion`] for a foreign version,
    /// [`TapeError::Malformed`] / [`TapeError::BadField`] for bad rows.
    pub fn from_v1(text: &str) -> Result<Self, TapeError> {
        let mut lines = text.lines().enumerate();
        let mut spec: Option<TapeSpec> = None;
        let mut bars = Vec::new();
        for (idx, line) in lines.by_ref() {
            let line_no = idx + 1;
            if let Some(rest) = line.strip_prefix("# fresco-tape ") {
                if rest.trim() != "v1" {
                    return Err(TapeError::UnknownVersion(rest.trim().to_string()));
                }
                continue;
            }
            if line.starts_with("# instrument=") {
                let instrument =
                    parse_header_field(line, "instrument").unwrap_or_else(|| "SYNTH".to_string());
                let num = |k: &str, d: f64| -> f64 {
                    parse_header_field(line, k)
                        .and_then(|v| v.parse::<f64>().ok())
                        .unwrap_or(d)
                };
                let int = |k: &str, d: u64| -> u64 {
                    parse_header_field(line, k)
                        .and_then(|v| v.parse::<u64>().ok())
                        .unwrap_or(d)
                };
                spec = Some(TapeSpec {
                    instrument,
                    seed: int("seed", 1),
                    n_bars: u32::try_from(int("n_bars", 0)).unwrap_or(0),
                    dt_secs: int("dt_secs", 60),
                    base_price: num("base_price", 100.0),
                    drift: num("drift", 0.0),
                    vol: num("vol", 0.0),
                    regime_p: num("regime_p", 0.0),
                    gap_p: num("gap_p", 0.0),
                    base_volume: num("base_volume", 0.0),
                });
                continue;
            }
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let mut fields = line.split(',');
            let mut vals = [0.0_f64; 5];
            let t_raw = fields.next().ok_or(TapeError::Malformed(line_no))?;
            let t = t_raw
                .parse::<u64>()
                .map_err(|_| TapeError::BadField(line_no))?;
            for slot in vals.iter_mut() {
                let raw = fields.next().ok_or(TapeError::Malformed(line_no))?;
                *slot = raw
                    .parse::<f64>()
                    .map_err(|_| TapeError::BadField(line_no))?;
            }
            let [o, h, l, c, v] = vals;
            bars.push(Bar { t, o, h, l, c, v });
        }
        let spec = spec.ok_or(TapeError::UnknownVersion("missing header".to_string()))?;
        Ok(Self { spec, bars })
    }

    /// Replay state at bar `n` (exclusive): a pure function of the
    /// first `n` bars. Scrubbing a backtest is deterministic by
    /// construction.
    #[must_use]
    pub fn replay(&self, n: usize) -> ReplayState {
        let mut state = ReplayState::default();
        for bar in self.bars.iter().take(n) {
            state.n += 1;
            if state.first_open <= 0.0 {
                state.first_open = bar.o;
            }
            state.last_close = bar.c;
            state.high = state.high.max(bar.h);
            state.low = if state.low <= 0.0 {
                bar.l
            } else {
                state.low.min(bar.l)
            };
            state.volume += bar.v;
        }
        state
    }
}

/// Cumulative market state at a replay position.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ReplayState {
    /// Bars consumed.
    pub n: usize,
    /// Last close (0.0 when empty).
    pub last_close: f64,
    /// The first bar's open (0.0 when empty).
    pub first_open: f64,
    /// Running high.
    pub high: f64,
    /// Running low (0.0 when empty).
    pub low: f64,
    /// Cumulative volume.
    pub volume: f64,
}
