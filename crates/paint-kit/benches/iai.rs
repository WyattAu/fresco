//! Deterministic raster benchmarks (ADR-0022, algo-kit pattern): iai
//! gates instruction-count regressions; criterion-style wall clock
//! does not. Scenes are fixed - no RNG, no time, no environment
//! sensitivity. The blur/glass taps mirror the effects corpus.
#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
#![allow(clippy::cast_sign_loss, clippy::cast_possible_wrap)]
// the group macro generates undocumented pub items; bench target only
#![allow(missing_docs)]

use iai_callgrind::{library_benchmark, library_benchmark_group, main};
use paint_kit::effects::{backdrop_blur, gaussian_kernel, glass_card};
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};
use std::hint::black_box;

const W: usize = 384;
const H: usize = 853;

// A53-class logical viewport, painted once per bench run.
fn frame() -> Surface {
    Surface::new(W, H).unwrap_or_default()
}

fn painter() -> Painter {
    Painter::default()
}

fn rect(x: f64, y: f64, w: usize, h: usize) -> Rect {
    Rect::from_size(
        Vec2::new(x, y),
        Vec2::new(f64::from(w as u32), f64::from(h as u32)),
    )
}

fn opaque(color: [u8; 4]) -> Paint {
    Paint::from(Solid::new(color))
}

#[library_benchmark]
fn bench_fill_rect_full_frame() -> usize {
    let mut s = frame();
    let mut p = painter();
    p.fill_rect(&mut s, rect(0.0, 0.0, W, H), &opaque([26, 32, 44, 255]));
    black_box(s.data().len())
}

#[library_benchmark]
fn bench_fill_round_rect_x100() -> usize {
    let mut s = frame();
    let mut p = painter();
    for i in 0..100 {
        let x = f64::from(i % 10) * 36.0;
        let y = f64::from(i / 10) * 40.0;
        p.fill_round_rect(
            &mut s,
            rect(x, y, 32, 28),
            8.0,
            &opaque([72, 120, 240, 255]),
        );
    }
    black_box(s.data().len())
}

#[library_benchmark]
fn bench_fill_slices() -> usize {
    let mut s = frame();
    let mut p = painter();
    let tri = [
        Vec2::new(64.0, 8.0),
        Vec2::new(116.0, 60.0),
        Vec2::new(64.0, 60.0),
    ];
    p.fill_slices(&mut s, &[&tri], &opaque([200, 80, 160, 255]));
    black_box(s.data().len())
}

// GP-5 backdrop blur at sigma 2.0 on a 96x96 region: the effects
// workload (identical taps to the GPU pass).
#[library_benchmark]
fn bench_backdrop_blur() -> usize {
    let mut s = frame();
    let mut p = painter();
    p.fill_rect(&mut s, rect(0.0, 0.0, W, H), &opaque([24, 26, 32, 255]));
    let region = Rect::from_size(Vec2::new(48.0, 48.0), Vec2::new(128.0, 128.0));
    let kernel = gaussian_kernel(2.0);
    backdrop_blur(&mut s, region, &kernel);
    black_box(s.data().len())
}

#[library_benchmark]
fn bench_glass_card() -> usize {
    let mut s = frame();
    let mut p = painter();
    p.fill_rect(&mut s, rect(0.0, 0.0, W, H), &opaque([24, 26, 32, 255]));
    let region = Rect::from_size(Vec2::new(48.0, 48.0), Vec2::new(128.0, 128.0));
    let kernel = gaussian_kernel(2.0);
    glass_card(&mut s, region, [128, 160, 200, 96], &kernel);
    black_box(s.data().len())
}

library_benchmark_group!(
    name = bench_raster_core;
    benchmarks = bench_fill_rect_full_frame, bench_fill_round_rect_x100, bench_fill_slices
);

library_benchmark_group!(
    name = bench_effects;
    benchmarks = bench_backdrop_blur, bench_glass_card
);

main!(library_benchmark_groups = bench_raster_core, bench_effects);
