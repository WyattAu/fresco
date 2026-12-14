//! Offscreen GPU rendering (ADR-0006 GP-2.2): wgpu device setup, a
//! [`vello::Scene`] render into a texture, buffer readback, and blit
//! into a paint-kit [`Surface`]. Every oracle in this crate is
//! probe-gated: it skips gracefully when no GPU adapter is available
//! (headless CI) and runs for real where one exists.

use paint_kit::Surface;
use vello::Scene;

/// Errors from the offscreen render path.
#[derive(Debug)]
pub enum GpuRenderError {
    /// Adapter request failed (headless CI, no vulkan/metal/gl ICD).
    NoAdapter(String),
    /// Adapter or device creation failed.
    Device(String),
    /// vello renderer creation or render failed.
    Vello(String),
    /// Buffer readback failed.
    Readback(String),
}

impl std::fmt::Display for GpuRenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter(why) => write!(f, "no GPU adapter: {why}"),
            Self::Device(why) => write!(f, "device: {why}"),
            Self::Vello(why) => write!(f, "vello: {why}"),
            Self::Readback(why) => write!(f, "readback: {why}"),
        }
    }
}

impl std::error::Error for GpuRenderError {}

/// An offscreen GPU render context: device + queue + vello renderer.
pub struct OffscreenGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: vello::Renderer,
    /// Uncaptured wgpu errors land here (the default handler panics;
    /// the oracles treat a device error as a skip, not a parity
    /// verdict).
    error_slot: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

