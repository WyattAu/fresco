//! A-02 oracles: independent windows over one workspace state. Two
//! views (different dims) present the same workshop; the same
//! action sequence re-renders both (the sig covers dims, so each
//! window presents independently); each window's frames are
//! twin-deterministic (same-run instance equality - the recorded
//! doctrine for text-bearing frames). The winit multi-window
//! plumbing (Vec<WindowAttrs> routed by window id to one sink)
//! exists in window-kit; this pins the shared-state contract the
//! bin wires on device.

use fleet_dash::workshop::Workshop;

#[test]
fn two_windows_share_one_state_and_pin_per_window() {
    let mut ws = Workshop::default();
    ws.tick_n(5);
    // Window A (the desk monitor) renders, then window B (the laptop
    // view) at different dims: the dims are part of the frame
    // signature, so each window presents independently.
    let a1 = ws.render(640, 400).map(|r| r.to_vec());
    let b1 = ws.render(320, 240).map(|r| r.to_vec());
    assert!(a1.is_some(), "window A renders");
    assert!(b1.is_some(), "window B renders");
    // Re-render each window unchanged: skipped (each holds its own
    // last frame).
    assert!(ws.render(640, 400).is_none(), "A holds its frame");
    assert!(ws.render(320, 240).is_none(), "B holds its frame");
    // One shared action: a single tick re-renders BOTH windows.
    ws.tick();
    let a2 = ws.render(640, 400).map(|r| r.to_vec());
    let b2 = ws.render(320, 240).map(|r| r.to_vec());
    assert!(a2.is_some(), "the shared tick re-renders A");
    assert!(b2.is_some(), "the shared tick re-renders B");
    assert_ne!(a1, a2, "A's frame moved with the state");
    assert_ne!(b1, b2, "B's frame moved with the state");
    // The windows show the same state at different scales: distinct
    // frames. Per-window corpus pins are SAME-RUN TWIN pins (the
    // recorded doctrine: cross-run pins over text-bearing frames
    // drift between runner AA environments) - a twin workshop at
    // the same state renders each window byte-identically.
    assert_ne!(a1, b1, "different dims, different frames");
    let mut twin = Workshop::default();
    twin.tick_n(5);
    let ta = twin.render(640, 400).map(|r| r.to_vec());
    let tb = twin.render(320, 240).map(|r| r.to_vec());
    assert_eq!(a1, ta, "window A's frame is twin-deterministic");
    assert_eq!(b1, tb, "window B's frame is twin-deterministic");
    // Cursor scrub determinism holds per window too.
    ws.set_cursor(50);
    let sa = ws.render(640, 400).map(|r| r.to_vec());
    let sb = ws.render(320, 240).map(|r| r.to_vec());
    assert!(
        sa.is_some() && sb.is_some(),
        "the scrub reaches both windows"
    );
}
