use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use kurbo::{BezPath, PathEl, Shape as KurboShape};
use wgpu::util::{BufferInitDescriptor, DeviceExt};
use wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingType, BlendState, Buffer, BufferBindingType, BufferUsages,
    ColorTargetState, ColorWrites, Device, FragmentState, MultisampleState,
    PipelineCompilationOptions, PipelineLayoutDescriptor, PrimitiveState, Queue, RenderPass,
    RenderPipeline, RenderPipelineDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages,
    TextureFormat, VertexState,
};

use super::gradient_atlas::GradientAtlas;
use super::image_atlas::ImageAtlas;
use super::path_sdf_atlas::PathSdfAtlas;
use super::shapes::{QUAD_VERTICES, QuadVertex, ShapeInstance};
use super::tessellate::{FLATTEN_TOLERANCE, flatten_polyline};
use crate::geometry::{MeasurablePath, Shape};
use crate::style::{Border, Color, Fill, GradientHandle, GradientKind, ImageHandle};

fn hash_bezpath(path: &BezPath) -> u64 {
    let mut hasher = DefaultHasher::new();
    for el in path.elements() {
        match el {
            PathEl::MoveTo(point) | PathEl::LineTo(point) => {
                point.x.to_bits().hash(&mut hasher);
                point.y.to_bits().hash(&mut hasher);
            }
            PathEl::QuadTo(p1, p2) => {
                p1.x.to_bits().hash(&mut hasher);
                p1.y.to_bits().hash(&mut hasher);
                p2.x.to_bits().hash(&mut hasher);
                p2.y.to_bits().hash(&mut hasher);
            }
            PathEl::CurveTo(p1, p2, p3) => {
                p1.x.to_bits().hash(&mut hasher);
                p1.y.to_bits().hash(&mut hasher);
                p2.x.to_bits().hash(&mut hasher);
                p2.y.to_bits().hash(&mut hasher);
                p3.x.to_bits().hash(&mut hasher);
                p3.y.to_bits().hash(&mut hasher);
            }
            PathEl::ClosePath => {}
        }
    }
    hasher.finish()
}

fn hash_open_path(path: &BezPath, thickness: f32) -> u64 {
    let mut hasher = DefaultHasher::new();
    hash_bezpath(path).hash(&mut hasher);
    thickness.to_bits().hash(&mut hasher);
    hasher.finish()
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct WindowSize {
    width: f32,
    height: f32,
    scale: f32,
    _pad: f32,
}

/// A clip rect (logical px) and the instance to draw inside it.
type PendingShape = ([f32; 4], ShapeInstance);

/// Layout for one texture + one sampler, both used by the fragment shader.
fn texture_layout(device: &Device, label: &str) -> BindGroupLayout {
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
            BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                count: None,
                ty: BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            },
            BindGroupLayoutEntry {
                binding: 1,
                visibility: ShaderStages::FRAGMENT,
                count: None,
                ty: BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            },
        ],
    })
}