impl OffscreenGpu {
    /// Request an adapter and create the device, queue, and vello
    /// renderer. Adapters are tried high-performance first, then
    /// low-power, then the forced software fallback — a host whose
    /// hardware driver fails device creation (observed: NVIDIA +
    /// wgpu 30 "Not enough memory left") still renders through
    /// llvmpipe, keeping the oracles verifiable on real hosts.
    ///
    /// # Errors
    /// Returns [`GpuRenderError::NoAdapter`] when no adapter yields a
    /// device, [`GpuRenderError::Device`] or
    /// [`GpuRenderError::Vello`] when creation fails otherwise.
    pub fn new() -> Result<Self, GpuRenderError> {
        // wgpu 30 has no InstanceDescriptor::default(); construct
        // explicitly, mirroring vello 0.12's util.rs.
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            display: None,
            backends: wgpu::Backends::from_env().unwrap_or_default(),
            flags: wgpu::InstanceFlags::from_build_config().with_env(),
            memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
        });
        let mut last_err = String::new();
        let mut device = None;
        for (power, fallback) in [
            (wgpu::PowerPreference::HighPerformance, false),
            (wgpu::PowerPreference::LowPower, false),
            (wgpu::PowerPreference::LowPower, true),
        ] {
            let adapter =
                match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: power,
                    compatible_surface: None,
                    force_fallback_adapter: fallback,
                    // wgpu 30 field: opt into adapter limit buckets explicitly.
                    apply_limit_buckets: false,
                })) {
                    Ok(a) => a,
                    Err(e) => {
                        last_err = e.to_string();
                        continue;
                    }
                };
            match pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())) {
                Ok(pair) => {
                    device = Some(pair);
                    break;
                }
                Err(e) => last_err = e.to_string(),
            }
        }
        let (device, queue) = device.ok_or_else(|| GpuRenderError::NoAdapter(last_err.clone()))?;
        let error_slot = std::sync::Arc::new(std::sync::Mutex::new(None));
        let slot_for_handler = std::sync::Arc::clone(&error_slot);
        device.on_uncaptured_error(std::sync::Arc::new(move |e| {
            if let Ok(mut slot) = slot_for_handler.lock() {
                *slot = Some(format!("{e:?}"));
            }
        }));
        let renderer = vello::Renderer::new(
            &device,
            vello::RendererOptions {
                use_cpu: false,
                antialiasing_support: vello::AaSupport::all(),
                num_init_threads: None,
                pipeline_cache: None,
            },
        )
        .map_err(|e| GpuRenderError::Vello(e.to_string()))?;
        Ok(Self {
            device,
            queue,
            renderer,
            error_slot,
        })
    }

    /// Render a vello scene into a paint-kit [`Surface`] (RGBA8 blit
    /// from the GPU readback buffer). `base_color` fills the target
    /// before the scene renders; the corpus oracles use a transparent
    /// base with an explicit opaque background rect as the first op,
    /// so both paths composite identically.
    ///
    /// # Errors
    /// Returns [`GpuRenderError`] on texture creation, render, or
    /// readback failure.
    pub fn render_to_surface(
        &mut self,
        scene: &Scene,
        surface: &mut Surface,
        base_color: vello::peniko::Color,
        antialiasing: vello::AaConfig,
    ) -> Result<(), GpuRenderError> {
        if let Ok(mut slot) = self.error_slot.lock() {
            *slot = None;
        }
        let rect = surface.rect();
        let width = (rect.x1 as u32).max(1);
        let height = (rect.y1 as u32).max(1);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("fresco-gpu-offscreen"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::COPY_SRC
                // vello rasterizes through compute into a storage
                // texture; the target view must admit STORAGE_BINDING.
                | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let params = vello::RenderParams {
            base_color,
            width,
            height,
            antialiasing_method: antialiasing,
        };
        self.renderer
            .render_to_texture(&self.device, &self.queue, scene, &view, &params)
            .map_err(|e| GpuRenderError::Vello(e.to_string()))?;

        // Readback: rows are padded to COPY_BYTES_PER_ROW_ALIGNMENT.
        let bytes_per_pixel = 4_u32;
        let padded = (width * bytes_per_pixel).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-readback"),
            });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let (sender, receiver) = std::sync::mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = sender.send(result);
        });
        // wgpu 30: poll takes PollType and returns Result; a device
        // error here is fatal, surface it instead of hanging on recv.
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| GpuRenderError::Readback(e.to_string()))?;
        // Bounded wait: a lost map callback fails the oracle instead
        // of hanging the test runner.
        receiver
            .recv_timeout(std::time::Duration::from_secs(30))
            .map_err(|e| GpuRenderError::Readback(e.to_string()))?
            .map_err(|e| GpuRenderError::Readback(e.to_string()))?;

        // Blit: padded GPU rows → packed Surface rows (both RGBA8).
        let stride = width as usize * 4;
        let data = buffer
            .get_mapped_range(..)
            .map_err(|e| GpuRenderError::Readback(e.to_string()))?;
        let dst = surface.data_mut();
        for y in 0..height as usize {
            let src_row = y * padded as usize;
            let dst_row = y * stride;
            let (Some(src), Some(slot)) = (
                data.get(src_row..src_row + stride),
                dst.get_mut(dst_row..dst_row + stride),
            ) else {
                return Err(GpuRenderError::Readback(
                    "blit range out of bounds".to_string(),
                ));
            };
            slot.copy_from_slice(src);
        }
        drop(data);
        buffer.unmap();
        if let Ok(slot) = self.error_slot.lock()
            && let Some(err) = slot.as_ref()
        {
            return Err(GpuRenderError::Device(err.clone()));
        }
        Ok(())
    }

    /// Render with the fleet-dash scene-path convention: the
    /// workshop background color under Area AA.
    ///
    /// # Errors
    /// Returns [`GpuRenderError`] on texture creation, render, or
    /// readback failure.
    pub fn render_to_surface_default(
        &mut self,
        scene: &Scene,
        surface: &mut Surface,
        bg: [u8; 4],
    ) -> Result<(), GpuRenderError> {
        self.render_to_surface(
            scene,
            surface,
            vello::peniko::Color::from_rgba8(bg[0], bg[1], bg[2], bg[3]),
            vello::AaConfig::Area,
        )
    }
}

/// Whether the host can create a GPU device (probe-gates the
/// device-dependent parity oracle on headless CI). Tries the same
/// adapter ladder as [`OffscreenGpu::new`]: an adapter alone is not
/// enough — some hosts expose adapters whose device creation fails.
#[must_use]
pub fn gpu_adapter_available() -> bool {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        display: None,
        backends: wgpu::Backends::from_env().unwrap_or_default(),
        flags: wgpu::InstanceFlags::from_build_config().with_env(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
    });
    for (power, fallback) in [
        (wgpu::PowerPreference::HighPerformance, false),
        (wgpu::PowerPreference::LowPower, false),
        (wgpu::PowerPreference::LowPower, true),
    ] {
        let device = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: power,
            compatible_surface: None,
            force_fallback_adapter: fallback,
            apply_limit_buckets: false,
        });
        let Ok(adapter) = pollster::block_on(device) else {
            continue;
        };
        if pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).is_ok() {
            return true;
        }
    }
    false
}
