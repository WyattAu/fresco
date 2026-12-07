//! The estate status feed overlay (fleet-dash session 3): renders
//! text feed lines (sys-check output captured to a file, the
//! discovery index) as widget labels over the dashboard frame via a
//! transparent-root widget tree, so the charts beneath stay visible.
//! The tree is deterministic for a given line set.

use widget_kit::{WidgetColors, WidgetKind, WidgetTree};

/// Build the status overlay tree: a transparent-root column with one
/// label per feed line, stacked from the top. Deterministic.
#[must_use]
pub fn status_lines_tree(lines: &[String]) -> WidgetTree {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 4.0 });
    for line in lines {
        let label = tree.push(WidgetKind::Label {
            text: line.clone(),
            px_size: 13.0,
        });
        tree.add_child(root, label);
    }
    tree
}

/// WidgetColors for the overlay pass: transparent root so the charts
/// frame beneath stays visible (alpha-0 fill is a no-op in the
/// blender).
#[must_use]
pub fn overlay_colors() -> WidgetColors {
    WidgetColors {
        surface: [0, 0, 0, 0],
        ..WidgetColors::default()
    }
}
