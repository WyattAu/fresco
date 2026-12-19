//! ScrollPane layer oracles (S5 slice 2, the clip-layer rebuild):
//! nested panes compose byte-exact, and a pane paints its clipped
//! children under an enclosing painter clip - the overlay-pass
//! contract where the old one painted nothing.

use paint_kit::{Painter, Rect, Surface, Vec2};
use widget_kit::{
    LogicalAt, Size2D as WSize, WidgetColors, WidgetKind, WidgetRef, WidgetTree, paint_tree,
};

const W: usize = 160;
const H: usize = 160;

/// A pane containing `rows` labels, with an optional nested pane
/// carrying `inner_rows` of its own (both scrollable).
fn nested_tree(rows: usize, inner_rows: usize) -> (WidgetTree, WidgetRef, WidgetRef) {
    let mut tree = WidgetTree::new();
    let outer = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
    let content = tree.push(WidgetKind::Column { gap: 0.0 });
    tree.add_child(outer, content);
    for i in 0..rows {
        let label = tree.push(WidgetKind::Label {
            text: format!("outer {i}"),
            px_size: 14.0,
        });
        tree.add_child(content, label);
    }
    let inner = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
    tree.add_child(content, inner);
    let inner_content = tree.push(WidgetKind::Column { gap: 0.0 });
    tree.add_child(inner, inner_content);
    for i in 0..inner_rows {
        let label = tree.push(WidgetKind::Label {
            text: format!("inner {i}"),
            px_size: 14.0,
        });
        tree.add_child(inner_content, label);
    }
    tree.compute(WSize {
        width: W as f64,
        height: H as f64,
    });
    (tree, outer, inner)
}

/// Oracle (the nested pin): two ScrollPanes compose byte-exact -
/// same state twice paints identical bytes - and the inner pane's
/// offset visibly shifts its rows (the inner scroll reaches the
/// pixels through the outer pane's clip).
#[test]
fn nested_panes_compose_byte_exact_and_offsets_apply() {
    let paint = |outer_scroll: f64, inner_scroll: f64| -> Vec<u8> {
        let (mut tree, outer, inner) = nested_tree(3, 5);
        tree.set_scroll(outer, outer_scroll);
        tree.set_scroll(inner, inner_scroll);
        let mut surface = Surface::new(W, H).unwrap_or_default();
        let mut painter = Painter::default();
        paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
        surface.data().to_vec()
    };
    assert_eq!(
        paint(24.0, 24.0),
        paint(24.0, 24.0),
        "deterministic for the same nested state"
    );
    assert_ne!(
        paint(0.0, 0.0),
        paint(24.0, 0.0),
        "the outer offset changes pixels"
    );
    assert_ne!(
        paint(0.0, 0.0),
        paint(0.0, 48.0),
        "the inner offset changes pixels through the outer clip"
    );
}

/// Oracle (the overlay-pass contract): with an enclosing painter
/// clip over the LEFT half of the viewport, the pane paints its
/// clipped children - the clipped half equals the unclipped render's
/// same half, and the uncovered half stays background. This is the
/// composition the session-3b overlay drop lost.
#[test]
fn pane_paints_clipped_children_under_an_enclosing_clip() {
    let paint = |clip_left_half: bool| -> Vec<u8> {
        let (mut tree, pane) = {
            let mut tree = WidgetTree::new();
            let pane = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
            let content = tree.push(WidgetKind::Column { gap: 0.0 });
            tree.add_child(pane, content);
            for i in 0..12 {
                let label = tree.push(WidgetKind::Label {
                    text: format!("overlay row {i}"),
                    px_size: 14.0,
                });
                tree.add_child(content, label);
            }
            tree.compute(WSize {
                width: W as f64,
                height: H as f64,
            });
            (tree, pane)
        };
        tree.set_scroll(pane, 24.0);
        let mut surface = Surface::new(W, H).unwrap_or_default();
        let mut painter = Painter::default();
        if clip_left_half {
            painter.push_clip(Rect::from_size(
                Vec2::new(0.0, 0.0),
                Vec2::new(W as f64 / 2.0, H as f64),
            ));
        }
        paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
        surface.data().to_vec()
    };
    let unclipped = paint(false);
    let clipped = paint(true);

    // Bytes layout: RGBA, row-major, W*4 bytes per row.
    let stride = W * 4;
    let half_w_bytes = stride / 2;
    let mut mismatch_in_clipped_half = false;
    let mut content_in_uncovered_half = false;
    for (row_a, row_b) in unclipped
        .chunks_exact(stride)
        .zip(clipped.chunks_exact(stride))
    {
        let (left_a, _) = row_a.split_at(half_w_bytes);
        let (left_b, right_b) = row_b.split_at(half_w_bytes);
        if left_a != left_b {
            mismatch_in_clipped_half = true;
        }
        // The pane's background fill covers the full rect, so the
        // uncovered half is background: any non-zero byte there is
        // content the clip failed to hide.
        if right_b.iter().any(|byte| *byte != 0) {
            content_in_uncovered_half = true;
        }
    }
    assert!(
        !mismatch_in_clipped_half,
        "the covered half matches the unclipped render"
    );
    assert!(
        !content_in_uncovered_half,
        "the uncovered half stays background (the clip hid the rest)"
    );
}

/// Oracle (the pairing contract): every ScrollPane push has its pop -
/// the clip stack returns to depth zero through a full paint.
#[test]
fn clip_pairing_survives_nested_panes() {
    let (mut tree, outer, inner) = nested_tree(3, 5);
    tree.set_scroll(outer, 12.0);
    tree.set_scroll(inner, 24.0);
    // The scroll wheel routes also move offsets; drive one through
    // the public path to exercise the same stack.
    tree.scroll(LogicalAt { x: 10.0, y: 10.0 }, -12.0);
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    // Balanced pushes/pops are asserted indirectly: painting twice
    // from the same painter state yields identical bytes (a leaked
    // clip would clip the second paint differently).
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    let first = surface.data().to_vec();
    paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
    let second = surface.data().to_vec();
    assert_eq!(first, second, "no clip leaked out of the pane");
}
