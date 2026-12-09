//! Browser present (wasm32 + WebGPU): the dashboard frame painted as a
//! Vello scene on a canvas through `GpuPresent::present_scene` - the
//! same seam the desktop GPU present path uses.
//!
//! Build: trunk build (from this crate; Trunk.toml selects this bin
//! with the `web` feature). On native targets this bin only prints a
//! build hint.

#[cfg(target_arch = "wasm32")]
mod app {
    use std::cell::RefCell;
    use std::rc::Rc;

    use fresco_paint_gpu_kit::widget_renderer::GpuWidgetRenderer;
    use wasm_bindgen::prelude::*;
    use widget_kit::{WidgetColors, WidgetKind, WidgetTree};
    use window_kit::gpu_present::GpuPresent;

    /// The demo tree: what the page proves, plus the live frame counter.
    fn demo_tree(frame: u64, width: u32, height: u32) -> WidgetTree {
        let mut tree = WidgetTree::new();
        let root = tree.push(WidgetKind::Column { gap: 6.0 });
        let lines = [
            "fresco 1.1 - browser present".to_string(),
            "Vello scene painted on WebGPU".to_string(),
            format!("frame {frame}"),
            format!("canvas {width}x{height}"),
        ];
        for text in lines {
            let label = tree.push(WidgetKind::Label {
                text,
                px_size: 16.0,
            });
            tree.add_child(root, label);
        }
        tree
    }

    fn request_animation_frame(cb: &Closure<dyn FnMut()>) {
        if let Some(window) = web_sys::window() {
            let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }

    /// Schedule the recursive animation loop: paint the demo tree through
    /// GpuWidgetRenderer and present the scene on the canvas.
    fn run_loop(mut gpu: GpuPresent, canvas: web_sys::HtmlCanvasElement, dpr: f64) {
        let slot: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
        let next = Rc::clone(&slot);
        let mut frame: u64 = 0;
        *slot.borrow_mut() = Some(Closure::new(move || {
            frame += 1;
            let cw = ((f64::from(canvas.client_width()) * dpr).max(1.0)) as u32;
            let ch = ((f64::from(canvas.client_height()) * dpr).max(1.0)) as u32;
            if canvas.width() != cw || canvas.height() != ch {
                canvas.set_width(cw);
                canvas.set_height(ch);
            }
            gpu.resize(cw, ch, cw, ch);
            let mut tree = demo_tree(frame, cw, ch);
            // Widgets compute; renderers paint.
            tree.compute(widget_kit::Size2D {
                width: f64::from(cw),
                height: f64::from(ch),
            });
            let colors = WidgetColors {
                surface: [24, 26, 32, 255],
                ..WidgetColors::default()
            };
            let mut wr = GpuWidgetRenderer::default();
            widget_kit::render::paint_tree_with(&tree, &mut wr, &colors);
            let present = gpu.present_scene(wr.painter.scene());
            if let Some(document) = web_sys::window().and_then(|w| w.document())
                && let Some(debug) = document.get_element_by_id("debug")
            {
                debug.set_text_content(Some(&format!(
                    "frame {frame} present {present:?} acquire {:?}",
                    gpu.last_acquire()
                )));
            }
            if let Some(cb) = next.borrow().as_ref() {
                request_animation_frame(cb);
            }
        }));
        if let Some(cb) = slot.borrow().as_ref() {
            request_animation_frame(cb);
        }
    }

    /// Attach to the #fresco canvas and start the loop.
    pub fn run() -> Result<(), JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let document = window.document().ok_or("no document")?;
        let canvas: web_sys::HtmlCanvasElement = document
            .get_element_by_id("fresco")
            .ok_or("no #fresco canvas")?
            .dyn_into()?;
        let dpr = window.device_pixel_ratio().max(1.0);
        canvas.set_width(((f64::from(canvas.client_width()) * dpr).max(1.0)) as u32);
        canvas.set_height(((f64::from(canvas.client_height()) * dpr).max(1.0)) as u32);
        let loop_canvas = canvas.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match GpuPresent::from_canvas(loop_canvas.clone()).await {
                Ok(gpu) => run_loop(gpu, loop_canvas, dpr),
                Err(e) => {
                    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
                        document.set_title(&format!("fresco web: {e}"));
                    }
                }
            }
        });
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
fn main() -> Result<(), wasm_bindgen::JsValue> {
    app::run()
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("fleet-dash web is wasm-only: build with `trunk build` (wasm32-unknown-unknown)");
    std::process::exit(2);
}
