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

use fleet_dash::PacingDashboard;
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
    status_path: Option<PathBuf>,
    last_feed_poll: Option<Instant>,
    last_status_poll: Option<Instant>,
    status_lines: Vec<String>,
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
        let status_path = std::env::var_os("FRESCO_DASH_STATUS_FILE")
            .map(PathBuf::from)
            .or_else(|| {
                // Android: the app's external files dir is the adb-
                // pushable status feed location.
                if cfg!(target_os = "android") {
                    Some(PathBuf::from(
                        "/sdcard/Android/data/com.example.fleet_dash/files/status.txt",
                    ))
                } else {
                    None
                }
            });
        Self {
            dash: PacingDashboard::default(),
            feed_path,
            status_path,
            last_feed_poll: None,
            last_status_poll: None,
            status_lines: Vec::new(),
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
        let Some(path) = self.status_path.as_ref() else {
            return;
        };
        if let Ok(text) = std::fs::read_to_string(path) {
            self.status_lines = text.lines().map(str::to_string).collect();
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
                if !self.status_lines.is_empty() {
                    fleet_dash::render_status_overlay(
                        &mut self.surface,
                        &mut self.painter,
                        &self.status_lines,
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
