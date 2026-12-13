//! M-01: the workshop MCP tools - the quant workshop drivable and
//! verifiable by agents. STATELESS BY DETERMINISM: every tool
//! reconstructs the workshop from its input sequence (seed, ticks,
//! cursor, ticket keys, splitter moves) instead of holding session
//! state - the fresco determinism identity applied to the agent
//! surface. The same input sequence in, the same hash and the same
//! state out, from any process, at any time.
//!
//! Bounded outputs: hashes, counts, and small state vectors only -
//! tool output is agent context budget. Pixels leave only as a BMP
//! file dump when the caller names a path.

use fleet_dash::workshop::{Split, Workshop};
use serde_json::{Value, json};

/// The workshop's fixed instrument list (the seed varies the feed).
const INSTRUMENTS: [&str; 4] = ["BTC", "ETH", "SOL", "DOGE"];

fn as_u64(args: &Value, key: &str) -> Result<u64, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{key} must be a u64"))
}

fn opt_u64(args: &Value, key: &str) -> Result<Option<u64>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("{key} must be a u64")),
    }
}

fn as_usize_arg(args: &Value, key: &str) -> Result<usize, String> {
    let v = as_u64(args, key)?;
    usize::try_from(v).map_err(|_| format!("{key} overflows usize"))
}

fn opt_usize(args: &Value, key: &str) -> Result<Option<usize>, String> {
    Ok(opt_u64(args, key)?.and_then(|v| usize::try_from(v).ok()))
}

/// Build the workshop at the requested seed and advance it to the
/// requested tick count.
fn build(seed: u64, ticks: usize) -> Workshop {
    let mut ws =
        Workshop::with_instruments(INSTRUMENTS.iter().map(|s| (*s).to_string()).collect(), seed);
    ws.tick_n(ticks);
    ws
}

/// The bounded state summary the query tools return.
fn state_summary(ws: &Workshop) -> Value {
    let monitor: Vec<Value> = ws
        .strategy_status()
        .into_iter()
        .map(|s| {
            json!({
                "name": s.name,
                "equity": s.equity,
                "long": s.position == 1,
                "fills": s.fills,
            })
        })
        .collect();
    json!({
        "ticks": ws.feed_ticks(),
        "sessions": ws.strategy_sessions(),
        "cursor": ws.cursor(),
        "orders": ws.orders().len(),
        "monitor": monitor,
    })
}

