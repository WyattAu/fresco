//! ADR-0007 L0 oracles: the cache skips repeats, paints on change,
//! and through-cache bytes equal direct-render bytes (damage is
//! never a visible change).

use fleet_dash::cache::fnv64;

#[test]
fn repeat_signature_skips_paint_and_output_is_stable() {
    // The paint closure counts invocations; counts are read after
    // every frame call has been made (the closure holds &mut on them).
    let pixel_frame = || vec![7_u8; 1280 * 4];
    let mut paints = 0_usize;
    let mut renders = 0_usize;
    let mut cache: fleet_dash::cache::DamageCache<Vec<u8>> = fleet_dash::cache::DamageCache::new();

    // Frames 1-4: one paint, three skips. The closure drops before
    // the counter reads (it holds &mut on the counters).
    let outs: Vec<Option<Vec<u8>>> = {
        let mut frame = |sig: u64, dims: (u32, u32), bytes: Vec<u8>| -> Option<Vec<u8>> {
            renders += 1;
            if cache.unchanged(sig, dims) {
                return None; // skip: paint and present both skipped
            }
            paints += 1;
            cache.store(sig, dims, bytes.clone());
            Some(bytes)
        };
        (0..4)
            .map(|_| frame(fnv64(&pixel_frame()), (320, 100), pixel_frame()))
            .collect()
    };
    assert!(
        outs.first().unwrap_or(&None).is_some(),
        "the first frame must paint"
    );
    for out in outs.iter().skip(1) {
        assert!(out.is_none(), "an unchanged frame must skip");
    }
    assert_eq!(paints, 1, "one paint for four identical frames");
    assert_eq!(renders, 4);

    // Dims change: re-render even with identical input bytes.
    let taller = vec![7_u8; 1280 * 4];
    let out = {
        let mut frame = |sig: u64, dims: (u32, u32), bytes: Vec<u8>| -> Option<Vec<u8>> {
            renders += 1;
            if cache.unchanged(sig, dims) {
                return None;
            }
            paints += 1;
            cache.store(sig, dims, bytes.clone());
            Some(bytes)
        };
        frame(fnv64(&taller), (320, 200), taller)
    };
    assert!(out.is_some(), "a dims change must repaint");
    assert_eq!(paints, 2);

    let changed = vec![9_u8; 1280 * 4];
    let out = {
        let mut frame = |sig: u64, dims: (u32, u32), bytes: Vec<u8>| -> Option<Vec<u8>> {
            renders += 1;
            if cache.unchanged(sig, dims) {
                return None;
            }
            paints += 1;
            cache.store(sig, dims, bytes.clone());
            Some(bytes)
        };
        frame(fnv64(&changed), (320, 200), changed.clone())
    };
    assert!(out.is_some(), "a data change must repaint");
    assert_eq!(paints, 3);
    // The handed-out bytes are the fresh paint (damage is invisible).
    assert_eq!(out.unwrap_or_default(), changed);
}

#[test]
fn the_cached_frame_serves_a_present_without_repaint() {
    let mut cache: fleet_dash::cache::DamageCache<Vec<u8>> = fleet_dash::cache::DamageCache::new();
    let frame_bytes = vec![3_u8; 64];
    cache.store(fnv64(&frame_bytes), (16, 4), frame_bytes.clone());
    // The compositor evicted the buffer: re-present from the cache
    // with zero paint.
    assert_eq!(cache.frame().unwrap_or_default(), frame_bytes);
    assert!(cache.unchanged(fnv64(&frame_bytes), (16, 4)));
}

#[test]
fn dash_frame_skips_and_matches_direct_render() {
    use fleet_dash::{DashFrame, PacingDashboard, feeds::TextFeed};

    let csv = "1,1000,8000,60000\n2,1100,8100,60500\n";
    let dash = PacingDashboard::new(csv);
    let mut feeds = vec![TextFeed::new("syscheck", None)];
    if let Some(feed) = feeds.first_mut() {
        feed.lines = vec!["ok".to_string(), "hashes match".to_string()];
    }

    let mut frame = DashFrame::new();
    let w = 320_u32;
    let h = 200_u32;

    // Frame 1: renders (the bytes are consumed immediately so the
    // &mut borrow drops before the next call).
    let first: Option<Vec<u8>> = frame.render(&dash, &feeds, w, h).map(|b| b.to_vec());
    assert!(first.is_some(), "the first frame must render");
    assert_eq!(frame.renders(), 1);

    // Frames 2-3: identical inputs - skipped.
    let skip1 = frame.render(&dash, &feeds, w, h).is_some();
    let skip2 = frame.render(&dash, &feeds, w, h).is_some();
    assert_eq!(frame.renders(), 1, "unchanged inputs must skip the render");
    assert!(!skip1 && !skip2);

    // A feed change re-renders.
    if let Some(feed) = feeds.first_mut()
        && let Some(line) = feed.lines.get_mut(1)
    {
        *line = "hashes moved".to_string();
    }
    let second: Option<Vec<u8>> = frame.render(&dash, &feeds, w, h).map(|b| b.to_vec());
    assert!(second.is_some(), "a feed change must re-render");
    assert_eq!(frame.renders(), 2);

    // The through-cache bytes equal a direct render of the same
    // inputs (damage is never a visible change).
    let mut direct = paint_kit::Surface::new(w as usize, h as usize).unwrap_or_default();
    let mut painter = paint_kit::Painter::default();
    fleet_dash::render_pacing_panels(&mut direct, dash.rows());
    fleet_dash::render_feeds_overlay(&mut direct, &mut painter, &feeds);
    assert_eq!(
        second.unwrap_or_default(),
        direct.data(),
        "damage output must be byte-exact with a direct render"
    );
}
