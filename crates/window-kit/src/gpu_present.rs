//! GP-4: wgpu present path. Uploads the CPU-painted logical scene
//! (RGBA8) as a texture and upscales it to the window with a
//! fullscreen pass using integer nearest-neighbor math identical to
//! [`crate::blit::blit_upscaled`] - `sx = floor(dst_x * lw / dw)` via
//! `textureLoad`, no sampler - so the GPU frame is byte-exact with
//! the CPU blit and the parity oracle can demand equality.
//!
//! Widgets stay CPU-painted (deterministic, corpus-pinned); only the
//! present copy moves to the GPU. When no device can be created the
//! caller falls back to the softbuffer path (probe-gate doctrine).
//! GP-5 effects hook in as a post-process pass on this pipeline.

use vello::Scene;

/// The WGSL program: fullscreen triangle, integer NN texel fetch.
const SHADER: &str = r#"
struct Dims {
    lw: u32,
    lh: u32,
    dw: u32,
    dh: u32,
    bgra: u32,
    flip_y: u32,
};
@group(0) @binding(0) var<uniform> dims: Dims;
@group(0) @binding(1) var tex: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    var p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    return vec4<f32>(p[vi], 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dx = u32(pos.x);
    let dy = u32(pos.y);
    let sx = u32(floor(f32(dx) * f32(dims.lw) / f32(dims.dw)));
    var sy = u32(floor(f32(dy) * f32(dims.lh) / f32(dims.dh)));
    // Android present orientation: the Vulkan swapchain on some
    // devices (Samsung panel mounts) delivers our buffer Y-mirrored;
    // the ANativeWindow (softbuffer) path self-corrects. Compose
    // pre-flipped so the user sees what the CPU path sees. On-device
    // evidence: the scene texture dumps upright on Mali (title rows
    // at the top), the screencap arrives mirrored, and the same code
    // is upright on desktop and web - the flip is in the present
    // stage only.
    if (dims.flip_y == 1u) {
        sy = dims.lh - 1u - sy;
    }
    let x = min(sx, dims.lw - 1u);
    let y = min(sy, dims.lh - 1u);
    let c = textureLoad(tex, vec2<u32>(x, y), 0);
    let rgb = select(
        vec3<f32>(c.r, c.g, c.b),
        vec3<f32>(c.b, c.g, c.r),
        dims.bgra == 1u,
    );
    return vec4<f32>(rgb, c.a);
}
"#;

/// The GP-5 blur program: two separable passes over a region of the
/// logical scene, clamped at region edges (backdrop semantics),
/// pass-through outside. Kernel taps arrive via a second uniform.
const BLUR_SHADER: &str = r#"
struct Region {
    lw: u32,
    lh: u32,
    rx0: u32,
    ry0: u32,
    rx1: u32,
    ry1: u32,
    radius: u32,
    horiz: u32,
    // Glass tint (0-255 channels, 0 alpha disables the composite).
    tr: u32,
    tg: u32,
    tb: u32,
    ta: u32,
};
@group(0) @binding(0) var<uniform> region: Region;
@group(0) @binding(1) var<uniform> taps: array<vec4<f32>, 9>;
@group(0) @binding(2) var src: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    var p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    return vec4<f32>(p[vi], 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dx = u32(pos.x);
    let dy = u32(pos.y);
    let inside = dx >= region.rx0 && dx < region.rx1 && dy >= region.ry0 && dy < region.ry1;
    if !inside {
        return textureLoad(src, vec2<u32>(dx, dy), 0);
    }
    let horiz = region.horiz == 1u;
    var acc = vec3<f32>(0.0, 0.0, 0.0);
    let n = i32(region.radius) * 2 + 1;
    for (var k: i32 = 0; k < n; k = k + 1) {
        let off = k - i32(region.radius);
        let cx = clamp(i32(dx) + select(0, off, horiz), i32(region.rx0), i32(region.rx1) - 1);
        let cy = clamp(i32(dy) + select(off, 0, horiz), i32(region.ry0), i32(region.ry1) - 1);
        let c = textureLoad(src, vec2<u32>(u32(cx), u32(cy)), 0);
        let w = taps[k / 4][k % 4];
        acc = acc + vec3<f32>(c.r, c.g, c.b) * w;
    }
    // Glass tint composite (vertical pass only): PREMULTIPLIED
    // src-over with the exact integer formula paint-kit
    // blend_rect_solid uses, so both paths round identically.
    if region.ta > 0u && !horiz {
        let bi = vec3<u32>(
            u32(acc.r * 255.0 + 0.5),
            u32(acc.g * 255.0 + 0.5),
            u32(acc.b * 255.0 + 0.5),
        );
        let inv = 255u - region.ta;
        let r = (region.tr * 255u + bi.r * inv + 127u) / 255u;
        let gg = (region.tg * 255u + bi.g * inv + 127u) / 255u;
        let b = (region.tb * 255u + bi.b * inv + 127u) / 255u;
        return vec4<f32>(
            f32(r) / 255.0,
            f32(gg) / 255.0,
            f32(b) / 255.0,
            1.0,
        );
    }
    return vec4<f32>(acc.r, acc.g, acc.b, 1.0);
}
"#;

