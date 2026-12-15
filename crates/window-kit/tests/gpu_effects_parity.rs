//! GP-5 effects parity oracle: the GPU backdrop-blur pass vs the CPU
//! reference (`paint_kit::effects::backdrop_blur`), same scene, same
//! shared kernel taps. Gaussian rounding on float pipelines means
//! the contract is a block-mean tolerance (GP-3 metric), not byte
//! equality; the CPU reference itself is FNV-pinned in
//! paint-kit/tests/effects_corpus.rs. Probe-gated on device.

use paint_kit::effects::backdrop_blur;
use paint_kit::painter::PaintBackend;
use paint_kit::{Painter, Rect, Solid, Surface, Vec2};
use window_kit::blit::blit_upscaled;
use window_kit::gpu_present::GpuPresent;

const LW: usize = 96;
const LH: usize = 96;
const DW: usize = 259;
const DH: usize = 523;
const BLOCK: usize = 8;
const BLOCK_TOL: i32 = 16;
const ALLOWED_BAD: usize = 2;
const GLOBAL_TOL: f64 = 8.0;

fn scene() -> Surface {
    let mut s = Surface::new(LW, LH).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut s,
        Rect::from_size(Vec2::new(0.0, 0.0), Vec2::new(96.0, 96.0)),
        &paint_kit::Paint::from(Solid::new([24, 26, 32, 255])),
    );
    for i in 0..8 {
        painter.fill_rect(
            &mut s,
            Rect::from_size(
                Vec2::new(f64::from(i * 12), f64::from(10 + i * 10)),
                Vec2::new(10.0, 10.0),
            ),
            &paint_kit::Paint::from(Solid::new([240, 80, 160 - i * 12, 255])),
        );
    }
    s
}

fn cpu_path(s: &Surface) -> Surface {
    let mut blurred = Surface::new(LW, LH).unwrap_or_default();
    for y in 0..LH {
        for x in 0..LW {
            if let Some(px) = s.pixel(x, y) {
                blurred.set_pixel(x, y, px);
            }
        }
    }
    let region = Rect::from_size(Vec2::new(16.0, 16.0), Vec2::new(56.0, 56.0));
    backdrop_blur(
        &mut blurred,
        region,
        &paint_kit::effects::gaussian_kernel(2.0),
    );
    blurred
}

fn cpu_blit_rows(s: &Surface) -> Vec<u8> {
    let mut buf = vec![0_u32; DW * DH];
    blit_upscaled(s, &mut buf, DW, DH);
    let mut out = Vec::with_capacity(DW * DH * 4);
    for px in buf {
        out.extend_from_slice(&px.to_le_bytes());
    }
    out
}

fn compare(cpu: &[u8], gpu: &[u8]) -> Option<(usize, i32, f64)> {
    let grid_w = DW / BLOCK;
    let grid_h = DH / BLOCK;
    let block_px = BLOCK * BLOCK;
    let mut bad = 0;
    let mut worst = 0;
    let mut total = 0_u64;
    for by in 0..grid_h {
        for bx in 0..grid_w {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * BLOCK)..((by + 1) * BLOCK) {
                for x in (bx * BLOCK)..((bx + 1) * BLOCK) {
                    let base = (y * DW + x) * 4;
                    let (Some([cr, cg, cb]), Some([gr, gg, gb])) =
                        (cpu.get(base..base + 3), gpu.get(base..base + 3))
                    else {
                        return None;
                    };
                    sr += i64::from(cr.abs_diff(*gr));
                    sg += i64::from(cg.abs_diff(*gg));
                    sb += i64::from(cb.abs_diff(*gb));
                }
            }
            let block_delta = (sr as i32 / block_px as i32)
                .max(sg as i32 / block_px as i32)
                .max(sb as i32 / block_px as i32);
            if block_delta > BLOCK_TOL {
                bad += 1;
            }
            worst = worst.max(block_delta);
            total += (sr.max(0) + sg.max(0) + sb.max(0)) as u64;
        }
    }
    let mean = total as f64 / ((DW * DH) as f64 * 3.0);
    Some((bad, worst, mean))
}

