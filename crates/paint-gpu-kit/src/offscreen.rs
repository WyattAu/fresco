//! Offscreen GPU rendering: wgpu device setup, vello scene render
//! into a texture, buffer readback, and blit into a paint-kit
//! Surface (GP-2.2). Probe-gated: every oracle skips gracefully
//! when no GPU adapter is available.

use paint_kit::{Painter, Surface};
use vello::Scene;

/// Errors from the offscreen render path.
#[derive(Debug)]
pub enum GpuRenderError {
    /// No GPU adapter (headless CI, no vulkan/metal/gl).
    NoAdapter,
    /// wgpu operation failed.
    Wgpu(String),
    /// vello render failed.
    Vello(String),
    /// Buffer readback failed.
    Readback(String),
}

impl std::fmt::Display for GpuRenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoAdapter => write!(f, "no GPU adapter"),
            Self::Wgpu(why) => write!(f, "wgpu: {why}"),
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
}

impl OffscreenGpu {
    /// Request an adapter and create the device/queue/renderer.
    ///
    /// # Errors
    /// [`GpuRenderError::NoAdapter`] when no adapter is available.
    pub fn new() -> Result<Self, GpuRenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or(GpuRenderError::NoAdapter)?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor::default(),
            None,
        ))
        .map_err(|e| GpuRenderError::Wgpu(e.to_string()))?;
        let renderer = vello::Renderer::new()
            .map_err(|e| GpuRenderError::Vello(e.to_string()))?;
        Ok(Self {
            device,
            queue,
            renderer,
        })
    }

    /// Render a vello scene into a paint-kit Surface (RGBA8 blit
    /// from the GPU readback buffer).
    ///
    /// # Errors
    /// [`GpuRenderError`] on texture creation, render, or readback
    /// failure.
    pub fn render_to_surface(
        &mut self,
        scene: &Scene,
        surface: &mut Surface,
        base_color: vello::peniko::Color,
        antialiasing: vello::AaConfig,
    ) -> Result<(), GpuRenderError> {
        let width = surface.width().max(1) as u32;
        let height = surface.height().max(1) as u32;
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
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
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

        // Readback: copy the texture into a buffer and map it.
        let bytes_per_pixel = 4_u32;
        let padded = (width * bytes_per_pixel).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("fresco-gpu-readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("fresco-gpu-readback-encoder"),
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
        buffer.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device.poll(wgpu::Maintain::Wait);
        receiver
            .recv()
            .map_err(|e| GpuRenderError::Readback(e.to_string()))?
            .map_err(|e| GpuRenderError::Readback(e.to_string()))?;

        // Blit: RGBA8 device bytes → Surface RGBA8 (premultiplied).
        let data = buffer.get_mapped_range(..);
        for y in 0..(height as usize) {
            for x in 0..(width as usize) {
                let src = y * padded as usize + x * 4;
                let dst = y * surface.stride() + x * 4;
                if src + 4 > data.len() || dst + 4 > surface.data().len() {
                    continue;
                }
                let q = surface.data_mut();
                let (Some(slot), Some(chunk)) =
                    (q.get_mut(dst..dst + 4), data.get(src..src + 4))
                else {
                    continue;
                };
                slot.copy_from_slice(chunk);
            }
        }
        drop(data);
        buffer.unmap();
        Ok(())
    }
}
