//! The quant workshop shell (A-01): one window composing the replay
//! chart, the depth ladder, and the live blotter. Blotter ticks at
//! 1 Hz; the replay cursor auto-scrubs; ADR-0007 L0 skips paint and
//! present whenever neither input changed.
//!
//! Run: cargo run --release --bin workshop -p fleet-dash

use fleet_dash::workshop::Workshop;
use std::time::{Duration, Instant};
use window_kit::event::Event;
use window_kit::window::{EventSink, Present, Window, WindowAttrs};
use window_kit::winit_backend::WinitRunner;

const TICK: Duration = Duration::from_secs(1);
/// Cursor advance cadence (slower: the scrub is the point).
const SCRUB: Duration = Duration::from_millis(400);

struct WorkshopSink {
    ws: Workshop,
    last_tick: Option<Instant>,
    last_scrub: Option<Instant>,
    frames: u64,
    renders: u64,
    /// S3/L1: the GPU upload path (the `gpu` feature, FRESCO_GPU=1).
    /// The composition paints full-frame (text/widgets CPU); only
    /// the UPLOAD becomes partial - the damage plan's regions feed
    /// `present_with_damage` on the persistent scene texture.
    #[cfg(feature = "gpu")]
    gpu: Option<window_kit::gpu_present::GpuPresent>,
    #[cfg(feature = "gpu")]
    gpu_failed: bool,
}

impl EventSink for WorkshopSink {
    fn event(&mut self, window: &mut dyn Window, present: &mut dyn Present, event: &Event) {
        // The GPU-armed path presents through its own swapchain; the
        // softbuffer present serves the CPU path only.
        #[cfg(feature = "gpu")]
        let _ = present;
        match event {
            Event::RedrawRequested | Event::Resized(_) => {
                let phys = window.physical_size();
                // S3/L1: lazily arm the GPU upload path (the window's
                // swapchain). Falls back to the softbuffer present on
                // any device failure.
                #[cfg(feature = "gpu")]
                if self.gpu.is_none() && !self.gpu_failed {
                    let gpu_result = window
                        .winit_window()
                        .ok_or_else(|| "no winit window".to_string())
                        .and_then(|arc| {
                            window_kit::gpu_present::GpuPresent::for_window(arc)
                                .map_err(|e| e.to_string())
                        });
                    match gpu_result {
                        Ok(gpu) => self.gpu = Some(gpu),
                        Err(e) => {
                            self.gpu_failed = true;
                            eprintln!("[workshop] gpu present unavailable: {e}");
                        }
                    }
                }
                // 1 Hz blotter tick.
                if self.last_tick.is_none_or(|t| t.elapsed() >= TICK) {
                    self.last_tick = Some(Instant::now());
                    self.ws.tick();
                }
                // Slow auto-scrub over the replay tape.
                if self.last_scrub.is_none_or(|t| t.elapsed() >= SCRUB) {
                    self.last_scrub = Some(Instant::now());
                    let next = self.ws.cursor() + 1;
                    self.ws.set_cursor(next);
                }
                let bytes = self.ws.render(phys.width, phys.height).map(|b| b.to_vec());
                let regions = self.ws.last_damage_regions();
                #[cfg(feature = "gpu")]
                if let (Some(bytes), Some(gpu)) = (bytes.as_deref(), self.gpu.as_mut()) {
                    // L1: the damage plan's regions upload; unnamed
                    // regions retain the previous texture content.
                    gpu.present_with_damage(bytes, &regions)
                        .unwrap_or_else(|e| eprintln!("[workshop] gpu present: {e}"));
                    self.renders += 1;
                }
                #[cfg(not(feature = "gpu"))]
                if bytes.is_some() {
                    let bytes = bytes.as_deref().unwrap_or(&[]);
                    let _ = present.present(window.id(), phys.width, phys.height, bytes);
                    self.renders += 1;
                }
                self.frames += 1;
                if self.frames.is_multiple_of(120) {
                    println!(
                        "[workshop] frame {} renders {} cursor {}",
                        self.frames,
                        self.renders,
                        self.ws.cursor()
                    );
                }
                window.request_redraw();
            }
            Event::CloseRequested => std::process::exit(0),
            _ => {}
        }
    }
}

fn main() {
    let runner = WinitRunner::new(vec![WindowAttrs {
        title: "fleet-dash workshop".to_string(),
        logical_size: Some(window_kit::event::LogicalSize {
            width: 900.0,
            height: 600.0,
        }),
        resizable: true,
    }]);
    let Ok(runner) = runner else {
        eprintln!("winit init failed (no display?) - the workshop needs a windowing session");
        std::process::exit(2);
    };
    let mut sink = WorkshopSink {
        ws: Workshop::default(),
        last_tick: None,
        last_scrub: None,
        frames: 0,
        renders: 0,
        #[cfg(feature = "gpu")]
        gpu: None,
        #[cfg(feature = "gpu")]
        gpu_failed: false,
    };
    // S2: FRESCO_GPU=1 arms the chart panels for the GPU scene path
    // (the gpu feature; the CPU raster stays the oracle).
    #[cfg(feature = "gpu")]
    if std::env::var_os("FRESCO_GPU").is_some() {
        sink.ws.arm_gpu();
        println!("[workshop] GPU scene path armed (FRESCO_GPU=1)");
    }
    let _ = runner.run(&mut sink);
}
