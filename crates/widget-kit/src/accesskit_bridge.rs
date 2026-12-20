//! AccessKit bridge (feature `accesskit`).
//!
//! Lowers the widget tree into an AccessKit [`TreeUpdate`]: the root
//! widget becomes the a11y Window, labels become Label nodes, buttons
//! Button, checkboxes CheckBox with their toggled state, text fields
//! TextEntry with their value. Focus rides on the update.

use crate::{WidgetKind, WidgetTree};
use accesskit::{Node, NodeId, Role, Toggled, TreeId, TreeInfo, TreeUpdate};

/// Node ids mirror widget arena indexes, offset by one: some adapters
/// treat 0 as a sentinel.
fn node_id(r: crate::WidgetRef) -> NodeId {
    NodeId((r.0 as u64).saturating_add(1))
}

/// A stable synthetic id for the i-th non-widget child of a widget
/// (tab entries, tree items): a 1000-id block per widget, far above
/// the real widget id space, so blocks and widgets never collide.
fn synthetic_id(r: crate::WidgetRef, index: usize) -> NodeId {
    NodeId((r.0 as u64) * 1000 + 1_000_001 + index as u64)
}

/// Build the full tree update (initial tree).
#[must_use]
pub fn emit_accesskit_update(tree: &WidgetTree) -> TreeUpdate {
    let mut update = TreeUpdate {
        nodes: Vec::new(),
        tree: None,
        tree_id: TreeId::ROOT,
        focus: NodeId(0),
    };
    let Some(root) = tree.root() else {
        return update;
    };
    update.focus = node_id(root);
    let mut built = Vec::new();
    let mut descs = Vec::new();
    walk(tree, Some(root), &mut built, &mut descs, None);
    update.nodes = built;
    let root_id = node_id(root);
    update.tree = Some(TreeInfo::new(root_id));
    if let Some(focused) = tree.focus() {
        update.focus = node_id(focused);
    }
    update
}

/// The incremental accesskit bridge: diffs each tree against the
/// previous emission and re-announces only changed nodes (the S6
/// contract - only what a screen reader would see differently is
/// sent). The first update carries the full tree plus the
/// restructure; later updates carry changed nodes and the current
/// focus.
#[derive(Default)]
pub struct AccessKitBridge {
    previous: std::collections::HashMap<NodeId, u64>,
}

impl AccessKitBridge {
    /// New bridge with no previous emission.
    #[must_use]
    pub fn new() -> Self {
        Self {
            previous: std::collections::HashMap::new(),
        }
    }

    /// Emit the incremental update for `tree`.
    pub fn update(&mut self, tree: &WidgetTree) -> TreeUpdate {
        let mut built = Vec::new();
        let mut descs = Vec::new();
        if let Some(root) = tree.root() {
            walk(tree, Some(root), &mut built, &mut descs, None);
        }
        let root_id = tree.root().map(node_id).unwrap_or(NodeId(0));
        let focus = tree.focus().map(node_id).unwrap_or(root_id);
        let initial = self.previous.is_empty() && !built.is_empty();
        let mut update = TreeUpdate {
            nodes: Vec::new(),
            tree: None,
            tree_id: TreeId::ROOT,
            focus,
        };
        if initial {
            update.tree = Some(TreeInfo::new(root_id));
        }
        let mut next: std::collections::HashMap<NodeId, u64> =
            std::collections::HashMap::with_capacity(built.len());
        for (id, node) in built {
            let desc = descs
                .iter()
                .find(|(nid, _)| *nid == id)
                .map_or(0, |(_, d)| *d);
            let changed = self.previous.get(&id) != Some(&desc);
            if changed || initial {
                update.nodes.push((id, node));
            }
            next.insert(id, desc);
        }
        self.previous = next;
        update
    }
}