/// The FNV-1a of the frame bytes (the screenshot oracle's hash).
fn frame_hash(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        h ^= u64::from(*byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// `workshop_screenshot`: render the workshop at the input sequence
/// and return the frame hash (plus a BMP dump when `out` is given).
/// The hash IS the screenshot oracle.
pub fn workshop_screenshot(args: &Value) -> Result<Value, String> {
    let seed = as_u64(args, "seed")?;
    let ticks = as_usize_arg(args, "ticks")?;
    let cursor = opt_usize(args, "cursor")?;
    let width = opt_usize(args, "width")?.unwrap_or(640);
    let height = opt_usize(args, "height")?.unwrap_or(400);
    let mut ws = build(seed, ticks);
    if let Some(c) = cursor {
        ws.set_cursor(c);
    }
    let wf = u32::try_from(width).map_err(|_| "width overflows u32")?;
    let hf = u32::try_from(height).map_err(|_| "height overflows u32")?;
    let frame: Option<Vec<u8>> = ws.render(wf, hf).map(|b| b.to_vec());
    let Some(bytes) = frame else {
        return Err("the workshop skipped the frame (inputs unchanged); reduce ticks".to_string());
    };
    let hash = frame_hash(&bytes);
    let mut out = json!({
        "fnv": format!("{hash:#018x}"),
        "width": width,
        "height": height,
        "state": state_summary(&ws),
    });
    if let Some(path) = args.get("out").and_then(Value::as_str) {
        let view = render_conformance::SurfaceRef::new(&bytes, width, height, width * 4);
        render_conformance::write_bmp(std::path::Path::new(path), &view)
            .map_err(|e| format!("write {path}: {e}"))?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert("dumped".to_string(), json!(path));
        }
    }
    Ok(out)
}

/// `workshop_query`: the bounded panel-state query - monitor rows,
/// orders, sessions, cursor, feed ticks. No pixels.
pub fn workshop_query(args: &Value) -> Result<Value, String> {
    let seed = as_u64(args, "seed")?;
    let ticks = as_usize_arg(args, "ticks")?;
    let ws = build(seed, ticks);
    Ok(json!({ "state": state_summary(&ws) }))
}

/// Map a scripted ticket key name to the widget's key.
fn ticket_key(name: &str) -> Option<widget_kit::form::TicketKey> {
    use widget_kit::form::TicketKey;
    match name {
        "backspace" => Some(TicketKey::Backspace),
        "next_field" | "tab" => Some(TicketKey::NextField),
        "toggle_side" | "side" => Some(TicketKey::ToggleSide),
        "submit" | "enter" => Some(TicketKey::Submit),
        "" => None,
        other => {
            let mut cs = other.chars();
            let (Some(c), None) = (cs.next(), cs.next()) else {
                return None;
            };
            Some(TicketKey::Char(c))
        }
    }
}

/// `workshop_interact`: apply an action sequence to a fresh
/// workshop and report the final state + frame hash. Actions run in
/// list order: {"op":"tick","n":5} | {"op":"cursor","n":42} |
/// {"op":"key","key":"5"} | {"op":"split","which":"rail","ratio":0.8}.
/// Apply one action to the workshop (the M-01/M-02 driver step).
fn apply_action(ws: &mut Workshop, i: usize, action: &Value) -> Result<(), String> {
    let op = action
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("action {i}: op must be a string"))?;
    match op {
        "tick" => {
            let n = as_usize_arg(action, "n")?;
            ws.tick_n(n);
            Ok(())
        }
        "cursor" => {
            let n = as_usize_arg(action, "n")?;
            ws.set_cursor(n);
            Ok(())
        }
        "key" => {
            let key = action
                .get("key")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("action {i}: key must be a string"))?;
            let tk =
                ticket_key(key).ok_or_else(|| format!("action {i}: unknown ticket key {key:?}"))?;
            let _ = ws.handle_ticket_key(tk);
            Ok(())
        }
        "split" => {
            let which = action
                .get("which")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("action {i}: which must be a string"))?;
            let ratio = action
                .get("ratio")
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("action {i}: ratio must be a number"))?;
            let split = match which {
                "left_row" => Split::LeftRow,
                "mid_row" => Split::MidRow,
                "rail" => Split::RailRow,
                "columns" => Split::Columns,
                "mid_right" => Split::MidRight,
                other => {
                    return Err(format!("action {i}: unknown split {other:?}"));
                }
            };
            ws.set_split(split, ratio);
            Ok(())
        }
        other => Err(format!("action {i}: unknown op {other:?}")),
    }
}

/// `workshop_interact`: apply an action sequence to a fresh
/// workshop and report the final state + frame hash. Actions run in
/// list order: {"op":"tick","n":5} | {"op":"cursor","n":42} |
/// {"op":"key","key":"5"} | {"op":"split","which":"rail","ratio":0.8}.
pub fn workshop_interact(args: &Value) -> Result<Value, String> {
    let seed = as_u64(args, "seed")?;
    let actions = args
        .get("actions")
        .and_then(Value::as_array)
        .ok_or_else(|| "actions must be an array".to_string())?;
    let width = opt_usize(args, "width")?.unwrap_or(640);
    let height = opt_usize(args, "height")?.unwrap_or(400);
    let mut ws =
        Workshop::with_instruments(INSTRUMENTS.iter().map(|s| (*s).to_string()).collect(), seed);
    let wf = u32::try_from(width).map_err(|_| "width overflows u32")?;
    let hf = u32::try_from(height).map_err(|_| "height overflows u32")?;
    for (i, action) in actions.iter().enumerate() {
        apply_action(&mut ws, i, action)?;
    }
    let frame_hash = ws.render(wf, hf).map(frame_hash);
    Ok(json!({
        "state": state_summary(&ws),
        "frame_fnv": frame_hash.map(|h| format!("{h:#018x}")),
        "dock": ws.dock_save(),
    }))
}

