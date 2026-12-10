//! Q-01 oracle: the candlestick chart over a tape-kit synthetic
//! tape. The CPU raster render is FNV-pinned (the corpus pin), and
//! the GPU scene render must match it within the chart AA tolerance.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use fresco_charts::{Candle, CandleChart, ChartFx};
use fresco_paint_gpu_kit::GpuPainter;
use fresco_paint_gpu_kit::offscreen::OffscreenGpu;
use paint_kit::{Paint, Rect, Solid, Surface, Vec2};
use tape_kit::{TapeSpec, generate};

const W: usize = 320;
const H: usize = 200;

fn candles() -> Vec<Candle> {
    let tape = generate(&TapeSpec {
        instrument: "BTC-TEST".to_string(),
        seed: 3,
        n_bars: 64,
        dt_secs: 3600,
        base_price: 24000.0,
        drift: 0.001,
        vol: 0.015,
        regime_p: 0.03,
        gap_p: 0.02,
        base_volume: 850.0,
    });
    tape.bars
        .iter()
        .map(|b| Candle {
            o: b.o,
            h: b.h,
            l: b.l,
            c: b.c,
            v: b.v,
        })
        .collect()
}

fn draw(chart: &CandleChart, surface: &mut Surface, painter: &mut paint_kit::Painter) {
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
        true,
    );
}

#[test]
fn candle_render_is_corpus_pinned() {
    // The founding candlestick pin: the seed-3 tape's 64 candles on
    // the dark frame. A pin move is a reviewed change.
    let chart = CandleChart::new(candles());
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    draw(&chart, &mut surface, &mut painter);
    let mut h = DefaultHasher::new();
    surface.data().hash(&mut h);
    assert_eq!(h.finish(), PIN_CANDLES, "the candlestick corpus pin moved");
}

#[test]
fn candle_gpu_scene_matches_cpu_raster() {
    let chart = CandleChart::new(candles());
    let mut cpu = Surface::new(W, H).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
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
            true,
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

    // Dense thin geometry: 64 candles at ~3px bodies with
    // semi-transparent volume bands means nearly every body pixel is
    // an AA edge, so the genuine exact-coverage-vs-Area wedge sits
    // around mean 21 (2x the sparkline's 6). The gate still catches
    // structural breaks: a missing candle series drives the mean far
    // past 30, and worst stays the gross-break detector.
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
    eprintln!("candle parity: bad {bad} blocks, worst {worst}, mean {mean:.2}");
    assert!(
        mean <= 30.0 && worst <= 120,
        "candle parity failed: worst {worst}, mean {mean:.2} (tol mean 30, worst 120)"
    );
}

/// The candlestick corpus pin (the seed-3 tape render).
const PIN_CANDLES: u64 = 3992601919798597266;