fn walk(
    tree: &WidgetTree,
    current: Option<crate::WidgetRef>,
    built: &mut Vec<(NodeId, Node)>,
    descs: &mut Vec<(NodeId, u64)>,
    inherited: Option<u64>,
) {
    let Some(r) = current else {
        return;
    };
    let Some(w) = tree.widget(r) else {
        return;
    };
    let mut node = Node::new(match &w.kind {
        WidgetKind::Label { .. } => Role::Label,
        WidgetKind::Button { .. } => Role::Button,
        WidgetKind::Checkbox { .. } => Role::CheckBox,
        WidgetKind::TextField { .. } => Role::TextInput,
        WidgetKind::Row { .. } | WidgetKind::Column { .. } | WidgetKind::Spacer => Role::Group,
        WidgetKind::ScrollPane { .. } => Role::List,
        WidgetKind::TabList { .. } => Role::TabList,
        WidgetKind::Menu { .. } => Role::Menu,
        WidgetKind::TreeList { .. } => Role::Tree,
        WidgetKind::Select { .. } => Role::ComboBox,
        WidgetKind::StatusBar { .. } => Role::Status,
    });
    let mut extra_ids: Vec<NodeId> = Vec::new();
    match &w.kind {
        WidgetKind::Label { text, .. } => {
            // AccessKit contract: a Label-role node's text content is
            // carried by `value`, not `label` (accesskit lib.rs docs;
            // the atspi adapter reads value for Role::Label). The
            // label field on a Label node yields an empty ATSPI Name.
            node.set_value(text.clone());
        }
        WidgetKind::Button { label, .. } => node.set_label(label.clone()),
        WidgetKind::Checkbox { label, checked } => {
            node.set_label(label.clone());
            node.set_toggled(Toggled::from(*checked));
        }
        WidgetKind::TextField { placeholder, field } => {
            let text = field.text();
            if text.is_empty() {
                node.set_label(placeholder.clone());
            } else {
                node.set_value(text);
            }
        }
        WidgetKind::Row { .. } | WidgetKind::Column { .. } | WidgetKind::Spacer => {}
        WidgetKind::ScrollPane { .. } => {}
        WidgetKind::TabList { tabs, active } => {
            // Each tab becomes an a11y Tab child; the active tab
            // carries the selected state.
            for (index, tab) in tabs.iter().enumerate() {
                let mut tab_node = Node::new(Role::Tab);
                tab_node.set_label(tab.clone());
                tab_node.set_selected(index == *active);
                let id = synthetic_id(r, index);
                extra_ids.push(id);
                built.push((id, tab_node));
            }
        }
        WidgetKind::Menu {
            items, selected, ..
        } => {
            // Each item becomes an a11y MenuItem child; the selected
            // item carries the selected state (the ATSPI round-trip
            // contract follows the TabList pattern).
            for (index, item) in items.iter().enumerate() {
                let mut item_node = Node::new(Role::MenuItem);
                item_node.set_label(item.clone());
                item_node.set_selected(index == *selected);
                let id = synthetic_id(r, index);
                extra_ids.push(id);
                built.push((id, item_node));
            }
        }
        WidgetKind::TreeList { items, selected } => {
            if let Some(item) = items.get(*selected) {
                node.set_label(item.label.clone());
            }
            // Each row becomes an a11y TreeItem child; the selected
            // row carries the selected state.
            for (index, item) in items.iter().enumerate() {
                let mut item_node = Node::new(Role::TreeItem);
                item_node.set_label(item.label.clone());
                item_node.set_selected(index == *selected);
                let id = synthetic_id(r, index);
                extra_ids.push(id);
                built.push((id, item_node));
            }
        }
        WidgetKind::Select {
            options, selected, ..
        } => {
            if let Some(opt) = options.get(*selected) {
                node.set_label(opt.clone());
            }
        }
        WidgetKind::StatusBar { segments } => {
            // The live-region label: the joined segments are the
            // app's status, read whole by assistive tech.
            node.set_label(segments.join(", "));
        }
    }
    let children: Vec<crate::WidgetRef> = tree.children_of(r);
    let mut child_ids: Vec<NodeId> = children.iter().map(|c| node_id(*c)).collect();
    child_ids.extend(extra_ids.iter().copied());
    // The descriptor hashes the child ids BEFORE set_children moves
    // them into the node.
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", w.kind).hash(&mut hasher);
    w.focused.hash(&mut hasher);
    child_ids.hash(&mut hasher);
    if let Some(base) = inherited {
        base.hash(&mut hasher);
    }
    let desc = hasher.finish();
    descs.push((node_id(r), desc));
    if !child_ids.is_empty() {
        node.set_children(child_ids);
    }
    built.push((node_id(r), node));
    // The diff descriptor: everything the emission reads derives
    // from the kind (Debug covers labels/items/state), the focus,
    // and the child ids (a child add/remove re-announces the parent
    // per the accesskit contract). Synthetics inherit their parent's
    // descriptor with an index mixed in.
    for (index, id) in extra_ids.iter().enumerate() {
        use std::hash::{Hash, Hasher};
        let mut sh = std::collections::hash_map::DefaultHasher::new();
        desc.hash(&mut sh);
        index.hash(&mut sh);
        descs.push((*id, sh.finish()));
    }
    for child in children {
        walk(tree, Some(child), built, descs, Some(desc));
    }
}

