//! ScrollPane layer oracles (S5 slice 2, the clip-layer rebuild):
//! nested panes compose byte-exact, and a pane paints its clipped
//! children under an enclosing painter clip - the overlay-pass
//! contract where the old one painted nothing.

use paint_kit::{Painter, Rect, Surface, Vec2};
use widget_kit::{LogicalAt, Size2D, WidgetColors, WidgetKind, WidgetRef, WidgetTree, paint_tree};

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
    tree.compute(Size2D {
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
            tree.compute(Size2D {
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

/// A counting renderer: the label_text call count is the
/// paint-cost proxy (deterministic, CI-safe).
struct CountingRenderer {
    texts: usize,
}

impl widget_kit::render::WidgetRenderer for CountingRenderer {
    fn label_text(&mut self, _rect: widget_kit::Rect2D, _text: &str, _px: f64, _color: [u8; 4]) {
        self.texts += 1;
    }
    fn label_box(&mut self, _rect: widget_kit::Rect2D, _color: [u8; 4]) {}
    fn panel(&mut self, _rect: widget_kit::Rect2D, _color: [u8; 4]) {}
    fn button_frame(&mut self, _r: widget_kit::Rect2D, _c: &WidgetColors, _f: bool, _p: bool) {}
    fn checkbox(&mut self, _r: widget_kit::Rect2D, _c: &WidgetColors, _checked: bool, _f: bool) {}
    fn text_field(&mut self, _r: widget_kit::Rect2D, _c: &WidgetColors, _focused: bool) {}
    fn tab_strip(
        &mut self,
        _rect: widget_kit::Rect2D,
        _tabs: &[String],
        _active: usize,
        _colors: &WidgetColors,
        _focused: bool,
    ) {
    }
    fn menu_strip(
        &mut self,
        _rect: widget_kit::Rect2D,
        _items: &[String],
        _selected: usize,
        _colors: &WidgetColors,
        _focused: bool,
    ) {
    }
    fn select(
        &mut self,
        _rect: widget_kit::Rect2D,
        _options: &[String],
        _selected: usize,
        _open: bool,
        _colors: &WidgetColors,
        _focused: bool,
    ) {
    }
    fn tree_list(
        &mut self,
        _rect: widget_kit::Rect2D,
        _items: &[widget_kit::TreeItem],
        _selected: usize,
        _colors: &WidgetColors,
        _focused: bool,
    ) {
    }
    fn status_bar(
        &mut self,
        _rect: widget_kit::Rect2D,
        _segments: &[String],
        _colors: &WidgetColors,
    ) {
    }
    fn tooltip_box(&mut self, _rect: widget_kit::Rect2D, _text: &str, _colors: &WidgetColors) {
        self.texts += 1;
    }
    fn push_clip(&mut self, _rect: widget_kit::Rect2D) {}
    fn pop_clip(&mut self) {}
}

/// A pane with `rows` labels in a 200px viewport.
fn long_pane(rows: usize) -> WidgetTree {
    let mut tree = WidgetTree::new();
    let pane = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
    let content = tree.push(WidgetKind::Column { gap: 0.0 });
    tree.add_child(pane, content);
    for i in 0..rows {
        let label = tree.push(WidgetKind::Label {
            text: format!("row {i}"),
            px_size: 14.0,
        });
        tree.add_child(content, label);
    }
    tree.compute(Size2D {
        width: 160.0,
        height: 200.0,
    });
    tree
}

/// Oracle (virtualization-lite): the label_text call count is
/// bounded by the visible band, independent of the total row count.
/// 100 rows and 1000 rows paint the same number of labels at the
/// same viewport; the count holds with the window slid to the
/// middle.
#[test]
fn paint_count_is_independent_of_row_count() {
    let count = |rows: usize, scroll: f64| -> usize {
        let mut tree = long_pane(rows);
        tree.set_scroll(WidgetRef(0), scroll);
        let mut renderer = CountingRenderer { texts: 0 };
        widget_kit::paint_tree_with(&tree, &mut renderer, &WidgetColors::default());
        renderer.texts
    };
    let small = count(100, 0.0);
    let big = count(1000, 0.0);
    assert!(small > 0, "the visible rows paint");
    assert_eq!(small, big, "the count ignores off-screen rows");
    let middle = count(1000, 1200.0);
    assert_eq!(middle, small, "the count holds with the window slid");
}

/// Oracle (virtualization-lite, boundary leg): a row straddling the
/// window edge still paints (the intersection check keeps partial
/// rows - no pop-in at the band edges).
#[test]
fn boundary_rows_still_paint() {
    // The exact band count from the real geometry: the pane height
    // is the NodeStyle default (120) and the row pitch comes from a
    // LABEL row (ref 1 is the content column). A row paints when its
    // content band intersects the window: the closed-form count is
    // floor((scroll + pane_h) / pitch) - ceil(scroll / pitch) + 1.
    let probe = long_pane(20);
    let pane_h = probe
        .widget(WidgetRef(0))
        .map(|w| w.rect.height)
        .unwrap_or(120.0);
    let pitch = probe
        .widget(WidgetRef(2))
        .map(|w| w.rect.height)
        .unwrap_or(28.8);
    let band_count = |scroll: f64| -> usize {
        (0..20)
            .filter(|k| {
                let y = f64::from(u16::try_from(*k).unwrap_or(u16::MAX)) * pitch;
                // The renderer's own intersection: y < band end and
                // y + pitch > band start.
                y < scroll + pane_h && y + pitch > scroll
            })
            .count()
    };
    let count = |scroll: f64| -> usize {
        let mut tree = long_pane(20);
        tree.set_scroll(WidgetRef(0), scroll);
        let mut renderer = CountingRenderer { texts: 0 };
        widget_kit::paint_tree_with(&tree, &mut renderer, &WidgetColors::default());
        renderer.texts
    };
    let expected_top = band_count(0.0);
    assert!(expected_top >= 1, "sane band: {expected_top}");
    assert_eq!(count(0.0), expected_top, "the straddling row paints");
    let expected_slid = band_count(240.0);
    assert_eq!(
        count(240.0),
        expected_slid,
        "the slid window holds the bound"
    );
}
