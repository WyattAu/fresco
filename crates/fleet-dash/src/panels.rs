//! The estate status feed overlay (fleet-dash session 3): renders
//! text feed lines (sys-check output captured to a file, the
//! discovery index) as widget labels over the dashboard frame via a
//! transparent-root widget tree, so the charts beneath stay visible.
//! The feed is bounded to the lines that fit the viewport (a long
//! sys-check dump clips to the visible count rather than overflowing
//! the frame; a ScrollPane wrapper was tried and dropped - its
//! nested-clip layout painted nothing in the overlay pass). The tree
//! is deterministic for a given line set.

use widget_kit::{WidgetColors, WidgetKind, WidgetTree};

/// The overlay viewport height in logical pixels: the dashboard frame
/// height minus the top/bottom margins.
pub const OVERLAY_VIEWPORT_H: f64 = 352.0;
/// One label row in logical pixels (13px text + the 4px column gap).
const LINE_H: f64 = 17.0;
/// The most lines the viewport shows.
pub const MAX_LINES: usize = (OVERLAY_VIEWPORT_H / LINE_H) as usize;
/// Content lines per feed in the multi-feed overlay: three feeds with
/// headings stay inside [`MAX_LINES`].
pub const PER_FEED_LINES: usize = 5;

/// Build the status overlay tree: a transparent-root column with one
/// label per visible feed line, stacked from the top, bounded to
/// [`MAX_LINES`]. Deterministic.
#[must_use]
pub fn status_lines_tree(lines: &[String]) -> WidgetTree {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 4.0 });
    for line in lines.iter().take(MAX_LINES) {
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
