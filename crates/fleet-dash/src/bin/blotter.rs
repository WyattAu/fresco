//! The quant workshop's live blotter (D-02 wiring): a winit shell
//! streaming synthetic ticks into the virtualized table at 1 Hz.
//!
//! ADR-0007 L0 applies: the frame signature is the blotter's cell
//! contents + dims, so paint+present run only on ticks (1 per
//! second) while the loop runs at display cadence - frames vs
//! renders is the skip-ratio evidence.
//!
//! Run: cargo run --release --bin blotter -p fleet-dash

use fleet_dash::blotter::BlotterFeed;
use fleet_dash::cache::fnv64;
use std::time::{Duration, Instant};
use widget_kit::Rect2D;
use widget_kit::table::TableModel;
use window_kit::event::Event;
use window_kit::window::{EventSink, Present, Window, WindowAttrs};
use window_kit::winit_backend::WinitRunner;

const W: u32 = 480;
const H: u32 = 22 + 18 * 12;
const TICK: Duration = Duration::from_secs(1);

struct BlotterSink {
    feed: BlotterFeed,
    surface: paint_kit::Surface,
    painter: paint_kit::Painter,
    last_sig: u64,
    last_tick: Option<Instant>,
    frames: u64,
    renders: u64,
}

impl BlotterSink {
    fn new() -> Self {
        let symbols: Vec<String> = ["BTC", "ETH", "SOL", "DOGE", "ADA", "DOT", "LINK", "AVAX"]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        Self {
            feed: BlotterFeed::new(symbols, 2026, 24_000.0, 0.008),
            surface: paint_kit::Surface::new(W as usize, H as usize).unwrap_or_default(),
            painter: paint_kit::Painter::default(),
            last_sig: 0,
            last_tick: None,
            frames: 0,
            renders: 0,
        }
    }

    /// One 1 Hz tick: advance the feed and refresh the signature.
    fn tick(&mut self) {
        self.feed.tick();
        self.last_tick = Some(Instant::now());
    }

    /// The frame signature: every cell's bytes + dims.
    fn signature(&self) -> u64 {
        let mut sig_bytes = Vec::new();
        let model = self.feed.model();
        for r in 0..model.rows() {
            for c in 0..model.cols() {
                sig_bytes.extend_from_slice(model.cell(r, c).as_bytes());
                sig_bytes.push(b'\n');
            }
        }
        sig_bytes.extend_from_slice(&W.to_le_bytes());
        sig_bytes.extend_from_slice(&H.to_le_bytes());
        fnv64(&sig_bytes)
    }
}

impl EventSink for BlotterSink {
    fn event(&mut self, window: &mut dyn Window, present: &mut dyn Present, event: &Event) {
        match event {
            Event::RedrawRequested | Event::Resized(_) => {
                // 1 Hz tick: the first frame and then on cadence.
                if self.last_tick.is_none_or(|t| t.elapsed() >= TICK) {
                    self.tick();
                }
                let phys = window.physical_size();
                let (w, h) = (phys.width, phys.height);
                if (w, h) != (W, H) {
                    // Fixed-size blotter: present at the native size.
                    let _ = (w, h);
                }
                let sig = self.signature();
                let unchanged =
                    sig == self.last_sig && self.surface.data().len() == (W * H * 4) as usize;
                if !unchanged {
                    self.surface =
                        paint_kit::Surface::new(W as usize, H as usize).unwrap_or_default();
                    let mut dl = widget_kit::DrawListPainter {
                        surface: &mut self.surface,
                        painter: &mut self.painter,
                        colors: widget_kit::WidgetColors::default(),
                    };
                    let t = widget_kit::table::Table::default();
                    t.render(
                        self.feed.model(),
                        &mut dl,
                        Rect2D {
                            x: 0.0,
                            y: 0.0,
                            width: W as f64,
                            height: H as f64,
                        },
                        0,
                        &widget_kit::WidgetColors::default(),
                    );
                    self.last_sig = sig;
                    self.renders += 1;
                }
                let _ = present.present(window.id(), W, H, self.surface.data());
                self.frames += 1;
                if self.frames.is_multiple_of(120) {
                    println!(
                        "[blotter] frame {} renders {} ticks {} rows {}",
                        self.frames,
                        self.renders,
                        self.feed.ticks(),
                        self.feed.model().rows()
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
        title: "fleet-dash blotter".to_string(),
        logical_size: Some(window_kit::event::LogicalSize {
            width: f64::from(W),
            height: f64::from(H),
        }),
        resizable: false,
    }]);
    let Ok(runner) = runner else {
        eprintln!("winit init failed (no display?) - the blotter needs a windowing session");
        std::process::exit(2);
    };
    let mut sink = BlotterSink::new();
    let _ = runner.run(&mut sink);
}
