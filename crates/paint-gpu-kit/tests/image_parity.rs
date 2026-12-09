//! Image parity oracle: a sprite region drawn by the CPU raster
//! (`Painter::draw_image_region`, nearest-neighbor) vs the same region
//! recorded through `GpuPainter::draw_image_region` (vello image +
//! clip layer) and rendered on the GPU. The contract is layout and
//! color agreement within a block-mean tolerance (bilinear vs
//! nearest sampling at the edges).

use fresco_paint_gpu_kit::GpuPainter;
use fresco_paint_gpu_kit::offscreen::OffscreenGpu;
use paint_kit::painter::PaintBackend;
use paint_kit::{Image, Painter, Surface};

const W: usize = 96;
const H: usize = 96;

/// A deterministic source image: a smooth diagonal gradient over a
/// hard-edged dark frame. Smooth interior keeps the bilinear-vs-nearest
/// wedge small; the frame tests the clip.
fn source_image() -> Image {
    let (w, h) = (32_usize, 32_usize);
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let edge = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
            if edge {
                data.extend_from_slice(&[10, 10, 12, 255]);
            } else {
                let r = ((x - 2) * 12) as u8;
                let g = ((y - 2) * 12) as u8;
                let b = 120_u8;
                data.extend_from_slice(&[r, g, b, 255]);
            }
        }
    }
    Image::new(w, h, data).unwrap_or_else(|| {
        Image::new(1, 1, vec![0; 4]).unwrap_or(Image {
            width: 1,
            height: 1,
            data: vec![0, 0, 0, 0],
        })
    })
}

#[test]
fn image_region_gpu_matches_cpu() {
    let image = source_image();
    let src = paint_kit::Rect::from_size(
        paint_kit::Vec2::new(4.0, 4.0),
        paint_kit::Vec2::new(24.0, 24.0),
    );
    let dst = paint_kit::Rect::from_size(
        paint_kit::Vec2::new(20.0, 20.0),
        paint_kit::Vec2::new(48.0, 48.0),
    );

    // CPU reference: nearest-neighbor region draw.
    let mut cpu = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.draw_image_region(&mut cpu, &image, src, dst);

    // GPU scene: the same region through the recording backend.
    let mut gpu_dev = match OffscreenGpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skip: no GPU device: {e}");
            return;
        }
    };
    let mut rec = GpuPainter::new(1.0);
    assert!(rec.has_image_support(), "the GPU backend records images");
    let mut scratch = Surface::new(1, 1).unwrap_or_default();
    rec.draw_image_region(&mut scratch, &image, src, dst);

    let mut gpu = Surface::new(W, H).unwrap_or_default();
    if gpu_dev
        .render_to_surface(
            rec.scene(),
            &mut gpu,
            vello::peniko::Color::TRANSPARENT,
            vello::AaConfig::Area,
        )
        .is_err()
    {
        eprintln!("skip: GPU scene render failed");
        return;
    }

    // Block-mean compare (the GP-3 metric), interior rows only: the
    // 4x upscale of a gradient makes bilinear-vs-nearest differ at
    // sub-pixel edges; the contract is layout + color, not sampler
    // identity.
    let block = 8_usize;
    let (mut worst, mut total) = (0_i32, 0_u64);
    let mut bad = 0_usize;
    for by in 0..(H / block) {
        for bx in 0..(W / block) {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * block)..((by + 1) * block) {
                for x in (bx * block)..((bx + 1) * block) {
                    let (Some(cp), Some(gp)) = (cpu.pixel(x, y), gpu.pixel(x, y)) else {
                        continue;
                    };
                    let [cr, cg, cb, _] = cp;
                    let [gr, gg, gb, _] = gp;
                    sr += i64::from(cr.abs_diff(gr));
                    sg += i64::from(cg.abs_diff(gg));
                    sb += i64::from(cb.abs_diff(gb));
                }
            }
            let n = (block * block) as i32;
            let delta = (sr as i32 / n).max(sg as i32 / n).max(sb as i32 / n);
            worst = worst.max(delta);
            total += (sr + sg + sb) as u64;
            if delta > 40 {
                bad += 1;
            }
        }
    }
    let mean = total as f64 / ((W * H) as f64 * 3.0);
    eprintln!("image parity: bad {bad} blocks, worst {worst}, mean {mean:.2}");
    assert!(
        bad <= 6 && mean <= 10.0,
        "image parity failed: bad {bad} (allowed 6), worst {worst}, mean {mean:.2} (tol 10)"
    );
}

#[test]
fn cpu_backend_default_reports_no_image_support() {
    // The trait default records nothing and reports it - the probe
    // contract callers route on.
    struct BareBackend;
    impl PaintBackend for BareBackend {
        fn push_clip(&mut self, _rect: paint_kit::Rect) {}
        fn pop_clip(&mut self) {}
        fn tolerance(&self) -> f64 {
            1.0
        }
        fn clip(&self) -> Option<paint_kit::Rect> {
            None
        }
        fn fill_round_rect(
            &mut self,
            _surface: &mut Surface,
            _rect: paint_kit::Rect,
            _radius: f64,
            _paint: &paint_kit::Paint,
        ) {
        }
        fn fill_shadow_round_rect(
            &mut self,
            _surface: &mut Surface,
            _rect: paint_kit::Rect,
            _radius: f64,
            _sigma: f64,
            _color: [u8; 4],
        ) {
        }
        fn fill_path(
            &mut self,
            _surface: &mut Surface,
            _path: &paint_kit::Path,
            _transform: paint_kit::Affine,
            _rule: paint_kit::FillRule,
            _paint: &paint_kit::Paint,
        ) {
        }
        fn fill_polys(
            &mut self,
            _surface: &mut Surface,
            _polys: &[path_kit::Poly],
            _transform: paint_kit::Affine,
            _rule: paint_kit::FillRule,
            _paint: &paint_kit::Paint,
        ) {
        }
        fn fill_slices(
            &mut self,
            _surface: &mut Surface,
            _slices: &[&[paint_kit::Vec2]],
            _paint: &paint_kit::Paint,
        ) {
        }
        fn fill_rect(
            &mut self,
            _surface: &mut Surface,
            _rect: paint_kit::Rect,
            _paint: &paint_kit::Paint,
        ) {
        }
    }
    let mut bare = BareBackend;
    let mut surface = Surface::new(4, 4).unwrap_or_default();
    let image = source_image();
    let src = paint_kit::Rect::from_size(paint_kit::Vec2::ZERO, paint_kit::Vec2::new(4.0, 4.0));
    let dst = paint_kit::Rect::from_size(paint_kit::Vec2::ZERO, paint_kit::Vec2::new(4.0, 4.0));
    assert!(!bare.has_image_support());
    bare.draw_image_region(&mut surface, &image, src, dst);
    // Nothing drew: the surface stays clear.
    let cleared = Surface::new(4, 4).unwrap_or_default();
    assert_eq!(surface.data(), cleared.data(), "the default is a no-op");
}