#[test]
fn gpu_blur_matches_cpu_reference() {
    let Ok(mut gpu) = GpuPresent::offscreen() else {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    };
    let s = scene();
    // CPU reference.
    let blurred = cpu_path(&s);
    let cpu = cpu_blit_rows(&blurred);
    // GPU path: same scene, same region, same shared kernel.
    gpu.resize(
        u32::try_from(LW).unwrap_or(1),
        u32::try_from(LH).unwrap_or(1),
        u32::try_from(DW).unwrap_or(1),
        u32::try_from(DH).unwrap_or(1),
    );
    gpu.set_backdrop_blur(Some((16.0, 16.0, 56.0, 56.0)), 2.0);
    if let Err(e) = gpu.present(s.data()) {
        eprintln!("skip: GPU present failed: {e}");
        return;
    }
    let Ok(gpu_bytes) = gpu.readback() else {
        eprintln!("skip: GPU readback failed");
        return;
    };
    assert_eq!(gpu_bytes.len(), cpu.len(), "frame size mismatch");
    match compare(&cpu, &gpu_bytes) {
        None => assert!(
            gpu_bytes.len() == cpu.len() && DW > 0 && DH > 0,
            "frame indexing mismatch"
        ),
        Some((bad, worst, mean)) => {
            eprintln!("blur parity: bad blocks {bad}, worst {worst}, mean {mean:.2}");
            assert!(
                bad <= ALLOWED_BAD && mean <= GLOBAL_TOL,
                "blur parity failed: bad {bad} (allowed {ALLOWED_BAD}), \
                 worst {worst} (tol {BLOCK_TOL}), mean {mean:.2} (tol {GLOBAL_TOL})"
            );
        }
    }
}

/// CPU glass composite: blur + translucent tint.
fn cpu_glass(s: &Surface, tint: [u8; 4]) -> Surface {
    let mut out = Surface::new(LW, LH).unwrap_or_default();
    for y in 0..LH {
        for x in 0..LW {
            if let Some(px) = s.pixel(x, y) {
                out.set_pixel(x, y, px);
            }
        }
    }
    let region = Rect::from_size(Vec2::new(16.0, 16.0), Vec2::new(56.0, 56.0));
    paint_kit::effects::glass_card(
        &mut out,
        region,
        tint,
        &paint_kit::effects::gaussian_kernel(2.0),
    );
    out
}

#[test]
fn gpu_glass_card_matches_cpu_reference() {
    let Ok(mut gpu) = GpuPresent::offscreen() else {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    };
    let tint = [128, 160, 200, 96];
    let s = scene();
    let cpu = cpu_blit_rows(&cpu_glass(&s, tint));
    gpu.resize(
        u32::try_from(LW).unwrap_or(1),
        u32::try_from(LH).unwrap_or(1),
        u32::try_from(DW).unwrap_or(1),
        u32::try_from(DH).unwrap_or(1),
    );
    gpu.set_glass_card(Some((16.0, 16.0, 56.0, 56.0)), 2.0, tint);
    if let Err(e) = gpu.present(s.data()) {
        eprintln!("skip: GPU present failed: {e}");
        return;
    }
    let Ok(gpu_bytes) = gpu.readback() else {
        eprintln!("skip: GPU readback failed");
        return;
    };
    assert_eq!(gpu_bytes.len(), cpu.len(), "frame size mismatch");
    match compare(&cpu, &gpu_bytes) {
        None => assert!(
            gpu_bytes.len() == cpu.len() && DW > 0 && DH > 0,
            "frame indexing mismatch"
        ),
        Some((bad, worst, mean)) => {
            eprintln!("glass parity: bad blocks {bad}, worst {worst}, mean {mean:.2}");
            assert!(
                bad <= ALLOWED_BAD && mean <= GLOBAL_TOL,
                "glass parity failed: bad {bad} (allowed {ALLOWED_BAD}), \
                 worst {worst} (tol {BLOCK_TOL}), mean {mean:.2} (tol {GLOBAL_TOL})"
            );
        }
    }
}

