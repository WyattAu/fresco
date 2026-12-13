//! fresco-mcp: the MCP server exposing fresco's render/verify
//! pipeline to agents - the agent-native form of the determinism
//! identity. JSON-RPC 2.0 over stdio (one request per line, one
//! response per line; stdout is the protocol, diagnostics go to
//! stderr), per the estate MCP pattern:
//! `initialize` / `notifications/*` / `ping` / `tools/list` /
//! `tools/call`, one [`call_tool`] dispatch.
//!
//! Tools (bounded outputs - tool output is agent context budget):
//! - `render_rects`: render a rect list onto a surface, write a BMP,
//!   return the path + FNV hash (the determinism contract exposed).
//! - `parity_compare`: two BMP files -> block-mean parity stats (the
//!   GP-3 oracle metric).
//! - `pacing_stats`: a fresco pacing CSV -> fps/paint/present
//!   percentiles (the fleet-dash feed).
//! - `list_crates`: the published crate family with one-liners.
//! - `bench_baselines`: the pinned iai instruction baselines.
//! - `verify_tests`: run `cargo test -p <package>` with a timeout,
//!   return the bounded tail (the corpus verification).
//! - `workshop_screenshot` / `workshop_query` / `workshop_interact` /
//!   `workshop_verify`: the quant workshop drivable and verifiable
//!   by agents (M-01) - stateless by determinism, the same input
//!   sequence in, the same hash and state out (fresco-mcp v2 scope,
//!   quant-first).
//! - `workshop_ops`: the M-03 live ops console - workshop health
//!   plus the rendered ops strip's hash.
//! - `workshop_scenario`: the M-02 scenario runner - a scripted
//!   sequence plus assertions, the agent-runnable corpus artifact.

use serde_json::{Value, json};
use std::hint::black_box;

/// The MCP protocol version this server speaks.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

/// The server version (the workspace release line).
pub const SERVER_VERSION: &str = "1.0.0";

pub mod workshop;

