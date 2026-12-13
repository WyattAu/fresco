//! M-02 oracles: scenario in, verification out. The corpus
//! artifacts (scenarios/*.json) run through the same runner the
//! agent tool exposes; each must verify, and a deliberately wrong
//! expectation must fail LOUDLY with the check named.

use serde_json::{Value, json};

/// The corpus artifacts, compiled in: runtime file reads flap on the
/// dev tree (the recorded btrfs invisible-window lesson), and the
/// corpus must be immune.
const SCENARIOS: [(&str, &str); 3] = [
    ("ticket-flow", include_str!("../scenarios/ticket-flow.json")),
    (
        "replay-scrub",
        include_str!("../scenarios/replay-scrub.json"),
    ),
    (
        "dock-arrange",
        include_str!("../scenarios/dock-arrange.json"),
    ),
];

fn call(name: &str, args: &Value) -> Value {
    let res = fresco_mcp::call_tool(name, args);
    assert!(res.is_ok(), "{name} must succeed: {res:?}");
    res.unwrap_or(Value::Null)
}

fn call_scenario(script: &Value, label: &str) -> Value {
    let res = fresco_mcp::call_tool("workshop_scenario", script);
    assert!(res.is_ok(), "scenario {label} must run: {res:?}");
    res.unwrap_or(Value::Null)
}

#[test]
fn the_corpus_scenarios_verify() {
    for (name, text) in SCENARIOS {
        let script: Value =
            serde_json::from_str(text).unwrap_or_else(|e| json!({"parse_error": e.to_string()}));
        let report = call_scenario(&script, name);
        assert_eq!(
            report.get("pass").and_then(Value::as_bool),
            Some(true),
            "scenario {name} must verify: {report}"
        );
        let checks = report
            .get("checks")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        assert!(!checks.is_empty(), "scenario {name} must assert something");
        assert!(
            checks
                .iter()
                .all(|c| c.get("pass").and_then(Value::as_bool) == Some(true)),
            "every check in {name} passes"
        );
    }
}

#[test]
fn a_wrong_expectation_fails_loudly_with_the_check_named() {
    let report = call(
        "workshop_scenario",
        &json!({
            "seed": 12_u64,
            "steps": [{"op": "tick", "n": 2_u64}, {"op": "cursor", "n": 9_u64}],
            "assert": {"cursor": 999_u64}
        }),
    );
    assert_eq!(
        report.get("pass").and_then(Value::as_bool),
        Some(false),
        "a wrong expectation must not pass: {report}"
    );
    let checks = report
        .get("checks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(checks.len(), 1);
    assert_eq!(
        checks
            .first()
            .and_then(|c| c.get("check"))
            .and_then(Value::as_str),
        Some("cursor"),
        "the failing check is named"
    );
}

#[test]
fn scenarios_are_deterministic_across_runs() {
    let script = json!({
        "seed": 5_u64,
        "steps": [{"op": "tick", "n": 3_u64}, {"op": "key", "key": "7"}],
        "assert": {"orders": 0_u64}
    });
    let a = call("workshop_scenario", &script);
    let b = call("workshop_scenario", &script);
    assert_eq!(
        a.get("frame_fnv"),
        b.get("frame_fnv"),
        "the frame hash is stable"
    );
    assert_eq!(a.get("pass"), b.get("pass"));
}
