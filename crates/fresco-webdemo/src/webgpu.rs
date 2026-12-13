//! The S1 browser GPU path (wasm32 + the `web` feature): a glass
//! card rendered through [`GpuPresent::present_scene`] on a WebGPU
//! canvas. The JS page loads the module, calls
//! [`fresco_webdemo_gpu_start`] once (it finds the canvas by id,
//! builds the WebGPU presenter, and arms the glass card), then calls
//! [`fresco_webdemo_gpu_frame`] per requestAnimationFrame - each
//! call records one deterministic scene (frame counter, no RNG, no
//! wall clock) and presents it.
//!
//! Raw ABI, matching the WEB-1 convention: return codes over int,
//! pixels never cross the boundary (they go to the canvas through
//! the WebGPU swapchain).
//!
//! Page glue (the JS side of the contract; the served page calls
//! these three exports):
//!
//! ```js
//! const rc = fresco_webdemo_gpu_start();       // 0 = spawned, -1 = no canvas
//! const tick = () => {
//!   const frame = fresco_webdemo_gpu_frame();  // 2 = arming, 1 = presented
//!   if (frame < 0) return;                     // present error: stop
//!   requestAnimationFrame(tick);
//! };
//! if (rc === 0) requestAnimationFrame(tick);
//! ```
//!
//! Lane: wasm (IO-lanes doctrine). Compile gates: wasm32-unknown-
//! unknown AND wasm32-wasip1, default and web features, all four
//! verified green. Browser RUNTIME verification is pending a
//! served-page harness - a build-verified claim until then.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};

use paint_kit::painter::PaintBackend;
use paint_kit::{Painter, Rect, Solid, Surface, Vec2};
use wasm_bindgen::JsCast;

use window_kit::gpu_present::GpuPresent;

// The presenter, armed by the async start and driven by the frame
// export. wasm is single-threaded: a thread-local cell is the
// caller-safe shape.
thread_local! {
    static GPU: RefCell<Option<GpuPresent>> = const { RefCell::new(None) };
}

/// Logical scene size (upscaled to the canvas by the present pass).
const LW: u32 = 480;
const LH: u32 = 320;
/// The glass card region and material (the desktop glass test's
/// contract, at webdemo scale).
const REGION: (f32, f32, f32, f32) = (120.0, 60.0, 240.0, 160.0);
const SIGMA: f64 = 2.0;
const TINT: [u8; 4] = [24, 40, 64, 160];

/// Look up the demo canvas (`#fresco-canvas`) and start the WebGPU
/// presenter. Returns 0 when the async device setup has been
/// spawned (frames may report not-ready until it lands), negative
/// when the canvas is missing.
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_gpu_start() -> i32 {
    let Some(canvas) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("fresco-canvas"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
    else {
        return -1;
    };
    let dw = canvas.width().max(1);
    let dh = canvas.height().max(1);
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(mut gpu) = GpuPresent::from_canvas(canvas).await else {
            return;
        };
        gpu.resize(LW, LH, dw, dh);
        gpu.set_glass_card(Some(REGION), SIGMA, TINT);
        GPU.with(|cell| {
            *cell.borrow_mut() = Some(gpu);
        });
    });
    0
}

/// Present one frame. Returns 2 when the presenter is not armed yet,
/// 1 on a presented frame, negative on a present error. The scene is
/// a pure function of the frame counter.
#[unsafe(no_mangle)]
pub extern "C" fn fresco_webdemo_gpu_frame() -> i32 {
    GPU.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(gpu) = slot.as_mut() else {
            return 2_i32;
        };
        let frame = FRAME.fetch_add(1, Ordering::Relaxed);
        i32::from(present_frame(gpu, frame)) + 1
    })
}

static FRAME: AtomicU32 = AtomicU32::new(0);

/// Record one deterministic scene (the same op list every frame at
/// the same counter) and present it through the glass-armed path.
fn present_frame(gpu: &mut GpuPresent, frame: u32) -> bool {
    let mut rec = fresco_paint_gpu_kit::GpuPainter::new(0.25);
    let mut scratch = Surface::new(LW as usize, LH as usize).unwrap_or_default();
    let mut painter = Painter::default();
    let bg = Rect::from_size(Vec2::ZERO, Vec2::new(f64::from(LW), f64::from(LH)));
    painter.fill_rect(
        &mut scratch,
        bg,
        &paint_kit::Paint::from(Solid::new([20, 22, 30, 255])),
    );
    rec.fill_rect(
        &mut scratch,
        bg,
        &paint_kit::Paint::from(Solid::new([20, 22, 30, 255])),
    );
    for i in 0..5u32 {
        let x = f64::from((frame * 3 + i * 97) % (LW + 48));
        let y = 24.0 + f64::from(i * 52);
        let rect = Rect::from_size(Vec2::new(x, y), Vec2::new(48.0, 48.0));
        let blue = u8::try_from(200 - i * 28).unwrap_or(40);
        painter.fill_rect(
            &mut scratch,
            rect,
            &paint_kit::Paint::from(Solid::new([220, 90, blue, 255])),
        );
        rec.fill_rect(
            &mut scratch,
            rect,
            &paint_kit::Paint::from(Solid::new([220, 90, blue, 255])),
        );
    }
    gpu.present_scene(rec.scene()).is_ok()
}