/// The tool catalog: (name, description, input schema).
#[must_use]
pub fn tool_catalog() -> Vec<Value> {
    vec![
        json!({
            "name": "workshop_screenshot",
            "description": "Render the quant workshop at an input sequence (seed, ticks, cursor) and return the frame FNV hash - the screenshot oracle. Optional BMP dump via 'out'. Stateless: the same sequence always hashes identically.",
            "inputSchema": {"type":"object","properties":{"seed":{"type":"integer"},"ticks":{"type":"integer"},"cursor":{"type":"integer"},"width":{"type":"integer"},"height":{"type":"integer"},"out":{"type":"string"}},"required":["seed","ticks"]}
        }),
        json!({
            "name": "workshop_query",
            "description": "Query the workshop panel state at an input sequence: monitor rows (per-strategy equity/position/fills), orders, sessions, cursor, feed ticks. Bounded output, no pixels.",
            "inputSchema": {"type":"object","properties":{"seed":{"type":"integer"},"ticks":{"type":"integer"}},"required":["seed","ticks"]}
        }),
        json!({
            "name": "workshop_interact",
            "description": "Drive the workshop with an ordered action list (tick / cursor / ticket key / splitter move) and report the final state, frame hash, and dock serialization. Stateless: the full sequence in one call.",
            "inputSchema": {"type":"object","properties":{"seed":{"type":"integer"},"actions":{"type":"array"},"width":{"type":"integer"},"height":{"type":"integer"}},"required":["seed","actions"]}
        }),
        json!({
            "name": "workshop_scenario",
            "description": "The M-02 scenario runner: run a scripted workshop sequence (steps = interact actions) and verify its assertions (frame_fnv, orders, cursor, sessions, panels). pass=true is the verification; failures are named per check.",
            "inputSchema": {"type":"object","properties":{"seed":{"type":"integer"},"steps":{"type":"array"},"assert":{"type":"object"},"width":{"type":"integer"},"height":{"type":"integer"}},"required":["seed","steps"]}
        }),
        json!({
            "name": "workshop_ops",
            "description": "The M-03 live ops console: workshop health (renders, skips, skip ratio, feed ticks, sessions, orders, dock) plus the rendered ops strip's FNV hash. The strip renders in fresco; the JSON is the agent form.",
            "inputSchema": {"type":"object","properties":{"seed":{"type":"integer"},"ticks":{"type":"integer"}},"required":["seed","ticks"]}
        }),
        json!({
            "name": "workshop_verify",
            "description": "Corpus verification: rebuild the workshop frame at the input sequence and compare its FNV hash against the recorded expectation. matches=true is the verification.",
            "inputSchema": {"type":"object","properties":{"seed":{"type":"integer"},"ticks":{"type":"integer"},"cursor":{"type":"integer"},"expected":{"type":"string"}},"required":["seed","ticks","expected"]}
        }),
        json!({
            "name": "render_rects",
            "description": "Render a list of rects onto a fresh surface and write a BMP. Returns the path, the FNV-1a hash of the RGBA pixels (the determinism contract), and the size. Args: width, height, rects [{x,y,w,h,color:[r,g,b,a]}], out (path).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "width": {"type": "integer"},
                    "height": {"type": "integer"},
                    "rects": {"type": "array", "items": {"type": "object", "properties": {
                        "x": {"type": "number"}, "y": {"type": "number"},
                        "w": {"type": "number"}, "h": {"type": "number"},
                        "color": {"type": "array", "items": {"type": "integer"}}
                    }, "required": ["x","y","w","h","color"]}},
                    "out": {"type": "string"}
                },
                "required": ["width", "height", "rects", "out"]
            }
        }),
        json!({
            "name": "parity_compare",
            "description": "Compare two BMP renders with the GP-3 block-mean parity metric. Returns bad blocks, worst block-mean delta, global mean. Args: a (path), b (path), block (optional, default 16), tol (optional, default 16).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "a": {"type": "string"}, "b": {"type": "string"},
                    "block": {"type": "integer"}, "tol": {"type": "integer"}
                },
                "required": ["a", "b"]
            }
        }),
        json!({
            "name": "pacing_stats",
            "description": "Read a fresco pacing CSV and return fps/paint/present percentiles. Args: csv (path or inline CSV text).",
            "inputSchema": {
                "type": "object",
                "properties": {"csv": {"type": "string"}},
                "required": ["csv"]
            }
        }),
        json!({
            "name": "list_crates",
            "description": "List the published fresco crate family with one-line descriptions.",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "bench_baselines",
            "description": "The pinned iai instruction-count baselines for the raster core and effects (regression reference).",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "verify_tests",
            "description": "Run `cargo test -p <package>` in the fresco workspace with a timeout and return the bounded tail of the output. Args: package, timeout_secs (optional, default 600).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "package": {"type": "string"},
                    "timeout_secs": {"type": "integer"}
                },
                "required": ["package"]
            }
        }),
    ]
}

/// Standard FNV-1a 32-bit over bytes.
fn fnv(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in bytes {
        h ^= u32::from(*b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

fn as_usize(v: &Value, key: &str) -> Result<usize, String> {
    v.get(key)
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .ok_or_else(|| format!("missing or invalid '{key}' (expected a non-negative integer)"))
}

fn as_f64(v: &Value, key: &str) -> Result<f64, String> {
    v.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| format!("missing or invalid '{key}' (expected a number)"))
}

fn as_str<'v>(v: &'v Value, key: &str) -> Result<&'v str, String> {
    v.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing or invalid '{key}' (expected a string)"))
}

fn color_of(v: &Value) -> Result<[u8; 4], String> {
    let arr = v
        .as_array()
        .ok_or_else(|| "color must be [r,g,b,a]".to_string())?;
    let mut out = [0_u8; 4];
    for (slot, item) in out.iter_mut().zip(arr) {
        *slot = u8::try_from(item.as_u64().unwrap_or(0).min(255)).unwrap_or(255);
    }
    Ok(out)
}

