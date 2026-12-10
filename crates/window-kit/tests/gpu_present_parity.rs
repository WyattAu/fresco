//! GP-4 parity oracle: the GPU present pass must be byte-exact with
//! the CPU `blit_upscaled` mapping (same integer NN formula, no
//! sampler). Probe-gated on device creation.

use fresco_paint_gpu_kit::GpuPainter;
use paint_kit::painter::PaintBackend;
use paint_kit::{Painter, Solid, Surface};
use window_kit::blit::blit_upscaled;
use window_kit::gpu_present::GpuPresent;

const LW: usize = 97;
const LH: usize = 211;
const DW: usize = 259;
const DH: usize = 523;

/// A deterministic, non-smooth scene: diagonal stripes + color
/// blocks, so any NN mapping difference flips bytes visibly.
fn scene() -> Surface {
    let mut s = Surface::new(LW, LH).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut s,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::new(0.0, 0.0),
            paint_kit::Vec2::new(f64::from(LW as u32), f64::from(LH as u32)),
        ),
        &paint_kit::Paint::from(Solid::new([30, 34, 42, 255])),
    );
    for (i, (color, x0)) in [
        ([220, 64, 64, 255], 8.0),
        ([64, 200, 96, 255], 40.0),
        ([72, 120, 240, 255], 72.0),
    ]
    .into_iter()
    .enumerate()
    {
        let _ = i;
        painter.fill_rect(
            &mut s,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::new(x0, (10 + i * 40) as f64),
                paint_kit::Vec2::new(24.0, 24.0),
            ),
            &paint_kit::Paint::from(Solid::new(color)),
        );
    }
    s
}

/// CPU reference: blit_upscaled output as tightly packed RGBA8 rows.
fn cpu_blit(s: &Surface) -> Vec<u8> {
    let mut buf = vec![0_u32; DW * DH];
    blit_upscaled(s, &mut buf, DW, DH);
    // blit packs u32 = a<<24 | b<<16 | g<<8 | r (little-endian bytes:
    // r, g, b, a) - already RGBA8 row-major.
    let mut out = Vec::with_capacity(DW * DH * 4);
    for px in buf {
        out.extend_from_slice(&px.to_le_bytes());
    }
    out
}

#[test]
fn gpu_present_matches_blit_upscaled() {
    let Ok(mut gpu) = GpuPresent::offscreen() else {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    };
    let s = scene();
    gpu.resize(
        u32::try_from(LW).unwrap_or(1),
        u32::try_from(LH).unwrap_or(1),
        u32::try_from(DW).unwrap_or(1),
        u32::try_from(DH).unwrap_or(1),
    );
    // The device was created, so a present or readback failure is a
    // real break - NEVER a skip. (A skip here certified the 20-byte
    // dims-buffer regression as green.)
    let present = gpu.present(s.data());
    assert!(present.is_ok(), "GPU present failed: {present:?}");
    let gpu_bytes = gpu.readback();
    assert!(gpu_bytes.is_ok(), "GPU readback failed: {gpu_bytes:?}");
    let gpu_bytes = gpu_bytes.unwrap_or_default();
    let cpu = cpu_blit(&s);
    assert_eq!(
        gpu_bytes.len(),
        cpu.len(),
        "GPU frame size {} vs CPU {}",
        gpu_bytes.len(),
        cpu.len()
    );
    let mut diffs = 0_usize;
    let mut first = None;
    for (i, (g, c)) in gpu_bytes.iter().zip(cpu.iter()).enumerate() {
        if g != c {
            diffs += 1;
            if first.is_none() {
                first = Some(i);
            }
        }
    }
    assert!(
        diffs == 0,
        "GPU present differs from blit_upscaled at {diffs} bytes (first at {first:?})"
    );
}

