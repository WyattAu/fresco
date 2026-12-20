//! Allocation budgets per screen paint (S11): allocation-counter's
//! global allocator measures what one paint allocates; the budget is a
//! pinned ceiling, so a regression that starts allocating per-widget
//! or per-row fails here even before it shows in instruction counts.
//! Allocation counts are deterministic - no timing, no quiescence.

use allocation_counter::measure;
use widget_kit::{Size2D, WidgetColors, WidgetKind, WidgetTree, paint_tree};

const W: usize = 360;
const H: usize = 740;

/// A kestrel-like screen: the menu surface plus a virtualized feed.
fn screen(extra_rows: usize) -> WidgetTree {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let title = tree.push(WidgetKind::Label {
        text: "kestrel".to_string(),
        px_size: 22.0,
    });
    tree.add_child(root, title);
    let menu = tree.push(WidgetKind::Menu {
        items: vec!["Refresh".to_string(), "Play fresco game".to_string()],
        actions: vec![1, 2],
        selected: 0,
    });
    tree.add_child(root, menu);
    let feed = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
    if let Some(w) = tree.widget_mut(feed) {
        w.fixed_height = Some(240.0);
    }
    let rows = tree.push(WidgetKind::Column { gap: 0.0 });
    tree.add_child(feed, rows);
    for i in 0..240 + extra_rows {
        let row = tree.push(WidgetKind::Label {
            text: format!("session {i:04}  tick 0"),
            px_size: 12.0,
        });
        tree.add_child(rows, row);
    }
    tree.add_child(root, feed);
    tree.compute(Size2D {
        width: W as f64,
        height: H as f64,
    });
    tree
}

/// The allocations of one paint (surface reused; the lazy statics
/// warmed by a first paint before counting).
fn one_paint_allocations(extra_rows: usize) -> u64 {
    let tree = screen(extra_rows);
    let mut surface = paint_kit::Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    measure(|| {
        paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    })
    .count_total
}

/// Oracle (S11, alloc budget): one paint of the kestrel-like screen
/// allocates at most the pinned budget. Re-pinning is deliberate:
/// measure with ALLOC_DEBUG=1, then update the constant with the
/// reason in the commit.
#[test]
fn one_screen_paint_holds_the_alloc_budget() {
    // Pinned from the measured baseline (2026-12-20): one paint of the
    // 240-row feed screen allocated 1304. The ceiling carries ~7%
    // headroom for incidental churn; a real per-row or per-widget
    // allocation regression blows past it.
    const BUDGET: u64 = 1400;
    let seen = one_paint_allocations(0);
    if std::env::var_os("ALLOC_DEBUG").is_some() {
        eprintln!("one paint allocated: {seen} allocations");
    }
    assert!(
        seen <= BUDGET,
        "one paint allocated {seen} (budget {BUDGET})"
    );
}

/// Oracle (S11, alloc budget): the allocation count is INDEPENDENT of
/// the feed row count (virtualization allocates by the visible band) -
/// 600 extra rows change nothing.
#[test]
fn alloc_count_is_independent_of_row_count() {
    let base = one_paint_allocations(0);
    let big = one_paint_allocations(600);
    assert_eq!(
        base, big,
        "virtualization allocates by the band, not the rows ({base} vs {big})"
    );
}
