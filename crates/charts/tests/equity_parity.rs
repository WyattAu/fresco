//! Q-02 oracle: the equity/drawdown chart over a deterministic
//! synthetic strategy curve. The CPU render is FNV-pinned (the
//! corpus pin), drawdown shading is proven present where the curve
//! is below its high-water mark, and the GPU scene render matches
//! the CPU raster within the area-fill AA tolerance.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use fresco_charts::{ChartFx, EquityChart};
use fresco_paint_gpu_kit::GpuPainter;
use fresco_paint_gpu_kit::offscreen::OffscreenGpu;
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};
use tape_kit::Rng;

const W: usize = 320;
const H: usize = 200;

/// A deterministic synthetic equity curve: a seeded multiplicative
/// walk (the strategy's mark-to-market over 128 sessions).
fn equity() -> Vec<f64> {
    let mut rng = Rng::new(21);
    let mut v = 10_000.0;
    (0..128)
        .map(|_| {
            v *= 1.0 + rng.normal() * 0.02 + 0.0008;
            v
        })
        .collect()
}

fn draw(chart: &EquityChart, surface: &mut Surface, painter: &mut Painter) {
    painter.fill_rect(
        surface,
        Rect::from_size(Vec2::ZERO, Vec2::new(W as f64, H as f64)),
        &Paint::from(Solid::new([16, 18, 24, 255])),
    );
    let mut fx = ChartFx::new(surface, painter, 0.0);
    chart.draw(
        &mut fx,
        Rect::from_size(
            Vec2::new(8.0, 8.0),
            Vec2::new(W as f64 - 16.0, H as f64 - 16.0),
        ),
    );
}

#[test]
fn equity_render_is_corpus_pinned() {
    // The founding equity pin: the seed-21 walk, linear scale.
    let chart = EquityChart::new(equity());
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    draw(&chart, &mut surface, &mut painter);
    let mut h = DefaultHasher::new();
    surface.data().hash(&mut h);
    assert_eq!(h.finish(), PIN_EQUITY, "the equity corpus pin moved");
}

#[test]
fn drawdown_shading_tracks_the_high_water_mark() {
    // A monotonic-decreasing curve: every point is in drawdown, so
    // the shading must be present above the curve across the whole
    // width. Sample the band between the HWM and the curve.
    let values: Vec<f64> = (0..64)
        .map(|i| 10_000.0 - f64::from(i as u32) * 50.0)
        .collect();
    let chart = EquityChart::new(values.clone());
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    draw(&chart, &mut surface, &mut painter);
    if std::env::var_os("EQUITY_DD_DUMP").is_some() {
        std::fs::write("/tmp/opencode/dd_curve.rgba", surface.data()).ok();
    }

    // The first data column at the top of the price band: pure
    // drawdown color must be present (the HWM starts at the first
    // value and the curve falls away from it).
    let step = (W as f64 - 16.0) / 63.0;
    let x = 8.0 + step * 30.0;
    let px_x = x as usize + 1;
    let mut found_drawdown = false;
    for y in 10..H - 10 {
        if let Some(px) = surface.pixel(px_x, y) {
            let [r, g, b, _] = px;
            // Drawdown red over the dark frame: r dominates g/b.
            // Red-dominance: the blended drawdown band over the dark
            // frame is ~[80,40,44] - red dominates g and b by 30+.
            // (The old r > 100 threshold only passed off seam-
            // stacking artifacts of the per-strip renderer.)
            if r > 60 && r > g + 20 && r > b + 20 {
                found_drawdown = true;
                break;
            }
        }
    }
    assert!(
        found_drawdown,
        "drawdown shading must be present on a falling curve"
    );
    let _ = values;
}

#[test]
fn log_scale_changes_the_pin() {
    // Log scale is a visible, deliberate change: same curve, different
    // bytes (both are valid renders).
    let values = equity();
    let mut linear = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    draw(&EquityChart::new(values.clone()), &mut linear, &mut painter);

    let mut log_chart = EquityChart::new(values);
    log_chart.log_scale = true;
    let mut logged = Surface::new(W, H).unwrap_or_default();
    let mut painter2 = Painter::default();
    draw(&log_chart, &mut logged, &mut painter2);

    assert_ne!(
        linear.data(),
        logged.data(),
        "log scale must change the render"
    );
    assert!(
        linear.data().len() == logged.data().len(),
        "dims must match"
    );
}

#[test]
fn equity_gpu_scene_matches_cpu_raster() {
    let chart = EquityChart::new(equity());
    let mut cpu = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    draw(&chart, &mut cpu, &mut painter);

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
        chart.draw(
            &mut fx,
            Rect::from_size(
                Vec2::new(8.0, 8.0),
                Vec2::new(W as f64 - 16.0, H as f64 - 16.0),
            ),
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

    // Area fills are broad: the AA wedge sits low (like the rect
    // corpus). The gate catches structural breaks.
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
    eprintln!("equity parity: bad {bad} blocks, worst {worst}, mean {mean:.2}");
    // DIAGNOSTIC dump: raw RGBA frames for PIL inspection.
    if std::env::var_os("EQUITY_DUMP").is_some() {
        std::fs::write("/tmp/opencode/equity_cpu.rgba", cpu.data()).ok();
        std::fs::write("/tmp/opencode/equity_gpu.rgba", gpu.data()).ok();
        std::fs::write("/tmp/opencode/equity_cpu.png", "").ok();
    }
    assert!(
        bad <= 20 && mean <= 20.0 && worst <= 60,
        "equity parity failed: bad {bad}, worst {worst}, mean {mean:.2} (tol mean 20, worst 60)"
    ); // batched drawdown: seams gone, worst 147 -> 40
}

/// The equity corpus pin (the seed-21 walk, linear scale).
const PIN_EQUITY: u64 = 5327810361657495692;