/// `render_rects`: paint, hash, write the BMP.
fn render_rects(args: &Value) -> Result<Value, String> {
    let width = as_usize(args, "width")?.max(1);
    let height = as_usize(args, "height")?.max(1);
    let out = as_str(args, "out")?;
    let rects = args
        .get("rects")
        .and_then(Value::as_array)
        .ok_or_else(|| "rects must be an array".to_string())?;
    let mut surface = paint_kit::Surface::new(width, height)
        .ok_or_else(|| format!("cannot allocate a {width}x{height} surface"))?;
    let mut painter = paint_kit::Painter::default();
    for r in rects {
        let rect = paint_kit::Rect::from_size(
            paint_kit::Vec2::new(as_f64(r, "x")?, as_f64(r, "y")?),
            paint_kit::Vec2::new(as_f64(r, "w")?.max(0.0), as_f64(r, "h")?.max(0.0)),
        );
        let color = color_of(r.get("color").unwrap_or(&Value::Null))?;
        painter.fill_rect(
            &mut surface,
            rect,
            &paint_kit::Paint::from(paint_kit::Solid::new(color)),
        );
    }
    let hash = fnv(surface.data());
    let stride = width * 4;
    let view = render_conformance::SurfaceRef::new(surface.data(), width, height, stride);
    render_conformance::write_bmp(std::path::Path::new(out), &view)
        .map_err(|e| format!("write {out}: {e}"))?;
    Ok(json!({"path": out, "fnv": format!("{hash:#010x}"), "width": width, "height": height}))
}

/// A minimal 24-bit BMP reader: (width, height, RGB rows top-down).
fn read_bmp(path: &str) -> Result<(usize, usize, Vec<[u8; 3]>), String> {
    let data = std::fs::read(path).map_err(|e| format!("read {path}: {e}"))?;
    let u32_at = |o: usize| -> u32 {
        let mut b = [0_u8; 4];
        for (i, slot) in b.iter_mut().enumerate() {
            if let Some(v) = data.get(o + i) {
                *slot = *v;
            }
        }
        u32::from_le_bytes(b)
    };
    if data.get(0..2) != Some(b"BM") {
        return Err(format!("{path}: not a BMP"));
    }
    let offset = u32_at(10) as usize;
    let w_i = u32_at(18) as i32;
    let h_i = u32_at(22) as i32;
    let bpp = {
        let mut b = [0_u8; 2];
        for (i, slot) in b.iter_mut().enumerate() {
            if let Some(v) = data.get(28 + i) {
                *slot = *v;
            }
        }
        u16::from_le_bytes(b)
    };
    if bpp != 24 {
        return Err(format!("{path}: only 24-bit BMP supported (got {bpp})"));
    }
    let (w, h) = (w_i.unsigned_abs() as usize, h_i.unsigned_abs() as usize);
    let row_size = (w * 3).div_ceil(4) * 4;
    let mut px = Vec::with_capacity(w * h);
    for y in 0..h {
        let src_y = if h_i > 0 { h - 1 - y } else { y };
        for x in 0..w {
            let o = offset + src_y * row_size + x * 3;
            let b = data.get(o).copied().unwrap_or(0);
            let g = data.get(o + 1).copied().unwrap_or(0);
            let r = data.get(o + 2).copied().unwrap_or(0);
            px.push([r, g, b]);
        }
    }
    Ok((w, h, px))
}