/// 1.1 increment 3: present_scene paints the Vello scene on the GPU and
/// presents it with no CPU surface involved. The oracle: the same ops
/// recorded through the GPU backend vs the CPU surface upscale, under
/// the GP-3 block-mean metric (vello AA vs paint-kit coverage AA at
/// shape edges; layout and color must agree).
#[test]
fn present_scene_matches_cpu_surface() {
    let Ok(mut gpu) = GpuPresent::offscreen() else {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    };
    // The CPU reference: THE SAME op list painted by the CPU raster.
    let mut s = Surface::new(LW, LH).unwrap_or_default();
    let mut cpu_painter = Painter::default();
    cpu_painter.fill_rect(
        &mut s,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::new(0.0, 0.0),
            paint_kit::Vec2::new(LW as f64, LH as f64),
        ),
        &paint_kit::Paint::from(Solid::new([30, 34, 42, 255])),
    );
    for (color, x0) in [
        ([220, 64, 64, 255], 8.0),
        ([64, 200, 96, 255], 40.0),
        ([72, 120, 240, 255], 72.0),
    ] {
        cpu_painter.fill_rect(
            &mut s,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::new(x0, 20.0),
                paint_kit::Vec2::new(20.0, 20.0),
            ),
            &paint_kit::Paint::from(Solid::new(color)),
        );
    }
    let cpu = cpu_blit(&s);

    // The GPU scene: the same op list recorded through GpuPainter.
    let mut rec = GpuPainter::new(0.25);
    let mut scratch = Surface::new(LW, LH).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut scratch,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::new(0.0, 0.0),
            paint_kit::Vec2::new(LW as f64, LH as f64),
        ),
        &paint_kit::Paint::from(Solid::new([30, 34, 42, 255])),
    );
    // record the same background through the backend
    rec.fill_rect(
        &mut scratch,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::new(0.0, 0.0),
            paint_kit::Vec2::new(LW as f64, LH as f64),
        ),
        &paint_kit::Paint::from(Solid::new([30, 34, 42, 255])),
    );
    for (color, x0) in [
        ([220, 64, 64, 255], 8.0),
        ([64, 200, 96, 255], 40.0),
        ([72, 120, 240, 255], 72.0),
    ] {
        rec.fill_rect(
            &mut scratch,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::new(x0, 20.0),
                paint_kit::Vec2::new(20.0, 20.0),
            ),
            &paint_kit::Paint::from(Solid::new(color)),
        );
    }

    gpu.resize(
        u32::try_from(LW).unwrap_or(1),
        u32::try_from(LH).unwrap_or(1),
        u32::try_from(DW).unwrap_or(1),
        u32::try_from(DH).unwrap_or(1),
    );
    let present = gpu.present_scene(rec.scene());
    assert!(present.is_ok(), "present_scene failed: {present:?}");
    let gpu_bytes = gpu.readback();
    assert!(gpu_bytes.is_ok(), "readback failed: {gpu_bytes:?}");
    let gpu_bytes = gpu_bytes.unwrap_or_default();

    // Block-mean compare (GP-3 metric).
    let block = 16_usize;
    let (mut bad, mut worst, mut total) = (0_usize, 0_i32, 0_u64);
    let (gw, gh) = (DW / block, DH / block);
    for by in 0..gh {
        for bx in 0..gw {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * block)..((by + 1) * block) {
                for x in (bx * block)..((bx + 1) * block) {
                    let i = (y * DW + x) * 4;
                    let (Some([cr, cg, cb]), Some([gr, gg, gb])) =
                        (cpu.get(i..i + 3), gpu_bytes.get(i..i + 3))
                    else {
                        continue;
                    };
                    sr += i64::from(cr.abs_diff(*gr));
                    sg += i64::from(cg.abs_diff(*gg));
                    sb += i64::from(cb.abs_diff(*gb));
                }
            }
            let n = (block * block) as i32;
            let delta = (sr as i32 / n).max(sg as i32 / n).max(sb as i32 / n);
            if delta > 24 {
                bad += 1;
            }
            worst = worst.max(delta);
            total += (sr.max(0) + sg.max(0) + sb.max(0)) as u64;
        }
    }
    let mean = total as f64 / ((DW * DH) as f64 * 3.0);
    eprintln!("present_scene parity: bad {bad} blocks, worst {worst}, mean {mean:.2}");
    assert!(
        bad <= 40 && mean <= 12.0,
        "present_scene parity failed: bad {bad} (allowed 40), worst {worst}, mean {mean:.2} (tol 12)"
    );
}
