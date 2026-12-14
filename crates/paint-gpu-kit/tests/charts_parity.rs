//! S2: the charts on the scene path. The sparkline and bar charts
//! draw through `ChartFx` with (a) the CPU `Painter` and (b)
//! `GpuPainter` recording into the vello scene that `OffscreenGpu`
//! renders - the SAME op list through the SAME `PaintBackend`
//! contract, compared with the GP-3 block-mean metric (analytic GPU
//! AA vs CPU coverage AA at the polyline edges). Deterministic data
//! feeds: fixed series, no RNG, frame clock pinned at 0.
//!
//! Probe-gated on device creation.

use fresco_charts::{BarChart, ChartFx, Sparkline};
use fresco_paint_gpu_kit::{GpuPainter, OffscreenGpu, gpu_adapter_available};
use paint_kit::painter::PaintBackend;
use paint_kit::{Painter, Solid, Surface};

const W: usize = 160;
const H: usize = 96;
const BLOCK: usize = 8;
const BLOCK_TOL: i32 = 16;
const ALLOWED_BAD: usize = 3;
const GLOBAL_TOL: f64 = 8.0;

/// The deterministic data feed: a fixed series, identical for both
/// paths and every run.
fn series() -> Vec<f64> {
    (0..24)
        .map(|i| {
            let i = f64::from(u32::try_from(i).unwrap_or(0));
            20.0 + 30.0 * (i * 0.7).sin().abs() + i * 1.5
        })
        .collect()
}

/// Draw `chart` through the CPU painter into a raster.
fn cpu_frame(draw: impl FnOnce(&mut ChartFx)) -> Surface {
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut surface,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::ZERO,
            paint_kit::Vec2::new(f64::from(W as u32), f64::from(H as u32)),
        ),
        &paint_kit::Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut fx = ChartFx::new(&mut surface, &mut painter, 0.0);
    draw(&mut fx);
    surface
}

/// Draw `chart` through the GPU recorder into a recorded scene
/// rendered offscreen at the same logical size.
fn gpu_frame(draw: impl FnOnce(&mut ChartFx)) -> Surface {
    let mut scratch = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    painter.fill_rect(
        &mut scratch,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::ZERO,
            paint_kit::Vec2::new(f64::from(W as u32), f64::from(H as u32)),
        ),
        &paint_kit::Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut rec = GpuPainter::new(0.25);
    rec.fill_rect(
        &mut scratch,
        paint_kit::Rect::from_size(
            paint_kit::Vec2::ZERO,
            paint_kit::Vec2::new(f64::from(W as u32), f64::from(H as u32)),
        ),
        &paint_kit::Paint::from(Solid::new([16, 18, 24, 255])),
    );
    {
        let mut fx = ChartFx::new(&mut scratch, &mut rec, 0.0);
        draw(&mut fx);
    }
    let scene = rec.scene();
    let mut gpu_surface = Surface::new(W, H).unwrap_or_default();
    let Ok(mut gpu) = OffscreenGpu::new() else {
        // No adapter: a red flag frame - the caller's probe-gate
        // should have skipped already; this branch is defensive.
        let mut painter = Painter::default();
        painter.fill_rect(
            &mut gpu_surface,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::ZERO,
                paint_kit::Vec2::new(f64::from(W as u32), f64::from(H as u32)),
            ),
            &paint_kit::Paint::from(Solid::new([255, 0, 0, 255])),
        );
        return gpu_surface;
    };
    gpu.render_to_surface(
        scene,
        &mut gpu_surface,
        vello::peniko::Color::from_rgba8(16, 18, 24, 255),
        vello::AaConfig::Area,
    )
    .unwrap_or_default();
    gpu_surface
}

