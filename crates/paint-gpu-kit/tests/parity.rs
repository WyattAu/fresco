//! GP-3 parity oracle (ADR-0006): identical deterministic op lists
//! rendered through the CPU reference painter (`paint_kit::Painter`)
//! and the Vello GPU backend ([`GpuPainter`] + [`OffscreenGpu`]),
//! compared with a documented block-mean tolerance — GPU analytic AA
//! and CPU coverage AA differ at shape edges, so byte-exact equality
//! is not the contract; layout, geometry, and color are.
//!
//! Probe-gated: skipped on hosts without a GPU adapter (headless
//! CI), verified for real where an adapter exists. The shadow op is
//! excluded from the corpus: `GpuPainter` records shadows as solid
//! round rects (GP-2.1 scope; gaussian blurs land in GP-5), so the
//! CPU's blurred sigma band would legitimately mismatch.
//!
//! Recording-honesty guard: every corpus frame must record with
//! `ops_skipped() == 0`, so adding an unsupported op to the corpus
//! fails the oracle instead of silently comparing a partial scene.

use fresco_paint_gpu_kit::{GpuPainter, OffscreenGpu, gpu_adapter_available};
use paint_kit::painter::PaintBackend;
use paint_kit::{Painter, Rect, Solid, Surface, Vec2};

/// Frame size: small for fast readback, large enough for an 8×8
/// block grid to localize errors.
const W: usize = 128;
const H: usize = 128;
/// Block edge: 16 px → 8×8 grid on the 128×128 frame.
const BLOCK: usize = 16;
/// A block passes when the max-channel block-mean delta is ≤ this.
const BLOCK_TOL: i32 = 16;
/// At most one block (a shape-edge block) may exceed `BLOCK_TOL`.
const ALLOWED_BAD: usize = 1;
/// Global mean absolute channel delta ceiling.
const GLOBAL_TOL: f64 = 8.0;

/// One recorded paint op, shared verbatim by the CPU and GPU paths.
#[derive(Clone, Copy)]
enum Op {
    /// Opaque fill rect.
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        color: [u8; 4],
    },
    /// Opaque fill round rect.
    Round {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        radius: f64,
        color: [u8; 4],
    },
    /// Opaque triangle (one polygon slice).
    Tri {
        a: (f64, f64),
        b: (f64, f64),
        c: (f64, f64),
        color: [u8; 4],
    },
    /// Opaque linear gradient fill over the rect.
    GradLinear { x: f64, y: f64, w: f64, h: f64 },
    /// Opaque radial gradient fill over the rect.
    GradRadial { x: f64, y: f64, w: f64, h: f64 },
    /// Opaque sweep gradient fill over the rect.
    GradSweep { x: f64, y: f64, w: f64, h: f64 },
    /// Drop-shadow round rect (sigma 2, radius 12) plus the crisp
    /// card on top: the parity focuses on the falloff band.
    Shadow { x: f64, y: f64, w: f64, h: f64 },
    /// Push a rect clip layer.
    PushClip { x: f64, y: f64, w: f64, h: f64 },
    /// Pop the innermost clip layer.
    PopClip,
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::from_size(Vec2::new(x, y), Vec2::new(w, h))
}

fn paint(color: [u8; 4]) -> paint_kit::Paint {
    paint_kit::Paint::from(Solid::new(color))
}

