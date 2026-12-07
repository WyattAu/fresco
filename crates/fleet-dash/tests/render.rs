//! The corpus test: the composed pacing dashboard is deterministic
//! (two renders, byte-identical) and FNV-pinned. Re-pin the key only
//! with a reviewed panel change.

use fleet_dash::{feeds, render_pacing_panels};
use paint_kit::{Painter, Surface};

/// Standard FNV-1a 32-bit over bytes.
fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in bytes {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// A deterministic pacing feed shaped like the real fresco-game
/// pacing.csv: 4-column rows, frame numbers increasing, paint/present
/// microseconds, fps in milli-units.
fn sample_csv() -> String {
    let mut lines = Vec::new();
    for i in 0..60_u64 {
        let paint = 900 + (i * 37) % 900;
        let present = if i % 17 == 0 {
            11_350
        } else {
            7_400 + (i * 13) % 700
        };
        let fps = 30_000 + (i * 911) % 42_000;
        lines.push(format!("{i},{paint},{present},{fps}"));
    }
    lines.join("\n")
}

#[test]
fn dashboard_is_deterministic_and_fnv_pinned() {
    let rows = feeds::read_pacing_csv(&sample_csv());
    assert_eq!(rows.len(), 60, "feed parse must keep every row");

    let mut a = Surface::new(640, 400).unwrap_or_default();
    let mut b = Surface::new(640, 400).unwrap_or_default();
    render_pacing_panels(&mut a, &rows);
    render_pacing_panels(&mut b, &rows);
    assert_eq!(a.data(), b.data(), "dashboard render must be deterministic");

    let key = fnv(a.data());
    println!("pacing dashboard corpus key: {key:#010x}");
    // Golden key: 60-row synthetic feed, 640x400. Re-pin only with a
    // reviewed panel change.
    assert_eq!(
        key, 0x3ffe_322e,
        "pacing dashboard corpus drift: {key:#010x}"
    );
}

#[test]
fn legacy_three_column_rows_parse() {
    let rows = feeds::read_pacing_csv("1,900,30500\n2,1100,29500\n");
    assert_eq!(rows.len(), 2);
    let first = rows.first().map(|r| (r.frame, r.present_us));
    assert_eq!(first, Some((1, None)), "legacy rows carry no present_us");
}

#[test]
fn status_overlay_changes_frame_and_stays_deterministic() {
    let rows = feeds::read_pacing_csv(&sample_csv());
    let mut base = Surface::new(640, 400).unwrap_or_default();
    let mut with_overlay = Surface::new(640, 400).unwrap_or_default();
    render_pacing_panels(&mut base, &rows);
    let mut painter = Painter::default();
    render_pacing_panels(&mut with_overlay, &rows);

    let lines = [
        "estate status".to_string(),
        "\u{2713} ssh ok".to_string(),
        "\u{2713} opencode.jsonc valid".to_string(),
        "\u{2717} tailscale not enrolled".to_string(),
    ];
    fleet_dash::render_status_overlay(&mut with_overlay, &mut painter, &lines);

    // Deterministic: the same overlay twice, byte-identical.
    let mut again = Surface::new(640, 400).unwrap_or_default();
    render_pacing_panels(&mut again, &rows);
    fleet_dash::render_status_overlay(&mut again, &mut painter, &lines);
    assert_eq!(
        with_overlay.data(),
        again.data(),
        "overlay must be deterministic"
    );

    // The overlay must CHANGE the frame (labels draw over the charts).
    assert_ne!(with_overlay.data(), base.data(), "overlay drew nothing");
}
