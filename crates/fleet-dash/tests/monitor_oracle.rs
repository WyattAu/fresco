//! A-04 oracles: the strategy monitor. Synthetic strategy feeds in,
//! pinned state out (the panel pixels are pinned through the
//! same-run double-render doctrine: byte-equal per state, distinct
//! across states). The monitor state is a pure function of the tick
//! count - the seed drives the regime.

use fleet_dash::workshop::Workshop;
use fleet_dash::workshop::panel_rects;

fn fnv(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn monitor_state_is_a_pure_function_of_the_tick_count() {
    let mut a = Workshop::default();
    let mut b = Workshop::default();
    a.tick_n(37);
    b.tick_n(37);
    let sa = a.strategy_status();
    let sb = b.strategy_status();
    assert_eq!(sa, sb, "the same tick count must produce the same state");
    assert_eq!(sa.len(), 4, "one row per comparison strategy");
    assert_eq!(sa.first().map(|s| s.name.as_str()), Some("alpha"));

    // The state pin (decimal literal): name+equity+position+fills
    // bytes over the 37-tick state.
    let mut bytes = Vec::new();
    for s in &sa {
        bytes.extend_from_slice(s.name.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&s.equity.to_le_bytes());
        bytes.push(u8::from(s.position == 1));
        bytes.extend_from_slice(&u64::try_from(s.fills).unwrap_or(0).to_le_bytes());
    }
    assert_eq!(
        fnv(&bytes),
        7_355_412_905_256_845_430,
        "monitor state drifted"
    );
}

#[test]
fn fills_grow_monotonically_and_positions_stay_binary() {
    let mut ws = Workshop::default();
    let mut last_fills = [0usize; 4];
    for _ in 0..200 {
        ws.tick();
        let st = ws.strategy_status();
        for (last, s) in last_fills.iter_mut().zip(st.iter()) {
            assert!(s.position == 0 || s.position == 1, "positions are binary");
            assert!(s.fills >= *last, "fills only grow (strategy {})", s.name);
            *last = s.fills;
        }
    }
    // The seeded regime flips often enough to be a monitor: across
    // 200 sessions the strategies traded at all.
    let total: usize = ws.strategy_status().iter().map(|s| s.fills).sum();
    assert!(
        total > 10,
        "the synthetic regime must produce fills ({total})"
    );
}

#[test]
fn the_monitor_panel_renders_and_streams_with_ticks() {
    let mut ws = Workshop::default();
    let (w, h) = (640_u32, 400_u32);
    ws.tick_n(5);
    let f5a = ws.render(w, h).map(|r| r.to_vec());
    assert!(f5a.is_some());
    // The compositor holds an unchanged frame (None), and a SECOND
    // INSTANCE at the same tick count renders the identical bytes -
    // the double-render determinism doctrine.
    assert!(ws.render(w, h).is_none(), "unchanged inputs must skip");
    let mut twin = Workshop::default();
    twin.tick_n(5);
    let twin_frame = twin.render(w, h).map(|r| r.to_vec());
    assert_eq!(
        f5a, twin_frame,
        "the same synthetic feed state must render byte-identically"
    );
    ws.tick_n(7);
    let f12 = ws.render(w, h).map(|r| r.to_vec());
    assert!(f12.is_some());
    assert_ne!(f5a, f12, "twelve ticks of equity must move the panel");

    // The monitor REGION carries content: the bottom-right rail is
    // not background after five ticks (the rows painted).
    let (_, _, _, _, _, mon) = panel_rects(w, h - 22);
    let frame = f5a.unwrap_or_default();
    let stride = u64::from(w) * 4;
    let mut non_bg = 0usize;
    let bg = [16u8, 18, 24, 255];
    for y in (mon.y0 as usize + 2)..(mon.y1 as usize - 2) {
        let row = u64::try_from(y).unwrap_or(0) * stride;
        for x in (mon.x0 as usize + 2)..(mon.x1 as usize - 2) {
            let at = row + u64::try_from(x * 4).unwrap_or(0);
            let px = frame.get(at as usize..at as usize + 4);
            if px == Some(&bg) {
                continue;
            }
            if px.is_some() {
                non_bg += 1;
            }
        }
    }
    assert!(non_bg > 50, "the monitor rows must paint (got {non_bg})");
}
