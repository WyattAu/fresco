//! The fleet-dash live shell (session 2b): a real window streaming
//! the fresco pacing feed into the dashboard panels. The dashboard
//! refreshes on the data tick (1 Hz) and renders on every redraw;
//! winit's redraw chain drives the loop.
//!
//! Run: cargo run --release --bin live -p fleet-dash
//! (requires a display). Feed override:
//! FRESCO_DASH_FEED=/path/to/pacing.csv
//! Default feed: ~/.local/state/fresco-game/pacing.csv (the fresco
//! game's desktop pacing log).
//!
//! Estate text feeds (session 4, one env override each):
//! FRESCO_DASH_SYSCHECK_FILE  (default ~/.local/state/fleet/syscheck.txt)
//! FRESCO_DASH_DISCOVERY_FILE (default ~/.local/share/fleet/discovery/latest.md)
//! FRESCO_DASH_BUDGET_FILE    (default ~/.local/share/fleet/budget.txt)

use fleet_dash::PacingDashboard;
use fleet_dash::feeds::TextFeed;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use window_kit::event::Event;
use window_kit::window::{EventSink, Present, Window, WindowAttrs};
use window_kit::winit_backend::WinitRunner;

/// Data-tick period: the pacing feed is re-read once per second.
const FEED_POLL: Duration = Duration::from_secs(1);

/// Status-poll period: the estate status file is re-read at the
/// same 1 Hz cadence as the pacing feed.
const STATUS_POLL: Duration = Duration::from_secs(1);

struct FleetSink {
    dash: PacingDashboard,
    feed_path: PathBuf,
    /// The estate text feeds (session 4): sys-check, discovery, budget.
    text_feeds: Vec<TextFeed>,
    last_feed_poll: Option<Instant>,
    last_status_poll: Option<Instant>,
    surface: paint_kit::Surface,
    painter: paint_kit::Painter,
    last_dims: (usize, usize),
    frames: u64,
    refreshes: u64,
}

impl FleetSink {
    fn new() -> Self {
        let feed_path = std::env::var_os("FRESCO_DASH_FEED")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let home = std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_default();
                home.join(".local/state/fresco-game/pacing.csv")
            });
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        // One env override per feed; defaults are the real estate paths
        // (missing files render as empty feeds, never errors).
        let feed = |name: &str, var: &str, default: PathBuf| {
            let path = std::env::var_os(var).map(PathBuf::from).unwrap_or(default);
            TextFeed::new(name, Some(path))
        };
        let text_feeds = vec![
            feed(
                "syscheck",
                "FRESCO_DASH_SYSCHECK_FILE",
                home.join(".local/state/fleet/syscheck.txt"),
            ),
            feed(
                "discovery",
                "FRESCO_DASH_DISCOVERY_FILE",
                home.join(".local/share/fleet/discovery/latest.md"),
            ),
            feed(
                "budget",
                "FRESCO_DASH_BUDGET_FILE",
                home.join(".local/share/fleet/budget.txt"),
            ),
        ];
        Self {
            dash: PacingDashboard::default(),
            feed_path,
            text_feeds,
            last_feed_poll: None,
            last_status_poll: None,
            surface: paint_kit::Surface::new(640, 400).unwrap_or_default(),
            painter: paint_kit::Painter::default(),
            last_dims: (0, 0),
            frames: 0,
            refreshes: 0,
        }
    }

    /// Data tick: re-read the feed at most once per second.
    fn poll_refresh(&mut self) {
        if self.last_feed_poll.is_some_and(|t| t.elapsed() < FEED_POLL) {
            return;
        }
        self.last_feed_poll = Some(Instant::now());
        if let Ok(text) = std::fs::read_to_string(&self.feed_path) {
            let before = self.dash.rows().len();
            self.dash.refresh(&text);
            if self.dash.rows().len() != before {
                self.refreshes += 1;
            }
        }
        self.poll_status();
    }

    /// Status tick: re-read the estate status file (missing file = no
    /// overlay; the lines render over the charts) on its own 1 Hz
    /// cadence.
    fn poll_status(&mut self) {
        if self
            .last_status_poll
            .is_some_and(|t| t.elapsed() < STATUS_POLL)
        {
            return;
        }
        self.last_status_poll = Some(Instant::now());
        for feed in &mut self.text_feeds {
            feed.poll();
        }
    }
}

impl EventSink for FleetSink {
    fn event(&mut self, window: &mut dyn Window, present: &mut dyn Present, event: &Event) {
        match event {
            Event::RedrawRequested | Event::Resized(_) => {
                self.poll_refresh();
                let phys = window.physical_size();
                let (w, h) = (phys.width as usize, phys.height as usize);
                if self.last_dims != (w, h) {
                    self.last_dims = (w, h);
                    self.surface = paint_kit::Surface::new(w, h).unwrap_or_default();
                }
                self.dash.render(&mut self.surface);
                let has_lines = self.text_feeds.iter().any(|f| !f.lines.is_empty());
                if has_lines {
                    fleet_dash::render_feeds_overlay(
                        &mut self.surface,
                        &mut self.painter,
                        &self.text_feeds,
                    );
                }
                let _ = present.present(window.id(), phys.width, phys.height, self.surface.data());
                self.frames += 1;
                if self.frames.is_multiple_of(120) {
                    println!(
                        "[fleet-dash] frame {} rows {} refreshes {}",
                        self.frames,
                        self.dash.rows().len(),
                        self.refreshes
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
        title: "fleet-dash".to_string(),
        logical_size: Some(window_kit::event::LogicalSize {
            width: 640.0,
            height: 400.0,
        }),
        resizable: true,
    }]);
    let Ok(runner) = runner else {
        eprintln!("winit init failed (no display?) - fleet-dash needs a windowing session");
        std::process::exit(2);
    };
    let mut sink = FleetSink::new();
    let _ = runner.run(&mut sink);
}