/// A 2x box-downsampled copy of `frame`: the thin-stroke AA deltas
/// (analytic vs coverage rasterizers disagree on EVERY pixel of a
/// 3px polyline) average out, while geometry shifts persist at
/// block granularity.
fn downsample(frame: &Surface) -> Surface {
    let hw = W / 2;
    let hh = H / 2;
    let mut out = Surface::new(hw, hh).unwrap_or_default();
    let mut painter = Painter::default();
    for y in 0..hh {
        for x in 0..hw {
            let mut acc = [0_u64; 3];
            for dy in 0..2 {
                for dx in 0..2 {
                    if let Some(px) = frame.pixel(x * 2 + dx, y * 2 + dy) {
                        acc[0] += u64::from(px[0]);
                        acc[1] += u64::from(px[1]);
                        acc[2] += u64::from(px[2]);
                    }
                }
            }
            painter.fill_rect(
                &mut out,
                paint_kit::Rect::from_size(
                    paint_kit::Vec2::new(f64::from(x as u32), f64::from(y as u32)),
                    paint_kit::Vec2::new(1.0, 1.0),
                ),
                &paint_kit::Paint::from(Solid::new([
                    u8::try_from(acc[0] / 4).unwrap_or(255),
                    u8::try_from(acc[1] / 4).unwrap_or(255),
                    u8::try_from(acc[2] / 4).unwrap_or(255),
                    255,
                ])),
            );
        }
    }
    out
}

fn compare(cpu: &Surface, gpu: &Surface, label: &str) {
    let cpu = downsample(cpu);
    let gpu = downsample(gpu);
    let (mut bad, mut worst, mut total) = (0_usize, 0_i32, 0_u64);
    let grid = W / 2 / BLOCK;
    let block_px = BLOCK * BLOCK;
    for by in 0..grid {
        for bx in 0..grid {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * BLOCK)..((by + 1) * BLOCK) {
                for x in (bx * BLOCK)..((bx + 1) * BLOCK) {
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
            let delta = (sr as i32 / block_px as i32)
                .max(sg as i32 / block_px as i32)
                .max(sb as i32 / block_px as i32);
            if delta > BLOCK_TOL {
                bad += 1;
            }
            worst = worst.max(delta);
            total += (sr.max(0) + sg.max(0) + sb.max(0)) as u64;
        }
    }
    let mean = total as f64 / ((W / 2 * H / 2) as f64 * 3.0);
    eprintln!(
        "charts scene-path parity ({label}, 2x downsampled): bad {bad}, worst {worst}, mean {mean:.2}"
    );
    assert!(
        bad <= ALLOWED_BAD && mean <= GLOBAL_TOL,
        "{label} scene-path parity failed: bad {bad} (allowed {ALLOWED_BAD}), \
         worst {worst} (tol {BLOCK_TOL}), mean {mean:.2} (tol {GLOBAL_TOL})"
    );
}

#[test]
fn sparkline_on_the_scene_path_matches_the_cpu_raster() {
    if !gpu_adapter_available() {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    }
    let chart = Sparkline::new(series());
    let cpu = cpu_frame(|fx| {
        chart.draw(
            fx,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::new(8.0, 8.0),
                paint_kit::Vec2::new(f64::from(W as u32 - 16), f64::from(H as u32 - 16)),
            ),
            0.0,
        )
    });
    let gpu = gpu_frame(|fx| {
        chart.draw(
            fx,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::new(8.0, 8.0),
                paint_kit::Vec2::new(f64::from(W as u32 - 16), f64::from(H as u32 - 16)),
            ),
            0.0,
        )
    });
    compare(&cpu, &gpu, "sparkline");
}

#[test]
fn bar_chart_on_the_scene_path_matches_the_cpu_raster() {
    if !gpu_adapter_available() {
        eprintln!("skip: no GPU device (probe-gated)");
        return;
    }
    let chart = BarChart::new(series());
    let cpu = cpu_frame(|fx| {
        chart.draw(
            fx,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::new(8.0, 8.0),
                paint_kit::Vec2::new(f64::from(W as u32 - 16), f64::from(H as u32 - 16)),
            ),
            0.0,
        )
    });
    let gpu = gpu_frame(|fx| {
        chart.draw(
            fx,
            paint_kit::Rect::from_size(
                paint_kit::Vec2::new(8.0, 8.0),
                paint_kit::Vec2::new(f64::from(W as u32 - 16), f64::from(H as u32 - 16)),
            ),
            0.0,
        )
    });
    compare(&cpu, &gpu, "bar");
}
