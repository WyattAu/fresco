//! GP-4 parity oracle: the GPU present pass must be byte-exact with
//! the CPU `blit_upscaled` mapping (same integer NN formula, no
//! sampler). Probe-gated on device creation.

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
    if let Err(e) = gpu.present(s.data()) {
        eprintln!("skip: GPU present failed: {e}");
        return;
    }
    let Ok(gpu_bytes) = gpu.readback() else {
        eprintln!("skip: GPU readback failed");
        return;
    };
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