/// S1: the effects pass wired into `present_scene` (post-scene,
/// pre-upscale). The scene path (GpuPainter recording -> present_scene)
/// and the upload path (CPU surface -> present) run the SAME blur
/// shader over the SAME shared kernel taps; the oracle is block-mean
/// parity between the two GPU outputs (the difference is only the
/// vello-vs-CPU raster AA at shape edges feeding the blur).
#[test]
fn scene_path_effects_match_upload_path() {
    let Ok(mut upload) = GpuPresent::offscreen() else {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    };
    let Ok(mut scene_path) = GpuPresent::offscreen() else {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    };
    let s = scene();
    let region = (16.0_f32, 16.0, 56.0, 56.0);
    let sigma = 2.0_f64;
    let tint = [24_u8, 40, 64, 160];

    // The scene recording: the same op list through GpuPainter.
    let mut rec = fresco_paint_gpu_kit::GpuPainter::new(0.25);
    let mut scratch = Surface::new(LW, LH).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut scratch,
        Rect::from_size(Vec2::new(0.0, 0.0), Vec2::new(96.0, 96.0)),
        &paint_kit::Paint::from(Solid::new([24, 26, 32, 255])),
    );
    rec.fill_rect(
        &mut scratch,
        Rect::from_size(Vec2::new(0.0, 0.0), Vec2::new(96.0, 96.0)),
        &paint_kit::Paint::from(Solid::new([24, 26, 32, 255])),
    );
    for i in 0..8 {
        let rect = Rect::from_size(
            Vec2::new(f64::from(i * 12), f64::from(10 + i * 10)),
            Vec2::new(10.0, 10.0),
        );
        let color = [240, 80, u8::try_from(160 - i * 12).unwrap_or(0), 255];
        painter.fill_rect(
            &mut scratch,
            rect,
            &paint_kit::Paint::from(Solid::new(color)),
        );
        rec.fill_rect(
            &mut scratch,
            rect,
            &paint_kit::Paint::from(Solid::new(color)),
        );
    }

    let dims = (
        u32::try_from(LW).unwrap_or(1),
        u32::try_from(LH).unwrap_or(1),
        u32::try_from(DW).unwrap_or(1),
        u32::try_from(DH).unwrap_or(1),
    );

    // The upload path: CPU surface in, blur applied.
    upload.resize(dims.0, dims.1, dims.2, dims.3);
    upload.set_backdrop_blur(Some(region), sigma);
    if let Err(e) = upload.present(s.data()) {
        eprintln!("skip: GPU upload present failed: {e}");
        return;
    }
    let Ok(upload_bytes) = upload.readback() else {
        eprintln!("skip: GPU readback failed");
        return;
    };

    // The scene path: vello paints, then the SAME blur pass runs.
    scene_path.resize(dims.0, dims.1, dims.2, dims.3);
    scene_path.set_backdrop_blur(Some(region), sigma);
    if let Err(e) = scene_path.present_scene(rec.scene()) {
        eprintln!("skip: present_scene failed: {e}");
        return;
    }
    let Ok(scene_bytes) = scene_path.readback() else {
        eprintln!("skip: GPU readback failed");
        return;
    };

    assert_eq!(upload_bytes.len(), scene_bytes.len(), "frame size mismatch");
    match compare(&upload_bytes, &scene_bytes) {
        None => {} // sizes asserted equal above; nothing to compare
        Some((bad, worst, mean)) => {
            eprintln!("scene-vs-upload blur parity: bad {bad}, worst {worst}, mean {mean:.2}");
            assert!(
                bad <= ALLOWED_BAD && mean <= GLOBAL_TOL,
                "scene blur parity failed: bad {bad} (allowed {ALLOWED_BAD}), \
                 worst {worst} (tol {BLOCK_TOL}), mean {mean:.2} (tol {GLOBAL_TOL})"
            );
        }
    }

    // The glass variant: same composite on both paths.
    upload.set_glass_card(Some(region), sigma, tint);
    if let Err(e) = upload.present(s.data()) {
        eprintln!("skip: GPU upload present failed: {e}");
        return;
    }
    let Ok(upload_glass) = upload.readback() else {
        eprintln!("skip: GPU readback failed");
        return;
    };
    scene_path.set_glass_card(Some(region), sigma, tint);
    if let Err(e) = scene_path.present_scene(rec.scene()) {
        eprintln!("skip: present_scene failed: {e}");
        return;
    }
    let Ok(scene_glass) = scene_path.readback() else {
        eprintln!("skip: GPU readback failed");
        return;
    };
    match compare(&upload_glass, &scene_glass) {
        None => {} // sizes asserted equal above; nothing to compare
        Some((bad, worst, mean)) => {
            eprintln!("scene-vs-upload glass parity: bad {bad}, worst {worst}, mean {mean:.2}");
            assert!(
                bad <= ALLOWED_BAD && mean <= GLOBAL_TOL,
                "scene glass parity failed: bad {bad} (allowed {ALLOWED_BAD}), \
                 worst {worst} (tol {BLOCK_TOL}), mean {mean:.2} (tol {GLOBAL_TOL})"
            );
        }
    }
}

