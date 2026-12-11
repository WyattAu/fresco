//! A-01: the quant workshop shell. Composes the replay chart, the
//! depth ladder, and the live blotter into one multi-panel surface
//! with a deterministic split layout and the ADR-0007 L0 signature
//! skip (paint+present only when an input changes).
//!
//! The layout is pure: same workspace dims, same panel rects.

use crate::blotter::BlotterFeed;
use crate::cache::fnv64;
use crate::replay::replay;
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};
use widget_kit::DrawListPainter;
use widget_kit::Rect2D;

/// The panel rects for a workspace of `w` x `h`: (replay, ladder,
/// blotter). Replay owns the right half; the ladder sits top-left
/// and the blotter fills the rest of the left column.
#[must_use]
pub fn panel_rects(w: u32, h: u32) -> (Rect, Rect, Rect) {
    let wf = f64::from(w);
    let hf = f64::from(h);
    let pad = 4.0;
    let gap = 4.0;
    let left_w = (wf - pad * 2.0 - gap) * 0.45;
    let right_w = (wf - pad * 2.0 - gap) - left_w;
    let split_y = (hf - pad * 2.0 - gap) * 0.5;
    (
        // Replay: the right half.
        Rect {
            x0: pad + left_w + gap,
            y0: pad,
            x1: pad + left_w + gap + right_w,
            y1: hf - pad,
        },
        // Ladder: top-left.
        Rect {
            x0: pad,
            y0: pad,
            x1: pad + left_w,
            y1: pad + split_y,
        },
        // Blotter: bottom-left.
        Rect {
            x0: pad,
            y0: pad + split_y + gap,
            x1: pad + left_w,
            y1: hf - pad,
        },
    )
}

/// The composed workshop render state.
pub struct Workshop {
    feed: BlotterFeed,
    tape: tape_kit::Tape,
    cursor: usize,
    last_sig: u64,
    last_dims: (u32, u32),
    last_frame: Option<Vec<u8>>,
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
            cursor: 0,
            last_sig: 0,
            last_dims: (0, 0),
            last_frame: None,
        }
    }
}

impl Workshop {
    /// Advance one blotter tick.
    pub fn tick(&mut self) {
        self.feed.tick();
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
        let (replay_r, ladder_r, blotter_r) = panel_rects(w, h);
        let mut surface = Surface::new(w as usize, h as usize).unwrap_or_default();
        let mut painter = Painter::default();
        painter.fill_rect(
            &mut surface,
            Rect::from_size(Vec2::ZERO, Vec2::new(f64::from(w), f64::from(h))),
            &Paint::from(Solid::new([16, 18, 24, 255])),
        );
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
        ladder.draw(&mut fx, ladder_r);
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
                y: blotter_r.y0,
                width: blotter_r.width(),
                height: blotter_r.height(),
            },
            0,
            &widget_kit::WidgetColors::default(),
        );
        self.last_sig = sig;
        self.last_dims = (w, h);
        self.last_frame = Some(surface.data().to_vec());
        self.last_frame.as_deref()
    }
}

use fresco_charts::ChartFx;
