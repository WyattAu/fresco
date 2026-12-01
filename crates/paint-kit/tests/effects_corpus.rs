//! GP-5 effects corpus: the CPU reference backdrop blur is
//! deterministic and its output is FNV-pinned - the GPU pass is
//! verified against this reference with a tolerance oracle in
//! window-kit (the same kernel taps are uploaded to the shader, so
//! only 8-bit rounding separates the two).

use paint_kit::effects::{backdrop_blur, gaussian_kernel};
use paint_kit::{Painter, Rect, Solid, Surface, Vec2};

/// Standard FNV-1a 32-bit over bytes.
fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in bytes {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// A deterministic scene with high-contrast content inside and
/// outside the blur region (variance reduction must be visible).
fn scene() -> Surface {
    let mut s = Surface::new(96, 96).unwrap_or_default();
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

#[test]
fn kernel_is_deterministic_and_normalized() {
    let k1 = gaussian_kernel(2.5);
    let k2 = gaussian_kernel(2.5);
    assert_eq!(k1, k2, "same sigma must produce the same taps");
    let sum: f64 = k1.iter().map(|w| f64::from(*w)).sum();
    assert!((sum - 1.0).abs() < 1e-2, "kernel sum {sum} not ~1");
    assert_eq!(k1.len(), 2 * 8 + 1, "sigma 2.5 -> radius 8 taps");
    assert!(
        gaussian_kernel(0.1).len() == 3,
        "tiny sigma clamps to radius 1"
    );
}

#[test]
fn blur_is_deterministic_fnv_pinned() {
    let kernel = gaussian_kernel(2.0);
    let mut a = scene();
    let mut b = scene();
    let region = Rect::from_size(Vec2::new(16.0, 16.0), Vec2::new(56.0, 56.0));
    backdrop_blur(&mut a, region, &kernel);
    backdrop_blur(&mut b, region, &kernel);
    assert_eq!(a.data(), b.data(), "blur must be deterministic");
    let key = fnv(a.data());
    // Golden key: CPU reference, region (16,16,72,72), sigma 2.0.
    // Re-pin ONLY with a reviewed reference change.
    // Golden key: CPU reference, region (16,16,72,72), sigma 2.0,
    // scene as above. Re-pin ONLY with a reviewed reference change.
    assert_eq!(key, 0x3a13_f737, "effects corpus key drift: {key:#010x}");
}

#[test]
fn blur_leaves_region_outside_untouched() {
    let kernel = gaussian_kernel(2.0);
    let mut a = scene();
    let before = a.data().to_vec();
    let region = Rect::from_size(Vec2::new(32.0, 32.0), Vec2::new(32.0, 32.0));
    backdrop_blur(&mut a, region, &kernel);
    // Pixels strictly outside the region must be byte-identical.
    let (x0, y0) = (32usize, 32usize);
    for y in 0..96usize {
        for x in 0..96usize {
            let inside = x >= x0 && x < x0 + 32 && y >= y0 && y < y0 + 32;
            if !inside
                && let (Some(p), Some(q)) = (
                    a.pixel(x, y),
                    before.get((y * 96 + x) * 4..(y * 96 + x) * 4 + 4),
                )
            {
                let [q0, q1, q2, q3] = match q {
                    &[q0, q1, q2, q3] => [q0, q1, q2, q3],
                    _ => continue,
                };
                assert_eq!(
                    p,
                    [q0, q1, q2, q3],
                    "pixel ({x},{y}) outside region changed"
                );
            }
        }
    }
}

#[test]
fn blur_reduces_variance_inside_region() {
    let kernel = gaussian_kernel(3.0);
    let mut a = scene();
    let before = a.data().to_vec();
    let region = Rect::from_size(Vec2::new(16.0, 16.0), Vec2::new(56.0, 56.0));
    backdrop_blur(&mut a, region, &kernel);
    let variance = |data: &[u8]| -> f64 {
        let mut sum = 0.0_f64;
        let mut n = 0.0_f64;
        for y in 20usize..68 {
            for x in 20usize..68 {
                let o = (y * 96 + x) * 4;
                if let Some([r, g, b]) = data.get(o..o + 3) {
                    sum += f64::from(*r) + f64::from(*g) + f64::from(*b);
                    n += 3.0;
                }
            }
        }
        let mean = sum / n.max(1.0);
        let mut v = 0.0_f64;
        for y in 20usize..68 {
            for x in 20usize..68 {
                let o = (y * 96 + x) * 4;
                if let Some([r, g, b]) = data.get(o..o + 3) {
                    for c in [r, g, b] {
                        let d = f64::from(*c) - mean;
                        v += d * d;
                    }
                }
            }
        }
        v / n.max(1.0)
    };
    assert!(
        variance(a.data()) < variance(&before),
        "blur must reduce in-region variance"
    );
}
