use std::iter;
use std::sync::Arc;

use glyphon::FontSystem;
use wgpu::{
    CommandEncoderDescriptor, CurrentSurfaceTexture, Device, DeviceDescriptor, Instance, LoadOp,
    Operations, Queue, RenderPassColorAttachment, RenderPassDescriptor, RequestAdapterOptions,
    StoreOp, Surface, SurfaceConfiguration, TextureViewDescriptor,
};
use winit::dpi::LogicalSize;
use winit::window::Window;

use super::shape_pass::ShapePass;
use super::text_layer::TextLayer;
use crate::Error;
use crate::draw_queue::{DrawElement, DrawQueue, Layer};
use crate::geometry::{Rect, Shape};
use crate::style::{Border, Color, ImageHandle};
use crate::text::{TextMeasurer, TextStyle};

/// Owns the GPU and turns one frame of draw calls into pixels.
pub(crate) struct Painter {
    surface: Surface<'static>,
    surface_config: SurfaceConfiguration,
    device: Device,
    queue: Queue,

    shapes: ShapePass,
    text: TextLayer,

    scale_factor: f32,
    background: wgpu::Color,
}

impl Painter {
    pub(crate) async fn new(window: Arc<Window>) -> Result<Painter, Error> {
        let instance = Instance::default();

        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| Error::Gpu(Box::from(e)))?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| Error::Gpu(Box::from(e)))?;
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor::default())
            .await
            .map_err(|e| Error::Gpu(Box::from(e)))?;

        let scale = window.scale_factor();
        let physical = window.inner_size();
        let logical: LogicalSize<f32> = physical.to_logical(scale);

        let capabilities = surface.get_capabilities(&adapter);
        let mut surface_config = surface
            .get_default_config(&adapter, physical.width, physical.height)
            .ok_or_else(|| Error::Gpu(Box::from("no suitable adapter found")))?;
        // the shader writes colors as-is, so it needs a non-sRGB target
        if let Some(format) = [
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8Unorm,
        ]
        .into_iter()
        .find(|format| capabilities.formats.contains(format))
        {
            surface_config.format = format;
        }
        surface.configure(&device, &surface_config);

        let shapes = ShapePass::new(
            &device,
            surface_config.format,
            [logical.width, logical.height],
            scale as f32,
        );
        let text = TextLayer::new(&device, &queue, surface_config.format);

        Ok(Painter {
            surface,
            surface_config,
            device,
            queue,
            shapes,
            text,
            scale_factor: scale as f32,
            background: wgpu::Color::BLACK,
        })
    }

    pub(crate) fn begin_frame(&mut self) {
        self.shapes.begin_frame();
        self.text.begin_frame();
    }

    pub(crate) fn set_background(&mut self, color: Color) {
        self.background = wgpu::Color {
            r: color.r as f64,
            g: color.g as f64,
            b: color.b as f64,
            a: color.a as f64,
        };
    }

    #[expect(dead_code, reason = "image fills cannot be loaded by apps yet")]
    pub(crate) fn load_image(&mut self, path: &str) -> Result<ImageHandle, image::ImageError> {
        self.shapes.load_image(&self.queue, path)
    }

    #[expect(dead_code, reason = "custom fonts (ui.add_font) are not written yet")]
    pub(crate) fn load_font_bytes(&mut self, data: Vec<u8>) {
        self.text
            .load_font_bytes(data)
            .expect("failed to load font bytes")
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_overlay_shape(
        &mut self,
        shape: Shape,
        border: Border,
        blur_radius: f32,
        sharp: f32,
        clip: [f32; 4],
        rotation: f32,
    ) {
        let instance = self.shapes.lower_shape(
            &self.queue,
            self.scale_factor,
            shape,
            border,
            blur_radius,
            sharp,
            rotation,
            1.0,
        );
        self.shapes.push_overlay(clip, instance);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_open_shape(
        &mut self,
        shape: Shape,
        border: Border,
        blur_radius: f32,
        sharp: f32,
        clip: [f32; 4],
        rotation: f32,
        reveal: f32,
    ) {
        let instance = self.shapes.lower_shape(
            &self.queue,
            self.scale_factor,
            shape,
            border,
            blur_radius,
            sharp,
            rotation,
            reveal,
        );
        self.shapes.push(clip, instance);
    }

    pub(crate) fn draw_text(
        &mut self,
        text: &str,
        style: &TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        self.text.draw(text, style, position, bounds);
    }

    pub(crate) fn draw_overlay_text(
        &mut self,
        text: &str,
        style: &TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        self.text.draw_overlay(text, style, position, bounds);
    }

    pub(crate) fn draw(&mut self, queue: &DrawQueue) {
        for (layer, element) in queue.iter() {
            let overlay = *layer >= Layer::OVERLAY;
            match element {
                DrawElement::Shape(element) if element.path.is_empty() => {}
                DrawElement::Shape(element) => {
                    let shape = Shape {
                        path: element.path.clone(),
                        fill: element.fill.clone(),
                    };
                    let sharp = if element.sharp { 1.0 } else { 0.0 };
                    if overlay {
                        self.draw_overlay_shape(
                            shape,
                            element.border,
                            element.blur_radius,
                            sharp,
                            clip_edges(element.clip),
                            element.rotation.in_radians(),
                        );
                    } else {
                        self.draw_open_shape(
                            shape,
                            element.border,
                            element.blur_radius,
                            sharp,
                            clip_edges(element.clip),
                            element.rotation.in_radians(),
                            element.reveal,
                        );
                    }
                }
                DrawElement::Text(text) => {
                    let position = [text.position.x, text.position.y];
                    let bounds = rect_edges(text.bounds);
                    if let Some(buffer) = &text.laid_out {
                        let color = text.style.color;
                        self.text
                            .draw_laid_out(buffer.clone(), color, position, bounds, overlay);
                    } else if overlay {
                        self.draw_overlay_text(&text.text, &text.style, position, bounds);
                    } else {
                        self.draw_text(&text.text, &text.style, position, bounds);
                    }
                }
            }
        }
    }

    // presenting

    pub(crate) fn present(&mut self) {
        let surface_texture = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture) => texture,
            _ => return,
        };
        let view = surface_texture
            .texture
            .create_view(&TextureViewDescriptor::default());

        let (width, height) = (self.surface_config.width, self.surface_config.height);

        // everything that needs `&mut` happens before the pass borrows our buffers
        self.shapes.upload(&self.device, &self.queue);
        self.text
            .prepare(&self.device, &self.queue, width, height, self.scale_factor);

        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(self.background),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
                multiview_mask: None,
            });

            // shapes, then text on top of them
            self.shapes
                .draw(&mut pass, self.scale_factor, (width, height));
            // reset the scissor first, or text inherits the last shape group's clip
            pass.set_scissor_rect(0, 0, width, height);
            self.text.render(&mut pass);

            // overlays: their shapes must come before their text or the fill covers it
            self.shapes
                .draw_overlay(&mut pass, self.scale_factor, (width, height));
            pass.set_scissor_rect(0, 0, width, height);
            self.text.render_overlay(&mut pass);
        }

        self.queue.submit(iter::once(encoder.finish()));
        self.queue.present(surface_texture);
    }

    // window changes

    pub(crate) fn set_scale_factor(&mut self, scale: f64) {
        self.scale_factor = scale as f32;
        self.write_window_uniform();
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        self.surface_config.width = width;
        self.surface_config.height = height;
        self.surface.configure(&self.device, &self.surface_config);
        self.write_window_uniform();
    }

    fn write_window_uniform(&self) {
        self.shapes.write_window_uniform(
            &self.queue,
            self.surface_config.width,
            self.surface_config.height,
            self.scale_factor,
        );
    }
}

impl TextMeasurer for Painter {
    fn measure(&mut self, text: &str, style: &TextStyle) -> f32 {
        self.text.measure(text, style)
    }

    fn line_height(&self) -> f32 {
        self.text.line_height()
    }

    fn font_system(&mut self) -> &mut FontSystem {
        self.text.font_system()
    }
}

fn rect_edges(rect: Rect) -> [f32; 4] {
    [rect.x(), rect.y(), rect.right(), rect.bottom()]
}

fn clip_edges(clip: Option<Rect>) -> [f32; 4] {
    clip.map_or([0.0, 0.0, f32::MAX, f32::MAX], rect_edges)
}