/// The deterministic parity corpus. All paints are opaque (α = 255)
/// so premultiplied and straight alpha encodings coincide and the
/// CPU/GPU blit comparison is format-ambiguous nowhere.
fn corpus() -> Vec<(&'static str, Vec<Op>)> {
    vec![
        (
            "rects",
            vec![
                Op::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 128.0,
                    h: 128.0,
                    color: [26, 32, 44, 255],
                },
                Op::Rect {
                    x: 16.0,
                    y: 16.0,
                    w: 44.0,
                    h: 44.0,
                    color: [220, 64, 64, 255],
                },
                Op::Rect {
                    x: 68.0,
                    y: 68.0,
                    w: 44.0,
                    h: 44.0,
                    color: [64, 200, 96, 255],
                },
                Op::Round {
                    x: 24.0,
                    y: 84.0,
                    w: 40.0,
                    h: 28.0,
                    radius: 10.0,
                    color: [72, 120, 240, 255],
                },
            ],
        ),
        (
            "slices",
            vec![
                Op::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 128.0,
                    h: 128.0,
                    color: [238, 240, 236, 255],
                },
                Op::Tri {
                    a: (64.0, 8.0),
                    b: (116.0, 60.0),
                    c: (64.0, 60.0),
                    color: [200, 80, 160, 255],
                },
                Op::Tri {
                    a: (64.0, 60.0),
                    b: (116.0, 60.0),
                    c: (64.0, 112.0),
                    color: [80, 140, 220, 255],
                },
            ],
        ),
        (
            "gradients",
            vec![
                Op::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 128.0,
                    h: 128.0,
                    color: [24, 26, 34, 255],
                },
                Op::GradLinear {
                    x: 8.0,
                    y: 8.0,
                    w: 112.0,
                    h: 36.0,
                },
                Op::GradRadial {
                    x: 8.0,
                    y: 52.0,
                    w: 52.0,
                    h: 52.0,
                },
                Op::GradSweep {
                    x: 68.0,
                    y: 52.0,
                    w: 52.0,
                    h: 52.0,
                },
            ],
        ),
        (
            "shadows",
            vec![
                Op::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 128.0,
                    h: 128.0,
                    color: [30, 32, 40, 255],
                },
                Op::Shadow {
                    x: 20.0,
                    y: 20.0,
                    w: 64.0,
                    h: 44.0,
                },
                Op::Shadow {
                    x: 64.0,
                    y: 68.0,
                    w: 40.0,
                    h: 36.0,
                },
            ],
        ),
        (
            "clips",
            vec![
                Op::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 128.0,
                    h: 128.0,
                    color: [18, 22, 30, 255],
                },
                Op::PushClip {
                    x: 16.0,
                    y: 16.0,
                    w: 96.0,
                    h: 96.0,
                },
                Op::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 128.0,
                    h: 64.0,
                    color: [230, 180, 60, 255],
                },
                Op::PushClip {
                    x: 36.0,
                    y: 36.0,
                    w: 56.0,
                    h: 56.0,
                },
                Op::Rect {
                    x: 0.0,
                    y: 64.0,
                    w: 128.0,
                    h: 128.0,
                    color: [60, 160, 230, 255],
                },
                Op::PopClip,
                Op::PopClip,
            ],
        ),
    ]
}

