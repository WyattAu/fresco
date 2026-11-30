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

/// The WGSL program: fullscreen triangle, integer NN texel fetch.
const SHADER: &str = r#"
struct Dims {
    lw: u32,
    lh: u32,
    dw: u32,
    dh: u32,
    bgra: u32,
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
    let sy = u32(floor(f32(dy) * f32(dims.lh) / f32(dims.dh)));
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
/// window-kit sits below paint-gpu-kit in the layering).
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

/// The uniform block: logical + physical dims and the channel-order
/// flag (5 × u32 = 20 bytes, little-endian).
#[must_use]
pub fn dims_bytes(lw: u32, lh: u32, dw: u32, dh: u32, bgra: bool) -> [u8; 20] {
    let mut b = [0_u8; 20];
    for (i, v) in [lw, lh, dw, dh, u32::from(bgra)].into_iter().enumerate() {
        let off = i * 4;
        if let Some(slot) = b.get_mut(off..off + 4) {
            slot.copy_from_slice(v.to_le_bytes().as_slice());
        }
    }
    b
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
    dims_dirty: bool,
    /// Configured window surface; `None` in offscreen oracle mode.
    surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>,
    /// Last offscreen render target (oracle readback source).
    oracle_tex: Option<wgpu::Texture>,
    /// Uncaptured errors land here instead of panicking.
    error_slot: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

impl GpuPresent {
    fn from_parts(
        surface: Option<(wgpu::Surface<'static>, wgpu::SurfaceConfiguration)>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        error_slot: std::sync::Arc<std::sync::Mutex<Option<String>>>,
        format: wgpu::TextureFormat,
        bgra: bool,
    ) -> Self {
        let pipeline = make_pipeline(&device, format);
        let dims_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-dims"),
            size: 20,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&dims_buf, 0, &dims_bytes(1, 1, 1, 1, bgra));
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
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let scene_view = scene_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = make_bind(&device, &pipeline, &dims_buf, &scene_view);
        Self {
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
            dims_dirty: false,
            surface,
            oracle_tex: None,
            error_slot,
        }
    }

    /// Build a presenter targeting `window` (wgpu stores the Arc and
    /// keeps the window alive with the surface).
    ///
    /// # Errors
    /// [`GpuPresentError::NoDevice`] when no adapter yields a device;
    /// [`GpuPresentError::Surface`] when the window surface cannot be
    /// created or configured.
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
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);
        Ok(Self::from_parts(
            Some((surface, config)),
            device,
            queue,
            error_slot,
            format,
            bgra,
        ))
    }

    /// Offscreen presenter for the parity oracle: same pipeline, no
    /// window surface.
    ///
    /// # Errors
    /// [`GpuPresentError::NoDevice`] when no adapter yields a device.
    pub fn offscreen() -> Result<Self, GpuPresentError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: None,
            backends: wgpu::Backends::from_env().unwrap_or_default(),
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        });
        let (_adapter, device, queue, error_slot) = setup_device(&instance)?;
        Ok(Self::from_parts(
            None,
            device,
            queue,
            error_slot,
            wgpu::TextureFormat::Rgba8Unorm,
            false,
        ))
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
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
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
                &dims_bytes(self.scene_lw, self.scene_lh, self.dw, self.dh, self.bgra),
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
        let mut frame_guard: Option<wgpu::SurfaceTexture> = None;
        let view = match self.surface.as_ref() {
            Some((surface, _config)) => {
                let frame = match surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(frame)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
                    // Transient (timeout / occluded): skip this frame
                    // and keep the path alive, per the wgpu-30
                    // guidance ("skip the current frame and try
                    // again later").
                    wgpu::CurrentSurfaceTexture::Timeout
                    | wgpu::CurrentSurfaceTexture::Occluded => return Ok(()),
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
        // Dropping the SurfaceTexture presents it (wgpu 30 model);
        // hold it until after submit.
        drop(frame_guard);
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
                    min_binding_size: wgpu::BufferSize::new(20),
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
