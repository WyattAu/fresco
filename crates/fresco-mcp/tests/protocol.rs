//! Protocol + tool tests for fresco-mcp: the JSON-RPC surface
//! (initialize, ping, tools/list, tools/call, notifications, unknown
//! methods) and each tool's happy and failure paths.
// Indexing is the readable form of assertion on known-shape JSON in
// tests (house pattern); a wrong index is a failing test, not a bug.
#![allow(clippy::indexing_slicing)]

use fresco_mcp::{call_tool, handle_request, serve_line};
use serde_json::json;

#[test]
fn initialize_handshake() {
    let resp = handle_request(&json!({"jsonrpc": "2.0", "id": 1, "method": "initialize"}));
    let resp = resp.unwrap_or_default();
    assert_eq!(resp.get("id"), Some(&json!(1)));
    let info = &resp["result"]["serverInfo"];
    assert_eq!(info["name"], "fresco-mcp");
    assert!(resp["result"]["capabilities"].get("tools").is_some());
}

#[test]
fn notification_has_no_response() {
    let resp = handle_request(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert!(resp.is_none());
}

#[test]
fn ping_and_tools_list() {
    let ping =
        handle_request(&json!({"jsonrpc": "2.0", "id": 2, "method": "ping"})).unwrap_or_default();
    assert_eq!(ping["result"], json!({}));
    let list = handle_request(&json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list"}))
        .unwrap_or_default();
    let tools = list["result"]["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        tools.len(),
        12,
        "the twelve-tool catalog (v1 six + the workshop six)"
    );
    let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    assert!(names.contains(&"render_rects"));
    assert!(names.contains(&"parity_compare"));
    assert!(names.contains(&"workshop_screenshot"));
    assert!(names.contains(&"workshop_query"));
    assert!(names.contains(&"workshop_interact"));
    assert!(names.contains(&"workshop_verify"));
    assert!(names.contains(&"workshop_ops"));
    assert!(names.contains(&"workshop_scenario"));
}

#[test]
fn unknown_method_is_an_error() {
    let resp = handle_request(&json!({"jsonrpc": "2.0", "id": 4, "method": "no/such"}))
        .unwrap_or_default();
    assert_eq!(resp["error"]["code"], json!(-32601));
}

#[test]
fn render_rects_is_deterministic() {
    let dir = std::env::temp_dir().join("fresco_mcp_test");
    let _ = std::fs::create_dir_all(&dir);
    let a = dir.join("a.bmp");
    let b = dir.join("b.bmp");
    let args = json!({
        "width": 64, "height": 48,
        "rects": [
            {"x": 0.0, "y": 0.0, "w": 64.0, "h": 48.0, "color": [24, 26, 32, 255]},
            {"x": 8.0, "y": 8.0, "w": 24.0, "h": 16.0, "color": [220, 64, 64, 255]}
        ]
    });
    let mut args_a = args.clone();
    args_a["out"] = json!(a.to_string_lossy());
    let mut args_b = args;
    args_b["out"] = json!(b.to_string_lossy());
    let ra = call_tool("render_rects", &args_a).unwrap_or_default();
    let rb = call_tool("render_rects", &args_b).unwrap_or_default();
    assert_eq!(ra["fnv"], rb["fnv"], "same op list must hash the same");
    assert!(a.exists() && b.exists(), "BMPs written");

    // parity_compare of a frame with itself: zero everywhere.
    let parity = call_tool(
        "parity_compare",
        &json!({"a": a.to_string_lossy(), "b": b.to_string_lossy()}),
    )
    .unwrap_or_default();
    assert_eq!(parity["bad_blocks"], json!(0));
    assert_eq!(parity["worst_block_mean"], json!(0));
}

#[test]
fn parity_detects_a_change() {
    let dir = std::env::temp_dir().join("fresco_mcp_test");
    let _ = std::fs::create_dir_all(&dir);
    let a = dir.join("pa.bmp");
    let b = dir.join("pb.bmp");
    let base = json!({"width": 32, "height": 32,
        "rects": [{"x": 0.0, "y": 0.0, "w": 32.0, "h": 32.0, "color": [0, 0, 0, 255]}]});
    let mut aa = base.clone();
    aa["out"] = json!(a.to_string_lossy());
    let _ = call_tool("render_rects", &aa);
    let changed = json!({"width": 32, "height": 32, "out": b.to_string_lossy(),
        "rects": [{"x": 0.0, "y": 0.0, "w": 32.0, "h": 32.0, "color": [200, 0, 0, 255]}]});
    let _ = call_tool("render_rects", &changed);
    let parity = call_tool(
        "parity_compare",
        &json!({"a": a.to_string_lossy(), "b": b.to_string_lossy()}),
    )
    .unwrap_or_default();
    assert!(
        parity["bad_blocks"].as_u64().unwrap_or(0) > 0,
        "a red vs black frame must show bad blocks"
    );
}

#[test]
fn pacing_stats_from_inline_csv() {
    let stats = call_tool(
        "pacing_stats",
        &json!({"csv": "1,900,7400,30000\n2,1100,7500,34000\n3,1000,7600,36000\n"}),
    )
    .unwrap_or_default();
    assert_eq!(stats["rows"], json!(3));
    assert!(stats["present_us"]["p50"].as_u64().unwrap_or(0) > 0);
}

#[test]
fn unknown_tool_is_an_error() {
    let err = call_tool("nope", &json!({}));
    assert!(err.is_err());
}

#[test]
fn serve_line_roundtrip() {
    let line = r#"{"jsonrpc":"2.0","id":9,"method":"ping"}"#;
    let resp = serve_line(line).unwrap_or_default();
    assert!(resp.contains("\"id\":9"));
}
