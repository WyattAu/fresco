//! The tape-kit oracles: determinism, invariants, byte-stable
//! serialization, replay purity, loud versioning, and the born
//! corpus pin.

use tape_kit::{Tape, TapeError, TapeSpec, generate};

/// The founding corpus pin (the spec(1) tape). Computed once; a move
/// is a reviewed change.
const PIN_DEFAULT_TAPE: u64 = 0x8084_E017_4138_C58A;

fn spec(seed: u64) -> TapeSpec {
    TapeSpec {
        instrument: "BTC-TEST".to_string(),
        seed,
        n_bars: 256,
        dt_secs: 60,
        base_price: 100.0,
        drift: 0.0005,
        vol: 0.02,
        regime_p: 0.02,
        gap_p: 0.01,
        base_volume: 1000.0,
    }
}

/// Standard FNV-1a 64 over bytes.
fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

#[test]
fn same_seed_same_tape_bytes() {
    let a = generate(&spec(42)).to_v1();
    let b = generate(&spec(42)).to_v1();
    assert_eq!(a, b, "same seed must produce byte-identical tapes");
    assert_ne!(
        generate(&spec(43)).to_v1(),
        a,
        "different seeds must differ"
    );
}

#[test]
fn bars_respect_ohlc_invariants() {
    let tape = generate(&spec(7));
    assert_eq!(tape.bars.len(), 256);
    for bar in &tape.bars {
        assert!(bar.o > 0.0 && bar.h > 0.0 && bar.l > 0.0 && bar.c > 0.0);
        assert!(bar.h >= bar.o && bar.h >= bar.c, "high brackets the body");
        assert!(bar.l <= bar.o && bar.l <= bar.c, "low brackets the body");
        assert!(bar.v >= 0.0);
    }
}

#[test]
fn serialization_is_byte_stable_through_round_trip() {
    let tape = generate(&spec(99));
    let text = tape.to_v1();
    let parsed = Tape::from_v1(&text);
    assert!(parsed.is_ok(), "valid tape must parse: {parsed:?}");
    let reparsed = parsed.unwrap_or_else(|_| Tape {
        spec: spec(99),
        bars: Vec::new(),
    });
    // Fixed 6-decimal serialization is idempotent: re-serializing a
    // parsed tape reproduces the bytes exactly.
    assert_eq!(reparsed.to_v1(), text, "round-trip must be byte-exact");
    assert_eq!(reparsed.bars.len(), tape.bars.len());
}

#[test]
fn unknown_version_is_loud() {
    let v2 = Tape::from_v1("# fresco-tape v2\n# fields=t,o,h,l,c,v\n");
    assert!(
        matches!(v2, Err(TapeError::UnknownVersion(_))),
        "v2 must be rejected loudly"
    );
    assert!(
        Tape::from_v1("# fields=t,o\n1,2\n").is_err(),
        "a tape without a version header must be rejected"
    );
}

#[test]
fn replay_is_pure_and_prefix_consistent() {
    let tape = generate(&spec(5));
    let empty = tape.replay(0);
    assert_eq!(empty.n, 0);
    assert!(empty.first_open <= 0.0 && empty.last_close <= 0.0);

    let n = 100;
    let a = tape.replay(n);
    let b = tape.replay(n);
    assert_eq!(a, b, "replay must be pure");

    // Prefix consistency: the state at n equals the manual fold of
    // the first n bars.
    let mut manual = tape_kit::ReplayState::default();
    for bar in tape.bars.iter().take(n) {
        manual.n += 1;
        if manual.first_open <= 0.0 {
            manual.first_open = bar.o;
        }
        manual.last_close = bar.c;
        manual.high = manual.high.max(bar.h);
        manual.low = if manual.low <= 0.0 {
            bar.l
        } else {
            manual.low.min(bar.l)
        };
        manual.volume += bar.v;
    }
    assert_eq!(a, manual);

    // Monotonic volume under a longer replay.
    assert!(tape.replay(200).volume >= tape.replay(50).volume);
}

#[test]
fn the_corpus_is_born() {
    // The founding pin: the default-seed tape's bytes are FNV-pinned.
    // A pin move is a reviewed change, never a silent re-baseline.
    let text = generate(&spec(1)).to_v1();
    let pin = fnv(text.as_bytes());
    assert_eq!(pin, PIN_DEFAULT_TAPE, "the corpus pin moved");
    assert_eq!(text.lines().count(), 256 + 3, "header rows + bars");
}

#[test]
fn a_realistic_tape_has_gaps() {
    // With gap_p active the tape must contain at least one gap - the
    // generator is not trivially flat.
    let tape = generate(&spec(11));
    let mut gap_bars = 0_usize;
    for pair in tape.bars.windows(2) {
        if let [prev, cur] = pair {
            let jump = ((cur.o - prev.c) / prev.c).abs();
            if jump > 0.02 {
                gap_bars += 1;
            }
        }
    }
    assert!(
        gap_bars >= 1,
        "gaps must occur with gap_p=0.01 over 256 bars"
    );
}