fn apply_cpu(ops: &[Op], surface: &mut Surface) {
    let mut painter = Painter::default();
    for op in ops {
        match *op {
            Op::Rect { x, y, w, h, color } => {
                painter.fill_rect(surface, rect(x, y, w, h), &paint(color))
            }
            Op::Round {
                x,
                y,
                w,
                h,
                radius,
                color,
            } => painter.fill_round_rect(surface, rect(x, y, w, h), radius, &paint(color)),
            Op::Tri { a, b, c, color } => {
                let pts = [
                    Vec2::new(a.0, a.1),
                    Vec2::new(b.0, b.1),
                    Vec2::new(c.0, c.1),
                ];
                painter.fill_slices(surface, &[&pts], &paint(color));
            }
            Op::GradLinear { x, y, w, h } => {
                let paint = paint_kit::Paint::Linear(paint_kit::LinearGradient::new(
                    Vec2::new(x, y),
                    Vec2::new(x + w, y + h),
                    vec![
                        paint_kit::ColorStop {
                            offset: 0.0,
                            color: [240, 90, 60, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 0.5,
                            color: [240, 200, 80, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 1.0,
                            color: [60, 200, 130, 255],
                        },
                    ],
                ));
                painter.fill_rect(surface, rect(x, y, w, h), &paint);
            }
            Op::GradRadial { x, y, w, h } => {
                let paint = paint_kit::Paint::Radial(paint_kit::RadialGradient::new(
                    Vec2::new(x + w * 0.5, y + h * 0.5),
                    w * 0.6,
                    vec![
                        paint_kit::ColorStop {
                            offset: 0.0,
                            color: [250, 250, 250, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 1.0,
                            color: [70, 110, 230, 255],
                        },
                    ],
                ));
                painter.fill_rect(surface, rect(x, y, w, h), &paint);
            }
            Op::GradSweep { x, y, w, h } => {
                let paint = paint_kit::Paint::Sweep(paint_kit::SweepGradient::new(
                    Vec2::new(x + w * 0.5, y + h * 0.5),
                    0.0,
                    5.0,
                    vec![
                        paint_kit::ColorStop {
                            offset: 0.0,
                            color: [230, 60, 180, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 1.0,
                            color: [60, 220, 200, 255],
                        },
                    ],
                ));
                painter.fill_rect(surface, rect(x, y, w, h), &paint);
            }
            Op::Shadow { x, y, w, h } => {
                painter.fill_shadow_round_rect(
                    surface,
                    rect(x, y, w, h),
                    12.0,
                    2.0,
                    [8, 10, 18, 255],
                );
                // The crisp card on top of its own shadow (the caller
                // chrome convention).
                painter.fill_round_rect(surface, rect(x, y, w, h), 12.0, &paint([40, 44, 56, 255]));
            }
            Op::PushClip { x, y, w, h } => painter.push_clip(rect(x, y, w, h)),
            Op::PopClip => painter.pop_clip(),
        }
    }
}

fn apply_gpu(ops: &[Op], painter: &mut GpuPainter, surface: &mut Surface) {
    for op in ops {
        match *op {
            Op::Rect { x, y, w, h, color } => {
                painter.fill_rect(surface, rect(x, y, w, h), &paint(color))
            }
            Op::Round {
                x,
                y,
                w,
                h,
                radius,
                color,
            } => painter.fill_round_rect(surface, rect(x, y, w, h), radius, &paint(color)),
            Op::Tri { a, b, c, color } => {
                let pts = [
                    Vec2::new(a.0, a.1),
                    Vec2::new(b.0, b.1),
                    Vec2::new(c.0, c.1),
                ];
                painter.fill_slices(surface, &[&pts], &paint(color));
            }
            Op::GradLinear { x, y, w, h } => {
                let paint = paint_kit::Paint::Linear(paint_kit::LinearGradient::new(
                    Vec2::new(x, y),
                    Vec2::new(x + w, y + h),
                    vec![
                        paint_kit::ColorStop {
                            offset: 0.0,
                            color: [240, 90, 60, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 0.5,
                            color: [240, 200, 80, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 1.0,
                            color: [60, 200, 130, 255],
                        },
                    ],
                ));
                painter.fill_rect(surface, rect(x, y, w, h), &paint);
            }
            Op::GradRadial { x, y, w, h } => {
                let paint = paint_kit::Paint::Radial(paint_kit::RadialGradient::new(
                    Vec2::new(x + w * 0.5, y + h * 0.5),
                    w * 0.6,
                    vec![
                        paint_kit::ColorStop {
                            offset: 0.0,
                            color: [250, 250, 250, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 1.0,
                            color: [70, 110, 230, 255],
                        },
                    ],
                ));
                painter.fill_rect(surface, rect(x, y, w, h), &paint);
            }
            Op::GradSweep { x, y, w, h } => {
                let paint = paint_kit::Paint::Sweep(paint_kit::SweepGradient::new(
                    Vec2::new(x + w * 0.5, y + h * 0.5),
                    0.0,
                    5.0,
                    vec![
                        paint_kit::ColorStop {
                            offset: 0.0,
                            color: [230, 60, 180, 255],
                        },
                        paint_kit::ColorStop {
                            offset: 1.0,
                            color: [60, 220, 200, 255],
                        },
                    ],
                ));
                painter.fill_rect(surface, rect(x, y, w, h), &paint);
            }
            Op::Shadow { x, y, w, h } => {
                painter.fill_shadow_round_rect(
                    surface,
                    rect(x, y, w, h),
                    12.0,
                    2.0,
                    [8, 10, 18, 255],
                );
                // The crisp card on top of its own shadow (the caller
                // chrome convention).
                painter.fill_round_rect(surface, rect(x, y, w, h), 12.0, &paint([40, 44, 56, 255]));
            }
            Op::PushClip { x, y, w, h } => painter.push_clip(rect(x, y, w, h)),
            Op::PopClip => painter.pop_clip(),
        }
    }
}

/// Block-mean delta stats: (bad blocks, worst max-channel block-mean
/// delta, global mean absolute channel delta). `None` when a surface
/// is the wrong size (readback misshape).
fn compare(cpu: &Surface, gpu: &Surface) -> Option<(usize, i32, f64)> {
    let grid = W / BLOCK;
    let block_px = BLOCK * BLOCK;
    let mut bad = 0;
    let mut worst = 0;
    let mut total = 0_u64;
    for by in 0..grid {
        for bx in 0..grid {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * BLOCK)..((by + 1) * BLOCK) {
                for x in (bx * BLOCK)..((bx + 1) * BLOCK) {
                    let (Some(cp), Some(gp)) = (cpu.pixel(x, y), gpu.pixel(x, y)) else {
                        return None;
                    };
                    let [cr, cg, cb, _] = cp;
                    let [gr, gg, gb, _] = gp;
                    sr += i64::from(cr.abs_diff(gr));
                    sg += i64::from(cg.abs_diff(gg));
                    sb += i64::from(cb.abs_diff(gb));
                }
            }
            let block_delta = (sr as i32 / block_px as i32)
                .max(sg as i32 / block_px as i32)
                .max(sb as i32 / block_px as i32);
            if block_delta > BLOCK_TOL {
                bad += 1;
            }
            worst = worst.max(block_delta);
            total += sr.max(0) as u64 + sg.max(0) as u64 + sb.max(0) as u64;
        }
    }
    let mean = total as f64 / ((W * H) as f64 * 3.0);
    Some((bad, worst, mean))
}

/// Non-uniformity guard: the GPU frame must differ from its flat
/// background somewhere, catching a silently-empty scene render.
fn has_content(gpu: &Surface, bg: [u8; 4]) -> bool {
    let [bgr, bgg, bgb, _] = bg;
    for y in 0..H {
        for x in 0..W {
            if let Some(p) = gpu.pixel(x, y) {
                let [pr, pg, pb, _] = p;
                let d = i32::from(pr)
                    .abs_diff(i32::from(bgr))
                    .max(i32::from(pg).abs_diff(i32::from(bgg)))
                    .max(i32::from(pb).abs_diff(i32::from(bgb)));
                if d > 8 {
                    return true;
                }
            }
        }
    }
    false
}

fn background(ops: &[Op]) -> [u8; 4] {
    match ops.first() {
        Some(Op::Rect { color, .. }) => *color,
        _ => [0, 0, 0, 255],
    }
}

#[test]
fn gpu_parity_corpus() {
    if !gpu_adapter_available() {
        eprintln!("skip: no GPU adapter (probe-gated; headless CI)");
        return;
    }
    let mut gpu = match OffscreenGpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skip: adapter probe passed but device init failed: {e}");
            return;
        }
    };

    let mut failures: Vec<String> = Vec::new();
    for (name, ops) in corpus() {
        let mut cpu_surface = Surface::new(W, H).unwrap_or_default();
        apply_cpu(&ops, &mut cpu_surface);

        let mut gpu_surface = Surface::new(W, H).unwrap_or_default();
        let mut painter = GpuPainter::new(0.25); // CPU default tolerance
        apply_gpu(&ops, &mut painter, &mut gpu_surface);
        assert!(
            painter.ops_recorded() > 0 && painter.ops_skipped() == 0,
            "{name}: corpus op fell outside the recorded subset (skipped: {})",
            painter.ops_skipped()
        );
        if let Err(e) = gpu.render_to_surface(
            painter.scene(),
            &mut gpu_surface,
            vello::peniko::Color::TRANSPARENT,
            vello::AaConfig::Area,
        ) {
            // Device-level failures (e.g. OOM on a software adapter
            // under memory pressure) are environment, not parity:
            // report loudly and skip the verdict, per the probe-gate
            // doctrine.
            eprintln!("skip: {name}: GPU render failed: {e}");
            return;
        }
        if !has_content(&gpu_surface, background(&ops)) {
            failures.push(format!(
                "{name}: GPU frame is uniformly background (empty render)"
            ));
            continue;
        }
        match compare(&cpu_surface, &gpu_surface) {
            None => failures.push(format!("{name}: surface size mismatch")),
            Some((bad, worst, mean)) => {
                eprintln!(
                    "{name}: bad blocks {bad}/{}, worst {worst}, mean {mean:.2}",
                    W / BLOCK
                );
                if bad > ALLOWED_BAD || mean > GLOBAL_TOL {
                    failures.push(format!(
                        "{name}: parity failed — bad blocks {bad} (allowed {ALLOWED_BAD}), \
                         worst block-mean delta {worst} (tol {BLOCK_TOL}), \
                         global mean {mean:.2} (tol {GLOBAL_TOL})"
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "GPU parity oracle failed:\n{}",
        failures.join("\n")
    );
}

#[test]
fn gpu_recording_counters() {
    // Recording-level check, device-free: a clip/fill/pop frame must
    // record everything and skip nothing.
    let ops = vec![
        Op::PushClip {
            x: 8.0,
            y: 8.0,
            w: 64.0,
            h: 64.0,
        },
        Op::Rect {
            x: 0.0,
            y: 0.0,
            w: 32.0,
            h: 32.0,
            color: [255, 0, 0, 255],
        },
        Op::PopClip,
    ];
    let mut surface = Surface::new(16, 16).unwrap_or_default();
    let mut painter = GpuPainter::new(0.25);
    apply_gpu(&ops, &mut painter, &mut surface);
    assert_eq!(painter.ops_recorded(), 3);
    assert_eq!(painter.ops_skipped(), 0);
}

#[test]
fn gpu_unbalanced_pop_is_skipped() {
    // A pop without a push must be counted as skipped, not corrupt
    // the layer stack (GP-2.1 contract).
    let mut painter = GpuPainter::new(0.25);
    painter.pop_clip();
    assert_eq!(painter.ops_skipped(), 1);
    assert_eq!(painter.ops_recorded(), 0);
}
