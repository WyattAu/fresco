//! B-01: the backtest replay shell. Streams the replay cursor
//! through a tape-kit tape and renders the equity curve + a state
//! line through the table renderer. ADR-0007 L0 applies: the frame
//! signature is the replay position + dims, so paint+present run
//! only when the cursor moves.
//!
//! Run: cargo run --release --bin replay -p fleet-dash

use fleet_dash::cache::fnv64;
use fleet_dash::replay::{ReplayFrame, replay, replay_set};
use fresco_charts::{ChartFx, OverlayChart};
use paint_kit::Rect;
use std::time::{Duration, Instant};
use widget_kit::Rect2D;
use widget_kit::render::WidgetRenderer;
use window_kit::event::Event;
use window_kit::window::{EventSink, Present, Window, WindowAttrs};
use window_kit::winit_backend::WinitRunner;

const W: u32 = 480;
const H: u32 = 300;
/// Cursor step per auto-advance tick.
const STEP: usize = 1;
const ADVANCE: Duration = Duration::from_millis(120);

struct ReplaySink {
    tape: tape_kit::Tape,
    cursor: usize,
    frame_cache: Option<ReplayFrame>,
    last_sig: u64,
    last_advance: Option<Instant>,
    frames: u64,
    renders: u64,
}

impl ReplaySink {
    fn new() -> Self {
        let tape = tape_kit::generate(&tape_kit::TapeSpec {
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
        Self {
            tape,
            cursor: 0,
            frame_cache: None,
            last_sig: 0,
            last_advance: None,
            frames: 0,
            renders: 0,
        }
    }

    fn frame(&mut self) -> &ReplayFrame {
        if self.frame_cache.as_ref().is_none_or(|f| f.n != self.cursor) {
            self.frame_cache = Some(replay(&self.tape, self.cursor));
        }
        self.frame_cache
            .as_ref()
            .unwrap_or_else(|| unreachable!("frame_cache populated above"))
    }

    /// Render at the current cursor. Returns the frame bytes.
    fn paint(&mut self) -> Vec<u8> {
        let frame = self.frame().clone();
        let mut surface = paint_kit::Surface::new(W as usize, H as usize).unwrap_or_default();
        let mut painter = paint_kit::Painter::default();
        painter.fill_rect(
            &mut surface,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::ZERO,
                paint_kit::Vec2::new(f64::from(W), f64::from(H)),
            ),
            &paint_kit::Paint::from(paint_kit::Solid::new([16, 18, 24, 255])),
        );
        {
            let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
            // Price series with trade markers (Q-05) + the replay cursor.
            let closes: Vec<f64> = frame.closes.clone();
            fleet_dash::replay::draw_price_with_trades(
                &mut fx,
                Rect {
                    x0: 8.0,
                    y0: 8.0,
                    x1: f64::from(W) - 8.0,
                    y1: 118.0,
                },
                &closes,
                &frame.trade_bars,
                frame.n.saturating_sub(1),
            );
            // B-02: the comparison view - full tape candles with the
            // three strategy equity prefixes overlaid on one shared
            // scale (pure function of the cursor).
            let set = replay_set(&self.tape, frame.n);
            let candles: Vec<(f64, f64, f64, f64)> = self
                .tape
                .bars
                .iter()
                .map(|b| (b.o, b.h, b.l, b.c))
                .collect();
            let curves: Vec<Vec<f64>> = set.iter().map(|s| s.frame.equity.clone()).collect();
            let chart = OverlayChart::new(candles, curves);
            chart.draw(
                &mut fx,
                Rect {
                    x0: 8.0,
                    y0: 128.0,
                    x1: f64::from(W) - 8.0,
                    y1: 210.0,
                },
                0.0,
            );
        }
        // State line + the B-02 comparison line (per-strategy return).
        let n_bars = frame.n;
        let pos = if frame.position == 1 { "LONG" } else { "flat" };
        let ret = frame.total_return() * 100.0;
        let line = format!(
            "bars {n_bars}/{} pos {pos} trades {} realized {:.2} return {ret:.2}%",
            self.tape.bars.len(),
            frame.trades.len(),
            frame.realized
        );
        let set = replay_set(&self.tape, n_bars);
        let cmp_parts: Vec<String> = set
            .iter()
            .map(|s| format!("{} {:+.1}%", s.name, s.frame.total_return() * 100.0))
            .collect();
        let cmp_line = format!("compare {}", cmp_parts.join(" "));
        let mut dl = widget_kit::DrawListPainter {
            surface: &mut surface,
            painter: &mut painter,
            colors: widget_kit::WidgetColors::default(),
        };
        WidgetRenderer::label_text(
            &mut dl,
            Rect2D {
                x: 8.0,
                y: f64::from(H) - 64.0,
                width: f64::from(W) - 16.0,
                height: 22.0,
            },
            &line,
            15.0,
            [200, 204, 214, 255],
        );
        WidgetRenderer::label_text(
            &mut dl,
            Rect2D {
                x: 8.0,
                y: f64::from(H) - 42.0,
                width: f64::from(W) - 16.0,
                height: 22.0,
            },
            &cmp_line,
            13.0,
            [150, 154, 164, 255],
        );
        // Cursor bar at the chart's right edge (the scrub position).
        WidgetRenderer::label_box(
            &mut dl,
            Rect2D {
                x: 8.0 + (f64::from(W) - 16.0) * (n_bars as f64 / self.tape.bars.len() as f64),
                y: 8.0,
                width: 2.0,
                height: f64::from(H) - 90.0,
            },
            [220, 200, 90, 255],
        );
        surface.data().to_vec()
    }
}

impl EventSink for ReplaySink {
    fn event(&mut self, window: &mut dyn Window, present: &mut dyn Present, event: &Event) {
        match event {
            Event::RedrawRequested | Event::Resized(_) => {
                // Auto-advance the cursor on cadence, wrapping.
                if self.last_advance.is_none_or(|t| t.elapsed() >= ADVANCE) {
                    self.last_advance = Some(Instant::now());
                    self.cursor += STEP;
                    if self.cursor > self.tape.bars.len() {
                        self.cursor = 0;
                    }
                }
                let sig = fnv64(&self.cursor.to_le_bytes());
                if sig != self.last_sig {
                    let bytes = self.paint();
                    let _ = present.present(window.id(), W, H, &bytes);
                    self.last_sig = sig;
                    self.renders += 1;
                    // Env-gated frame dump (visual verification).
                    if let Some(path) = std::env::var_os("FRESCO_REPLAY_DUMP") {
                        let _ = std::fs::write(&path, &bytes);
                    }
                }
                self.frames += 1;
                if self.frames.is_multiple_of(120) {
                    println!(
                        "[replay] frame {} renders {} cursor {}",
                        self.frames, self.renders, self.cursor
                    );
                }
                window.request_redraw();
            }
            Event::CloseRequested => std::process::exit(0),
            _ => {}
        }
    }
}

fn main() {
    let runner = WinitRunner::new(vec![WindowAttrs {
        title: "fleet-dash replay".to_string(),
        logical_size: Some(window_kit::event::LogicalSize {
            width: f64::from(W),
            height: f64::from(H),
        }),
        resizable: false,
    }]);
    let Ok(runner) = runner else {
        eprintln!("winit init failed (no display?) - replay needs a windowing session");
        std::process::exit(2);
    };
    let mut sink = ReplaySink::new();
    let _ = runner.run(&mut sink);
}
