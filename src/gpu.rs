use std::iter;
use std::sync::Arc;

use wgpu::{
    Color, CommandEncoderDescriptor, CurrentSurfaceTexture, Device, DeviceDescriptor, Instance,
    LoadOp, Operations, Queue, RenderPassColorAttachment, RenderPassDescriptor,
    RequestAdapterOptions, StoreOp, Surface, SurfaceConfiguration, TextureFormat,
    TextureViewDescriptor,
};
use winit::window::Window;

pub(crate) struct Gpu {
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
}

impl Gpu {
    pub(crate) async fn new(window: Arc<Window>) -> Gpu {
        let instance = Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .expect("*GASP*. failed to create the surface");
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .expect("Oh my, there's not suitable GPU adapter!");
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .expect("I failed to open the GPU device! I FAAAILED *sobs*");

        let size = window.inner_size();
        let capabilities = surface.get_capabilities(&adapter);
        let mut config = surface
            .get_default_config(&adapter, size.width, size.height)
            .expect("surface isn't supported by this adapter! What a shame!");

        // Prefer a non-sRGB format. We don't like sRGB here.
        if let Some(format) = [TextureFormat::Bgra8Unorm, TextureFormat::Rgba8Unorm]
            .iter()
            .find(|format| capabilities.formats.contains(format))
        {
            config.format = *format;
        }
        surface.configure(&device, &config);

        Gpu {
            surface,
            device,
            queue,
            config,
        }
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    /// Fills the window with this color
    pub(crate) fn clear(&self, color: Color) {
        let surface_texture = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture) => texture,
            _ => return,
        };
        let view = surface_texture
            .texture
            .create_view(&TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());

        {
            let _pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(color),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });
            // * //
        }

        self.queue.submit(iter::once(encoder.finish()));
        self.queue.present(surface_texture);
    }
}
