//! M-01 oracles: the workshop drivable and verifiable by agents.
//! Stateless-by-determinism: the same input sequence in, the same
//! hash and state out - across calls, across processes, across
//! time. Verification matches on the recorded hash and drifts
//! loudly on any change.

use serde_json::{Value, json};
use std::path::Path;

fn call(name: &str, args: Value) -> Value {
    let res = fresco_mcp::call_tool(name, &args);
    assert!(res.is_ok(), "{name} must succeed: {res:?}");
    res.unwrap_or(Value::Null)
}

#[test]
fn the_same_sequence_hashes_identically_across_calls() {
    let args = json!({"seed": 7_u64, "ticks": 12_u64, "width": 320_u64, "height": 200_u64});
    let a = call("workshop_screenshot", args.clone());
    let b = call("workshop_screenshot", args);
    assert_eq!(
        a.get("fnv"),
        b.get("fnv"),
        "the screenshot oracle is the hash"
    );
    let h = a.get("fnv").and_then(Value::as_str).unwrap_or_default();
    assert!(h.starts_with("0x"), "the hash carries the 0x prefix: {h}");
}

#[test]
fn ticks_move_the_hash_and_the_state() {
    let a = call(
        "workshop_screenshot",
        json!({"seed": 3_u64, "ticks": 5_u64}),
    );
    let b = call(
        "workshop_screenshot",
        json!({"seed": 3_u64, "ticks": 9_u64}),
    );
    assert_ne!(a.get("fnv"), b.get("fnv"), "more ticks, different frame");
    let sessions = |v: &Value| {
        v.get("state")
            .and_then(|s| s.get("sessions"))
            .and_then(Value::as_u64)
    };
    assert_eq!(sessions(&a), Some(6), "five ticks plus the initial session");
    assert_eq!(sessions(&b), Some(10));
}

#[test]
fn the_query_is_bounded_and_complete() {
    let q = call("workshop_query", json!({"seed": 1_u64, "ticks": 3_u64}));
    let state = q.get("state").unwrap_or(&Value::Null);
    for key in ["ticks", "sessions", "cursor", "orders", "monitor"] {
        assert!(state.get(key).is_some(), "the query carries {key}");
    }
    let monitor = state
        .get("monitor")
        .and_then(Value::as_array)
        .unwrap_or(&Vec::new())
        .clone();
    assert_eq!(monitor.len(), 4, "one monitor row per strategy");
    assert!(
        monitor.iter().all(|r| r.get("name").is_some()
            && r.get("equity").is_some()
            && r.get("fills").is_some()),
        "each row carries name/equity/fills"
    );
}

#[test]
fn interactions_apply_in_order_and_determine_the_frame() {
    let actions = json!([
        {"op": "tick", "n": 4_u64},
        {"op": "key", "key": "5"},
        {"op": "key", "key": "0"},
        {"op": "key", "key": "next_field"},
        {"op": "key", "key": "5"},
        {"op": "key", "key": "0"},
        {"op": "key", "key": "0"},
        {"op": "key", "key": "submit"},
        {"op": "cursor", "n": 42_u64},
        {"op": "split", "which": "rail", "ratio": 0.8},
    ]);
    let args = json!({"seed": 9_u64, "actions": actions});
    let a = call("workshop_interact", args.clone());
    let b = call("workshop_interact", args);
    assert_eq!(a, b, "the same action sequence must land identically");
    let state = a.get("state").unwrap_or(&Value::Null);
    assert_eq!(
        state.get("orders").and_then(Value::as_u64),
        Some(1),
        "the typed ticket (5, 0, next_field, 500, submit) must land one order"
    );
    assert_eq!(
        state.get("cursor").and_then(Value::as_u64),
        Some(42),
        "the cursor action moved the replay cursor"
    );
    let dock = a.get("dock").and_then(Value::as_str).unwrap_or_default();
    assert!(
        dock.contains("0.800000"),
        "the splitter move lands in the dock: {dock}"
    );
}

#[test]
fn unknown_actions_are_rejected_not_guessed() {
    let res = fresco_mcp::call_tool(
        "workshop_interact",
        &json!({"seed": 1_u64, "actions": [{"op": "explode"}]}),
    );
    assert!(res.is_err(), "an unknown op must error");
    let res = fresco_mcp::call_tool(
        "workshop_interact",
        &json!({"seed": 1_u64, "actions": [{"op": "split", "which": "sideways", "ratio": 0.5}]}),
    );
    assert!(res.is_err(), "an unknown split must error");
}

#[test]
fn verification_matches_the_recorded_hash_and_drifts_loudly() {
    let shot = call(
        "workshop_screenshot",
        json!({"seed": 21_u64, "ticks": 7_u64}),
    );
    let recorded = shot
        .get("fnv")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let ok = call(
        "workshop_verify",
        json!({"seed": 21_u64, "ticks": 7_u64, "expected": recorded}),
    );
    assert_eq!(
        ok.get("matches").and_then(Value::as_bool),
        Some(true),
        "the recorded hash verifies"
    );
    let drifted = call(
        "workshop_verify",
        json!({"seed": 21_u64, "ticks": 8_u64, "expected": recorded}),
    );
    assert_eq!(
        drifted.get("matches").and_then(Value::as_bool),
        Some(false),
        "a different sequence must NOT verify against the recording"
    );
}

#[test]
fn the_dump_writes_a_readable_bmp() {
    let out = "/tmp/opencode/mcp-workshop-smoke.bmp";
    let res = call(
        "workshop_screenshot",
        json!({"seed": 5_u64, "ticks": 2_u64, "width": 200_u64, "height": 120_u64, "out": out}),
    );
    assert_eq!(
        res.get("dumped").and_then(Value::as_str),
        Some(out),
        "the dump path echoes back"
    );
    let meta = Path::new(out).metadata();
    assert!(meta.is_ok(), "the BMP must exist and stat");
    assert!(
        meta.map(|m| m.len()).unwrap_or(0) > 54,
        "a BMP carries at least its header"
    );
}

#[test]
fn the_ops_console_reports_health_and_renders_deterministically() {
    let a = call("workshop_ops", json!({"seed": 11_u64, "ticks": 6_u64}));
    let b = call("workshop_ops", json!({"seed": 11_u64, "ticks": 6_u64}));
    assert_eq!(a, b, "the ops console is deterministic");
    let state = a.get("state").unwrap_or(&Value::Null);
    assert_eq!(state.get("sessions").and_then(Value::as_u64), Some(7));
    assert_eq!(
        state.get("renders").and_then(Value::as_u64),
        Some(0),
        "the ops snapshot renders nothing itself"
    );
    assert!(state.get("skip_pct").is_some() && state.get("dock").is_some());
    // The rendered strip carries its own stable hash.
    let strip = a
        .get("strip_fnv")
        .and_then(Value::as_str)
        .unwrap_or_default();
    assert!(strip.starts_with("0x"), "the strip hash: {strip}");
}