/// `parity_compare`: the GP-3 block-mean metric over two BMPs.
fn parity_compare(args: &Value) -> Result<Value, String> {
    let a_path = as_str(args, "a")?;
    let b_path = as_str(args, "b")?;
    let block = args
        .get("block")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(16)
        .max(1);
    let tol = args.get("tol").and_then(Value::as_i64).unwrap_or(16) as i32;
    let (aw, ah, a) = read_bmp(a_path)?;
    let (bw, bh, b) = read_bmp(b_path)?;
    if (aw, ah) != (bw, bh) {
        return Err(format!("size mismatch: {aw}x{ah} vs {bw}x{bh}"));
    }
    let mut bad = 0_usize;
    let mut worst = 0_i32;
    let mut total = 0_u64;
    let grid_w = aw.div_ceil(block);
    let grid_h = ah.div_ceil(block);
    for by in 0..grid_h {
        for bx in 0..grid_w {
            let (mut sr, mut sg, mut sb, mut n) = (0_i64, 0_i64, 0_i64, 0_i64);
            for y in (by * block)..((by + 1) * block).min(ah) {
                for x in (bx * block)..((bx + 1) * block).min(aw) {
                    let i = y * aw + x;
                    let (Some(pa), Some(pb)) = (a.get(i), b.get(i)) else {
                        continue;
                    };
                    let [ar, ag, ab] = *pa;
                    let [br, bg, bb] = *pb;
                    sr += (i64::from(ar) - i64::from(br)).abs();
                    sg += (i64::from(ag) - i64::from(bg)).abs();
                    sb += (i64::from(ab) - i64::from(bb)).abs();
                    n += 1;
                }
            }
            let denom = n.max(1);
            let block_delta = ((sr / denom).max(sg / denom).max(sb / denom)) as i32;
            if block_delta > tol {
                bad += 1;
            }
            worst = worst.max(block_delta);
            total += (sr + sg) as u64;
        }
    }
    let mean = total as f64 / ((aw * ah) as f64 * 3.0);
    Ok(
        json!({"bad_blocks": bad, "worst_block_mean": worst, "global_mean": format!("{mean:.2}"), "size": format!("{aw}x{ah}")}),
    )
}

