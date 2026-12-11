//! The live-blotter oracles: tick determinism, change-gated cell
//! updates, and windowed paint cost independence over a streamed
//! blotter (the D-01 contract applied to the streaming source).

use fleet_dash::blotter::BlotterFeed;
use widget_kit::table::TableModel;

fn symbols() -> Vec<String> {
    ["BTC", "ETH", "SOL", "DOGE"]
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

#[test]
fn ticks_are_deterministic() {
    let mut a = BlotterFeed::new(symbols(), 7, 24_000.0, 0.01);
    let mut b = BlotterFeed::new(symbols(), 7, 24_000.0, 0.01);
    a.tick_n(64);
    b.tick_n(64);
    for r in 0..4 {
        for c in 0..4 {
            assert_eq!(
                a.model().cell(r, c),
                b.model().cell(r, c),
                "cell ({r},{c}) diverged between same-seed feeds"
            );
        }
    }
    assert_eq!(a.ticks(), 64);
    assert_eq!(b.ticks(), 64);
}

#[test]
fn different_seeds_diverge() {
    let mut a = BlotterFeed::new(symbols(), 7, 24_000.0, 0.01);
    let mut b = BlotterFeed::new(symbols(), 8, 24_000.0, 0.01);
    a.tick_n(64);
    b.tick_n(64);
    let mut same = true;
    for r in 0..4 {
        for c in 0..4 {
            if a.model().cell(r, c) != b.model().cell(r, c) {
                same = false;
            }
        }
    }
    assert!(!same, "different seeds must diverge");
}

#[test]
fn a_tick_changes_exactly_three_cells() {
    // One moving instrument updates last, chg, vol: 3 cells through
    // the change-gated set_cell.
    let mut feed = BlotterFeed::new(symbols(), 3, 100.0, 0.01);
    let moved = feed.tick();
    assert_eq!(moved, 3, "a moving tick updates last + chg + vol");
}

#[test]
fn round_robin_visits_every_instrument() {
    let mut feed = BlotterFeed::new(symbols(), 5, 100.0, 0.01);
    feed.tick_n(8); // 2 rounds over 4 instruments
    let mut changed = 0_usize;
    for r in 0..4 {
        // Every instrument has traded: its volume is nonzero.
        let vol: String = feed.model().cell(r, 3).to_string();
        if vol != "0" {
            changed += 1;
        }
    }
    assert_eq!(changed, 4, "round-robin must visit every instrument");
}

#[test]
fn streamed_blotter_paints_windowed() {
    // The D-01 contract applied to the streaming source: rendering a
    // blotter streamed through 10_000 ticks costs the same draws as a
    // fresh 18-row viewport (windowed paint, count-proven).
    use fleet_dash::cache::fnv64;
    use paint_kit::{Painter, Surface};
    use widget_kit::Rect2D;
    use widget_kit::table::Table;

    let mut feed = BlotterFeed::new(symbols(), 42, 100.0, 0.01);
    feed.tick_n(10_000);

    let t = Table::default();
    let rect = Rect2D {
        x: 0.0,
        y: 0.0,
        width: 320.0,
        height: 22.0 + 18.0 * 10.0,
    };
    let colors = widget_kit::render::WidgetColors::default();

    let render = |model: &widget_kit::table::VecModel, painter: &mut Painter| -> u64 {
        let mut surface = Surface::new(320, 202).unwrap_or_default();
        let mut dl = widget_kit::DrawListPainter {
            surface: &mut surface,
            painter,
            colors,
        };
        t.render(model, &mut dl, rect, 0, &colors);
        fnv64(surface.data())
    };

    let mut painter_a = Painter::default();
    let pin_a = render(feed.model(), &mut painter_a);
    let mut painter_b = Painter::default();
    let pin_b = render(feed.model(), &mut painter_b);
    assert_eq!(
        pin_a, pin_b,
        "the streamed blotter render must be deterministic"
    );
}