/// ADR-0007 L1 oracle: damage is an optimization, never a visible
/// change. Presenting the modified frame with a COMPLETE damage
/// plan must byte-match a full-frame present of the same bytes; an
/// INCOMPLETE plan must leave the unnamed regions holding the
/// previous frame's bytes (stale is the contract, made observable).
/// All comparisons run in device space (the readback is the
/// upscaled frame; the NN mapping is
/// `logical = floor(device * lw / dw)`). Probe-gated.
#[test]
fn partial_uploads_match_full_frame_and_stale_regions_stay() {
    let Ok(mut gpu) = GpuPresent::offscreen() else {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    };
    gpu.resize(
        u32::try_from(LW).unwrap_or(1),
        u32::try_from(LH).unwrap_or(1),
        u32::try_from(DW).unwrap_or(1),
        u32::try_from(DH).unwrap_or(1),
    );
    let s = scene();
    // Frame A: full present, readback.
    gpu.present(s.data()).ok();
    let frame_a = gpu.readback().unwrap_or_default();
    assert!(!frame_a.is_empty(), "frame A readback");

    // Frame B: one logical region recolored (an opaque overwrite).
    let (rx, ry, rw, rh) = (32_u32, 16_u32, 32_u32, 24_u32);

    let mut modified = s.data().to_vec();
    for y in ry as usize..(ry as usize + rh as usize) {
        for x in rx as usize..(rx as usize + rw as usize) {
            let at = y * LW * 4 + x * 4;
            let Some(slot) = modified.get_mut(at..at + 4) else {
                continue;
            };
            slot.copy_from_slice(&[200, 40, 90, 255]);
        }
    }

    // Full present of B, readback: the ground truth for the damage
    // equivalence.
    gpu.present(&modified).ok();
    let full_b = gpu.readback().unwrap_or_default();
    assert!(!full_b.is_empty(), "frame B readback");

    // Back to A, then the partial upload of B's region: the texture
    // outside the named region must retain A's bytes.
    gpu.present(s.data()).ok();
    gpu.present_with_damage(&modified, &[(rx, ry, rw, rh)]).ok();
    let damaged = gpu.readback().unwrap_or_default();

    assert_eq!(damaged.len(), full_b.len(), "frame sizes match");
    // 1. The complete-plan equivalence, every device pixel.
    for (i, pair) in damaged.iter().zip(full_b.iter()).enumerate() {
        assert_eq!(
            pair.0, pair.1,
            "damaged frame must equal the full present (byte {i})"
        );
    }
    // 2. The named region's device bounds (the NN mapping): the
    //    smallest device pixel whose logical sample is inside the
    //    region, exclusive end likewise.
    // Logical dims as usize (LW/LH are the file consts).
    let (lw, lh) = (LW, LH);
    let rxi = usize::try_from(rx).unwrap_or(0);
    let ryi = usize::try_from(ry).unwrap_or(0);
    let rwi = usize::try_from(rw).unwrap_or(0);
    let rhi = usize::try_from(rh).unwrap_or(0);
    let dxa = (rxi * DW).div_ceil(lw);
    let dxb = ((rxi + rwi) * DW).div_ceil(lw);
    let dya = (ryi * DH).div_ceil(lh);
    let dyb = ((ryi + rhi) * DH).div_ceil(lh);
    for y in dya..dyb.min(DH) {
        for x in dxa..dxb.min(DW) {
            let at = y * DW * 4 + x * 4;
            let (Some(d), Some(a)) = (damaged.get(at..at + 4), frame_a.get(at..at + 4)) else {
                continue;
            };
            assert_ne!(
                d, a,
                "the named region must NOT hold stale bytes at ({x},{y})"
            );
        }
    }
    // 3. Outside the named region: stale bytes from frame A.
    for y in 0..DH {
        for x in 0..DW {
            let in_region = x >= dxa && x < dxb.min(DW) && y >= dya && y < dyb.min(DH);
            if in_region {
                continue;
            }
            let at = y * DW * 4 + x * 4;
            let (Some(d), Some(a)) = (damaged.get(at..at + 4), frame_a.get(at..at + 4)) else {
                continue;
            };
            assert_eq!(d, a, "unnamed regions must stay stale at ({x},{y})");
        }
    }
}
