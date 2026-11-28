//! ImageMagick-class image operations on paint-kit surfaces
//! (app-support layer above paint-kit, unpublished).
//!
//! Every operation is a pure, deterministic function of its input
//! surface: same input, same output bytes. The corpus test pins a
//! per-op FNV key over a procedural fixture so any change to an
//! operation's output diffs a hash. Ops assume opaque or
//! premultiplied-consistent pixels; alpha is preserved as-is and the
//! color math treats straight and premultiplied identically (they
//! coincide for opaque images, the dominant case).

use paint_kit::Surface;

/// Grayscale in place: per-pixel Rec.601 luma on the color channels.
pub fn grayscale(surface: &mut Surface) {
    for_each_pixel(surface, |px| {
        let luma = (0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]))
            .round() as u8;
        [luma, luma, luma, px[3]]
    });
}

/// Invert in place: 255 minus each color channel (alpha preserved).
pub fn invert(surface: &mut Surface) {
    for_each_pixel(surface, |px| [255 - px[0], 255 - px[1], 255 - px[2], px[3]]);
}

/// Threshold in place: per-pixel Rec.601 luma against `level`;
/// above maps to white, at-or-below to black. Alpha preserved.
pub fn threshold(surface: &mut Surface, level: u8) {
    for_each_pixel(surface, |px| {
        let luma = (0.299 * f64::from(px[0]) + 0.587 * f64::from(px[1]) + 0.114 * f64::from(px[2]))
            .round() as u8;
        let v = if luma > level { 255 } else { 0 };
        [v, v, v, px[3]]
    });
}

/// Tint in place: linear blend of each color channel toward `color`
/// by `strength` in 0.0..=1.0 (clamped). Alpha preserved.
pub fn colorize(surface: &mut Surface, color: [u8; 4], strength: f64) {
    let k = strength.clamp(0.0, 1.0);
    for_each_pixel(surface, |px| {
        let mix = |a: u8, b: u8| (f64::from(a) * (1.0 - k) + f64::from(b) * k).round() as u8;
        [
            mix(px[0], color[0]),
            mix(px[1], color[1]),
            mix(px[2], color[2]),
            px[3],
        ]
    });
}

/// Flip horizontally in place.
pub fn flip_h(surface: &mut Surface) {
    let (width, height) = (surface.width(), surface.height());
    for y in 0..height {
        for x in 0..width / 2 {
            let mx = width - 1 - x;
            let a = y * surface.stride() + x * 4;
            let b = y * surface.stride() + mx * 4;
            swap_pixels(surface, a, b);
        }
    }
}

/// Flip vertically in place.
pub fn flip_v(surface: &mut Surface) {
    let (width, height) = (surface.width(), surface.height());
    for y in 0..height / 2 {
        let my = height - 1 - y;
        for x in 0..width {
            let a = y * surface.stride() + x * 4;
            let b = my * surface.stride() + x * 4;
            swap_pixels(surface, a, b);
        }
    }
}

/// Rotate 90 degrees clockwise into a new surface (dimensions swap).
#[must_use]
pub fn rotate90(surface: &Surface) -> Surface {
    let w = surface.width();
    let h = surface.height();
    let mut out = Surface::new(h, w).unwrap_or_default();
    for y in 0..h {
        for x in 0..w {
            let Some(px) = surface.pixel(x, y) else {
                continue;
            };
            // Clockwise: (x, y) -> (h - 1 - y, x).
            out.set_pixel(h - 1 - y, x, px);
        }
    }
    out
}

/// Nearest-neighbor resize into a new surface.
#[must_use]
pub fn resize_nearest(surface: &Surface, width: usize, height: usize) -> Surface {
    let mut out = Surface::new(width, height).unwrap_or_default();
    let (sw, sh) = (surface.width(), surface.height());
    if sw == 0 || sh == 0 {
        return out;
    }
    for y in 0..height {
        let sy = (y * sh / height.max(1)).min(sh - 1);
        for x in 0..width {
            let sx = (x * sw / width.max(1)).min(sw - 1);
            let Some(px) = surface.pixel(sx, sy) else {
                continue;
            };
            out.set_pixel(x, y, px);
        }
    }
    out
}

/// Box blur in place (separable, `radius` passes of a 3-tap kernel;
/// radius 0 is a no-op). Edge-clamped.
pub fn box_blur(surface: &mut Surface, radius: u32) {
    if radius == 0 {
        return;
    }
    let (w, h) = (surface.width(), surface.height());
    if w < 2 || h < 2 {
        return;
    }
    let passes = radius.min(4);
    let mut scratch = Surface::new(w, h).unwrap_or_default();
    for _ in 0..passes {
        blur_pass_h(surface, &mut scratch);
        blur_pass_v(&scratch, surface);
    }
}

