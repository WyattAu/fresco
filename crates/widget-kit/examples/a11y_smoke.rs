//! AK-5 smoke: build a widget tree, register it on the Linux
//! accessibility bus through the ATSPI delivery adapter, hold it for
//! a few seconds so the tree is introspectable, then exit.
//!
//! Run under a desktop session: the adapter connects to the user's
//! a11y bus (at-spi). Evidence is collected by introspecting the bus
//! while this runs.

use paint_kit::{Painter, Surface};
use widget_kit::{A11yServer, WidgetColors, WidgetKind, WidgetTree, paint_tree};

fn build() -> WidgetTree {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let title = tree.push(WidgetKind::Label {
        text: "fresco a11y smoke".to_string(),
        px_size: 16.0,
    });
    tree.add_child(root, title);
    let button = tree.push(WidgetKind::Button {
        label: "Activate".to_string(),
        action: 1,
    });
    tree.add_child(root, button);
    let checkbox = tree.push(WidgetKind::Checkbox {
        label: "Smoke checked".to_string(),
        checked: true,
    });
    tree.add_child(root, checkbox);
    let field = tree.push(WidgetKind::TextField {
        placeholder: "type here".to_string(),
        field: ui_text_edit::TextField::new(ui_text_edit::StringBuffer::new()),
    });
    tree.add_child(root, field);
    tree.set_focus(Some(field));
    tree
}

fn main() {
    println!("[a11y-smoke] building tree");
    let tree = build();
    println!("[a11y-smoke] creating ATSPI delivery server");
    let mut server = A11yServer::new("fresco-a11y-smoke");
    server.push(&tree);
    // Paint one frame so the demo tree has a live surface (the app
    // story is a real window; the smoke exercises only delivery).
    let mut surface = Surface::new(200, 120).unwrap_or_default();
    let mut painter = Painter::default();
    println!("[a11y-smoke] tree registered, holding 6 seconds for bus introspection");
    let hold: u64 = std::env::var("A11Y_HOLD_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6);
    let paint_tree_ref = tree;
    for i in 0..hold {
        println!("[a11y-smoke] {}s", i + 1);
        paint_tree(
            &paint_tree_ref,
            &mut surface,
            &mut painter,
            &WidgetColors::default(),
        );
        server.push(&paint_tree_ref);
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    let requests = server.take_action_requests();
    println!("[a11y-smoke] action requests received: {}", requests.len());
    println!("[a11y-smoke] done");
}