fn texture_group(
    device: &Device,
    label: &str,
    layout: &BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> BindGroup {
    device.create_bind_group(&BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            },
            BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// Draws rects, ellipses, paths, gradients and images as instanced quads.
pub(super) struct ShapePass {
    render_pipeline: RenderPipeline,

    window_size_buffer: Buffer,
    bind_group: BindGroup,

    quad_vertex_buffer: Buffer,
    shape_instance_buffer: Buffer,
    shape_instance_capacity: usize,
    pending_shapes: Vec<PendingShape>,
    pending_overlay_shapes: Vec<PendingShape>,

    gradient_atlas: GradientAtlas,
    gradient_bind_group: BindGroup,

    path_sdf_atlas: PathSdfAtlas,
    path_sdf_bind_group: BindGroup,

    image_atlas: ImageAtlas,
    image_bind_group: BindGroup,
}

impl ShapePass {
    pub(super) fn new(
        device: &Device,
        format: TextureFormat,
        logical_size: [f32; 2],
        scale: f32,
    ) -> ShapePass {
        let window_size_buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&[WindowSize {
                width: logical_size[0],
                height: logical_size[1],
                scale,
                _pad: 0.0,
            }]),
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        });

        let bind_group_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::VERTEX_FRAGMENT,
                count: None,
                ty: BindingType::Buffer {
                    ty: BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            }],
        });
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &bind_group_layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: window_size_buffer.as_entire_binding(),
            }],
        });

        let gradient_atlas = GradientAtlas::new(device);
        let gradient_layout = texture_layout(device, "gradient atlas bind group layout");
        let gradient_bind_group = texture_group(
            device,
            "gradient atlas bind group",
            &gradient_layout,
            &gradient_atlas.texture_view,
            &gradient_atlas.sampler,
        );

        let image_atlas = ImageAtlas::new(device);
        let image_layout = texture_layout(device, "image atlas bind group layout");
        let image_bind_group = texture_group(
            device,
            "image atlas bind group",
            &image_layout,
            &image_atlas.texture_view,
            &image_atlas.sampler,
        );

        let path_sdf_atlas = PathSdfAtlas::new(device);
        let path_sdf_layout = texture_layout(device, "path sdf atlas bind group layout");
        let path_sdf_bind_group = texture_group(
            device,
            "path sdf atlas bind group",
            &path_sdf_layout,
            path_sdf_atlas.texture_view(),
            path_sdf_atlas.sampler(),
        );

        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[
                Some(&bind_group_layout),
                Some(&gradient_layout),
                Some(&image_layout),
                Some(&path_sdf_layout),
            ],
            immediate_size: 0,
        });

        let shader_module = device.create_shader_module(ShaderModuleDescriptor {
            label: None,
            source: ShaderSource::Wgsl(Cow::Borrowed(include_str!("shader.wgsl"))),
        });

        let render_pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader_module,
                entry_point: Some("vs_main"),
                buffers: &[Some(QuadVertex::LAYOUT), Some(ShapeInstance::LAYOUT)],
                compilation_options: PipelineCompilationOptions::default(),
            },
            fragment: Some(FragmentState {
                module: &shader_module,
                entry_point: Some("fs_main"),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
                compilation_options: PipelineCompilationOptions::default(),
            }),
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let quad_vertex_buffer = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&QUAD_VERTICES),
            usage: BufferUsages::VERTEX,
        });

        let shape_instance_capacity: usize = 16;
        let shape_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (shape_instance_capacity * std::mem::size_of::<ShapeInstance>()) as u64,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        ShapePass {
            render_pipeline,
            window_size_buffer,
            bind_group,
            quad_vertex_buffer,
            shape_instance_buffer,
            shape_instance_capacity,
            pending_shapes: Vec::new(),
            pending_overlay_shapes: Vec::new(),
            gradient_atlas,
            gradient_bind_group,
            path_sdf_atlas,
            path_sdf_bind_group,
            image_atlas,
            image_bind_group,
        }
    }

    pub(super) fn write_window_uniform(
        &self,
        queue: &Queue,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) {
        queue.write_buffer(
            &self.window_size_buffer,
            0,
            bytemuck::cast_slice(&[WindowSize {
                width: width_px as f32 / scale,
                height: height_px as f32 / scale,
                scale,
                _pad: 0.0,
            }]),
        );
    }

    #[expect(dead_code, reason = "image fills cannot be loaded by apps yet")]
    pub(super) fn load_image(
        &mut self,
        queue: &Queue,
        path: &str,
    ) -> Result<ImageHandle, image::ImageError> {
        self.image_atlas.load(queue, path)
    }

    pub(super) fn begin_frame(&mut self) {
        self.pending_shapes.clear();
        self.pending_overlay_shapes.clear();
    }

    pub(super) fn push(&mut self, clip: [f32; 4], instance: ShapeInstance) {
        self.pending_shapes.push((clip, instance));
    }

    pub(super) fn push_overlay(&mut self, clip: [f32; 4], instance: ShapeInstance) {
        self.pending_overlay_shapes.push((clip, instance));
    }

    /// Turns a shape into the instance the shader draws, baking atlases as needed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_shape(
        &mut self,
        queue: &Queue,
        scale: f32,
        shape: Shape,
        border: Border,
        blur_radius: f32,
        sharp: f32,
        rotation: f32,
        reveal: f32,
    ) -> ShapeInstance {
        let border_width = if border.width > 0.0 {
            (border.width * scale).round().max(1.0) / scale
        } else {
            0.0
        };

        let path_sdf_handle = match &shape.path {
            MeasurablePath::Free(bez_path) => {
                let key = hash_bezpath(bez_path);
                Some(self.path_sdf_atlas.bake_cached(queue, bez_path, key, scale))
            }
            MeasurablePath::Open {
                centerline,
                thickness,
            } => {
                let polyline = flatten_polyline(centerline, FLATTEN_TOLERANCE);
                let key = hash_open_path(centerline, *thickness);
                let tight = KurboShape::bounding_box(centerline);
                let margin = *thickness as f64 * 0.5 + 24.0;
                let bounds = tight.inset(margin);
                Some(
                    self.path_sdf_atlas
                        .bake_open_cached(queue, &polyline, *thickness, bounds, key, scale),
                )
            }
            _ => None,
        };
        let (shape_kind, position, size, corner_radius, extra_rotation) = match &shape.path {
            MeasurablePath::Rect(rounded_rect) => {
                let rect = rounded_rect.rect();
                let radii = rounded_rect.radii();
                (
                    0.0,
                    [rect.x0 as f32, rect.y0 as f32],
                    [(rect.x1 - rect.x0) as f32, (rect.y1 - rect.y0) as f32],
                    [
                        radii.top_left as f32,
                        radii.top_right as f32,
                        radii.bottom_right as f32,
                        radii.bottom_left as f32,
                    ],
                    0.0,
                )
            }
            MeasurablePath::Ellipse(ellipse) => {
                let (radii, ellipse_rotation) = ellipse.radii_and_rotation();
                let center = ellipse.center();
                (
                    1.0,
                    [(center.x - radii.x) as f32, (center.y - radii.y) as f32],
                    [(radii.x * 2.0) as f32, (radii.y * 2.0) as f32],
                    [0.0; 4],
                    ellipse_rotation as f32,
                )
            }
            MeasurablePath::Free(_) | MeasurablePath::Open { .. } => {
                let handle = path_sdf_handle.unwrap();
                (2.0, handle.origin, handle.size, [0.0; 4], 0.0)
            }
        };
        let rotation = rotation + extra_rotation;

        let (fill_kind, color, gradient_angle, gradient_center, gradient_row, image_uv) =
            match shape.fill {
                Fill::Solid(color) => (0.0, color, 0.0, [0.0, 0.0], 0.0, [0.0; 4]),
                Fill::Gradient(gradient) => {
                    let handle = self.gradient_atlas.bake_cached(queue, &gradient);
                    let row = match handle {
                        GradientHandle::Ramp { row } => row as f32,
                        GradientHandle::Mesh { .. } => 0.0,
                    };
                    let (kind, param0, center) = gradient_parameters(&gradient.kind);
                    (kind, Color::TRANSPARENT, param0, center, row, [0.0; 4])
                }
                Fill::Image(handle) => {
                    (5.0, Color::TRANSPARENT, 0.0, [0.0; 2], 0.0, handle.atlas_uv)
                }
            };

        ShapeInstance {
            position,
            size,
            color,
            corner_radius,
            border_color: border.color,
            render_params: [border_width, blur_radius, sharp, fill_kind],
            shape_params: [shape_kind, gradient_angle, gradient_row, rotation],
            gradient_center,
            image_uv,
            sdf_uv: path_sdf_handle.map(|h| h.uv_rect).unwrap_or([0.0; 4]),
            path_params: [
                reveal,
                path_sdf_handle
                    .map(|h| h.total_length)
                    .unwrap_or(1_000_000.0),
                0.0,
                0.0,
            ],
        }
    }

    /// Uploads this frame's instances. Call before the render pass starts.
    pub(super) fn upload(&mut self, device: &Device, queue: &Queue) {
        let total = self.pending_shapes.len() + self.pending_overlay_shapes.len();
        if total > self.shape_instance_capacity {
            self.shape_instance_capacity = total * 2;
            let placeholder = ShapeInstance {
                position: [0.0; 2],
                size: [0.0; 2],
                color: Color::TRANSPARENT,
                corner_radius: [8.0; 4],
                border_color: Color::TRANSPARENT,
                render_params: [5.0, 5.0, 0.0, 0.0],
                shape_params: [0.0; 4],
                gradient_center: [0.0; 2],
                image_uv: [0.0; 4],
                sdf_uv: [0.0; 4],
                path_params: [1.0, 0.0, 0.0, 0.0],
            };
            self.shape_instance_buffer = device.create_buffer_init(&BufferInitDescriptor {
                label: None,
                contents: bytemuck::cast_slice(&vec![placeholder; self.shape_instance_capacity]),
                usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            });
        }

        let mut instances: Vec<ShapeInstance> =
            self.pending_shapes.iter().map(|(_, r)| *r).collect();
        instances.extend(self.pending_overlay_shapes.iter().map(|(_, r)| *r));
        queue.write_buffer(
            &self.shape_instance_buffer,
            0,
            bytemuck::cast_slice(&instances),
        );
    }

    pub(super) fn draw(&self, pass: &mut RenderPass<'_>, scale: f32, surface: (u32, u32)) {
        self.bind(pass);
        self.draw_batches(pass, &self.pending_shapes, 0, scale, surface);
    }

    pub(super) fn draw_overlay(&self, pass: &mut RenderPass<'_>, scale: f32, surface: (u32, u32)) {
        if self.pending_overlay_shapes.is_empty() {
            return;
        }
        self.bind(pass);
        let first = self.pending_shapes.len();
        self.draw_batches(pass, &self.pending_overlay_shapes, first, scale, surface);
    }

    fn bind(&self, pass: &mut RenderPass<'_>) {
        pass.set_pipeline(&self.render_pipeline);
        pass.set_vertex_buffer(0, self.quad_vertex_buffer.slice(..));
        pass.set_vertex_buffer(1, self.shape_instance_buffer.slice(..));
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_bind_group(1, &self.gradient_bind_group, &[]);
        pass.set_bind_group(2, &self.image_bind_group, &[]);
        pass.set_bind_group(3, &self.path_sdf_bind_group, &[]);
    }

    /// Groups consecutive shapes sharing a clip rect into one draw call; paint order is unchanged.
    fn draw_batches(
        &self,
        pass: &mut RenderPass<'_>,
        shapes: &[PendingShape],
        first_instance: usize,
        scale: f32,
        (surface_w, surface_h): (u32, u32),
    ) {
        let mut start = 0;
        while start < shapes.len() {
            let clip = shapes[start].0;
            let mut end = start + 1;
            while end < shapes.len() && shapes[end].0 == clip {
                end += 1;
            }

            // clamped: wgpu panics on a scissor rect past the target or with zero size
            let x = (clip[0] * scale).max(0.0) as u32;
            let y = (clip[1] * scale).max(0.0) as u32;
            let right = ((clip[2] * scale).max(0.0) as u32).min(surface_w);
            let bottom = ((clip[3] * scale).max(0.0) as u32).min(surface_h);

            if right > x && bottom > y {
                pass.set_scissor_rect(x, y, right - x, bottom - y);
                pass.draw(
                    0..QUAD_VERTICES.len() as u32,
                    (first_instance + start) as u32..(first_instance + end) as u32,
                );
            }
            start = end;
        }
    }
}

fn gradient_parameters(kind: &GradientKind) -> (f32, f32, [f32; 2]) {
    match kind {
        GradientKind::Linear { angle } => (1.0, angle.in_radians(), [0.0, 0.0]),
        GradientKind::Radial { center, radius } => (2.0, *radius, [center.x, center.y]),
        GradientKind::Conic { center } => (3.0, 0.0, [center.x, center.y]),
        GradientKind::Mesh { .. } => (4.0, 0.0, [0.0, 0.0]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gradient_in_degrees_points_the_same_way_as_before_the_unit_change() {
        let (_, angle_for_the_shader, _) = gradient_parameters(&GradientKind::Linear {
            angle: crate::geometry::Angle::degrees(90.0),
        });
        let direction = (angle_for_the_shader.cos(), angle_for_the_shader.sin());
        let degrees_converted_by_the_old_shader = 90.0_f32.to_radians();
        let old_direction = (
            degrees_converted_by_the_old_shader.cos(),
            degrees_converted_by_the_old_shader.sin(),
        );
        assert_eq!(direction, old_direction);
    }
}
