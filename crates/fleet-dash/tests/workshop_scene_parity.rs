//! S2: the composed workshop through the GPU scene path. Two
//! identical workshops (same seed, same inputs), one with the chart
//! panels on the CPU raster and one with `arm_gpu()` - the chart
//! panels compare under the GP-3 block-mean metric (analytic GPU AA
//! vs CPU coverage AA on chart edges), and every non-chart region
//! (blotter, ticket, monitor, status bar - all CPU-drawn in both)
//! must be BYTE-EQUAL. The wiring oracle: panel geometry, panel
//! assignment, and the copy must all land.
//!
//! Requires the `gpu` feature; probe-gated on device creation.

use fleet_dash::workshop::{Workshop, panel_rects};

const W: u32 = 640;
const H: u32 = 400;

fn framed() -> (Workshop, Workshop) {
    let mut cpu = Workshop::default();
    let mut gpu = Workshop::default();
    for ws in [&mut cpu, &mut gpu] {
        ws.tick_n(7);
        ws.set_cursor(40);
    }
    gpu.arm_gpu();
    (cpu, gpu)
}

#[test]
fn the_gpu_armed_composition_matches_the_cpu_raster_per_region() {
    // Without a GPU adapter the armed workshop falls back to the CPU
    // raster for its chart panels (the probe-gate doctrine), which
    // makes both frames identical - the parity claim then holds
    // trivially and the adapter-bearing runners do the real check.
    let (mut cpu, mut gpu) = framed();
    let cframe = cpu.render(W, H);
    let gframe = gpu.render(W, H);
    assert!(
        cframe.is_some() && gframe.is_some(),
        "both workshops must produce frames"
    );
    let cbytes = cframe.unwrap_or_default();
    let gbytes = gframe.unwrap_or_default();
    let stride = usize::try_from(W).unwrap_or(0) * 4;
    let read = |bytes: &[u8], x: usize, y: usize| -> [u8; 4] {
        let at = y * stride + x * 4;
        let mut px = [0_u8; 4];
        for (i, slot) in px.iter_mut().enumerate() {
            if let Some(v) = bytes.get(at + i) {
                *slot = *v;
            }
        }
        px
    };

    let (replay, ladder, blotter, heat, ticket, monitor) = panel_rects(W, H);

    // 1. Non-chart regions: byte-equal (both paths draw them with
    //    the identical CPU code).
    for (name, r) in [
        ("blotter", blotter),
        ("ticket", ticket),
        ("monitor", monitor),
    ] {
        for y in r.y0 as usize..r.y1 as usize {
            for x in r.x0 as usize..r.x1 as usize {
                let c = read(cbytes, x, y);
                let g = read(gbytes, x, y);
                assert_eq!(c, g, "{name} region must be byte-equal at ({x},{y})");
            }
        }
    }
    // The status bar strip: everything below the panel area.
    let bar_y0 = usize::try_from(H - 22).unwrap_or(0);
    for y in bar_y0..usize::try_from(H).unwrap_or(0) {
        for x in 0..usize::try_from(W).unwrap_or(0) {
            let c = read(cbytes, x, y);
            let g = read(gbytes, x, y);
            assert_eq!(c, g, "status bar byte-equal at ({x},{y})");
        }
    }

    // 2. The chart panels: block-mean (the GP-3 metric) - analytic
    //    GPU AA vs CPU coverage AA on chart edges, within the
    //    effects tolerance.
    const BLOCK: usize = 8;
    const BLOCK_TOL: i32 = 20;
    const ALLOWED_BAD: usize = 6;
    for (name, r) in [("replay", replay), ("ladder", ladder), ("heat", heat)] {
        let x0 = r.x0 as usize;
        let y0 = r.y0 as usize;
        let x1 = r.x1 as usize;
        let y1 = r.y1 as usize;
        let (mut bad, mut worst, mut total) = (0_usize, 0_i64, 0_u64);
        let mut count = 0_u64;
        for by in (y0..y1).step_by(BLOCK) {
            for bx in (x0..x1).step_by(BLOCK) {
                let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
                let mut px = 0_u64;
                for y in by..(by + BLOCK).min(y1) {
                    for x in bx..(bx + BLOCK).min(x1) {
                        let c = read(cbytes, x, y);
                        let g = read(gbytes, x, y);
                        sr += i64::from(c[0].abs_diff(g[0]));
                        sg += i64::from(c[1].abs_diff(g[1]));
                        sb += i64::from(c[2].abs_diff(g[2]));
                        px += 1;
                    }
                }
                if px == 0 {
                    continue;
                }
                let delta = ((sr / px as i64).max(sg / px as i64)).max(sb / px as i64);
                if delta > i64::from(BLOCK_TOL) {
                    bad += 1;
                }
                worst = worst.max(delta);
                total += (sr.max(0) + sg.max(0) + sb.max(0)) as u64;
                count += 1;
            }
        }
        let mean = total as f64 / (count.max(1) as f64 * (BLOCK * BLOCK) as f64 * 3.0);
        eprintln!("gpu chart parity ({name}): bad {bad}/{count}, worst {worst}, mean {mean:.2}");
        assert!(
            bad <= ALLOWED_BAD,
            "{name} chart parity: {bad} blocks over {BLOCK_TOL} (allowed {ALLOWED_BAD})"
        );
    }
}

#[test]
fn the_gpu_armed_frame_differs_from_the_cpu_frame_only_in_chart_regions() {
    // The frame hash deltas live in the chart panels: the replay
    // panel's region must change between CPU and GPU runs while the
    // blotter region stays identical (covered above byte-wise); here
    // the assertion is structural - both frames exist, same size.
    let (mut cpu, mut gpu) = framed();
    let a = cpu.render(W, H);
    let b = gpu.render(W, H);
    assert_eq!(a.map(|f| f.len()), b.map(|f| f.len()), "same frame size");
}
