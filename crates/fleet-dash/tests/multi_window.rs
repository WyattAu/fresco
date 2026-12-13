//! A-02 oracles: independent windows over one workspace state. Two
//! views (different dims) present the same workshop; the same
//! action sequence re-renders both (the sig covers dims, so each
//! window presents independently); each window's frames are
//! corpus-pinned per window. The winit multi-window plumbing
//! (Vec<WindowAttrs> routed by window id to one sink) exists in
//! window-kit; this pins the shared-state contract the bin wires
//! on device.

use fleet_dash::workshop::Workshop;

fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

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
    // frames, each pinned (the per-window corpus pins, decimal).
    assert_ne!(a1, b1, "different dims, different frames");
    let empty: Vec<u8> = Vec::new();
    let pin_a = fnv(a1.as_deref().unwrap_or(&empty));
    let pin_b = fnv(b1.as_deref().unwrap_or(&[]));
    const PIN_A: u64 = 8_819_259_777_944_941_518;
    const PIN_B: u64 = 9_074_064_398_820_822_536;
    assert_eq!(pin_a, PIN_A, "window A's corpus pin drifted");
    assert_eq!(pin_b, PIN_B, "window B's corpus pin drifted");
    // Cursor scrub determinism holds per window too.
    ws.set_cursor(50);
    let sa = ws.render(640, 400).map(|r| r.to_vec());
    let sb = ws.render(320, 240).map(|r| r.to_vec());
    assert!(
        sa.is_some() && sb.is_some(),
        "the scrub reaches both windows"
    );
}
