//! Frame allocation budgets (ADR-0022, alloc-kit pattern): the raster
//! hot path must not start heap-allocating. The Tracking allocator
//! counts every allocation; budgets are committed in raster.budget and
//! checked against measured snapshots. A regression that starts
//! allocating (or leaks) fails CI with the measured numbers.
//!
//! One test function drives every measurement sequentially: the
//! Tracking allocator is process-global, so parallel test threads
//! would pollute each other's counts.

#[global_allocator]
static TRACKING: alloc_kit::Tracking = alloc_kit::Tracking;

use alloc_kit::{Budget, Snapshot};
use paint_kit::effects::{backdrop_blur, gaussian_kernel, glass_card};
use paint_kit::{Paint, Painter, Rect, Solid, Surface, Vec2};

const W: usize = 384;
const H: usize = 853;

fn frame() -> Surface {
    Surface::new(W, H).unwrap_or_default()
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::from_size(Vec2::new(x, y), Vec2::new(w, h))
}

fn paint(color: [u8; 4]) -> paint_kit::Paint {
    Paint::from(Solid::new(color))
}

/// The corpus scene background, painted before each measurement so
/// the measured allocation counts cover only the operation under
/// test.
fn paint_background(s: &mut Surface, p: &mut Painter) {
    p.fill_rect(
        s,
        rect(0.0, 0.0, W as f64, H as f64),
        &paint([24, 26, 32, 255]),
    );
}

fn load_budgets() -> Vec<(String, Budget)> {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let path = std::path::Path::new(manifest).join("tests/raster.budget");
    match alloc_kit::load_budget_file(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("budget file load failed: {e}");
            Vec::new()
        }
    }
}

fn apply(budgets: &[(String, Budget)], name: &str, snap: Snapshot) {
    let violation = budgets.iter().find(|(n, _)| n == name).map_or_else(
        || {
            Some(format!(
                "{name}: no budget entry in raster.budget (allocs {}, live bytes {})",
                snap.total_allocs, snap.live_bytes
            ))
        },
        |(_, budget)| {
            budget
                .check(name, snap)
                .err()
                .map(|v| {
                    format!(
                        "{name}: allocation budget violated - {v:?} (measured allocs {}, live bytes {})",
                        snap.total_allocs, snap.live_bytes
                    )
                })
        },
    );
    assert!(
        violation.is_none(),
        "{}",
        violation.unwrap_or_else(|| "unknown budget failure".to_string())
    );
    eprintln!(
        "{name}: allocs {} live bytes {}",
        snap.total_allocs, snap.live_bytes
    );
}

#[test]
fn raster_hot_path_within_budget() {
    let budgets = load_budgets();
    assert!(
        budgets.len() >= 3,
        "raster.budget must define at least 3 budgets (found {})",
        budgets.len()
    );

    // fill_rect: the background op every frame runs.
    let mut s = frame();
    let mut p = Painter::default();
    paint_background(&mut s, &mut p);
    alloc_kit::reset();
    p.fill_rect(
        &mut s,
        rect(10.0, 10.0, 300.0, 100.0),
        &paint([220, 64, 64, 255]),
    );
    let snap = alloc_kit::snapshot();
    apply(&budgets, "fill_rect", snap);

    // backdrop_blur: the GP-5 effects kernel (scratch surface + taps).
    paint_background(&mut s, &mut p);
    let region = Rect::from_size(Vec2::new(48.0, 48.0), Vec2::new(128.0, 128.0));
    let kernel = gaussian_kernel(2.0);
    alloc_kit::reset();
    backdrop_blur(&mut s, region, &kernel);
    let snap = alloc_kit::snapshot();
    apply(&budgets, "backdrop_blur", snap);

    // glass_card: blur + premultiplied tint composite.
    paint_background(&mut s, &mut p);
    alloc_kit::reset();
    glass_card(&mut s, region, [128, 160, 200, 96], &kernel);
    let snap = alloc_kit::snapshot();
    apply(&budgets, "glass_card", snap);
}