/// How the last frame acquisition went (Android surface-lifecycle
/// diagnostics: a starvation run shows Skip timeouts where real
/// presents should be).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcquireOutcome {
    /// Acquired and presented.
    Presented,
    /// Acquire timed out; frame skipped (path stays alive).
    Timeout,
    /// Window occluded; frame skipped.
    Occluded,
}

/// Errors from the GPU present path.
#[derive(Debug)]
pub enum GpuPresentError {
    /// No adapter yielded a device (headless CI, no ICDs).
    NoDevice(String),
    /// Window surface creation or configuration failed.
    Surface(String),
    /// Pipeline or GPU operation failed.
    Gpu(String),
}

impl std::fmt::Display for GpuPresentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDevice(why) => write!(f, "no device: {why}"),
            Self::Surface(why) => write!(f, "surface: {why}"),
            Self::Gpu(why) => write!(f, "gpu: {why}"),
        }
    }
}

impl std::error::Error for GpuPresentError {}

/// Adapter + device + queue + the uncaptured-error slot. Mirrors
/// paint-gpu-kit's OffscreenGpu ladder (duplicated, not shared:
/// window-kit sits below paint-gpu-kit in the layering). Native only:
/// the wasm path awaits the same requests (no blocking allowed).
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::type_complexity)]
fn setup_device(
    instance: &wgpu::Instance,
) -> Result<
    (
        wgpu::Adapter,
        wgpu::Device,
        wgpu::Queue,
        std::sync::Arc<std::sync::Mutex<Option<String>>>,
    ),
    GpuPresentError,
> {
    let mut last_err = String::new();
    for (power, fallback) in [
        (wgpu::PowerPreference::HighPerformance, false),
        (wgpu::PowerPreference::LowPower, false),
        (wgpu::PowerPreference::LowPower, true),
    ] {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: power,
            compatible_surface: None,
            force_fallback_adapter: fallback,
            apply_limit_buckets: false,
        }));
        let Ok(adapter) = adapter else {
            last_err = "no adapter".to_string();
            continue;
        };
        let got = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()));
        if let Ok((device, queue)) = got {
            let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
            let handler_slot = std::sync::Arc::clone(&slot);
            device.on_uncaptured_error(std::sync::Arc::new(move |e| {
                if let Ok(mut g) = handler_slot.lock() {
                    *g = Some(format!("{e:?}"));
                }
            }));
            return Ok((adapter, device, queue, slot));
        }
        last_err = match got {
            Err(e) => e.to_string(),
            Ok(_) => String::from("unreachable"),
        };
    }
    Err(GpuPresentError::NoDevice(last_err))
}

/// The uniform block: logical + physical dims, the channel-order
/// flag, and the Android present-orientation flip flag (6 × u32 =
/// 24 bytes, little-endian).
#[must_use]
pub fn dims_bytes(lw: u32, lh: u32, dw: u32, dh: u32, bgra: bool, flip_y: bool) -> [u8; 24] {
    let mut b = [0_u8; 24];
    for (i, v) in [lw, lh, dw, dh, u32::from(bgra), u32::from(flip_y)]
        .into_iter()
        .enumerate()
    {
        let off = i * 4;
        if let Some(slot) = b.get_mut(off..off + 4) {
            slot.copy_from_slice(v.to_le_bytes().as_slice());
        }
    }
    b
}

/// GP-5 backdrop-blur state: region in logical px, the shared
/// gaussian kernel (paint_kit::effects::gaussian_kernel taps uploaded
/// verbatim), ping-pong scene-size textures for the two separable
/// passes, and the bind groups for H (scene -> pp_a) and V
/// (pp_a -> pp_b).
struct BlurState {
    region: (f32, f32, f32, f32),
    radius: u32,
    tint: [u8; 4],
    // Ownership is load-bearing: the bind groups reference these
    // resources; dropping them would invalidate the pipeline binds.
    region_buf: wgpu::Buffer,
    #[allow(dead_code)]
    kernel_buf: wgpu::Buffer,
    pipeline: wgpu::RenderPipeline,
    #[allow(dead_code)]
    pp_a: wgpu::Texture,
    pp_a_view: wgpu::TextureView,
    #[allow(dead_code)]
    pp_b: wgpu::Texture,
    pp_b_view: wgpu::TextureView,
    bind_h: wgpu::BindGroup,
    bind_v: wgpu::BindGroup,
}

