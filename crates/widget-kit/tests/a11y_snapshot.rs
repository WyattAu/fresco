//! A11y snapshot oracles (S6 slice 1): the tree a screen reader sees
//! is corpus-pinned like pixels - the canonical text snapshot is
//! asserted verbatim, so an a11y regression diffs like text. Focus
//! order is pinned as a sequence.

use widget_kit::{Size2D, WidgetKind, WidgetTree};

fn panel_like() -> WidgetTree {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let title = tree.push(WidgetKind::Label {
        text: "kestrel".to_string(),
        px_size: 18.0,
    });
    tree.add_child(root, title);
    let menu = tree.push(WidgetKind::Menu {
        items: vec!["Refresh".to_string(), "Play".to_string()],
        actions: vec![1, 2],
        selected: 0,
    });
    tree.add_child(root, menu);
    tree.set_focus(Some(menu));
    let best = tree.push(WidgetKind::Label {
        text: "best 0".to_string(),
        px_size: 12.0,
    });
    tree.add_child(root, best);
    tree.compute(Size2D {
        width: 200.0,
        height: 160.0,
    });
    tree
}

/// Oracle (REQ-A1-class, snapshot leg): the panel-like tree's a11y
/// snapshot is pinned verbatim - roles, names, the focused marker,
/// and the depth structure.
#[test]
fn panel_snapshot_pin() {
    let tree = panel_like();
    let snap = widget_kit::a11y::a11y_snapshot(&tree);
    let want = "Window \"\"\n  \
        Paragraph \"kestrel\"\n  \
        Menu \"Refresh\" [focused]\n  \
        Paragraph \"best 0\"\n";
    assert_eq!(snap, want, "the panel snapshot drifted");
}

/// Oracle (snapshot leg, form leg): the checkbox carries its
/// tri-state in the snapshot; the text field emits a Textbox.
#[test]
fn form_snapshot_pin_states() {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let field = tree.push(WidgetKind::TextField {
        placeholder: "name".to_string(),
        field: ui_text_edit::TextField::new(ui_text_edit::StringBuffer::new()),
    });
    tree.add_child(root, field);
    let check = tree.push(WidgetKind::Checkbox {
        label: "compact".to_string(),
        checked: true,
    });
    tree.add_child(root, check);
    tree.compute(Size2D {
        width: 200.0,
        height: 100.0,
    });
    let snap = widget_kit::a11y::a11y_snapshot(&tree);
    assert!(
        snap.contains("Textbox \"\""),
        "the field emits a Textbox: {snap}"
    );
    assert!(
        snap.contains("Checkbox \"compact\" [checked]"),
        "the checked state is pinned: {snap}"
    );
    // Toggling flips the pinned state (behavior, not just chrome).
    if let Some(w) = tree.widget_mut(check)
        && let WidgetKind::Checkbox { checked, .. } = &mut w.kind
    {
        *checked = false;
    }
    let snap = widget_kit::a11y::a11y_snapshot(&tree);
    assert!(
        snap.contains("Checkbox \"compact\" [unchecked]"),
        "the unchecked state is pinned: {snap}"
    );
}

/// Oracle (S6 focus-order leg): the Tab chain over a mixed tree
/// visits exactly the focusable widgets in tree order and wraps.
#[test]
fn focus_order_pin() {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let plain = tree.push(WidgetKind::Label {
        text: "static".to_string(),
        px_size: 12.0,
    });
    tree.add_child(root, plain);
    let button = tree.push(WidgetKind::Button {
        label: "first".to_string(),
        action: 1,
    });
    tree.add_child(root, button);
    let menu = tree.push(WidgetKind::Menu {
        items: vec!["m".to_string()],
        actions: vec![1],
        selected: 0,
    });
    tree.add_child(root, menu);
    let check = tree.push(WidgetKind::Checkbox {
        label: "second".to_string(),
        checked: false,
    });
    tree.add_child(root, check);
    tree.compute(Size2D {
        width: 200.0,
        height: 160.0,
    });

    let focused_label = |tree: &WidgetTree| -> String {
        let Some(r) = tree.focus() else {
            return String::new();
        };
        match tree.widget(r).map(|w| &w.kind) {
            Some(WidgetKind::Button { label, .. }) | Some(WidgetKind::Checkbox { label, .. }) => {
                label.clone()
            }
            Some(WidgetKind::Menu {
                items, selected, ..
            }) => items.get(*selected).cloned().unwrap_or_default(),
            _ => String::new(),
        }
    };

    // The chain: button -> menu -> checkbox -> wrap to button.
    let mut order = Vec::new();
    for _ in 0..4 {
        tree.focus_next();
        order.push(focused_label(&tree));
    }
    assert_eq!(
        order,
        vec![
            "first".to_string(),
            "m".to_string(),
            "second".to_string(),
            "first".to_string()
        ],
        "the focus order is pinned and wraps"
    );
}
