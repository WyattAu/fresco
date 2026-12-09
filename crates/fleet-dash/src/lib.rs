//! The estate's fleet telemetry dashboard, built on the fresco 1.0
//! stack - the dogfood application. Session 1 scope: headless,
//! corpus-pinnable panel rendering over the fresco pacing feed (fps
//! sparkline, paint and present bar panels). Later sessions add the
//! windowed live shell and the wider estate feeds.
//!
//! Every panel render is deterministic: same rows in, same pixels
//! out - the corpus test pins the composed frame.

pub mod feeds;
pub mod panels;

use fresco_charts::{BarChart, ChartFx, Sparkline};
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};

use feeds::PacingRow;

/// Panel background color.
const BG: [u8; 4] = [24, 26, 32, 255];
/// Dashboard frame size: fixed for the corpus render.
const DASH_W: usize = 640;
const DASH_H: usize = 400;

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::from_size(Vec2::new(x, y), Vec2::new(w, h))
}

fn solid(color: [u8; 4]) -> Paint {
    Paint::from(Solid::new(color))
}

/// Render the pacing dashboard: fps sparkline, paint bars, present
/// bars, stacked. Deterministic - the corpus test pins the bytes.
pub fn render_pacing_panels(surface: &mut Surface, rows: &[PacingRow]) {
    let mut painter = Painter::default();
    painter.fill_rect(
        surface,
        rect(0.0, 0.0, DASH_W as f64, DASH_H as f64),
        &solid(BG),
    );
    let mut fx = ChartFx::new(surface, &mut painter, 0.0);

    let third = (DASH_H - 32) / 3;
    let half_w = DASH_W / 2 - 12;
    let lower_y = third + 16;
    let lower_h = DASH_H - lower_y - 24;

    let fps = feeds::fps_series(rows);
    if !fps.is_empty() {
        Sparkline::new(fps).draw(
            &mut fx,
            rect(8.0, 8.0, (DASH_W - 16) as f64, third as f64),
            0.0,
        );
    }

    let paint = feeds::paint_series(rows);
    if !paint.is_empty() {
        BarChart::new(paint).draw(
            &mut fx,
            rect(8.0, lower_y as f64, half_w as f64, lower_h as f64),
            0.0,
        );
    }

    let present = feeds::present_series(rows);
    if !present.is_empty() {
        BarChart::new(present).draw(
            &mut fx,
            rect(
                (DASH_W / 2 + 4) as f64,
                lower_y as f64,
                half_w as f64,
                lower_h as f64,
            ),
            0.0,
        );
    }
}

/// The live dashboard state: the accumulated pacing rows plus the
/// streaming refresh contract. The windowed shell (session 2b) owns
/// the winit loop and calls `refresh` on its data tick and `render`
/// on its draw tick; the headless corpus test drives both directly.
#[derive(Default)]
pub struct PacingDashboard {
    rows: Vec<PacingRow>,
}

impl PacingDashboard {
    /// A dashboard starting from an initial CSV read (may be empty).
    #[must_use]
    pub fn new(initial_csv: &str) -> Self {
        let mut dash = Self { rows: Vec::new() };
        dash.refresh(initial_csv);
        dash
    }

    /// Streaming refresh: append newly-seen rows from a fresh read of
    /// the pacing file. Deterministic.
    pub fn refresh(&mut self, csv_text: &str) {
        feeds::append_new_rows(&mut self.rows, csv_text);
    }

    /// The accumulated rows (read-only access for tests and callers).
    #[must_use]
    pub fn rows(&self) -> &[PacingRow] {
        &self.rows
    }

    /// Render the dashboard onto a surface. Deterministic for a given
    /// row set.
    pub fn render(&self, surface: &mut Surface) {
        render_pacing_panels(surface, &self.rows);
    }
}

/// Render the status overlay: feed lines as labels over the current
/// frame (transparent root; charts stay visible beneath). The lines
/// come from an estate text feed (sys-check output captured to a
/// file, the discovery index). Deterministic.
pub fn render_status_overlay(surface: &mut Surface, painter: &mut Painter, lines: &[String]) {
    let mut tree = panels::status_lines_tree(lines);
    // Widgets compute; renderers paint - without this the labels have
    // zero rects and nothing draws.
    tree.compute(widget_kit::Size2D {
        width: surface.width() as f64,
        height: surface.height() as f64,
    });
    let colors = panels::overlay_colors();
    widget_kit::paint_tree(&tree, surface, painter, &colors);
}

/// Render the multi-feed overlay (session 4): every estate text feed
/// as a headed section, bounded to the viewport. Deterministic for a
/// given feed set.
pub fn render_feeds_overlay(
    surface: &mut Surface,
    painter: &mut Painter,
    feeds: &[feeds::TextFeed],
) {
    let lines = feeds::display_lines(feeds, panels::PER_FEED_LINES);
    render_status_overlay(surface, painter, &lines);
}
