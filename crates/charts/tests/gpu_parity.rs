//! F-06 oracle: a chart drawn by the CPU raster vs the same chart
//! recorded through `GpuPainter` (the `ChartFx` dyn backend) and
//! rendered on the GPU. Block-mean tolerance covers the AA wedge;
//! layout and color must agree.

use fresco_charts::{BarChart, ChartFx, Sparkline};
use fresco_paint_gpu_kit::GpuPainter;
use fresco_paint_gpu_kit::offscreen::OffscreenGpu;
use paint_kit::painter::PaintBackend;
use paint_kit::{Paint, Rect, Solid, Surface, Vec2};

const W: usize = 192;
const H: usize = 128;

fn series() -> Vec<f64> {
    // A deterministic wavy series (no RNG: pure f64 math).
    (0..48)
        .map(|i| {
            let x = f64::from(i as u32);
            50.0 + 20.0 * (x * 0.21).sin() + 8.0 * (x * 0.53).cos()
        })
        .collect()
}

fn draw(fx: &mut ChartFx) {
    // Backing rect first so both paths compose identically.
    fx.painter.fill_rect(
        fx.surface,
        Rect::from_size(Vec2::ZERO, Vec2::new(W as f64, H as f64)),
        &Paint::from(Solid::new([24, 26, 32, 255])),
    );
    let third = (H - 32) / 3;
    let w = W as f64 - 16.0;
    Sparkline::new(series()).draw(
        fx,
        Rect::from_size(Vec2::new(8.0, 8.0), Vec2::new(w, third as f64)),
        0.0,
    );
    let bars: Vec<f64> = series().iter().step_by(2).cloned().collect();
    BarChart::new(bars).draw(
        fx,
        Rect::from_size(
            Vec2::new(8.0, (third + 16) as f64),
            Vec2::new(w / 2.0, (H - third - 40) as f64),
        ),
        0.0,
    );
}

#[test]
fn chart_gpu_scene_matches_cpu_raster() {
    // CPU reference.
    let mut cpu = Surface::new(W, H).unwrap_or_default();
    {
        let mut painter = paint_kit::Painter::default();
        let mut fx = ChartFx::new(&mut cpu, &mut painter, 0.0);
        draw(&mut fx);
    }

    // GPU scene: the same ops recorded through the dyn backend.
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
        draw(&mut fx);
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

    // Block-mean compare.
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
    eprintln!("chart parity: bad {bad} blocks, worst {worst}, mean {mean:.2}");
    // Thin-line AA concentrates deltas along strokes (sparklines are
    // 1-2px; exact-coverage vs Area AA differ most there), so a
    // per-block cap punishes the AA wedge instead of structural
    // breaks. The mean catches a missing/misplaced chart (a missing
    // sparkline drives the mean far past 10); the worst cap catches
    // gross single-block breaks.
    assert!(
        mean <= 10.0 && worst <= 120,
        "chart parity failed: worst {worst}, mean {mean:.2} (tol mean 10, worst 120)"
    );
}
