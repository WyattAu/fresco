//! Tooltip oracles (S5, REQ-W6): the hover hint resolves the hit
//! widget first, falls back to the nearest ancestor, and the box
//! paints deterministically with the hint text changing pixels.

use widget_kit::{LogicalAt, Size2D, WidgetColors, WidgetKind, WidgetRef, WidgetTree};

const W: f64 = 200.0;
const H: f64 = 200.0;

fn tooltip_tree() -> (WidgetTree, WidgetRef, WidgetRef) {
    // root (no hint) -> container (hint) -> {hinted label, plain label}.
    // The container is inset: the root's edges stay hint-free.
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 0.0 });
    let top = tree.push(WidgetKind::Row { gap: 0.0 });
    if let Some(w) = tree.widget_mut(top) {
        w.fixed_height = Some(24.0);
    }
    tree.add_child(root, top);
    let mid = tree.push(WidgetKind::Row { gap: 0.0 });
    tree.add_child(root, mid);
    let left = tree.push(WidgetKind::Row { gap: 0.0 });
    if let Some(w) = tree.widget_mut(left) {
        w.fixed_width = Some(24.0);
    }
    tree.add_child(mid, left);
    let container = tree.push(WidgetKind::Column { gap: 8.0 });
    tree.set_tooltip(container, "container hint");
    tree.add_child(mid, container);
    let hinted = tree.push(WidgetKind::Label {
        text: "hinted".to_string(),
        px_size: 14.0,
    });
    tree.set_tooltip(hinted, "label hint");
    tree.add_child(container, hinted);
    let plain = tree.push(WidgetKind::Label {
        text: "plain".to_string(),
        px_size: 14.0,
    });
    tree.add_child(container, plain);
    tree.compute(Size2D {
        width: W,
        height: H,
    });
    (tree, container, hinted)
}

/// Oracle (REQ-W6, resolution): the hit widget's own hint wins; a
/// plain widget falls back to the nearest ancestor's; off-widget is
/// None.
#[test]
fn tooltip_resolution_and_fallback() {
    let (tree, container, hinted) = tooltip_tree();
    let Some(hr) = tree.widget(hinted).map(|w| w.rect) else {
        return;
    };
    let center = LogicalAt {
        x: hr.x + hr.width / 2.0,
        y: hr.y + hr.height / 2.0,
    };
    assert_eq!(
        tree.tooltip_at(center).as_deref(),
        Some("label hint"),
        "the widget's own hint wins"
    );
    // The plain label sits beside the hinted one in the same
    // container; its point takes the container's hint through the
    // ancestor walk.
    let Some(container_rect) = tree.widget(container).map(|w| w.rect) else {
        return;
    };
    let plain_center = LogicalAt {
        x: container_rect.x + container_rect.width / 2.0,
        y: container_rect.y + container_rect.height - 4.0,
    };
    assert_eq!(
        tree.tooltip_at(plain_center).as_deref(),
        Some("container hint"),
        "ancestor fallback covers children without their own hint"
    );
    // The root's top strip (outside the hinted container) is
    // hint-free: no hint anywhere on the chain.
    let Some(root_rect) = tree.widget(WidgetRef(0)).map(|w| w.rect) else {
        return;
    };
    assert_eq!(
        tree.tooltip_at(LogicalAt {
            x: root_rect.x + root_rect.width / 2.0,
            y: root_rect.y + 4.0,
        }),
        None,
        "off-container has no hint"
    );
}

/// Oracle (REQ-W6, render leg): the hint box paints deterministically
/// and the hint text changes pixels.
#[test]
fn tooltip_box_paint_is_stable_and_text_changes_pixels() {
    use widget_kit::Rect2D;
    use widget_kit::render::WidgetRenderer;
    let mut surface = paint_kit::Surface::new(W as usize, H as usize).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    let colors = WidgetColors::default();
    let rect = Rect2D {
        x: 20.0,
        y: 20.0,
        width: 120.0,
        height: 24.0,
    };
    let mut dl = widget_kit::DrawListPainter {
        surface: &mut surface,
        painter: &mut painter,
        colors: WidgetColors::default(),
    };
    dl.tooltip_box(rect, "first hint", &colors);
    let first = surface.data().to_vec();

    let mut surface = paint_kit::Surface::new(W as usize, H as usize).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    let mut dl = widget_kit::DrawListPainter {
        surface: &mut surface,
        painter: &mut painter,
        colors: WidgetColors::default(),
    };
    dl.tooltip_box(rect, "first hint", &colors);
    let again = surface.data().to_vec();

    let mut surface = paint_kit::Surface::new(W as usize, H as usize).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    let mut dl = widget_kit::DrawListPainter {
        surface: &mut surface,
        painter: &mut painter,
        colors: WidgetColors::default(),
    };
    dl.tooltip_box(rect, "second hint", &colors);
    let other = surface.data().to_vec();

    assert_eq!(first, again, "deterministic for the same hint");
    assert_ne!(first, other, "the hint text reaches the pixels");
}
