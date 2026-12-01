//! Effects (ADR-0006 GP-5): the CPU reference implementations for
//! the GPU post-process passes. The gaussian kernel is computed once
//! here (deterministic f64) and shared with the GPU path by
//! uploading the same taps - both sides blur with the same weights,
//! so the GPU-vs-CPU oracle tolerances only cover 8-bit rounding.
//! Everything in this module is deterministic: no time, no entropy,
//! stable iteration order, corpus-pinnable output.

use crate::{Rect, Surface};

/// Maximum blur radius (kernel half-width) the effects pipeline
/// supports. The GPU kernel uniform is sized for this bound.
pub const MAX_RADIUS: usize = 16;

/// A discrete gaussian kernel: normalized weights over the offsets
/// `-(radius..=radius)`. Deterministic f64 math, rounded to f32 for
/// the uniform upload; the CPU path applies the same f32 taps.
#[must_use]
pub fn gaussian_kernel(sigma: f64) -> Vec<f32> {
    let sigma = sigma.max(0.3);
    let radius = ((sigma * 3.0).ceil() as usize).min(MAX_RADIUS);
    let mut weights = vec![0.0_f64; 2 * radius + 1];
    let mut total = 0.0_f64;
    for (i, w) in weights.iter_mut().enumerate() {
        let x = i as f64 - radius as f64;
        let v = (-x * x / (2.0 * sigma * sigma)).exp();
        *w = v;
        total += v;
    }
    weights.into_iter().map(|w| (w / total) as f32).collect()
}

/// Clamp-quantized access: coordinates outside the region clamp to
/// the region edge (backdrop semantics: the card edge extends the
/// background, never samples outside it).
fn sample(surface: &Surface, x: usize, y: usize) -> [u8; 4] {
    surface.pixel(x, y).unwrap_or([0, 0, 0, 255])
}

/// One separable pass (horizontal or vertical) over `region` with
/// `kernel`, reading `src` and writing into `dst`. Region-clamped.
fn separable_pass(
    src: &Surface,
    dst: &mut Surface,
    region: &Rect,
    kernel: &[f32],
    horizontal: bool,
) {
    let radius = kernel.len().saturating_sub(1) / 2;
    let rw = region.x1 - region.x0;
    let rh = region.y1 - region.y0;
    if rw <= 0.0 || rh <= 0.0 {
        return;
    }
    let x0 = region.x0.max(0.0) as usize;
    let y0 = region.y0.max(0.0) as usize;
    let x1 = ((region.x1.ceil() as usize).min(src.rect().x1 as usize)).max(x0 + 1);
    let y1 = ((region.y1.ceil() as usize).min(src.rect().y1 as usize)).max(y0 + 1);
    for y in y0..y1 {
        for x in x0..x1 {
            let (mut ar, mut ag, mut ab, mut aa) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
            for (k, weight) in kernel.iter().enumerate() {
                let off = (k as isize - radius as isize) as i64;
                let (sx, sy) = if horizontal {
                    (
                        (i64::try_from(x).unwrap_or(0) + off).clamp(
                            i64::try_from(x0).unwrap_or(0),
                            i64::try_from(x1.saturating_sub(1)).unwrap_or(0),
                        ),
                        i64::try_from(y).unwrap_or(0),
                    )
                } else {
                    (
                        i64::try_from(x).unwrap_or(0),
                        (i64::try_from(y).unwrap_or(0) + off).clamp(
                            i64::try_from(y0).unwrap_or(0),
                            i64::try_from(y1.saturating_sub(1)).unwrap_or(0),
                        ),
                    )
                };
                let px = sample(src, sx.max(0) as usize, sy.max(0) as usize);
                let [pr, pg, pb, pa] = px;
                let w = f64::from(*weight);
                ar += f64::from(pr) * w;
                ag += f64::from(pg) * w;
                ab += f64::from(pb) * w;
                aa += f64::from(pa) * w;
            }
            let out = [
                ar.round().clamp(0.0, 255.0) as u8,
                ag.round().clamp(0.0, 255.0) as u8,
                ab.round().clamp(0.0, 255.0) as u8,
                aa.round().clamp(0.0, 255.0) as u8,
            ];
            dst.set_pixel(x, y, out);
        }
    }
    let _ = (rw, rh);
}

/// Backdrop blur (CPU reference for the GP-5 GPU pass): blur
/// `region` of the surface in place with `kernel` (two separable
/// passes through a scratch surface). Region edges clamp (extend).
/// Deterministic; the corpus pins the output bytes.
pub fn backdrop_blur(surface: &mut Surface, region: Rect, kernel: &[f32]) {
    if kernel.len() < 3 {
        return;
    }
    let w = surface.rect().x1 as usize;
    let h = surface.rect().y1 as usize;
    let mut scratch = Surface::new(w, h).unwrap_or_default();
    // Seed the scratch with the current surface so the un-blurred
    // area survives the ping-pong untouched.
    for y in 0..h {
        for x in 0..w {
            if let Some(px) = surface.pixel(x, y) {
                scratch.set_pixel(x, y, px);
            }
        }
    }
    separable_pass(surface, &mut scratch, &region, kernel, true);
    separable_pass(&scratch, surface, &region, kernel, false);
}

/// Glass card (CPU reference for the GP-5 GPU composite): backdrop
/// blur over `region`, then a translucent `tint` blended straight-
/// alpha over the blurred area. The app draws the card's chrome
/// (label, border) on top via normal widget painting. Deterministic;
/// corpus-pinnable.
pub fn glass_card(surface: &mut Surface, region: Rect, tint: [u8; 4], kernel: &[f32]) {
    backdrop_blur(surface, region, kernel);
    if tint[3] == 0 {
        return;
    }
    // The blend family takes PREMULTIPLIED colors (house convention:
    // Solid::new premultiplies at construction). Premultiply here so
    // the composite is standard src-over.
    let a = u32::from(tint[3]);
    let pm = [
        (u32::from(tint[0]) * a + 127) / 255,
        (u32::from(tint[1]) * a + 127) / 255,
        (u32::from(tint[2]) * a + 127) / 255,
    ];
    let x0 = region.x0.max(0.0) as usize;
    let y0 = region.y0.max(0.0) as usize;
    let x1 = ((region.x1.ceil() as usize).min(surface.rect().x1 as usize)).max(x0);
    let y1 = ((region.y1.ceil() as usize).min(surface.rect().y1 as usize)).max(y0);
    surface.blend_rect_solid(
        x0,
        y0,
        x1,
        y1,
        [pm[0] as u8, pm[1] as u8, pm[2] as u8, tint[3]],
    );
}