/// GPU presenter for a window (or an offscreen target for the
/// parity oracle). Holds device + queue + the upscale pipeline.
pub struct GpuPresent {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    dims_buf: wgpu::Buffer,
    bind: wgpu::BindGroup,
    scene_tex: wgpu::Texture,
    scene_view: wgpu::TextureView,
    scene_lw: u32,
    scene_lh: u32,
    dw: u32,
    dh: u32,
    bgra: bool,
    /// Android present orientation: compose pre-flipped so the swapchain
    /// delivers what the CPU path sees (see the WGSL flip comment).
    flip_y: bool,
    dims_dirty: bool,
    /// Configured window surface; `None` in offscreen oracle mode.
    surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>,
    /// Last offscreen render target (oracle readback source).
    oracle_tex: Option<wgpu::Texture>,
    /// Blur bind layout (device-owned, created with the pipeline).
    blur_layout: wgpu::BindGroupLayout,
    /// GP-5 backdrop blur; `None` disables the pass.
    blur: Option<BlurState>,
    /// Tint for the next blur state (glass composite).
    pending_tint: [u8; 4],
    /// Uncaptured errors land here instead of panicking.
    error_slot: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    /// How the most recent acquisition went.
    last_acquire: AcquireOutcome,
    /// Vello renderer for GPU-side scene painting (present_scene).
    vello: vello::Renderer,
}