fn blur_pass_h(src: &Surface, dst: &mut Surface) {
    let (w, h) = (src.width(), src.height());
    for y in 0..h {
        for x in 0..w {
            let xm = if x == 0 { 0 } else { x - 1 };
            let xp = if x + 1 == w { w - 1 } else { x + 1 };
            let mut acc = [0.0_f64; 4];
            for (sx, weight) in [(xm, 1.0), (x, 1.0), (xp, 1.0)] {
                let Some(px) = src.pixel(sx, y) else {
                    continue;
                };
                for (acc_c, px_c) in acc.iter_mut().zip(px.iter()) {
                    *acc_c += weight * f64::from(*px_c);
                }
            }
            let blended: [u8; 4] = acc.map(|v| (v / 3.0).round() as u8);
            dst.set_pixel(x, y, blended);
        }
    }
}

fn blur_pass_v(src: &Surface, dst: &mut Surface) {
    let (w, h) = (src.width(), src.height());
    for y in 0..h {
        let ym = if y == 0 { 0 } else { y - 1 };
        let yp = if y + 1 == h { h - 1 } else { y + 1 };
        for x in 0..w {
            let mut acc = [0.0_f64; 4];
            for (sy, weight) in [(ym, 1.0), (y, 1.0), (yp, 1.0)] {
                let Some(px) = src.pixel(x, sy) else {
                    continue;
                };
                for (acc_c, px_c) in acc.iter_mut().zip(px.iter()) {
                    *acc_c += weight * f64::from(*px_c);
                }
            }
            let blended: [u8; 4] = acc.map(|v| (v / 3.0).round() as u8);
            dst.set_pixel(x, y, blended);
        }
    }
}

/// 3x3 sharpen kernel in place (center weight 5, neighbors -1,
/// edge-clamped; result clamped to 0..=255).
pub fn sharpen(surface: &mut Surface) {
    let (w, h) = (surface.width(), surface.height());
    if w < 3 || h < 3 {
        return;
    }
    let snapshot = surface.clone();
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let mut out = [0.0_f64; 4];
            for (dx, dy, weight) in [
                (-1_i64, 0_i64, -1.0),
                (1, 0, -1.0),
                (0, -1, -1.0),
                (0, 1, -1.0),
                (0, 0, 5.0),
            ] {
                let sx = (x as i64 + dx).max(0).min((w - 1) as i64) as usize;
                let sy = (y as i64 + dy).max(0).min((h - 1) as i64) as usize;
                let Some(px) = snapshot.pixel(sx, sy) else {
                    continue;
                };
                for (out_c, px_c) in out.iter_mut().zip(px.iter()) {
                    *out_c += weight * f64::from(*px_c);
                }
            }
            let clamped: [u8; 4] = [
                out[0].round().clamp(0.0, 255.0) as u8,
                out[1].round().clamp(0.0, 255.0) as u8,
                out[2].round().clamp(0.0, 255.0) as u8,
                out[3].round().clamp(0.0, 255.0) as u8,
            ];
            surface.set_pixel(x, y, clamped);
        }
    }
}

/// Composite `src` over `dst` at (x, y) with source-over blending.
/// Pixels outside `dst` are skipped.
pub fn composite_over(dst: &mut Surface, src: &Surface, x: i64, y: i64) {
    let (sw, sh) = (src.width(), src.height());
    for sy in 0..sh {
        for sx in 0..sw {
            let dx = x + sx as i64;
            let dy = y + sy as i64;
            if dx < 0 || dy < 0 {
                continue;
            }
            let (dx, dy) = (dx as usize, dy as usize);
            if dx >= dst.width() || dy >= dst.height() {
                continue;
            }
            let Some(spx) = src.pixel(sx, sy) else {
                continue;
            };
            let alpha = f64::from(spx[3]) / 255.0;
            if alpha >= 1.0 {
                dst.set_pixel(dx, dy, spx);
                continue;
            }
            let Some(dpx) = dst.pixel(dx, dy) else {
                continue;
            };
            let blended: [u8; 4] = [
                (f64::from(spx[0]) * alpha + f64::from(dpx[0]) * (1.0 - alpha)).round() as u8,
                (f64::from(spx[1]) * alpha + f64::from(dpx[1]) * (1.0 - alpha)).round() as u8,
                (f64::from(spx[2]) * alpha + f64::from(dpx[2]) * (1.0 - alpha)).round() as u8,
                spx[3] + f64::from(dpx[3]).mul_add(1.0 - alpha, 0.0).round() as u8,
            ];
            dst.set_pixel(dx, dy, blended);
        }
    }
}

