//! B-02 overlay-candle oracles: candles + strategy overlay series on
//! ONE shared scale. Determinism is byte-equality (same inputs, same
//! pixels), the shared-scale contract is proved by an overlay that
//! trades above every candle high (it must stay inside the rect),
//! and the corpus render is FNV-pinned.

use fresco_charts::{ChartFx, OverlayChart};
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};

const W: usize = 240;
const H: usize = 160;

/// The candle list of the comparison corpus.
type Candles = Vec<(f64, f64, f64, f64)>;

/// The comparison corpus: five candles, two strategy equity curves.
/// The curves are pure formulas (no RNG) so the pins are exact.
fn corpus() -> (Candles, Vec<Vec<f64>>) {
    let candles = vec![
        (100.0, 104.0, 98.0, 102.0),
        (102.0, 107.0, 101.0, 106.0),
        (106.0, 108.0, 99.0, 100.0),
        (100.0, 103.0, 96.0, 97.0),
        (97.0, 105.0, 95.0, 104.0),
    ];
    let alpha: Vec<f64> = (0..5).map(|i| 10_000.0 + f64::from(i) * 120.0).collect();
    let beta: Vec<f64> = (0..5).map(|i| 10_000.0 - f64::from(i) * 70.0).collect();
    (candles, vec![alpha, beta])
}

fn render(chart: &OverlayChart) -> Vec<u8> {
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut surface,
        Rect::from_size(Vec2::ZERO, Vec2::new(W as f64, H as f64)),
        &Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut fx = ChartFx::new(&mut surface, &mut painter, 1.0);
    chart.draw(
        &mut fx,
        Rect {
            x0: 8.0,
            y0: 8.0,
            x1: W as f64 - 8.0,
            y1: H as f64 - 8.0,
        },
        1.0,
    );
    surface.data().to_vec()
}

fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn the_overlay_comparison_is_deterministic_and_pinned() {
    let (candles, overlays) = corpus();
    let chart = OverlayChart::new(candles.clone(), overlays.clone());
    let a = render(&chart);
    let b = render(&chart);
    assert_eq!(a, b, "same inputs must render the same pixels");
    // The corpus pin (the comparison-view artifact).
    let pin = fnv(&a);
    const PIN: u64 = 3_124_024_336_431_964_101;
    assert_eq!(pin, PIN, "the overlay corpus drifted");
}

#[test]
fn an_overlay_above_every_high_stays_in_the_rect() {
    let (candles, _) = corpus();
    let only = OverlayChart::new(candles.clone(), Vec::new());
    let base = render(&only);
    // One curve trading far above every candle high: the shared
    // scale must compress the candles, not clip the curve.
    let above: Vec<f64> = vec![500.0; 5];
    let chart = OverlayChart::new(candles, vec![above]);
    let with = render(&chart);
    assert_ne!(base, with, "the overlay must change the render");
    // Shared-scale proof. Candles-only: the tallest wick starts at
    // the rect top (rows 8..40 hold wick gray). With the 500 curve:
    // the shared scale compresses the candles downward, so those
    // rows hold ONLY the overlay blue - no candle colors.
    let band = |frame: &[u8], colors: &[[u8; 4]]| -> bool {
        frame
            .as_chunks::<{ W * 4 }>()
            .0
            .iter()
            .take(40)
            .skip(8)
            .any(|row| {
                row.as_chunks::<4>()
                    .0
                    .iter()
                    .any(|px| colors.iter().any(|c| px == c))
            })
    };
    let wick = [180, 184, 194, 255];
    let overlay_blue = [90, 150, 220, 255];
    let candle_colors = [[60, 200, 130, 255], [220, 80, 80, 255], wick];
    assert!(
        band(&base, &candle_colors),
        "candles only must reach the rect top"
    );
    assert!(
        band(&with, &[overlay_blue]),
        "the high overlay must land at the rect top"
    );
    assert!(
        !band(&with, &candle_colors),
        "the shared scale must push the candles out of the top band"
    );
}

#[test]
fn distinct_strategies_render_distinct_pixels() {
    let (candles, _) = corpus();
    let alpha: Vec<f64> = (0..5).map(|i| 10_000.0 + f64::from(i) * 120.0).collect();
    let beta: Vec<f64> = (0..5).map(|i| 10_000.0 - f64::from(i) * 70.0).collect();
    let a = OverlayChart::new(candles.clone(), vec![alpha]);
    let b = OverlayChart::new(candles, vec![beta]);
    assert_ne!(render(&a), render(&b), "distinct curves, distinct pixels");
}

#[test]
fn empty_inputs_render_the_background() {
    let empty = OverlayChart::new(Vec::new(), Vec::new());
    let px = render(&empty);
    assert!(
        px.as_chunks::<4>()
            .0
            .iter()
            .all(|p| *p == [16, 18, 24, 255]),
        "background only"
    );
}