impl GpuPresent {
    fn from_parts(
        surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        error_slot: std::sync::Arc<std::sync::Mutex<Option<String>>>,
        format: wgpu::TextureFormat,
        bgra: bool,
    ) -> Result<Self, GpuPresentError> {
        let pipeline = make_pipeline(&device, format);
        let blur_layout = make_blur_layout(&device);
        let dims_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-dims"),
            // 6 x u32: keep in sync with dims_bytes (lw, lh, dw, dh,
            // bgra, flip_y). A 20-byte buffer here made every
            // write_buffer a validation error - the whole present path
            // silently stopped drawing (777b92a regression, caught on
            // the browser console).
            size: 24,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&dims_buf, 0, &dims_bytes(1, 1, 1, 1, bgra, false));
        let scene_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fresco-gpu-scene"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT
                // vello rasterizes through compute into the target.
                | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let scene_view = scene_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = make_bind(&device, &pipeline, &dims_buf, &scene_view);
        let vello = vello::Renderer::new(
            &device,
            vello::RendererOptions {
                use_cpu: false,
                antialiasing_support: vello::AaSupport::all(),
                num_init_threads: None,
                pipeline_cache: None,
            },
        )
        .map_err(|e| GpuPresentError::Gpu(e.to_string()))?;
        Ok(Self {
            device,
            queue,
            pipeline,
            dims_buf,
            bind,
            scene_tex,
            scene_view,
            scene_lw: 1,
            scene_lh: 1,
            dw: 1,
            dh: 1,
            bgra,
            flip_y: cfg!(target_os = "android"),
            dims_dirty: false,
            surface,
            oracle_tex: None,
            blur_layout,
            blur: None,
            pending_tint: [0, 0, 0, 0],
            last_acquire: AcquireOutcome::Presented,
            vello,
            error_slot,
        })
    }

    /// Build a presenter targeting `window` (wgpu stores the Arc and
    /// keeps the window alive with the surface).
    ///
    /// # Errors
    /// [`GpuPresentError::NoDevice`] when no adapter yields a device;
    /// [`GpuPresentError::Surface`] when the window surface cannot be
    /// created or configured.
    // The window constructor needs winit, which the `web` feature
    // omits: gate on gpu-present (winit's carrier) rather than
    // wasm32 alone (the web feature + native target previously
    // failed to compile here).
    #[cfg(all(not(target_arch = "wasm32"), feature = "gpu-present"))]
    pub fn for_window(
        window: std::sync::Arc<winit::window::Window>,
    ) -> Result<Self, GpuPresentError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: None,
            backends: wgpu::Backends::from_env().unwrap_or_default(),
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        });
        let surface = instance
            .create_surface(window)
            .map_err(|e| GpuPresentError::Surface(e.to_string()))?;
        let (adapter, device, queue, error_slot) = setup_device(&instance)?;
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .first()
            .copied()
            .ok_or_else(|| GpuPresentError::Surface("no surface formats".to_string()))?;
        let bgra = format == wgpu::TextureFormat::Bgra8Unorm
            || format == wgpu::TextureFormat::Bgra8UnormSrgb;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: 1,
            height: 1,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            // Fifo depth 2: the session-3/4 evidence (2026-12-07) showed
            // the depth-1 experiment did not change the periodic
            // staleness signature (both depths starve together after
            // the compositor stops consuming), and depth 2 is the
            // conventional value - the staleness is a surface/compositor
            // issue, not a queue-depth one.
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        Self::from_parts(
            Some((surface, config)),
            device,
            queue,
            error_slot,
            format,
            bgra,
        )
    }

    /// Offscreen presenter for the parity oracle: same pipeline, no
    /// window surface.
    ///
    /// # Errors
    /// [`GpuPresentError::NoDevice`] when no adapter yields a device.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn offscreen() -> Result<Self, GpuPresentError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: None,
            backends: wgpu::Backends::from_env().unwrap_or_default(),
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        });
        let (_adapter, device, queue, error_slot) = setup_device(&instance)?;
        Self::from_parts(
            None,
            device,
            queue,
            error_slot,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        )
    }

    /// Browser present (wasm32 + `web`): build a presenter against a
    /// WebGPU canvas. Async because wasm cannot block on adapter or
    /// device requests - the caller spawns this (wasm-bindgen-futures).
    ///
    /// # Errors
    /// [`GpuPresentError::Surface`] when the canvas surface cannot be
    /// created or configured; [`GpuPresentError::NoDevice`] when no
    /// adapter yields a device.
    #[cfg(all(target_arch = "wasm32", feature = "web"))]
    pub async fn from_canvas(canvas: web_sys::HtmlCanvasElement) -> Result<Self, GpuPresentError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: None,
            backends: wgpu::Backends::BROWSER_WEBGPU,
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        });
        let (cw, ch) = (canvas.width().max(1), canvas.height().max(1));
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| GpuPresentError::Surface(e.to_string()))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            })
            .await
            .map_err(|e| GpuPresentError::NoDevice(e.to_string()))?;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| GpuPresentError::NoDevice(e.to_string()))?;
        let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let handler_slot = std::sync::Arc::clone(&slot);
        device.on_uncaptured_error(std::sync::Arc::new(move |e| {
            if let Ok(mut g) = handler_slot.lock() {
                *g = Some(format!("{e:?}"));
            }
        }));
        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .first()
            .copied()
            .ok_or_else(|| GpuPresentError::Surface("no surface formats".to_string()))?;
        let bgra = format == wgpu::TextureFormat::Bgra8Unorm
            || format == wgpu::TextureFormat::Bgra8UnormSrgb;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: cw,
            height: ch,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: caps
                .alpha_modes
                .first()
                .copied()
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        Self::from_parts(Some((surface, config)), device, queue, slot, format, bgra)
    }

    /// How the most recent acquisition went (diagnostics: a
    /// starvation run shows Timeout where Presented should be).
    #[must_use]
    pub fn last_acquire(&self) -> AcquireOutcome {
        self.last_acquire
    }

    /// Resize the logical scene and the physical target. Cheap when
    /// nothing changed.
    pub fn resize(&mut self, lw: u32, lh: u32, dw: u32, dh: u32) {
        let lw = lw.max(1);
        let lh = lh.max(1);
        let dw = dw.max(1);
        let dh = dh.max(1);
        if lw != self.scene_lw || lh != self.scene_lh {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("fresco-gpu-scene"),
                size: wgpu::Extent3d {
                    width: lw,
                    height: lh,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::STORAGE_BINDING,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            self.scene_tex = tex;
            self.scene_view = view;
            self.scene_lw = lw;
            self.scene_lh = lh;
            self.bind = make_bind(
                &self.device,
                &self.pipeline,
                &self.dims_buf,
                &self.scene_view,
            );
        }
        if (dw != self.dw || dh != self.dh)
            && let Some((surface, config)) = self.surface.as_mut()
        {
            config.width = dw;
            config.height = dh;
            surface.configure(&self.device, config);
        }
        self.dw = dw;
        self.dh = dh;
        self.dims_dirty = true;
    }

    /// GP-5: enable/disable the backdrop-blur pass. `region` is in
    /// logical pixels; the kernel comes from
    /// `paint_kit::effects::gaussian_kernel(sigma)` - the exact taps
    /// the CPU reference applies, so the GPU-vs-CPU oracle tolerances
    /// cover 8-bit rounding only.
    pub fn set_backdrop_blur(&mut self, region: Option<(f32, f32, f32, f32)>, sigma: f64) {
        self.pending_tint = [0, 0, 0, 0];
        self.set_blur_region(region, sigma);
    }

    /// GP-5 glass card: backdrop blur + translucent tint composite
    /// over `region` (the CPU reference is
    /// `paint_kit::effects::glass_card`). The app draws the card's
    /// chrome on top via normal widget painting.
    pub fn set_glass_card(
        &mut self,
        region: Option<(f32, f32, f32, f32)>,
        sigma: f64,
        tint: [u8; 4],
    ) {
        let a = u32::from(tint[3]);
        self.pending_tint = [
            ((u32::from(tint[0]) * a + 127) / 255) as u8,
            ((u32::from(tint[1]) * a + 127) / 255) as u8,
            ((u32::from(tint[2]) * a + 127) / 255) as u8,
            tint[3],
        ];
        self.set_blur_region(region, sigma);
    }

    /// Shared blur-state builder for the public APIs.
    fn set_blur_region(&mut self, region: Option<(f32, f32, f32, f32)>, sigma: f64) {
        let Some((rx, ry, rw, rh)) = region else {
            if self.blur.take().is_some() {
                // Upscale reads the un-blurred scene again.
                self.bind = make_bind(
                    &self.device,
                    &self.pipeline,
                    &self.dims_buf,
                    &self.scene_view,
                );
            }
            return;
        };
        let kernel = paint_kit::effects::gaussian_kernel(sigma);
        let radius = kernel.len().saturating_sub(1) / 2;
        let mut taps = [0.0_f32; 36]; // 9 vec4 rows (WGSL uniform stride)
        for (i, w) in kernel.iter().enumerate() {
            if let Some(slot) = taps.get_mut(i) {
                *slot = *w;
            }
        }
        let mut taps_bytes = Vec::with_capacity(taps.len() * 4);
        for t in taps {
            taps_bytes.extend_from_slice(t.to_le_bytes().as_slice());
        }
        let region_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-blur-region"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let kernel_buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-blur-kernel"),
            size: 144,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&kernel_buf, 0, &taps_bytes);
        let pipeline = make_blur_pipeline(&self.device, &self.blur_layout);
        let (pp_a, pp_a_view, pp_b, pp_b_view) = self.make_pingpong();
        let bind_h = make_blur_bind(
            &self.device,
            &self.blur_layout,
            &region_buf,
            &kernel_buf,
            &self.scene_view,
        );
        let bind_v = make_blur_bind(
            &self.device,
            &self.blur_layout,
            &region_buf,
            &kernel_buf,
            &pp_a_view,
        );
        self.blur = Some(BlurState {
            region: (rx, ry, rw, rh),
            radius: u32::try_from(radius).unwrap_or(1),
            tint: self.pending_tint,
            region_buf,
            kernel_buf,
            pipeline,
            pp_a,
            pp_a_view,
            pp_b,
            pp_b_view,
            bind_h,
            bind_v,
        });
        // Upscale reads the blurred result.
        self.bind = make_bind(
            &self.device,
            &self.pipeline,
            &self.dims_buf,
            &self.pp_b_view_of(),
        );
    }

    /// Ping-pong textures at the current logical size.
    #[allow(clippy::type_complexity)]
    fn make_pingpong(
        &self,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let make = |label: &str| {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: self.scene_lw,
                    height: self.scene_lh,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };
        let (a, av) = make("fresco-gpu-blur-pp-a");
        let (b, bv) = make("fresco-gpu-blur-pp-b");
        (a, av, b, bv)
    }

    /// The view the upscale pass should read (blurred when active).
    fn pp_b_view_of(&self) -> wgpu::TextureView {
        self.blur
            .as_ref()
            .map(|b| b.pp_b_view.clone())
            .unwrap_or_else(|| self.scene_view.clone())
    }

    /// Upload the logical scene and present one frame. Errors are
    /// checked, not panics (uncaptured wgpu errors land in the slot).
    ///
    /// # Errors
    /// [`GpuPresentError::Gpu`] on upload or uncaptured device
    /// errors; [`GpuPresentError::Surface`] when the window surface
    /// cannot provide a frame.
    pub fn present(&mut self, scene_rgba: &[u8]) -> Result<(), GpuPresentError> {
        if let Ok(mut slot) = self.error_slot.lock() {
            *slot = None;
        }
        if self.dims_dirty {
            self.queue.write_buffer(
                &self.dims_buf,
                0,
                &dims_bytes(
                    self.scene_lw,
                    self.scene_lh,
                    self.dw,
                    self.dh,
                    self.bgra,
                    self.flip_y,
                ),
            );
            self.dims_dirty = false;
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.scene_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            scene_rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.scene_lw * 4),
                rows_per_image: Some(self.scene_lh),
            },
            wgpu::Extent3d {
                width: self.scene_lw,
                height: self.scene_lh,
                depth_or_array_layers: 1,
            },
        );
        // GP-5: the effects pass runs post-scene-upload, pre-upscale.
        self.run_backdrop_blur();
        let mut frame_guard: Option<wgpu::SurfaceTexture> = None;
        let view = match self.surface.as_ref() {
            Some((surface, _config)) => {
                let frame = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(frame)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                        self.last_acquire = AcquireOutcome::Presented;
                        frame
                    }
                    // Transient (timeout / occluded): skip this frame
                    // and keep the path alive, per the wgpu-30
                    // guidance ("skip the current frame and try
                    // again later") - but report it: a starvation run
                    // is timeouts where real presents should be.
                    wgpu::CurrentSurfaceTexture::Timeout => {
                        self.last_acquire = AcquireOutcome::Timeout;
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Occluded => {
                        self.last_acquire = AcquireOutcome::Occluded;
                        return Ok(());
                    }
                    // Structural: config outdated (caller reconfigures
                    // on resize) or the surface/device is broken.
                    other => {
                        return Err(GpuPresentError::Surface(format!(
                            "frame unavailable: {other:?}"
                        )));
                    }
                };
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                frame_guard = Some(frame);
                view
            }
            None => {
                let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("fresco-gpu-oracle-target"),
                    size: wgpu::Extent3d {
                        width: self.dw,
                        height: self.dh,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                self.oracle_tex = Some(tex);
                view
            }
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-present"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fresco-gpu-present-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        // wgpu 30: a dropped SurfaceTexture is DISCARDED - presenting
        // is an explicit queue call.
        if let Some(frame) = frame_guard {
            self.queue.present(frame);
        }
        if let Ok(slot) = self.error_slot.lock()
            && let Some(err) = slot.as_ref()
        {
            return Err(GpuPresentError::Gpu(err.clone()));
        }
        Ok(())
    }

    /// 1.1 increment 3: paint a Vello scene ON THE GPU and present it -
    /// no CPU surface, no full-frame upload. The scene renders into the
    /// logical-size target, then the existing NN upscale pass presents
    /// it. The CPU blit remains the reference for the parity oracle.
    ///
    /// # Errors
    /// [`GpuPresentError::Gpu`] on vello render or uncaptured device
    /// errors; [`GpuPresentError::Surface`] when the window surface
    /// cannot provide a frame.
    pub fn present_scene(&mut self, scene: &Scene) -> Result<(), GpuPresentError> {
        if let Ok(mut slot) = self.error_slot.lock() {
            *slot = None;
        }
        if self.dims_dirty {
            self.queue.write_buffer(
                &self.dims_buf,
                0,
                &dims_bytes(
                    self.scene_lw,
                    self.scene_lh,
                    self.dw,
                    self.dh,
                    self.bgra,
                    self.flip_y,
                ),
            );
            self.dims_dirty = false;
        }
        let params = vello::RenderParams {
            base_color: vello::peniko::Color::TRANSPARENT,
            width: self.scene_lw,
            height: self.scene_lh,
            antialiasing_method: vello::AaConfig::Area,
        };
        self.vello
            .render_to_texture(&self.device, &self.queue, scene, &self.scene_view, &params)
            .map_err(|e| GpuPresentError::Gpu(e.to_string()))?;
        // S1: the effects pass runs post-scene, pre-upscale - the
        // same contract the upload path has.
        self.run_backdrop_blur();
        self.present_recorded_frame()
    }

    /// Debug: copy the raw scene texture to a file (u32 lw, u32 lh,
    /// u32 bytes_per_row header + RGBA8 rows padded to 256 bytes) for
    /// on-device orientation and content analysis. Blocks until the
    /// map completes. Desktop/Android only (pollster).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn debug_dump_scene(&mut self, path: &std::path::Path) {
        use std::io::Write as _;
        let (lw, lh) = (self.scene_lw, self.scene_lh);
        let bytes_per_row = (lw * 4).div_ceil(256);
        let buf_size = bytes_per_row * lh;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-scene-dump"),
            size: u64::from(buf_size),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-scene-dump-enc"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.scene_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: lw,
                height: lh,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        buf.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = tx.send(result);
        });
        let _ = self.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        if rx.recv_timeout(std::time::Duration::from_secs(30)).is_err() {
            return;
        }
        if let Ok(data) = buf.get_mapped_range(..)
            && let Ok(mut f) = std::fs::File::create(path)
        {
            let _ = f.write_all(&lw.to_le_bytes());
            let _ = f.write_all(&lh.to_le_bytes());
            let _ = f.write_all(&bytes_per_row.to_le_bytes());
            let _ = f.write_all(&data);
        }
        buf.unmap();
    }

    /// GP-5: run the pending backdrop blur (two separable passes
    /// over the region; pass-through outside). Ping-pong preserves
    /// untouched texels via the shader's pass-through, so no seeding
    /// copies needed. Called after the scene texture is populated
    /// (upload or scene path), before the upscale pass reads
    /// `self.bind` (which points at the blurred ping-pong when a
    /// blur is active).
    fn run_backdrop_blur(&mut self) {
        let Some(blur) = self.blur.as_ref() else {
            return;
        };
        let (rx, ry, rw, rh) = blur.region;
        let rx0 = (rx.max(0.0).floor() as u32).min(self.scene_lw);
        let ry0 = (ry.max(0.0).floor() as u32).min(self.scene_lh);
        let rx1 = ((rx + rw).ceil() as u32).clamp(rx0, self.scene_lw);
        let ry1 = ((ry + rh).ceil() as u32).clamp(ry0, self.scene_lh);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-blur"),
            });
        // Horizontal pass.
        self.queue.write_buffer(
            &blur.region_buf,
            0,
            &blur_region_bytes(
                [
                    self.scene_lw,
                    self.scene_lh,
                    rx0,
                    ry0,
                    rx1,
                    ry1,
                    blur.radius,
                ],
                blur.tint,
                true,
            ),
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fresco-gpu-blur-h"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &blur.pp_a_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            pass.set_pipeline(&blur.pipeline);
            pass.set_bind_group(0, &blur.bind_h, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        // Vertical pass.
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-blur-v"),
            });
        self.queue.write_buffer(
            &blur.region_buf,
            0,
            &blur_region_bytes(
                [
                    self.scene_lw,
                    self.scene_lh,
                    rx0,
                    ry0,
                    rx1,
                    ry1,
                    blur.radius,
                ],
                blur.tint,
                false,
            ),
        );
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fresco-gpu-blur-v"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &blur.pp_b_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            pass.set_pipeline(&blur.pipeline);
            pass.set_bind_group(0, &blur.bind_v, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
    }

    /// ADR-0007 L1: partial uploads. The caller paints the full
    /// frame (the paint still covers everything) and names the
    /// regions that changed; only those regions upload to the scene
    /// texture - the rest of the texture retains the previous
    /// frame's bytes. The upscale and present are the full-frame
    /// path unchanged, and the GP-5 effects pass re-runs over the
    /// updated texture.
    ///
    /// Regions are `(x, y, w, h)` in logical pixels, clamped to the
    /// scene; empty regions are skipped. The texture persists
    /// between presents, so regions not uploaded keep the previous
    /// content: damage plans must be complete (every changed region
    /// named) or the frame renders stale - damage is an
    /// optimization, never a visible change, when the plan is
    /// complete.
    ///
    /// # Errors
    /// Same as [`Self::present`].
    pub fn present_with_damage(
        &mut self,
        scene_rgba: &[u8],
        damage: &[(u32, u32, u32, u32)],
    ) -> Result<(), GpuPresentError> {
        if let Ok(mut slot) = self.error_slot.lock() {
            *slot = None;
        }
        if self.dims_dirty {
            self.queue.write_buffer(
                &self.dims_buf,
                0,
                &dims_bytes(
                    self.scene_lw,
                    self.scene_lh,
                    self.dw,
                    self.dh,
                    self.bgra,
                    self.flip_y,
                ),
            );
            self.dims_dirty = false;
        }
        let stride = self.scene_lw * 4;
        for &(rx, ry, rw, rh) in damage {
            let x0 = rx.min(self.scene_lw.saturating_sub(1));
            let y0 = ry.min(self.scene_lh.saturating_sub(1));
            let w = rw.min(self.scene_lw - x0);
            let h = rh.min(self.scene_lh - y0);
            if w == 0 || h == 0 {
                continue;
            }
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.scene_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d { x: x0, y: y0, z: 0 },
                    aspect: wgpu::TextureAspect::All,
                },
                scene_rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: u64::from(y0) * u64::from(stride) + u64::from(x0 * 4),
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(self.scene_lh),
                },
                wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
            );
        }
        // The effects pass re-runs over the updated texture.
        self.run_backdrop_blur();
        self.present_recorded_frame()
    }

    /// The upscale-and-present half shared by `present` and
    /// `present_scene`: the scene texture is already populated.
    fn present_recorded_frame(&mut self) -> Result<(), GpuPresentError> {
        let mut frame_guard: Option<wgpu::SurfaceTexture> = None;
        let view = match self.surface.as_ref() {
            Some((surface, _config)) => {
                let frame = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(frame)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                        self.last_acquire = AcquireOutcome::Presented;
                        frame
                    }
                    wgpu::CurrentSurfaceTexture::Timeout => {
                        self.last_acquire = AcquireOutcome::Timeout;
                        return Ok(());
                    }
                    wgpu::CurrentSurfaceTexture::Occluded => {
                        self.last_acquire = AcquireOutcome::Occluded;
                        return Ok(());
                    }
                    other => {
                        return Err(GpuPresentError::Surface(format!(
                            "frame unavailable: {other:?}"
                        )));
                    }
                };
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                frame_guard = Some(frame);
                view
            }
            None => {
                let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("fresco-gpu-oracle-target"),
                    size: wgpu::Extent3d {
                        width: self.dw,
                        height: self.dh,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                self.oracle_tex = Some(tex);
                view
            }
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-present"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fresco-gpu-present-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
        if let Some(frame) = frame_guard {
            self.queue.present(frame);
        }
        if let Ok(slot) = self.error_slot.lock()
            && let Some(err) = slot.as_ref()
        {
            return Err(GpuPresentError::Gpu(err.clone()));
        }
        Ok(())
    }

    /// Readback the last offscreen render (oracle only). Returns
    /// tightly packed RGBA8 rows at the configured physical size.
    ///
    /// # Errors
    /// [`GpuPresentError::Gpu`] when no offscreen render has happened
    /// or the readback fails.
    pub fn readback(&mut self) -> Result<Vec<u8>, GpuPresentError> {
        let tex = self
            .oracle_tex
            .clone()
            .ok_or_else(|| GpuPresentError::Gpu("no offscreen render yet".to_string()))?;
        let dw = self.dw;
        let dh = self.dh;
        let padded = (dw * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-oracle-readback"),
            size: u64::from(padded) * u64::from(dh),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-oracle-copy"),
            });
        encoder.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(dh),
                },
            },
            wgpu::Extent3d {
                width: dw,
                height: dh,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| GpuPresentError::Gpu(e.to_string()))?;
        receiver
            .recv_timeout(std::time::Duration::from_secs(30))
            .map_err(|e| GpuPresentError::Gpu(e.to_string()))?
            .map_err(|e| GpuPresentError::Gpu(e.to_string()))?;
        let data = buffer
            .get_mapped_range(..)
            .map_err(|e| GpuPresentError::Gpu(e.to_string()))?;
        let mut out = Vec::with_capacity((dw * dh * 4) as usize);
        for y in 0..dh {
            let start = (y * padded) as usize;
            let end = start + (dw * 4) as usize;
            if let Some(row) = data.get(start..end) {
                out.extend_from_slice(row);
            } else {
                drop(data);
                buffer.unmap();
                return Err(GpuPresentError::Gpu(
                    "readback row out of bounds".to_string(),
                ));
            }
        }
        drop(data);
        buffer.unmap();
        Ok(out)
    }
}

