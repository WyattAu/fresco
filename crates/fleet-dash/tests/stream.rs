//! The streaming-refresh corpus test: the live dashboard's
//! refresh-then-render cycle is deterministic, the composed frame is
//! FNV-pinned per refresh stage, and repeated feeds dedup by frame
//! ordinal. Re-pin the keys only with a reviewed panel change.

use fleet_dash::PacingDashboard;
use paint_kit::Surface;

/// Standard FNV-1a 32-bit over bytes.
fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in bytes {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// A synthetic pacing chunk: `count` rows starting at frame `start`.
fn chunk(start: u64, count: u64) -> String {
    let mut lines = Vec::new();
    for i in 0..count {
        let frame = start + i;
        let paint = 900 + ((frame * 37) % 900);
        let present = if frame.is_multiple_of(17) {
            11_350
        } else {
            7_400 + (frame * 13) % 700
        };
        let fps = 30_000 + (frame * 911) % 42_000;
        lines.push(format!("{frame},{paint},{present},{fps}"));
    }
    lines.join("\n")
}

#[test]
fn streaming_refresh_is_deterministic_and_pinned() {
    // Stage 1: the initial feed (frames 0..30).
    let mut dash = PacingDashboard::new(&chunk(0, 30));
    assert_eq!(dash.rows().len(), 30, "initial refresh");

    let mut a = Surface::new(640, 400).unwrap_or_default();
    dash.render(&mut a);
    let key_a = fnv(a.data());

    // Stage 2: thirty more frames arrive (frames 30..60).
    dash.refresh(&chunk(30, 30));
    assert_eq!(dash.rows().len(), 60, "streaming append");

    let mut b = Surface::new(640, 400).unwrap_or_default();
    dash.render(&mut b);
    let key_b = fnv(b.data());

    // Stage 3: a repeated feed (frames 30..60 again) must dedup.
    dash.refresh(&chunk(30, 30));
    assert_eq!(dash.rows().len(), 60, "repeated rows must not duplicate");

    let mut c = Surface::new(640, 400).unwrap_or_default();
    dash.render(&mut c);
    let key_c = fnv(c.data());

    assert_eq!(key_b, key_c, "stage 3 dedup must not change the frame");
    assert_ne!(key_a, key_b, "stage 2 growth must change the frame");

    println!("streaming corpus keys: stage1 {key_a:#010x}, stage2 {key_b:#010x}");

    // Pinned keys (the stage-1 30-row frame and the stage-2 60-row
    // frame; stage 2 matches render.rs's pinned key — same synthetic
    // feed). Re-pin only with a reviewed panel change.
    assert_eq!(key_a, 0xa0ea_712c, "stage-1 corpus drift: {key_a:#010x}");
    assert_eq!(key_b, 0x3ffe_322e, "stage-2 corpus drift: {key_b:#010x}");
}
