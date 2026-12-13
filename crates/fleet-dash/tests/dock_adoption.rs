//! A-01 dock-adoption oracles: the dock tree is the workshop's
//! panel geometry source of truth. The default dock reproduces the
//! canonical layout, splitter moves re-render through the
//! signature, saved layouts round-trip, and malformed serials are
//! rejected without disturbing the running workshop.

use fleet_dash::workshop::{Split, Workshop, default_dock, dock_to_rects, panel_rects};

fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn the_default_dock_is_the_canonical_layout() {
    // The dock laid out at 900x600 must reproduce panel_rects
    // exactly - one source of truth.
    let via_fn = panel_rects(900, 600);
    let rects = dock_to_rects(&default_dock(), 900, 600);
    let get = |id: usize| rects.iter().find(|(p, _)| *p == id).map(|(_, r)| *r);
    let (replay, ladder, blotter, heat, ticket, monitor) = via_fn;
    assert_eq!(get(0), Some(replay), "replay rect from the dock");
    assert_eq!(get(1), Some(ladder), "ladder rect from the dock");
    assert_eq!(get(2), Some(blotter), "blotter rect from the dock");
    assert_eq!(get(3), Some(heat), "heat rect from the dock");
    assert_eq!(get(4), Some(ticket), "ticket rect from the dock");
    assert_eq!(get(5), Some(monitor), "monitor rect from the dock");
}

#[test]
fn the_default_layout_saves_to_a_pinned_corpus() {
    let saved = default_dock().save();
    let pin = fnv(saved.as_bytes());
    const PIN: u64 = 8_284_749_460_242_974_561;
    assert_eq!(pin, PIN, "the default layout corpus drifted");
}

#[test]
fn a_splitter_move_renders_through_the_signature() {
    let mut ws = Workshop::default();
    let (w, h) = (640_u32, 400_u32);
    let before = ws.render(w, h).map(|r| r.to_vec());
    assert!(before.is_some());
    // Unchanged: skipped.
    assert!(ws.render(w, h).is_none());
    // Move the rail splitter: the ratio is scene state, so the
    // compositor must re-render.
    let rail_before = ws.dock().save();
    ws.set_split(Split::RailRow, 0.8);
    assert_ne!(ws.dock().save(), rail_before, "the ratio moved");
    let after = ws.render(w, h);
    assert!(after.is_some(), "a splitter move must re-render");
    // The ticket/monitor boundary moved with it.
    let rects = dock_to_rects(ws.dock(), w, h - 22);
    let ticket = rects.iter().find(|(p, _)| *p == 4).map(|(_, r)| *r);
    let monitor = rects.iter().find(|(p, _)| *p == 5).map(|(_, r)| *r);
    assert!(
        ticket.is_some() && monitor.is_some(),
        "the rail panels must exist"
    );
    let moved = ticket
        .zip(monitor)
        .is_some_and(|(t, m)| t.height() > m.height());
    assert!(moved, "0.8 gives the ticket more room");
}

#[test]
fn saved_layouts_round_trip_through_the_workshop() {
    let mut ws = Workshop::default();
    ws.set_split(Split::Columns, 0.4);
    ws.set_split(Split::RailRow, 0.7);
    let saved = ws.dock_save();
    let rects_before = dock_to_rects(ws.dock(), 800, 500);
    // A fresh workshop loads the saved layout.
    let mut fresh = Workshop::default();
    assert!(fresh.dock_load(&saved), "a canonical save must load");
    assert_eq!(
        dock_to_rects(fresh.dock(), 800, 500),
        rects_before,
        "the loaded layout must reproduce the saved geometry"
    );
    // Malformed input is rejected and the dock survives.
    assert!(!fresh.dock_load("h(nan,leaf(0),leaf(1))"));
    assert_eq!(dock_to_rects(fresh.dock(), 800, 500), rects_before);
}
