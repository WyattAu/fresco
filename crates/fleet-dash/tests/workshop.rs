//! A-01 oracles: the workshop layout is deterministic, the composed
//! render is signature-skipped (repeat inputs = no paint), inputs
//! changing = re-render, and double-render equality holds on both
//! the tick and cursor paths.

use fleet_dash::workshop::{Workshop, panel_rects};

#[test]
fn panel_layout_is_deterministic_and_sane() {
    let (replay, ladder, blotter) = panel_rects(900, 600);
    // Replay owns the right half.
    assert!(replay.x0 > ladder.x1, "replay starts right of the ladder");
    // Ladder top-left, blotter below it, same left edge and width.
    assert_eq!(ladder.x0, blotter.x0);
    assert_eq!(ladder.width(), blotter.width());
    assert!(ladder.y0 < blotter.y0, "ladder above blotter");
    // All panels inside the workspace.
    for (name, r) in [("replay", replay), ("ladder", ladder), ("blotter", blotter)] {
        assert!(r.x0 >= 0.0 && r.y0 >= 0.0, "{name} starts off-canvas");
        assert!(r.x1 <= 900.0 && r.y1 <= 600.0, "{name} ends off-canvas");
        assert!(r.width() > 0.0 && r.height() > 0.0, "{name} is empty");
    }
    // Deterministic: same dims, same rects.
    let (r2, l2, b2) = panel_rects(900, 600);
    assert_eq!((r2, l2, b2), (replay, ladder, blotter));
    // Sanity on the Rect type: width is x1 - x0.
    assert!((replay.width() - (replay.x1 - replay.x0)).abs() < 1e-9);
}

#[test]
fn workshop_renders_once_per_input_change() {
    let mut ws = Workshop::default();
    let (w, h) = (640_u32, 400_u32);

    // Frame 1: renders.
    let first = ws.render(w, h);
    assert!(first.is_some(), "the first frame must render");

    // Frames 2+: no tick, no cursor move - skipped.
    assert!(ws.render(w, h).is_none(), "unchanged inputs must skip");
    assert!(ws.render(w, h).is_none());

    // A blotter tick re-renders.
    ws.tick();
    let out = ws.render(w, h);
    assert!(out.is_some(), "a tick must re-render");

    // No further change - skipped again.
    assert!(
        ws.render(w, h).is_none(),
        "still unchanged after the render"
    );

    // A cursor move re-renders.
    ws.set_cursor(100);
    let out = ws.render(w, h);
    assert!(out.is_some(), "a cursor move must re-render");
    let rendered_len = out.map(|b| b.len()).unwrap_or(0);
    assert_eq!(rendered_len, 640 * 400 * 4, "the frame covers the canvas");
}

#[test]
fn workshop_double_render_is_deterministic() {
    // Two workshops, same inputs: byte-identical surfaces.
    let mut a = Workshop::default();
    let mut b = Workshop::default();
    a.tick();
    a.set_cursor(64);
    b.tick();
    b.set_cursor(64);
    let bytes_a = a.render(640, 400).unwrap_or_default();
    let bytes_b = b.render(640, 400).unwrap_or_default();
    assert_eq!(
        bytes_a, bytes_b,
        "same inputs must produce byte-identical workshop frames"
    );
    // Non-trivial content: the frame is not empty.
    assert!(bytes_a.len() == 640 * 400 * 4);
}
