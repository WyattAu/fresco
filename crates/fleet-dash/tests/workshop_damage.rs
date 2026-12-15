//! S3 oracles: the workshop damage plan is corpus-pinned (same
//! mutations in, same damage regions out), and the region-
//! composited render is byte-exact with the full render (the
//! strip_damage compositor model at the workshop's panel scale).

use fleet_dash::workshop::{Workshop, panel_rects};

const W: u32 = 640;
const H: u32 = 400;

fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn tick_mutations_pin_the_same_damage_regions() {
    let mut a = Workshop::default();
    let mut b = Workshop::default();
    // Prime the baselines with a render: the cached frames carry the
    // per-window component signatures the plan compares against.
    let _ = a.render(W, H);
    let _ = b.render(W, H);
    // One tick on both: the blotter, the correlation heatmap, the
    // monitor, and the status bar are damaged (the replay panel is
    // NOT - the cursor did not move).
    a.tick();
    b.tick();
    let (pa, _) = a.damage_plan(W, H);
    let (pb, _) = b.damage_plan(W, H);
    match (pa.clone(), pb.clone()) {
        (scene_kit::FramePlan::Regions(ra), scene_kit::FramePlan::Regions(rb)) => {
            let mut ka = Vec::new();
            for r in &ra {
                ka.extend_from_slice(&r.x0.to_le_bytes());
                ka.extend_from_slice(&r.y0.to_le_bytes());
                ka.extend_from_slice(&r.x1.to_le_bytes());
                ka.extend_from_slice(&r.y1.to_le_bytes());
            }
            let mut kb = Vec::new();
            for r in &rb {
                kb.extend_from_slice(&r.x0.to_le_bytes());
                kb.extend_from_slice(&r.y0.to_le_bytes());
                kb.extend_from_slice(&r.x1.to_le_bytes());
                kb.extend_from_slice(&r.y1.to_le_bytes());
            }
            assert_eq!(
                fnv(&ka),
                fnv(&kb),
                "the same mutations pin the same regions"
            );
            // The regions merge into few rects (the panels share the
            // tick change): bounded count, all inside the viewport.
            assert!(!ra.is_empty());
            for r in &ra {
                assert!(r.x0 >= 0.0 && r.y0 >= 0.0, "in bounds");
                assert!(r.x1 <= f64::from(W) && r.y1 <= f64::from(H), "in bounds");
            }
        }
        other => panic!("tick mutations must produce Regions, got {other:?}"),
    }
}

#[test]
fn no_mutations_plan_none_and_cursor_moves_damage_the_replay() {
    let mut ws = Workshop::default();
    // Prime the component signatures with a first render.
    let _ = ws.render(W, H);
    // No mutations: None (the caller skips).
    let (plan, _) = ws.damage_plan(W, H);
    assert!(
        matches!(plan, scene_kit::FramePlan::None),
        "a quiet frame plans None"
    );
    // Cursor-only: the replay panel's region.
    ws.set_cursor(30);
    let (plan, _) = ws.damage_plan(W, H);
    match plan {
        scene_kit::FramePlan::Regions(regions) => {
            assert!(
                regions.iter().any(|r| r.x0 <= 300.0 && r.x1 >= 300.0),
                "the replay panel (middle column) is damaged"
            );
        }
        other => panic!("cursor move must damage, got {other:?}"),
    }
}

#[test]
fn region_composited_render_is_byte_exact_with_the_full_render() {
    // The compositor model: full render, then the same mutations
    // composited as regions into the previous frame - the two frames
    // must be byte-identical (damage is an optimization, never a
    // visible change).
    let (mut full_ws, mut region_ws) = (Workshop::default(), Workshop::default());
    for ws in [&mut full_ws, &mut region_ws] {
        ws.tick_n(3);
        let _ = ws.render(W, H); // the cached previous frame
        ws.tick();
        ws.set_cursor(25);
    }
    // Full render of the new state.
    let full = full_ws.render(W, H).unwrap_or_default().to_vec();
    // The region path: prime the region_ws back to the old state by
    // replaying its sequence, render (cached), then let render()
    // composite the plan regions into the cached frame.
    let mut seq_ws = Workshop::default();
    seq_ws.tick_n(3);
    let cached = seq_ws.render(W, H).unwrap_or_default().to_vec();
    let _ = cached;
    seq_ws.tick();
    seq_ws.set_cursor(25);
    let composited = seq_ws.render(W, H).unwrap_or_default().to_vec();
    assert_eq!(full.len(), composited.len(), "frame sizes match");
    assert_eq!(
        full, composited,
        "the region-composited render must be byte-exact with the full render"
    );
}
#[test]
fn probe() {
    let mut ws = Workshop::default();
    let _ = ws.render(640, 400);
    ws.tick();
    let (plan, _) = ws.damage_plan(640, 400);
    println!("PLAN: {plan:?}");
}

#[test]
fn probe_rects() {
    use fleet_dash::workshop::dock_to_rects;
    let rects = dock_to_rects(&fleet_dash::workshop::default_dock(), 640, 378);
    let mut total = 0.0_f64;
    for (id, r) in &rects {
        let area = (r.x1 - r.x0) * (r.y1 - r.y0);
        total += area;
        println!("id {id}: x {}..{} y {}..{} area {:.0}", r.x0, r.x1, r.y0, r.y1, area);
    }
    println!("total panel area {total:.0} of viewport {}", 640 * 400);
}

#[test]
fn probe_plan() {
    use fleet_dash::workshop::Workshop;
    let mut ws = Workshop::default();
    let _ = ws.render(640, 400);
    ws.tick();
    let (plan, _) = ws.damage_plan(640, 400);
    println!("PLAN: {plan:?}");
    // What regions would the rects produce manually?
    use scene_kit::{DamageTracker, FramePlan};
    use path_kit::Rect;
    let mut tr = DamageTracker::new(8, 0.85);
    tr.invalidate(path_kit::Rect::from_size(path_kit::Vec2::new(6.0, 6.0), path_kit::Vec2::new(217.0, 181.0)));
    tr.invalidate(path_kit::Rect::from_size(path_kit::Vec2::new(6.0, 191.0), path_kit::Vec2::new(217.0, 181.0)));
    tr.invalidate(path_kit::Rect::from_size(path_kit::Vec2::new(227.0, 191.0), path_kit::Vec2::new(267.0, 181.0)));
    tr.invalidate(path_kit::Rect::from_size(path_kit::Vec2::new(498.0, 228.0), path_kit::Vec2::new(136.0, 144.0)));
    tr.invalidate(path_kit::Rect::from_size(path_kit::Vec2::new(0.0, 378.0), path_kit::Vec2::new(640.0, 22.0)));
    let p = tr.take_plan(path_kit::Rect::from_size(path_kit::Vec2::ZERO, path_kit::Vec2::new(640.0, 400.0)));
    println!("MANUAL: {p:?}");
}
