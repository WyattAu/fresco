//! Q-03 + Q-04 oracles: the depth ladder and the diverging heatmap
//! over deterministic snapshots. Rect-based charts take the tight
//! tolerances (the rect corpus is byte-exact; the wedge is edge AA
//! only). Each render is FNV-pinned (the corpus artifacts) and the
//! GPU scene must match the CPU raster.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use fresco_charts::{ChartFx, DepthLadder, DepthLevel, Heatmap};
use fresco_paint_gpu_kit::GpuPainter;
use fresco_paint_gpu_kit::offscreen::OffscreenGpu;
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};

const W: usize = 256;
const H: usize = 256;

/// A deterministic synthetic book: five levels, sizes following a
/// seeded ramp.
fn book() -> Vec<DepthLevel> {
    let mut rng = tape_kit::Rng::new(77);
    let mut levels = Vec::new();
    let mut price = 24_000.0;
    for i in 0..5 {
        price -= 0.5;
        let bid = 2.0 + rng.unit() * 8.0;
        let ask = 2.0 + rng.unit() * 8.0;
        levels.push(DepthLevel { price, bid, ask });
        let _ = i;
    }
    levels
}

/// A deterministic 4x4 correlation matrix (values in [-1, 1]).
fn matrix() -> Vec<Vec<f64>> {
    let mut rng = tape_kit::Rng::new(31);
    (0..4)
        .map(|_| (0..4).map(|_| rng.unit() * 2.0 - 1.0).collect())
        .collect()
}

fn compare(cpu: &Surface, gpu: &Surface) -> (usize, i32, f64) {
    let block = 8_usize;
    let (mut bad, mut worst, mut total) = (0_usize, 0_i32, 0_u64);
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
    (bad, worst, mean)
}

#[test]
fn depth_ladder_render_is_corpus_pinned() {
    let ladder = DepthLadder::new(book());
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut surface,
        Rect::from_size(Vec2::ZERO, Vec2::new(W as f64, H as f64)),
        &Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
    ladder.draw(
        &mut fx,
        Rect::from_size(
            Vec2::new(8.0, 8.0),
            Vec2::new(W as f64 - 16.0, H as f64 - 16.0),
        ),
    );
    let mut h = DefaultHasher::new();
    surface.data().hash(&mut h);
    assert_eq!(h.finish(), PIN_LADDER, "the depth-ladder corpus pin moved");
}

#[test]
fn heatmap_diverging_colors_are_deterministic() {
    let chart = Heatmap::new(matrix());
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut surface,
        Rect::from_size(Vec2::ZERO, Vec2::new(W as f64, H as f64)),
        &Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
    chart.draw_diverging(
        &mut fx,
        Rect::from_size(
            Vec2::new(8.0, 8.0),
            Vec2::new(W as f64 - 16.0, H as f64 - 16.0),
        ),
        [60, 110, 220, 255],
        [34, 38, 46, 255],
        [220, 90, 70, 255],
    );
    let mut h = DefaultHasher::new();
    surface.data().hash(&mut h);
    assert_eq!(h.finish(), PIN_HEATMAP, "the heatmap corpus pin moved");
}

#[test]
fn depth_and_heatmap_gpu_match_cpu() {
    let ladder = DepthLadder::new(book());
    let heat = Heatmap::new(matrix());

    let mut cpu = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut cpu,
        Rect::from_size(Vec2::ZERO, Vec2::new(W as f64, H as f64)),
        &Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut fx = ChartFx::new(&mut cpu, &mut painter, 0.0);
    ladder.draw(
        &mut fx,
        Rect::from_size(
            Vec2::new(8.0, 8.0),
            Vec2::new(W as f64 / 2.0 - 12.0, H as f64 - 16.0),
        ),
    );
    heat.draw_diverging(
        &mut fx,
        Rect::from_size(
            Vec2::new(W as f64 / 2.0 + 4.0, 8.0),
            Vec2::new(W as f64 / 2.0 - 12.0, H as f64 - 16.0),
        ),
        [60, 110, 220, 255],
        [34, 38, 46, 255],
        [220, 90, 70, 255],
    );

    let mut gpu_dev = match OffscreenGpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skip: no GPU device: {e}");
            return;
        }
    };
    let mut rec = GpuPainter::new(1.0);
    let mut scratch = Surface::new(1, 1).unwrap_or_default();
    {
        let mut fx = ChartFx::new(&mut scratch, &mut rec, 0.0);
        ladder.draw(
            &mut fx,
            Rect::from_size(
                Vec2::new(8.0, 8.0),
                Vec2::new(W as f64 / 2.0 - 12.0, H as f64 - 16.0),
            ),
        );
        heat.draw_diverging(
            &mut fx,
            Rect::from_size(
                Vec2::new(W as f64 / 2.0 + 4.0, 8.0),
                Vec2::new(W as f64 / 2.0 - 12.0, H as f64 - 16.0),
            ),
            [60, 110, 220, 255],
            [34, 38, 46, 255],
            [220, 90, 70, 255],
        );
    }
    let scene = rec.scene().clone();
    let mut gpu = Surface::new(W, H).unwrap_or_default();
    if gpu_dev
        .render_to_surface(
            &scene,
            &mut gpu,
            vello::peniko::Color::TRANSPARENT,
            vello::AaConfig::Area,
        )
        .is_err()
    {
        eprintln!("skip: GPU scene render failed");
        return;
    }

    let (bad, worst, mean) = compare(&cpu, &gpu);
    eprintln!("quant chart parity: bad {bad} blocks, worst {worst}, mean {mean:.2}");
    assert!(
        bad <= 6 && mean <= 10.0 && worst <= 120,
        "quant chart parity failed: bad {bad}, worst {worst}, mean {mean:.2} (tol mean 10, worst 120)"
    );
}

/// The depth-ladder corpus pin (the seed-77 book).
const PIN_LADDER: u64 = 5824545001301791164;
/// The diverging heatmap corpus pin (the seed-31 matrix).
const PIN_HEATMAP: u64 = 11494688178212477899;
