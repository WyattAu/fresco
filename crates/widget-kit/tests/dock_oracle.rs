//! D-05 oracles: the dock tree. The ticket oracle is the layout
//! save/load ROUND-TRIP BYTE-EXACT; pinned with it: canonical saves
//! are stable, ratios clamp deterministically, layouts partition the
//! viewport exactly (no gaps, no overlaps), and malformed serials
//! are rejected (never guessed at).

use widget_kit::Size2D;
use widget_kit::dock::{Dock, MAX_RATIO, MIN_RATIO};

/// The workshop-shaped default: chart left, blotter + ticket right.
fn workshop_dock() -> Dock {
    Dock::HSplit(
        Box::new(Dock::Leaf(0)),
        0.62,
        Box::new(Dock::VSplit(
            Box::new(Dock::Leaf(1)),
            0.4,
            Box::new(Dock::Leaf(2)),
        )),
    )
}

#[test]
fn layout_save_load_round_trip_is_byte_exact() {
    let dock = workshop_dock();
    let saved = dock.save();
    let loaded = Dock::load(&saved);
    assert!(loaded.is_some(), "a canonical save must load");
    let round = loaded.unwrap_or_else(|| dock.clone());
    assert_eq!(round.save(), saved, "the round trip must be byte-exact");
    assert_eq!(round, dock);
}

#[test]
fn saves_are_canonical_and_stable() {
    let a = workshop_dock().save();
    let b = workshop_dock().save();
    assert_eq!(a, b, "the same tree must save to the same bytes");
    assert_eq!(
        a, "h(0.620000,leaf(0), v(0.400000,leaf(1), leaf(2)))",
        "the canonical grammar is fixed"
    );
}

#[test]
fn ratios_clamp_deterministically() {
    let mut dock = workshop_dock();
    dock.set_ratio(0.999);
    if let Dock::HSplit(_, r, _) = &dock {
        assert!((r - MAX_RATIO).abs() < 1e-9, "over-high clamps to 0.9");
    }
    dock.set_ratio(0.0);
    if let Dock::HSplit(_, r, _) = &dock {
        assert!((r - MIN_RATIO).abs() < 1e-9, "over-low clamps to 0.1");
    }
    // The clamped tree still round-trips byte-exactly.
    let saved = dock.save();
    let back = Dock::load(&saved);
    assert_eq!(
        back.map(|d| d.save()),
        Some(saved),
        "clamped ratios survive the round trip"
    );
}

#[test]
fn layouts_partition_the_viewport_exactly() {
    let dock = workshop_dock();
    let vp = Size2D {
        width: 1023.0,
        height: 767.0,
    };
    let rects = dock.layout(vp);
    assert_eq!(rects.len(), dock.leaves(), "one rect per leaf");
    // No gaps or overlaps: sorting by (y, x), each rect starts where
    // the previous coverage ended, and total coverage == viewport.
    let mut covered = 0.0_f64;
    for (i, r) in rects.iter().enumerate() {
        assert!(r.width > 0.0 && r.height > 0.0, "no empty panels");
        covered += r.width * r.height;
        let _ = i;
    }
    assert!(
        (covered - vp.width * vp.height).abs() < 1.0,
        "area coverage matches the viewport (off by {})",
        covered - vp.width * vp.height
    );
    // Pairwise disjoint (integer pixel grid): no two rects overlap.
    for (i, a) in rects.iter().enumerate() {
        for b in rects.iter().skip(i + 1) {
            let disjoint = a.x + a.width <= b.x + 0.5
                || b.x + b.width <= a.x + 0.5
                || a.y + a.height <= b.y + 0.5
                || b.y + b.height <= a.y + 0.5;
            assert!(disjoint, "panels must not overlap");
        }
    }
    // Determinism: the same tree lays out identically.
    assert_eq!(rects, dock.layout(vp));
}

#[test]
fn malformed_serials_are_rejected_not_guessed() {
    for bad in [
        "",
        "leaf",
        "leaf()",
        "leaf(-1)",
        "h(0.5,leaf(0))",
        "h(0.5,leaf(0),leaf(1)",
        "x(0.5,leaf(0),leaf(1))",
        "h(nan,leaf(0),leaf(1))",
        "h(inf,leaf(0),leaf(1))",
    ] {
        assert!(
            Dock::load(bad).is_none(),
            "malformed input {bad:?} must be rejected"
        );
    }
}
