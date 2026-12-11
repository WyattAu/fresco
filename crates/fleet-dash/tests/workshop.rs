//! A-01 oracles: the workshop layout is deterministic, the composed
//! render is signature-skipped (repeat inputs = no paint), inputs
//! changing = re-render, and double-render equality holds on both
//! the tick and cursor paths.

use fleet_dash::workshop::{Workshop, panel_rects};

#[test]
fn panel_layout_is_deterministic_and_sane() {
    let (replay, ladder, blotter, heat) = panel_rects(900, 600);
    // Right column: replay above heatmap. Left column: ladder above
    // blotter. Columns share edges; rows share edges.
    assert!(replay.y1 <= heat.y0 + 1.0, "replay above heatmap");
    assert!(ladder.y1 <= blotter.y0 + 1.0, "ladder above blotter");
    assert_eq!(replay.x0, heat.x0, "right column aligned");
    assert_eq!(ladder.x0, blotter.x0, "left column aligned");
    // All panels inside the workspace and non-empty.
    for (name, r) in [
        ("replay", replay),
        ("ladder", ladder),
        ("blotter", blotter),
        ("heat", heat),
    ] {
        assert!(r.x0 >= 0.0 && r.y0 >= 0.0, "{name} starts off-canvas");
        assert!(r.x1 <= 900.0 && r.y1 <= 600.0, "{name} ends off-canvas");
        assert!(r.width() > 0.0 && r.height() > 0.0, "{name} is empty");
    }
    // Deterministic: same dims, same rects.
    assert_eq!(panel_rects(900, 600), (replay, ladder, blotter, heat));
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