/// `pacing_stats`: percentiles from the fleet-dash feed.
fn pacing_stats(args: &Value) -> Result<Value, String> {
    let source = as_str(args, "csv")?;
    let text = if source.contains('\n') || source.contains(',') {
        source.to_string()
    } else {
        std::fs::read_to_string(source).map_err(|e| format!("read {source}: {e}"))?
    };
    let rows = fleet_dash::feeds::read_pacing_csv(&text);
    if rows.is_empty() {
        return Ok(json!({"rows": 0}));
    }
    let mut paint: Vec<u64> = rows.iter().map(|r| r.paint_us).collect();
    let mut present: Vec<u64> = rows.iter().filter_map(|r| r.present_us).collect();
    let mut fps: Vec<f64> = rows.iter().map(|r| r.fps_milli as f64 / 1000.0).collect();
    paint.sort_unstable();
    present.sort_unstable();
    fps.sort_by(f64::total_cmp);
    let pct = |v: &[u64], p: f64| {
        v.get(((v.len() as f64 * p) as usize).min(v.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0)
    };
    let pct_f = |v: &[f64], p: f64| {
        v.get(((v.len() as f64 * p) as usize).min(v.len().saturating_sub(1)))
            .copied()
            .unwrap_or(0.0)
    };
    Ok(json!({
        "rows": rows.len(),
        "paint_us": {"p50": pct(&paint, 0.5), "p90": pct(&paint, 0.9), "p99": pct(&paint, 0.99)},
        "present_us": if present.is_empty() { Value::Null } else { json!({"p50": pct(&present, 0.5), "p90": pct(&present, 0.9), "p99": pct(&present, 0.99)}) },
        "fps": {"p10": pct_f(&fps, 0.1), "p50": pct_f(&fps, 0.5)},
    }))
}

/// `list_crates`: the published family.
fn list_crates() -> Value {
    json!([
        {"name": "fresco-path-kit", "what": "2D path construction and flattening"},
        {"name": "fresco-layout-kit", "what": "flow/flex layout engine"},
        {"name": "fresco-scene-kit", "what": "retained scene graph with damage tracking"},
        {"name": "fresco-anim-kit", "what": "deterministic animation sampling"},
        {"name": "fresco-paint-kit", "what": "exact-coverage CPU raster (the reference) + effects"},
        {"name": "fresco-window-kit", "what": "winit facade, software present, self-healing GPU present"},
        {"name": "fresco-widget-kit", "what": "retained widgets, AccessKit bridge, IME"},
        {"name": "fresco-text-kit", "what": "shaped bidi text, font stack"},
        {"name": "fresco-charts", "what": "21 chart types"},
        {"name": "fresco-image-fx", "what": "image processing"},
        {"name": "fresco-fx", "what": "backgrounds and visual effects"},
        {"name": "fresco-phys-kit", "what": "2D physics"},
        {"name": "fresco-fluid-kit", "what": "SPH fluid solver"},
        {"name": "fresco-ecs-kit", "what": "entity-component-system store"},
        {"name": "fresco-three-kit", "what": "glTF 2.0 subset import"},
        {"name": "fresco-wave-kit", "what": "WAV import/export"},
        {"name": "fresco-mesh-kit", "what": "mesh data structures"},
        {"name": "fresco-audio-kit", "what": "deterministic synth + CPAL output"},
        {"name": "fresco-video-kit", "what": "deterministic video export"},
    ])
}

/// `bench_baselines`: the pinned iai numbers.
fn bench_baselines() -> Value {
    json!([
        {"bench": "fill_rect_full_frame", "instructions": 12_793_262},
        {"bench": "fill_round_rect_x100", "instructions": 152_706_293},
        {"bench": "fill_slices", "instructions": 2_582_249},
        {"bench": "backdrop_blur", "instructions": 74_598_795},
        {"bench": "glass_card", "instructions": 75_240_925},
    ])
}

/// `verify_tests`: the corpus gate, bounded.
fn verify_tests(args: &Value) -> Result<Value, String> {
    let package = as_str(args, "package")?;
    if !package
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err("package must be a crate name (letters, digits, dash)".to_string());
    }
    let timeout = args
        .get("timeout_secs")
        .and_then(Value::as_u64)
        .unwrap_or(600);
    let out = std::process::Command::new("timeout")
        .arg(timeout.to_string())
        .args(["cargo", "test", "-p", package, "--quiet"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .map_err(|e| format!("spawn cargo: {e}"))?;
    let code = out.status.code().unwrap_or(-1);
    let text = String::from_utf8_lossy(&out.stdout);
    let tail: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .rev()
        .take(12)
        .collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    Ok(json!({
        "exit": code,
        "ok": code == 0,
        "tail": tail.join("\\n"),
    }))
}

/// One dispatch for `tools/call`: Ok serializes into content, Err
/// becomes isError text.
pub fn call_tool(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "render_rects" => render_rects(args),
        "parity_compare" => parity_compare(args),
        "pacing_stats" => pacing_stats(args),
        "list_crates" => Ok(list_crates()),
        "bench_baselines" => Ok(bench_baselines()),
        "verify_tests" => verify_tests(args),
        "workshop_screenshot" => workshop::workshop_screenshot(args),
        "workshop_query" => workshop::workshop_query(args),
        "workshop_interact" => workshop::workshop_interact(args),
        "workshop_verify" => workshop::workshop_verify(args),
        "workshop_ops" => workshop::workshop_ops(args),
        "workshop_scenario" => workshop::workshop_scenario(args),
        other => Err(format!("unknown tool '{other}'")),
    }
}

/// Handle one JSON-RPC request. Returns the response value, or `None`
/// for notifications (no response on the wire).
#[must_use]
pub fn handle_request(req: &Value) -> Option<Value> {
    let id = req.get("id").cloned();
    // Notifications (notifications/initialized etc) have no id and
    // expect no response.
    let id = id?;
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let result: Result<Value, (i64, String)> = match method {
        "initialize" => Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "fresco-mcp", "version": SERVER_VERSION},
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tool_catalog()})),
        "tools/call" => {
            let params = req.get("params").cloned().unwrap_or(Value::Null);
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call_tool(name, &args) {
                Ok(payload) => Ok(json!({
                    "content": [{"type": "text", "text": payload.to_string()}],
                })),
                Err(e) => Ok(json!({
                    "content": [{"type": "text", "text": e}],
                    "isError": true,
                })),
            }
        }
        other => Err((-32601, format!("method not found: {other}"))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, msg)) => {
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg}})
        }
    })
}

/// Serve one line of input, returning the response line (if any).
#[must_use]
pub fn serve_line(line: &str) -> Option<String> {
    let req: Value = serde_json::from_str(line).ok()?;
    let resp = handle_request(&req)?;
    black_box(&req);
    Some(resp.to_string())
}