/// FNV-1a 64-bit over the whole surface (corpus key helper).
#[must_use]
pub fn surface_key(surface: &Surface) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in surface.data() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn for_each_pixel(surface: &mut Surface, f: impl Fn([u8; 4]) -> [u8; 4]) {
    let stride = surface.stride();
    let width = surface.width();
    let height = surface.height();
    let data = surface.data_mut();
    for y in 0..height {
        for x in 0..width {
            let base = y * stride + x * 4;
            let Some(q) = data.get_mut(base..base + 4) else {
                continue;
            };
            let Ok(px) = <[u8; 4]>::try_from(&*q) else {
                continue;
            };
            let out = f(px);
            q.copy_from_slice(&out);
        }
    }
}

/// Swap two 4-byte pixels by absolute byte offset.
fn swap_pixels(surface: &mut Surface, a: usize, b: usize) {
    if a == b {
        return;
    }
    let data = surface.data_mut();
    let (Some(qa), Some(qb)) = (data.get(a..a + 4), data.get(b..b + 4)) else {
        return;
    };
    let (Ok(va), Ok(vb)) = (<[u8; 4]>::try_from(qa), <[u8; 4]>::try_from(qb)) else {
        return;
    };
    if let Some(qa) = data.get_mut(a..a + 4) {
        qa.copy_from_slice(&vb);
    }
    if let Some(qb) = data.get_mut(b..b + 4) {
        qb.copy_from_slice(&va);
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use super::*;
    use paint_kit::{Paint, Painter, Rect, Solid, Vec2};

    /// One corpus case: a name plus its mutating op.
    type OpCase = (&'static str, Box<dyn Fn(&mut Surface)>);

    fn fill(color: [u8; 4]) -> Paint {
        Paint::Solid(Solid::premul(color))
    }

    /// Procedural fixture: gradient background, two filled shapes.
    fn fixture() -> Surface {
        let mut surface = Surface::new(48, 48).unwrap_or_default();
        surface.fill_solid([16, 18, 26, 255]);
        let mut painter = Painter::default();
        painter.fill_round_rect(
            &mut surface,
            Rect::from_size(Vec2::new(6.0, 6.0), Vec2::new(20.0, 16.0)),
            4.0,
            &fill([90, 150, 220, 255]),
        );
        painter.fill_round_rect(
            &mut surface,
            Rect::from_size(Vec2::new(22.0, 24.0), Vec2::new(18.0, 14.0)),
            3.0,
            &fill([230, 120, 90, 255]),
        );
        surface
    }

    /// Oracle (REQ-M1): every op is deterministic - two applications
    /// produce identical bytes - and every op changes the fixture.
    #[test]
    fn ops_are_deterministic_and_effectful() {
        let cases: Vec<OpCase> = vec![
            ("grayscale", Box::new(grayscale)),
            ("invert", Box::new(invert)),
            ("threshold", Box::new(|s| threshold(s, 96))),
            (
                "colorize",
                Box::new(|s| colorize(s, [200, 60, 40, 255], 0.5)),
            ),
            ("flip_h", Box::new(flip_h)),
            ("flip_v", Box::new(flip_v)),
            ("box_blur", Box::new(|s| box_blur(s, 1))),
            ("sharpen", Box::new(sharpen)),
        ];
        for (name, op) in &cases {
            let mut a = fixture();
            op(&mut a);
            let key_a = surface_key(&a);
            let mut b = fixture();
            op(&mut b);
            let key_b = surface_key(&b);
            assert_eq!(key_a, key_b, "{name} deterministic");
            let base = surface_key(&fixture());
            assert_ne!(key_a, base, "{name} must change the fixture");
        }
    }

    /// Oracle (REQ-M2): per-op golden keys over the fixture - any
    /// output change diffs a hash.
    #[test]
    fn corpus_matches_golden_keys() {
        let cases: Vec<OpCase> = vec![
            ("grayscale", Box::new(grayscale)),
            ("invert", Box::new(invert)),
            ("threshold", Box::new(|s| threshold(s, 96))),
            (
                "colorize",
                Box::new(|s| colorize(s, [200, 60, 40, 255], 0.5)),
            ),
            ("flip_h", Box::new(flip_h)),
            ("flip_v", Box::new(flip_v)),
            ("box_blur", Box::new(|s| box_blur(s, 1))),
            ("sharpen", Box::new(sharpen)),
        ];
        let mut got = Vec::new();
        for (name, op) in &cases {
            let mut surface = fixture();
            op(&mut surface);
            got.push((name.to_string(), surface_key(&surface)));
        }
        // Golden keys are filled in by the bootstrap run below; keep
        // them in one place for the paste.
        let want: Vec<(&str, u64)> = vec![
            ("grayscale", 2779894339816388693),
            ("invert", 5274011319963306205),
            ("threshold", 11076671072176758549),
            ("colorize", 13073955377279382909),
            ("flip_h", 8287384078818736085),
            ("flip_v", 14269181937432776693),
            ("box_blur", 8180487491572009629),
            ("sharpen", 15129568622560884301),
        ];
        for ((name, got_key), (_, want_key)) in got.iter().zip(want.iter()) {
            if *want_key == 0 {
                continue; // bootstrap pass prints first
            }
            assert_eq!(got_key, want_key, "scene {name} key");
        }
    }

    /// Prints the per-op keys to paste into the table above.
    #[test]
    fn corpus_bootstraps_keys() {
        let cases: Vec<OpCase> = vec![
            ("grayscale", Box::new(grayscale)),
            ("invert", Box::new(invert)),
            ("threshold", Box::new(|s| threshold(s, 96))),
            (
                "colorize",
                Box::new(|s| colorize(s, [200, 60, 40, 255], 0.5)),
            ),
            ("flip_h", Box::new(flip_h)),
            ("flip_v", Box::new(flip_v)),
            ("box_blur", Box::new(|s| box_blur(s, 1))),
            ("sharpen", Box::new(sharpen)),
        ];
        for (name, op) in &cases {
            let mut surface = fixture();
            op(&mut surface);
            println!("{name}: {}", surface_key(&surface));
        }
    }

    /// Oracle (REQ-M3): structural properties - invert and both flips
    /// are involutions; grayscale output is gray; threshold output is
    /// binary.
    #[test]
    fn structural_properties_hold() {
        // Invert involution.
        let mut a = fixture();
        invert(&mut a);
        invert(&mut a);
        assert_eq!(a.data(), fixture().data(), "invert twice = identity");
        // Flip involutions.
        let mut b = fixture();
        flip_h(&mut b);
        flip_h(&mut b);
        assert_eq!(b.data(), fixture().data(), "flip_h twice = identity");
        let mut c = fixture();
        flip_v(&mut c);
        flip_v(&mut c);
        assert_eq!(c.data(), fixture().data(), "flip_v twice = identity");
        // Grayscale: color channels equal.
        let mut d = fixture();
        grayscale(&mut d);
        for y in 0..d.height() {
            for x in 0..d.width() {
                let Some(px) = d.pixel(x, y) else {
                    continue;
                };
                assert_eq!(px[0], px[1], "gray r=g at {x},{y}");
                assert_eq!(px[1], px[2], "gray g=b at {x},{y}");
            }
        }
        // Threshold: only black or white color channels.
        let mut e = fixture();
        threshold(&mut e, 96);
        for y in 0..e.height() {
            for x in 0..e.width() {
                let Some(px) = e.pixel(x, y) else {
                    continue;
                };
                assert!(
                    (px[0] == 0 || px[0] == 255) && px[0] == px[1] && px[1] == px[2],
                    "binary at {x},{y}: {px:?}"
                );
            }
        }
    }

    /// Oracle (REQ-M4): rotate90 and resize_nearest preserve exact
    /// pixel counts and the rotation maps corners correctly.
    #[test]
    fn rotate_and_resize_shapes() {
        let surface = fixture();
        let rotated = rotate90(&surface);
        assert_eq!(rotated.width(), surface.height());
        assert_eq!(rotated.height(), surface.width());
        // Clockwise corner mapping: (0,0) -> (h-1, 0).
        let corner_src = surface.pixel(0, 0);
        let corner_dst = rotated.pixel(rotated.width() - 1, 0);
        assert_eq!(corner_src, corner_dst, "corner maps clockwise");
        let resized = resize_nearest(&surface, 96, 96);
        assert_eq!(resized.width(), 96);
        assert_eq!(resized.height(), 96);
    }

    /// Oracle (REQ-M5): compositing an opaque pixel replaces the
    /// destination; a fully transparent pixel leaves it untouched.
    #[test]
    fn composite_respects_alpha() {
        let mut dst = Surface::new(4, 4).unwrap_or_default();
        dst.fill_solid([10, 20, 30, 255]);
        let mut src = Surface::new(2, 2).unwrap_or_default();
        src.fill_solid([200, 0, 0, 255]);
        composite_over(&mut dst, &src, 1, 1);
        let replaced = dst.pixel(1, 1).unwrap_or([0; 4]);
        assert_eq!(replaced, [200, 0, 0, 255], "opaque replaces");
        let untouched = dst.pixel(0, 0).unwrap_or([0; 4]);
        assert_eq!(untouched, [10, 20, 30, 255], "outside untouched");
    }
}
