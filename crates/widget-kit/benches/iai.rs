//! Per-widget instruction baselines (S11, the ADR-0022 pattern
//! expanded from paint-kit to the widget layer): iai gates
//! instruction-count regressions; wall clock does not. Every scene is
//! fixed - no RNG, no time, no environment sensitivity - and the
//! renderer is the DrawListPainter over a fixed viewport, so a widget's
//! cost is its own paint plus its text.
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
#![allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
// the group macro generates undocumented pub items; bench target only
#![allow(missing_docs)]

use iai_callgrind::{library_benchmark, library_benchmark_group, main};
use std::hint::black_box;
use widget_kit::{
    Size2D, WidgetColors, WidgetKind, WidgetTree, paint_tree, render::WidgetRenderer,
};

const W: usize = 360;
const H: usize = 740;

// One widget in a fresh tree, laid out and painted once; returns
// the painted byte length so the compiler cannot elide the work.
fn paint_one(kind: WidgetKind) -> usize {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 0.0 });
    let w = tree.push(kind);
    tree.add_child(root, w);
    tree.compute(Size2D {
        width: W as f64,
        height: H as f64,
    });
    let mut surface = paint_kit::Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    black_box(surface.data().len())
}

// A session-feed pane: FEED rows of labels, scrolled to the middle -
// the virtualization cost (bounded by the visible band).
fn feed_pane(rows: usize, scroll: f64) -> usize {
    let mut tree = WidgetTree::new();
    let pane = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
    let content = tree.push(WidgetKind::Column { gap: 0.0 });
    tree.add_child(pane, content);
    for i in 0..rows {
        let label = tree.push(WidgetKind::Label {
            text: format!("session {i:04}  tick 0"),
            px_size: 12.0,
        });
        tree.add_child(content, label);
    }
    tree.compute(Size2D {
        width: W as f64,
        height: H as f64,
    });
    tree.set_scroll(pane, scroll);
    let mut surface = paint_kit::Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    black_box(surface.data().len())
}

#[library_benchmark]
fn label() -> usize {
    paint_one(WidgetKind::Label {
        text: "panel ready  refreshes 3".to_string(),
        px_size: 14.0,
    })
}

#[library_benchmark]
fn button() -> usize {
    paint_one(WidgetKind::Button {
        label: "Refresh".to_string(),
        action: 1,
    })
}

#[library_benchmark]
fn checkbox() -> usize {
    paint_one(WidgetKind::Checkbox {
        label: "Compact".to_string(),
        checked: true,
    })
}

#[library_benchmark]
fn tab_list() -> usize {
    paint_one(WidgetKind::TabList {
        tabs: vec![
            "Overview".to_string(),
            "Signals".to_string(),
            "Orders".to_string(),
        ],
        active: 1,
    })
}

#[library_benchmark]
fn menu() -> usize {
    paint_one(WidgetKind::Menu {
        items: vec![
            "Refresh".to_string(),
            "Play fresco game".to_string(),
            "About kestrel".to_string(),
        ],
        actions: vec![1, 2, 3],
        selected: 1,
    })
}

#[library_benchmark]
fn status_bar() -> usize {
    paint_one(WidgetKind::StatusBar {
        segments: vec![
            "session open".to_string(),
            "ticks 1204".to_string(),
            "orders 3".to_string(),
        ],
    })
}

// The virtualization baseline: 240 rows paint the visible band.
#[library_benchmark]
fn feed_240_rows_bounded() -> usize {
    feed_pane(240, 1_200.0)
}

// The scale control: 10x the rows, same band - the instruction count
// must stay flat (the cost oracle, measured).
#[library_benchmark]
fn feed_2400_rows_bounded() -> usize {
    feed_pane(2400, 12_000.0)
}

// The repeat-frame baseline: the SAME label painted 10 times (a
// mini animation loop). The glyph cache makes frames 2-10 nearly
// free on text - this bench is where that win is measured.
#[library_benchmark]
fn label_repeated_x10() -> usize {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 0.0 });
    let w = tree.push(WidgetKind::Label {
        text: "panel ready  refreshes 3".to_string(),
        px_size: 14.0,
    });
    tree.add_child(root, w);
    tree.compute(Size2D {
        width: W as f64,
        height: H as f64,
    });
    let mut surface = paint_kit::Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    for _ in 0..10 {
        paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    }
    black_box(surface.data().len())
}

// The tooltip overlay box: one hint over the viewport.
#[library_benchmark]
fn tooltip_box() -> usize {
    let mut surface = paint_kit::Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    let colors = WidgetColors::default();
    let mut dl = widget_kit::DrawListPainter {
        surface: &mut surface,
        painter: &mut painter,
        colors: WidgetColors::default(),
    };
    dl.tooltip_box(
        widget_kit::Rect2D {
            x: 20.0,
            y: 20.0,
            width: 160.0,
            height: 22.0,
        },
        "Up/Down moves; Enter or click activates",
        &colors,
    );
    black_box(surface.data().len())
}

library_benchmark_group!(
    name = widgets;
    benchmarks = label, label_repeated_x10, button, checkbox, tab_list, menu, status_bar, feed_240_rows_bounded, feed_2400_rows_bounded, tooltip_box
);

main!(library_benchmark_groups = widgets);
