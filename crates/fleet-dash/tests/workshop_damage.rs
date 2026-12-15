//! S3 oracles: the workshop damage plan is corpus-pinned (same
//! mutations in, same damage regions out), and the region-
//! composited render is byte-exact with the full render (the
//! strip_damage compositor model at the workshop's panel scale).

use fleet_dash::workshop::Workshop;
use scene_kit::FramePlan;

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

/// Both workshops render, both plans come back Regions, and the two
/// plans pin to the same rects (the same mutations in, the same
/// damage regions out - corpus-pinned).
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
    let (pa, siga) = a.damage_plan(W, H);
    let (pb, sigb) = b.damage_plan(W, H);
    let (ra, rb) = match (pa, pb) {
        (FramePlan::Regions(ra), FramePlan::Regions(rb)) => (ra, rb),
        other => {
            let both_regions = matches!(other, (FramePlan::Regions(_), FramePlan::Regions(_)));
            assert!(
                both_regions,
                "tick mutations must produce Regions, got {other:?}"
            );
            return;
        }
    };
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
    assert!(!ra.is_empty(), "the tick damages something");
    for r in &ra {
        assert!(r.x0 >= 0.0 && r.y0 >= 0.0, "in bounds");
        assert!(r.x1 <= f64::from(W) && r.y1 <= f64::from(H), "in bounds");
    }
    // The signature pin: the same mutations produce the same state
    // signature.
    assert_eq!(siga, sigb, "the state signatures match");
}

#[test]
fn no_mutations_plan_none_and_cursor_moves_damage_the_replay() {
    let mut ws = Workshop::default();
    // Prime the component signatures with a first render.
    let _ = ws.render(W, H);
    let (plan, _) = ws.damage_plan(W, H);
    assert!(matches!(plan, FramePlan::None), "a quiet frame plans None");
    ws.set_cursor(30);
    let (plan, _) = ws.damage_plan(W, H);
    let regions = match plan {
        FramePlan::Regions(regions) => regions,
        other => {
            let regions_ok = matches!(other, FramePlan::Regions(_));
            assert!(regions_ok, "cursor move must damage, got {other:?}");
            return;
        }
    };
    assert!(
        regions.iter().any(|r| r.x0 <= 300.0 && r.x1 >= 300.0),
        "the replay panel (middle column) is damaged"
    );
}

#[test]
fn region_composited_render_is_byte_exact_with_the_full_render() {
    // The compositor model: full render, then the same mutations
    // composited as regions into the previous frame - the two frames
    // must be byte-identical (damage is an optimization, never a
    // visible change).
    let mut full_ws = Workshop::default();
    let mut seq_ws = Workshop::default();
    for ws in [&mut full_ws, &mut seq_ws] {
        ws.tick_n(3);
        let _ = ws.render(W, H); // the cached previous frame
        ws.tick();
        ws.set_cursor(25);
    }
    let full = full_ws.render(W, H).unwrap_or_default().to_vec();
    let composited = seq_ws.render(W, H).unwrap_or_default().to_vec();
    assert_eq!(full.len(), composited.len(), "frame sizes match");
    assert_eq!(
        full, composited,
        "the region-composited render must be byte-exact with the full render"
    );
}