/// Compile the upscale pipeline for `format`.
fn make_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("fresco-gpu-present-shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("fresco-gpu-present-layout"),
        bind_group_layouts: &[Some(&make_bind_layout(device))],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("fresco-gpu-present-pipeline"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The bind group layout: uniform dims + the scene texture.
fn make_bind_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("fresco-gpu-present-bind-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    // 6 x u32 = 24: must match the WGSL Dims struct.
                    min_binding_size: wgpu::BufferSize::new(24),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

/// Bind the dims uniform + scene texture view.
fn make_bind(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    dims_buf: &wgpu::Buffer,
    scene_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("fresco-gpu-present-bind"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: dims_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(scene_view),
            },
        ],
    })
}

/// The blur uniform block: scene dims, integer region bounds
/// (exclusive rx1/ry1), kernel radius, and the pass direction flag
/// (8 × u32 = 32 bytes, little-endian).
#[must_use]
fn blur_region_bytes(dims: [u32; 7], tint: [u8; 4], horiz: bool) -> [u8; 48] {
    let mut b = [0_u8; 48];
    let [lw, lh, rx0, ry0, rx1, ry1, radius] = dims;
    let tint_u = [
        u32::from(tint[0]),
        u32::from(tint[1]),
        u32::from(tint[2]),
        u32::from(tint[3]),
    ];
    for (i, v) in [
        lw,
        lh,
        rx0,
        ry0,
        rx1,
        ry1,
        radius,
        u32::from(horiz),
        tint_u[0],
        tint_u[1],
        tint_u[2],
        tint_u[3],
    ]
    .into_iter()
    .enumerate()
    {
        let off = i * 4;
        if let Some(slot) = b.get_mut(off..off + 4) {
            slot.copy_from_slice(v.to_le_bytes().as_slice());
        }
    }
    b
}

/// The blur bind layout: region uniform + kernel taps + scene
/// texture (non-filterable; texelFetch semantics).
fn make_blur_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("fresco-gpu-blur-bind-layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(48),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(144),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

/// The separable blur pipeline over an Rgba8Unorm target.
fn make_blur_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("fresco-gpu-blur-shader"),
        source: wgpu::ShaderSource::Wgsl(BLUR_SHADER.into()),
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("fresco-gpu-blur-pipe-layout"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("fresco-gpu-blur-pipeline"),
        layout: Some(&pipe_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba8Unorm,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Bind region + kernel + source view for one blur pass.
fn make_blur_bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    region_buf: &wgpu::Buffer,
    kernel_buf: &wgpu::Buffer,
    src_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("fresco-gpu-blur-bind"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: region_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: kernel_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(src_view),
            },
        ],
    })
}
