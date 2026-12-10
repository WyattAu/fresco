//! Browser present (wasm32 + WebGPU): the fleet dashboard, live.
//!
//! The dashboard frame is CPU-painted (pacing panels from the fresco
//! game's pacing CSV + every estate text feed as a bounded overlay)
//! and presented on the canvas through the GPU upload path - the
//! same architecture as the desktop GPU present (CPU raster, GPU
//! upscale, no softbuffer). Feeds are fetched from same-origin
//! `/feeds/*` paths at 1 Hz; a missing or failing feed renders as an
//! empty panel, never an error (the session-4 contract).
//!
//! Build: trunk build (from this crate; Trunk.toml selects this bin
//! with the `web` feature). Serve with `scripts/serve-web.sh`, which
//! mirrors the real feed files into `dist/feeds/`. On native targets
//! this bin only prints a build hint.

#[cfg(target_arch = "wasm32")]
mod app {
    use std::cell::RefCell;
    use std::rc::Rc;

    use fleet_dash::PacingDashboard;
    use fleet_dash::feeds::TextFeed;
    use wasm_bindgen::JsCast as _;
    use wasm_bindgen::prelude::*;

    /// Same-origin feed URLs (served from `dist/feeds/`).
    const PACING_URL: &str = "feeds/pacing.csv";
    const TEXT_FEEDS: [(&str, &str); 3] = [
        ("syscheck", "feeds/syscheck.txt"),
        ("discovery", "feeds/latest.md"),
        ("budget", "feeds/budget.txt"),
    ];

    /// Shared dashboard state: the fetched feeds and the streaming
    /// pacing rows. The fetch callbacks write; the render loop reads.
    struct WebState {
        feeds: Vec<TextFeed>,
        dash: PacingDashboard,
        surface: paint_kit::Surface,
        painter: paint_kit::Painter,
        dims: (usize, usize),
    }

    impl WebState {
        fn new(cw: u32, ch: u32) -> Self {
            Self {
                feeds: TEXT_FEEDS
                    .iter()
                    .map(|(name, _)| TextFeed::new(name, None))
                    .collect(),
                dash: PacingDashboard::default(),
                surface: paint_kit::Surface::new(cw as usize, ch as usize).unwrap_or_default(),
                painter: paint_kit::Painter::default(),
                dims: (cw as usize, ch as usize),
            }
        }

        fn ensure_dims(&mut self, cw: u32, ch: u32) {
            let (w, h) = (cw as usize, ch as usize);
            if self.dims != (w, h) {
                self.dims = (w, h);
                self.surface = paint_kit::Surface::new(w, h).unwrap_or_default();
            }
        }
    }

    type SharedState = Rc<RefCell<WebState>>;

    /// Fetch a same-origin text feed and hand the body to `done`
    /// (None on any failure - an empty feed, never an error).
    fn fetch_text(url: &'static str, done: Box<dyn FnOnce(Option<String>)>) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let promise = window.fetch_with_str(url);
        wasm_bindgen_futures::spawn_local(async move {
            let text = (async {
                let resp = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
                let resp: web_sys::Response = resp.dyn_into().ok()?;
                if !resp.ok() {
                    return None;
                }
                let t = wasm_bindgen_futures::JsFuture::from(resp.text().ok()?)
                    .await
                    .ok()?;
                t.as_string()
            })
            .await;
            done(text);
        });
    }

    /// One 1 Hz poll: re-fetch every feed and the pacing CSV.
    fn poll_feeds(state: &SharedState) {
        fetch_text(PACING_URL, {
            let state = Rc::clone(state);
            Box::new(move |text| {
                if let Some(csv) = text {
                    state.borrow_mut().dash.refresh(&csv);
                }
            })
        });
        for (index, (_, url)) in TEXT_FEEDS.iter().enumerate() {
            fetch_text(url, {
                let state = Rc::clone(state);
                Box::new(move |text| {
                    if let Some(body) = text {
                        state.borrow_mut().feeds[index].lines =
                            body.lines().map(str::to_string).collect();
                    }
                })
            });
        }
    }

    fn request_animation_frame(cb: &Closure<dyn FnMut()>) {
        if let Some(window) = web_sys::window() {
            let _ = window.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }

    /// The render loop: paint the dashboard (pacing panels + feeds
    /// overlay) and present through the GPU upload path.
    fn run_loop(
        mut gpu: window_kit::gpu_present::GpuPresent,
        canvas: web_sys::HtmlCanvasElement,
        state: SharedState,
        dpr: f64,
    ) {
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
            // 1 Hz feed poll: 60 rAF frames at the display's cadence.
            if frame % 60 == 1 {
                poll_feeds(&state);
            }
            let mut st = state.borrow_mut();
            st.ensure_dims(cw, ch);
            let rows: Vec<fleet_dash::feeds::PacingRow> = st.dash.rows().to_vec();
            let feeds = st.feeds.clone();
            let state_ref = &mut *st;
            let WebState {
                surface, painter, ..
            } = state_ref;
            fleet_dash::render_pacing_panels(surface, &rows);
            fleet_dash::render_feeds_overlay(surface, painter, &feeds);
            let present = gpu.present(st.surface.data());
            drop(st);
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
        let state: SharedState =
            Rc::new(RefCell::new(WebState::new(canvas.width(), canvas.height())));
        let loop_canvas = canvas.clone();
        wasm_bindgen_futures::spawn_local(async move {
            match window_kit::gpu_present::GpuPresent::from_canvas(loop_canvas.clone()).await {
                Ok(gpu) => run_loop(gpu, loop_canvas, state, dpr),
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
