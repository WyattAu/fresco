//! A-01: the quant workshop shell. Composes the replay chart, the
//! depth ladder, and the live blotter into one multi-panel surface
//! with a deterministic split layout and the ADR-0007 L0 signature
//! skip (paint+present only when an input changes).
//!
//! The layout is pure: same workspace dims, same panel rects.

use crate::blotter::BlotterFeed;
use crate::cache::fnv64;
use crate::compare::{StrategySample, correlation_matrix};
use crate::replay::replay;
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};
use tape_kit::Rng;
use widget_kit::DrawListPainter;
use widget_kit::Rect2D;

/// The panel rects for a workspace of `w` x `h`: (replay, ladder,
/// blotter, heatmap). The right column splits into the replay
/// (top) and the strategy-correlation heatmap (bottom); the left
/// column into the ladder (top) and the blotter (bottom).
#[must_use]
pub fn panel_rects(w: u32, h: u32) -> (Rect, Rect, Rect, Rect) {
    let wf = f64::from(w);
    let hf = f64::from(h);
    let pad = 4.0;
    let gap = 4.0;
    let col_w = (wf - pad * 2.0 - gap) * 0.5;
    let row_h = (hf - pad * 2.0 - gap) * 0.5;
    let lx = pad;
    let rx = pad + col_w + gap;
    let ty = pad;
    let by = pad + row_h + gap;
    (
        // Replay: top-right.
        Rect {
            x0: rx,
            y0: ty,
            x1: rx + col_w,
            y1: ty + row_h,
        },
        // Ladder: top-left.
        Rect {
            x0: lx,
            y0: ty,
            x1: lx + col_w,
            y1: ty + row_h,
        },
        // Blotter: bottom-left.
        Rect {
            x0: lx,
            y0: by,
            x1: lx + col_w,
            y1: by + row_h,
        },
        // Heatmap: bottom-right.
        Rect {
            x0: rx,
            y0: by,
            x1: rx + col_w,
            y1: by + row_h,
        },
    )
}

/// The composed workshop render state.
/// A streaming comparison strategy: the equity curve grows one
/// session per workshop tick, seeded per strategy (deterministic).
pub struct LiveStrategy {
    /// The strategy name.
    pub name: String,
    /// Equity per session (grows with ticks).
    pub equity: Vec<f64>,
    rng: Rng,
}

impl LiveStrategy {
    fn new(name: &str, seed: u64) -> Self {
        Self {
            name: name.to_string(),
            equity: vec![10_000.0],
            rng: Rng::new(seed),
        }
    }

    fn advance(&mut self, vol: f64) {
        let last = self.equity.last().copied().unwrap_or(10_000.0);
        let next = last * (1.0 + self.rng.normal() * vol);
        self.equity.push(next);
    }
}

/// The composed quant workshop: streaming blotter, depth ladder,
/// replay chart, and the strategy-correlation heatmap in one
/// skip-gated surface.
pub struct Workshop {
    feed: BlotterFeed,
    tape: tape_kit::Tape,
    /// B-02: the streaming comparison strategies (correlation heatmap
    /// panel) - one session per workshop tick.
    strategies: Vec<LiveStrategy>,
    cursor: usize,
    last_sig: u64,
    last_dims: (u32, u32),
    last_frame: Option<Vec<u8>>,
    /// Frames rendered since construction (ADR-0007 skip-ratio metric).
    renders: u64,
}

impl Default for Workshop {
    fn default() -> Self {
        Self::with_instruments(
            ["BTC", "ETH", "SOL", "DOGE"]
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
            2026,
        )
    }
}

impl Workshop {
    /// A workshop over a custom instrument list (the scale lab drives
    /// this with 120 symbols).
    #[must_use]
    pub fn with_instruments(symbols: Vec<String>, seed: u64) -> Self {
        // The comparison set: four streaming strategies, seeded per
        // strategy (deterministic from the workshop seed).
        let strategies: Vec<LiveStrategy> = ["alpha", "beta", "gamma", "delta"]
            .iter()
            .enumerate()
            .map(|(i, name)| LiveStrategy::new(name, seed.wrapping_add(0x51 + i as u64)))
            .collect();
        Self {
            feed: BlotterFeed::new(symbols, seed, 24_000.0, 0.008),
            tape: tape_kit::generate(&tape_kit::TapeSpec {
                instrument: "WS".to_string(),
                seed: 12,
                n_bars: 200,
                dt_secs: 3600,
                base_price: 500.0,
                drift: 0.002,
                vol: 0.02,
                regime_p: 0.05,
                gap_p: 0.01,
                base_volume: 500.0,
            }),
            strategies,
            cursor: 0,
            last_sig: 0,
            last_dims: (0, 0),
            last_frame: None,
            renders: 0,
        }
    }
}

impl Workshop {
    /// Advance one blotter tick: the feed moves and every comparison
    /// strategy gains a session.
    pub fn tick(&mut self) {
        self.feed.tick();
        for strat in &mut self.strategies {
            strat.advance(0.015);
        }
    }

    /// Move the replay cursor to `n` (clamped to the tape).
    pub fn set_cursor(&mut self, n: usize) {
        self.cursor = n.min(self.tape.bars.len());
    }