/// `workshop_scenario`: the M-02 scenario runner. A scenario script
/// is a corpus artifact: {name, seed, steps, assert} where steps are
/// interact actions and assert pins the verification (frame hash,
/// orders, cursor, sessions). Scenario in, verification out - the
/// agent-runnable form of the determinism identity.
pub fn workshop_scenario(args: &Value) -> Result<Value, String> {
    let seed = as_u64(args, "seed")?;
    let steps = args
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| "steps must be an array".to_string())?;
    let width = opt_usize(args, "width")?.unwrap_or(640);
    let height = opt_usize(args, "height")?.unwrap_or(400);
    let expectations = args.get("assert").unwrap_or(&Value::Null);
    let mut ws =
        Workshop::with_instruments(INSTRUMENTS.iter().map(|s| (*s).to_string()).collect(), seed);
    let wf = u32::try_from(width).map_err(|_| "width overflows u32")?;
    let hf = u32::try_from(height).map_err(|_| "height overflows u32")?;
    for (i, step) in steps.iter().enumerate() {
        apply_action(&mut ws, i, step)?;
    }
    let frame_fnv = ws
        .render(wf, hf)
        .map(|b| format!("{:#018x}", frame_hash(b)));
    let snap = ws.ops_snapshot();
    let summary = state_summary(&ws);
    // The verification checks: each named expectation is compared
    // against the landed state; failures are reported, never silent.
    let mut checks: Vec<Value> = Vec::new();
    let mut all_pass = true;
    let mut check = |name: &str, expected: &Value, got: Value| {
        let pass = expected == &got;
        all_pass &= pass;
        checks.push(json!({"check": name, "expected": expected, "got": got, "pass": pass}));
    };
    if let Some(exp) = expectations.get("frame_fnv") {
        let got = frame_fnv.clone().map(Value::String).unwrap_or(Value::Null);
        check("frame_fnv", exp, got);
    }
    for (name, got) in [
        ("orders", json!(snap.orders)),
        ("cursor", json!(snap.cursor)),
        ("sessions", json!(snap.sessions)),
        ("panels", json!(snap.panels)),
    ] {
        if let Some(exp) = expectations.get(name) {
            check(name, exp, got);
        }
    }
    Ok(json!({
        "pass": all_pass,
        "checks": checks,
        "frame_fnv": frame_fnv,
        "state": summary,
    }))
}

/// `workshop_verify`: the corpus verification - rebuild the frame at
/// the input sequence and compare its hash against the recorded
/// expectation. True is the verification, false the drift alarm.
pub fn workshop_verify(args: &Value) -> Result<Value, String> {
    let expected = args
        .get("expected")
        .and_then(Value::as_str)
        .ok_or_else(|| "expected must be the recorded fnv string".to_string())?;
    let shot = workshop_screenshot(args)?;
    let got = shot
        .get("fnv")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    Ok(json!({
        "expected": expected,
        "got": got,
        "matches": got == expected,
    }))
}

/// `workshop_ops`: the M-03 live ops console - the workshop health
/// (renders, skips, skip ratio, feed ticks, sessions, orders,
/// panels, dock) plus the rendered ops strip's frame hash. The
/// strip renders in fresco; the JSON is the agent-consumable form.
pub fn workshop_ops(args: &Value) -> Result<Value, String> {
    let seed = as_u64(args, "seed")?;
    let ticks = as_usize_arg(args, "ticks")?;
    let ws = build(seed, ticks);
    let snap = ws.ops_snapshot();
    let strip_w = 560_usize;
    let strip_h = 26_usize;
    let mut surface = paint_kit::Surface::new(strip_w, strip_h)
        .ok_or_else(|| "cannot allocate the ops strip surface".to_string())?;
    let mut painter = paint_kit::Painter::default();
    {
        use widget_kit::DrawListPainter;
        let mut dl = DrawListPainter {
            surface: &mut surface,
            painter: &mut painter,
            colors: widget_kit::WidgetColors::default(),
        };
        fleet_dash::workshop::draw_ops_console(
            &mut dl,
            widget_kit::Rect2D {
                x: 0.0,
                y: 0.0,
                width: f64::from(u32::try_from(strip_w).unwrap_or(u32::MAX)),
                height: f64::from(u32::try_from(strip_h).unwrap_or(u32::MAX)),
            },
            &snap,
            &widget_kit::WidgetColors::default(),
        );
    }
    let strip_fnv = frame_hash(surface.data());
    Ok(json!({
        "state": {
            "ticks": snap.ticks,
            "sessions": snap.sessions,
            "cursor": snap.cursor,
            "orders": snap.orders,
            "renders": snap.renders,
            "skips": snap.skips,
            "skip_pct": snap.skip_pct,
            "panels": snap.panels,
            "dock": snap.dock,
        },
        "strip_fnv": format!("{strip_fnv:#018x}"),
        "strip": {"width": strip_w, "height": strip_h},
    }))
}