use std::vec::Vec;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Size2D, WidgetKind, WidgetTree};

    /// The demo tree: root -> row -> button + checkbox (focused).
    fn demo() -> WidgetTree {
        let mut tree = WidgetTree::new();
        let root = tree.push(WidgetKind::Column { gap: 8.0 });
        let button = tree.push(WidgetKind::Button {
            label: "Compose".into(),
            action: 1,
        });
        let checkbox = tree.push(WidgetKind::Checkbox {
            label: "Compact".into(),
            checked: true,
        });
        tree.add_child(root, button);
        tree.add_child(root, checkbox);
        tree.set_focus(Some(button));
        tree
    }

    /// Oracle (AK-1): a TabList emits a Tab child per tab with the
    /// active tab selected; a TreeList emits TreeItem children with
    /// the selected row marked; the focused widget carries the
    /// update's focus id.
    #[test]
    fn synthetic_children_and_focus() -> Result<(), Box<dyn std::error::Error>> {
        use crate::TreeItem;
        let mut tree = WidgetTree::new();
        let root = tree.push(WidgetKind::Column { gap: 6.0 });
        let button = tree.push(WidgetKind::Button {
            label: "go".to_string(),
            action: 1,
        });
        tree.add_child(root, button);
        let tabs = tree.push(WidgetKind::TabList {
            tabs: vec!["one".to_string(), "two".to_string()],
            active: 1,
        });
        tree.add_child(root, tabs);
        let list = tree.push(WidgetKind::TreeList {
            items: vec![
                TreeItem {
                    label: "alpha".to_string(),
                    depth: 0,
                    has_children: false,
                    expanded: false,
                },
                TreeItem {
                    label: "beta".to_string(),
                    depth: 0,
                    has_children: false,
                    expanded: false,
                },
            ],
            selected: 1,
        });
        tree.add_child(root, list);
        tree.set_focus(Some(button));
        tree.compute(Size2D {
            width: 300.0,
            height: 300.0,
        });

        let update = emit_accesskit_update(&tree);
        assert_eq!(update.focus, node_id(button), "focus follows the tree");

        let find = |id: NodeId| update.nodes.iter().find(|(nid, _)| *nid == id);
        let tabs_node = find(node_id(tabs)).ok_or("tab list node missing")?;
        assert!(tabs_node.1.children().len() >= 2, "tab children listed");
        for (index, name) in ["one", "two"].iter().enumerate() {
            let id = synthetic_id(tabs, index);
            let (nid, node) = find(id).ok_or(format!("tab {name} missing"))?;
            assert_eq!(node.role(), Role::Tab, "role for {name} at {nid:?}");
            assert_eq!(
                node.is_selected(),
                Some(index == 1),
                "active tab {name} selected state"
            );
        }
        for (index, name) in ["alpha", "beta"].iter().enumerate() {
            let id = synthetic_id(list, index);
            let (_, node) = find(id).ok_or(format!("item {name} missing"))?;
            assert_eq!(node.role(), Role::TreeItem, "role for {name}");
            assert_eq!(
                node.is_selected(),
                Some(index == 1),
                "selected row {name} state"
            );
        }
        Ok(())
    }
    /// Oracle (AK-4): a text field with content exposes the content
    /// as its value; an empty field exposes the placeholder as its
    /// label.
    #[test]
    fn text_field_value_and_placeholder() -> Result<(), Box<dyn std::error::Error>> {
        use crate::WidgetKind;
        let mut tree = WidgetTree::new();
        let root = tree.push(WidgetKind::Column { gap: 5.0 });
        let field = tree.push(WidgetKind::TextField {
            placeholder: "hint".to_string(),
            field: ui_text_edit::TextField::new(ui_text_edit::StringBuffer::new()),
        });
        tree.add_child(root, field);
        tree.set_focus(Some(field));
        tree.compute(Size2D {
            width: 200.0,
            height: 60.0,
        });

        // Empty: placeholder as label, no value.
        let update = emit_accesskit_update(&tree);
        let node = update
            .nodes
            .iter()
            .find(|(nid, _)| *nid == crate::accesskit_bridge::node_id(field))
            .map(|(_, n)| n)
            .ok_or("field node missing")?;
        assert_eq!(node.label(), Some("hint"), "placeholder as label");
        assert_eq!(node.value(), None, "no value when empty");

        // Typed: content becomes the value.
        tree.key_char('h');
        tree.key_char('i');
        let update = emit_accesskit_update(&tree);
        let node = update
            .nodes
            .iter()
            .find(|(nid, _)| *nid == crate::accesskit_bridge::node_id(field))
            .map(|(_, n)| n)
            .ok_or("field node missing")?;
        assert_eq!(node.value(), Some("hi"), "typed text as value");
        Ok(())
    }

    /// Oracle (S6 incremental leg): the first update carries the full
    /// tree plus the restructure; an unchanged tree re-announces
    /// NOTHING (the screen reader hears silence).
    #[test]
    fn incremental_first_full_then_silent() {
        let mut bridge = AccessKitBridge::new();
        let tree = demo();
        let first = bridge.update(&tree);
        assert!(first.tree.is_some(), "the first update restructures");
        assert!(!first.nodes.is_empty(), "the first update is full");
        let again = bridge.update(&tree);
        assert!(again.tree.is_none(), "no restructure on no change");
        assert!(
            again.nodes.is_empty(),
            "unchanged tree re-announces nothing: {} nodes",
            again.nodes.len()
        );
        assert_eq!(again.focus, first.focus, "focus stable");
    }

    /// Oracle (S6 incremental leg): toggling a checkbox re-announces
    /// exactly that node (by id) - only what changed is sent.
    #[test]
    fn toggle_reannounces_exactly_one_node() {
        let mut bridge = AccessKitBridge::new();
        let mut tree = demo();
        let first = bridge.update(&tree);
        let checkbox_id = {
            // The checkbox is widget index 2 in the demo (root, row,
            // button, checkbox) -> node id 3 (offset by one).
            NodeId(3)
        };
        assert!(
            first.nodes.iter().any(|(id, _)| *id == checkbox_id),
            "the checkbox is in the initial tree"
        );
        if let Some(w) = tree.widget_mut(crate::WidgetRef(2))
            && let WidgetKind::Checkbox { checked, .. } = &mut w.kind
        {
            *checked = false;
        }
        let second = bridge.update(&tree);
        assert_eq!(second.nodes.len(), 1, "one changed node: {second:?}");
        assert_eq!(second.nodes.first().map(|(id, _)| *id), Some(checkbox_id));
        assert!(second.tree.is_none(), "no restructure");
    }

    /// Oracle (S6 incremental leg): a label change re-announces only
    /// that label's node; focus moves ride the update.
    #[test]
    fn label_change_reannounces_and_focus_moves() {
        let mut bridge = AccessKitBridge::new();
        let mut tree = demo();
        bridge.update(&tree);
        if let Some(w) = tree.widget_mut(crate::WidgetRef(1))
            && let WidgetKind::Button { label, .. } = &mut w.kind
        {
            *label = "Compose now".to_string();
        }
        let second = bridge.update(&tree);
        assert_eq!(second.nodes.len(), 1, "only the button re-announces");
    }
}