    /// The cursor position.
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Frames rendered since construction (vs loop frames: the skip
    /// ratio is the ADR-0007 evidence).
    #[must_use]
    pub fn renders(&self) -> u64 {
        self.renders
    }

    /// The correlation matrix of the live strategies' daily returns.
    #[must_use]
    pub fn correlation(&self) -> Vec<Vec<f64>> {
        let samples: Vec<StrategySample> = self
            .strategies
            .iter()
            .map(|s| StrategySample::new(&s.name, s.equity.clone()))
            .collect();
        correlation_matrix(&samples)
    }

    /// Sessions per streaming strategy (grows one per workshop tick).
    #[must_use]
    pub fn strategy_sessions(&self) -> usize {
        self.strategies.first().map(|s| s.equity.len()).unwrap_or(0)
    }

    /// Paint the composed workspace if any input changed. Returns
    /// None when the signature is unchanged (paint and present both
    /// skipped; the compositor holds the last frame).
    pub fn render(&mut self, w: u32, h: u32) -> Option<&[u8]> {
        // Signature: cursor + tick counter + dims.
        let mut sig_bytes = Vec::new();
        sig_bytes.extend_from_slice(&self.cursor.to_le_bytes());
        sig_bytes.extend_from_slice(&self.feed.ticks().to_le_bytes());
        sig_bytes.extend_from_slice(&w.to_le_bytes());
        sig_bytes.extend_from_slice(&h.to_le_bytes());
        let sig = fnv64(&sig_bytes);
        if sig == self.last_sig && self.last_dims == (w, h) && self.last_frame.is_some() {
            return None;
        }
        let (replay_r, ladder_r, blotter_r, heat_r) = panel_rects(w, h);
        let title_h = 16.0;
        let mut surface = Surface::new(w as usize, h as usize).unwrap_or_default();
        let mut painter = Painter::default();
        painter.fill_rect(
            &mut surface,
            Rect::from_size(Vec2::ZERO, Vec2::new(f64::from(w), f64::from(h))),
            &Paint::from(Solid::new([16, 18, 24, 255])),
        );
        // Panel title strips (content insets below each title). The
        // strips are part of the full paint - the frame signature
        // covers them.
        for (name, r) in [
            ("REPLAY", &replay_r),
            ("BOOK", &ladder_r),
            ("BLOTTER", &blotter_r),
            ("CORRELATION", &heat_r),
        ] {
            painter.fill_rect(
                &mut surface,
                Rect::from_size(Vec2::new(r.x0, r.y0), Vec2::new(r.width(), title_h)),
                &Paint::from(Solid::new([40, 44, 54, 255])),
            );
            painter.fill_rect(
                &mut surface,
                Rect::from_size(
                    Vec2::new(r.x0 + 3.0, r.y0 + 3.0),
                    Vec2::new(r.width() - 6.0, title_h - 6.0),
                ),
                &Paint::from(Solid::new([200, 204, 214, 255])),
            );
            let _ = name;
        }
        // Replay chart at the cursor.
        let frame = replay(&self.tape, self.cursor);
        {
            let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
            let equity = fresco_charts::EquityChart::new(frame.equity.clone());
            equity.draw(&mut fx, replay_r);
        }
        // Depth ladder from the tape's last bars (the live book proxy).
        let ladder_levels: Vec<fresco_charts::DepthLevel> = self
            .tape
            .bars
            .iter()
            .rev()
            .take(8)
            .map(|b| fresco_charts::DepthLevel {
                price: b.c,
                bid: b.v * 0.6,
                ask: b.v * 0.4,
            })
            .collect();
        let ladder = fresco_charts::DepthLadder::new(ladder_levels);
        let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
        ladder.draw(
            &mut fx,
            Rect {
                x0: ladder_r.x0 + 2.0,
                y0: ladder_r.y0 + title_h,
                x1: ladder_r.x1 - 2.0,
                y1: ladder_r.y1 - 2.0,
            },
        );
        // Blotter table.
        let mut dl = DrawListPainter {
            surface: &mut surface,
            painter: &mut painter,
            colors: widget_kit::WidgetColors::default(),
        };
        let table = widget_kit::table::Table::default();
        table.render(
            self.feed.model(),
            &mut dl,
            Rect2D {
                x: blotter_r.x0,
                y: blotter_r.y0 + title_h,
                width: blotter_r.width(),
                height: blotter_r.height() - title_h,
            },
            0,
            &widget_kit::WidgetColors::default(),
        );
        // Strategy-correlation heatmap (B-02): recomputed from the
        // live strategies - it streams with the ticks.
        let matrix = self.correlation();
        let heat = fresco_charts::Heatmap::new(matrix);
        let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
        heat.draw_diverging(
            &mut fx,
            Rect {
                x0: heat_r.x0,
                y0: heat_r.y0 + title_h,
                x1: heat_r.x1 - 2.0,
                y1: heat_r.y1 - 2.0,
            },
            [60, 110, 220, 255],
            [34, 38, 46, 255],
            [220, 90, 70, 255],
        );
        self.last_sig = sig;
        self.last_dims = (w, h);
        self.last_frame = Some(surface.data().to_vec());
        self.last_frame.as_deref()
    }
}

use fresco_charts::ChartFx;
