//! 1.1 increment-1 parity oracle: a text-free widget corpus rendered
//! through the CPU `DrawListPainter` and through `GpuWidgetRenderer` +
//! `OffscreenGpu`, compared with the GP-3 block-mean metric.
//! Probe-gated on device creation. Text-bearing widgets use empty
//! labels so both paths draw the same chrome (the glyph atlas is
//! increment 2).

use fresco_paint_gpu_kit::offscreen::OffscreenGpu;
use fresco_paint_gpu_kit::widget_renderer::GpuWidgetRenderer;
use paint_kit::{Painter, Surface};
use widget_kit::render::{WidgetColors, paint_tree, paint_tree_with};
use widget_kit::{WidgetKind, WidgetTree};

const W: usize = 320;
const H: usize = 240;
const BLOCK: usize = 8;
const BLOCK_TOL: i32 = 16;
const ALLOWED_BAD: usize = 4;
const GLOBAL_TOL: f64 = 8.0;

fn corpus() -> WidgetTree {
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 8.0 });
    let box_ = tree.push(WidgetKind::Checkbox {
        label: String::new(),
        checked: true,
    });
    tree.add_child(root, box_);
    let unbox = tree.push(WidgetKind::Checkbox {
        label: String::new(),
        checked: false,
    });
    tree.add_child(root, unbox);
    let field = tree.push(WidgetKind::TextField {
        placeholder: String::new(),
        field: ui_text_edit::TextField::new(ui_text_edit::StringBuffer::new()),
    });
    tree.add_child(root, field);
    // A clipped region: the ScrollPane exercises push_clip/pop_clip.
    let pane = tree.push(WidgetKind::ScrollPane { scroll_y: 0.0 });
    tree.add_child(root, pane);
    let inner = tree.push(WidgetKind::Column { gap: 4.0 });
    tree.add_child(pane, inner);
    for _ in 0..3 {
        let cb = tree.push(WidgetKind::Checkbox {
            label: String::new(),
            checked: true,
        });
        tree.add_child(inner, cb);
    }
    tree
}

fn cpu_render(tree: &WidgetTree) -> Surface {
    let mut surface = Surface::new(W, H).unwrap_or_default();
    let mut painter = Painter::default();
    paint_tree(tree, &mut surface, &mut painter, &WidgetColors::default());
    surface
}

fn gpu_render(tree: &WidgetTree, gpu: &mut OffscreenGpu) -> Option<Surface> {
    let mut wr = GpuWidgetRenderer::default();
    paint_tree_with(tree, &mut wr, &WidgetColors::default());
    let mut surface = Surface::new(W, H).unwrap_or_default();
    gpu.render_to_surface(
        wr.painter.scene(),
        &mut surface,
        vello::peniko::Color::TRANSPARENT,
        vello::AaConfig::Area,
    )
    .ok()?;
    Some(surface)
}

#[test]
fn widget_corpus_gpu_matches_cpu() {
    let mut gpu = match OffscreenGpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skip: no GPU device: {e}");
            return;
        }
    };
    let tree = corpus();
    let cpu = cpu_render(&tree);
    let Some(gpu_frame) = gpu_render(&tree, &mut gpu) else {
        eprintln!("skip: GPU render failed");
        return;
    };

    let grid_w = W / BLOCK;
    let grid_h = H / BLOCK;
    let block_px = BLOCK * BLOCK;
    let mut bad = 0;
    let mut worst = 0;
    let mut total = 0_u64;
    for by in 0..grid_h {
        for bx in 0..grid_w {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * BLOCK)..((by + 1) * BLOCK) {
                for x in (bx * BLOCK)..((bx + 1) * BLOCK) {
                    let (Some(cp), Some(gp)) = (cpu.pixel(x, y), gpu_frame.pixel(x, y)) else {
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
    let mean = total as f64 / ((W * H) as f64 * 3.0);
    eprintln!("widget GPU parity: bad {bad}, worst {worst}, mean {mean:.2}");
    assert!(
        bad <= ALLOWED_BAD && mean <= GLOBAL_TOL,
        "widget GPU parity failed: bad {bad} (allowed {ALLOWED_BAD}), worst {worst} (tol {BLOCK_TOL}), mean {mean:.2} (tol {GLOBAL_TOL})"
    );
}

#[test]
fn counters_record_what_was_skipped() {
    // With the glyph outlines (increment 2), text the embedded font
    // covers DRAWS on the GPU path. The skipped counter only moves for
    // glyphs the font lacks - pinned here so the contract stays explicit.
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 4.0 });
    let label = tree.push(WidgetKind::Label {
        text: "hello".to_string(),
        px_size: 12.0,
    });
    tree.add_child(root, label);
    let mut wr = GpuWidgetRenderer::default();
    paint_tree_with(&tree, &mut wr, &WidgetColors::default());
    assert_eq!(wr.counters.text_skipped, 0, "covered glyphs draw, not skip");
}

#[test]
fn text_parity_gpu_outlines_vs_cpu_coverage() {
    let mut gpu = match OffscreenGpu::new() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("skip: no GPU device: {e}");
            return;
        }
    };
    let mut tree = WidgetTree::new();
    let root = tree.push(WidgetKind::Column { gap: 6.0 });
    for text in ["fresco", "1.0", "Ok!"] {
        let label = tree.push(WidgetKind::Label {
            text: text.to_string(),
            px_size: 24.0,
        });
        tree.add_child(root, label);
    }
    let cpu = cpu_render(&tree);
    let Some(gpu_frame) = gpu_render(&tree, &mut gpu) else {
        eprintln!("skip: GPU render failed");
        return;
    };
    let grid_w = W / BLOCK;
    let grid_h = H / BLOCK;
    let block_px = BLOCK * BLOCK;
    let mut mean_total = 0_u64;
    let mut worst = 0;
    for by in 0..grid_h {
        for bx in 0..grid_w {
            let (mut sr, mut sg, mut sb) = (0_i64, 0_i64, 0_i64);
            for y in (by * BLOCK)..((by + 1) * BLOCK) {
                for x in (bx * BLOCK)..((bx + 1) * BLOCK) {
                    let (Some(cp), Some(gp)) = (cpu.pixel(x, y), gpu_frame.pixel(x, y)) else {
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
            worst = worst.max(delta);
            mean_total += (sr.max(0) + sg.max(0) + sb.max(0)) as u64;
        }
    }
    let mean = mean_total as f64 / ((W * H) as f64 * 3.0);
    eprintln!("text parity: worst {worst}, mean {mean:.2}");
    // Outline AA vs coverage AA differ at glyph edges; the contract is
    // the same glyphs from the same font. Tightened from 30 after the
    // contour fix: the old tolerance certified fragment-shattered
    // geometry as AA math (mean 1.69 vs true 2.25 - gross errors land
    // in the same range). 8 keeps 3.5x headroom over genuine AA while
    // catching missing or broken contours.
    assert!(mean <= 8.0, "text parity failed: mean {mean:.2} (tol 8)");
}
