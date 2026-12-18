//! Menu behavior oracles (S5): navigation wraps, activation queues
//! the selected item's action id, the accessor contract holds, and
//! the render pin is stable with state changing pixels. The chrome
//! pin itself lives in chrome_oracle.

use widget_kit::{NavKey, Size2D, WidgetKind, WidgetRef, WidgetTree};

const W: f64 = 220.0;
const H: f64 = 200.0;

fn menu_tree() -> (WidgetTree, WidgetRef) {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 0.0 });
    let menu = tree.push(WidgetKind::Menu {
        items: vec![
            "Refresh".to_string(),
            "Play".to_string(),
            "Quit".to_string(),
        ],
        actions: vec![1, 2, 3],
        selected: 0,
    });
    tree.add_child(root, menu);
    tree.focus_next();
    tree.compute(Size2D {
        width: W,
        height: H,
    });
    (tree, menu)
}

/// Oracle (S5 interaction leg): Up/Down step the selection with
/// wrapping, and the accessor returns the selected label.
#[test]
fn menu_navigation_wraps() {
    let (mut tree, menu) = menu_tree();
    assert_eq!(
        tree.selected_menu_item(menu).as_deref(),
        Some("Refresh"),
        "starts at the first item"
    );
    tree.key_nav(NavKey::Down);
    assert_eq!(tree.selected_menu_item(menu).as_deref(), Some("Play"));
    tree.key_nav(NavKey::Down);
    assert_eq!(
        tree.selected_menu_item(menu).as_deref(),
        Some("Quit"),
        "reaches the last item"
    );
    tree.key_nav(NavKey::Down);
    assert_eq!(
        tree.selected_menu_item(menu).as_deref(),
        Some("Refresh"),
        "Down wraps to the first"
    );
    tree.key_nav(NavKey::Up);
    assert_eq!(
        tree.selected_menu_item(menu).as_deref(),
        Some("Quit"),
        "Up wraps back to the last"
    );
}

/// Oracle (S5 interaction leg): activating the focused menu queues
/// the SELECTED item's action id (the Button plumbing).
#[test]
fn menu_activation_queues_the_selected_action() {
    let (mut tree, menu) = menu_tree();
    tree.key_nav(NavKey::Down);
    tree.menu_activate(menu);
    assert_eq!(tree.take_actions(), vec![2], "the selected item's action");
    // Out-of-range-safe: activation with nothing selected is a no-op.
    let (mut empty, empty_menu) = (WidgetTree::new(), WidgetRef(0));
    let m = empty.push(WidgetKind::Menu {
        items: Vec::new(),
        actions: Vec::new(),
        selected: 0,
    });
    let _ = empty_menu;
    empty.focus_next();
    empty.menu_activate(m);
    assert!(empty.take_actions().is_empty(), "empty menu never queues");
}

/// Oracle (S5 render leg): the menu pin is stable and the selection
/// state changes pixels (the highlight row is visible, not just
/// internal).
#[test]
fn menu_render_pin_is_stable_and_state_changes_pixels() {
    use paint_kit::{Painter, Surface};
    use widget_kit::{WidgetColors, paint_tree};

    let paint = |selected: usize| -> Vec<u8> {
        let (mut tree, menu) = menu_tree();
        if let Some(w) = tree.widget_mut(menu)
            && let WidgetKind::Menu { selected: s, .. } = &mut w.kind
        {
            *s = selected;
        }
        tree.compute(Size2D {
            width: W,
            height: H,
        });
        let mut surface = Surface::new(W as usize, H as usize).unwrap_or_default();
        let mut painter = Painter::default();
        paint_tree(&tree, &mut surface, &mut painter, &WidgetColors::default());
        surface.data().to_vec()
    };
    assert_eq!(paint(0), paint(0), "deterministic for the same state");
    assert_ne!(paint(0), paint(1), "the selection changes pixels");
    assert_ne!(paint(0), paint(2), "a different selection differs too");
}
