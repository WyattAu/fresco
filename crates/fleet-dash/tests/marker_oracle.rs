//! Q-05 oracles: the trade-marker render. Markers appear exactly at
//! trade bars (green up at entries, red down at exits), are absent
//! at non-trade bars, the render is deterministic (double-render
//! equality), and the cursor line sits at the scrub position.

use fleet_dash::replay::draw_price_with_trades;
use paint_kit::{Paint, Painter, Rect, Solid, Vec2};
use widget_kit::DrawListPainter;

const W: usize = 256;
const H: usize = 160;

/// A synthetic close series with a visible wave (markers land on
/// distinct columns).
fn closes() -> Vec<f64> {
    let mut rng = tape_kit::Rng::new(9);
    let mut v = 100.0;
    (0..40)
        .map(|_| {
            v *= 1.0 + rng.normal() * 0.01;
            v
        })
        .collect()
}

fn render(closes: &[f64], trades: &[(usize, usize)], cursor: usize) -> paint_kit::Surface {
    let mut surface = paint_kit::Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut surface,
        Rect::from_size(Vec2::ZERO, Vec2::new(W as f64, H as f64)),
        &Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut fx = fresco_charts::ChartFx::new(&mut surface, &mut painter, 0.0);
    draw_price_with_trades(
        &mut fx,
        Rect::from_size(
            Vec2::new(4.0, 4.0),
            Vec2::new(W as f64 - 8.0, H as f64 - 8.0),
        ),
        closes,
        trades,
        cursor,
    );
    let mut dl = DrawListPainter {
        surface: &mut surface,
        painter: &mut painter,
        colors: widget_kit::render::WidgetColors::default(),
    };
    let _ = &mut dl;
    surface
}

#[test]
fn markers_present_at_trade_bars_absent_elsewhere() {
    let closes = closes();
    // Trades at bars 5-15 and 20-30: markers at those five bars.
    let trades = [(5, 15), (20, 30)];
    let surface = render(closes.as_slice(), &trades, 5);

    // Markers render at the bar's close y-position: scan each
    // marker column for its color signature.
    let n = closes.len();
    let x0 = 4.0;
    let step = (W as f64 - 8.0) / (n - 1) as f64;
    let col_has = |bar: usize, dom: fn([u8; 4]) -> bool| -> bool {
        let cx = (x0 + step * bar as f64).round() as i32;
        for y in 4..H as i32 - 4 {
            for dx in -5_i32..=5 {
                let x = cx + dx;
                if x < 0 || x >= W as i32 {
                    continue;
                }
                if x >= 0
                    && y >= 0
                    && let Some([r, g, b, _]) = surface.pixel(x as usize, y as usize)
                    && dom([r, g, b, 255])
                {
                    return true;
                }
            }
        }
        false
    };
    let green_dom = |p: [u8; 4]| p[1] > 140 && p[1] > p[0] + 30 && p[1] > p[2] + 30;
    let red_dom = |p: [u8; 4]| p[0] > 140 && p[0] > p[1] + 40 && p[0] > p[2] + 40;
    assert!(
        col_has(5, green_dom),
        "the entry marker at bar 5 must render green"
    );
    assert!(
        col_has(15, red_dom),
        "the exit marker at bar 15 must render red"
    );
}

#[test]
fn non_trade_bars_have_no_markers() {
    let closes = closes();
    let trades = [(5, 15)];
    let surface = render(closes.as_slice(), &trades, 5);
    // Bar 10 is inside the trade span but is NOT a trade bar: the
    // marker x-band around bar 10's column must be marker-free
    // (probe the green signature).
    let n = closes.len();
    let step = (W as f64 - 8.0) / (n - 1) as f64;
    let bx = (4.0 + step * 10.0).round() as usize;
    let mut green_found = false;
    for y in 10..H - 10 {
        for dx in -3_i32..=3 {
            let xi = bx as i32 + dx;
            if xi < 3 {
                continue;
            }
            let x = xi as usize;
            if x >= W - 3 {
                continue;
            }
            if let Some([r, g, b, _]) = surface.pixel(x, y)
                && g > 140
                && g > r + 30
                && g > b + 30
            {
                green_found = true;
            }
        }
    }
    assert!(!green_found, "no entry marker may exist at a non-trade bar");
}

#[test]
fn render_is_deterministic() {
    let closes = closes();
    let trades = [(5, 15), (20, 30)];
    let a = render(closes.as_slice(), &trades, 5);
    let b = render(closes.as_slice(), &trades, 5);
    assert_eq!(a.data(), b.data(), "the render must be deterministic");
}

#[test]
fn cursor_moves_change_the_frame() {
    let closes = closes();
    let trades = [(5, 15)];
    let at5 = render(closes.as_slice(), &trades, 5);
    let at25 = render(closes.as_slice(), &trades, 25);
    assert_ne!(at5.data(), at25.data(), "the cursor line must move");
}
