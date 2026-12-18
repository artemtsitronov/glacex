use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use wgpu::{Device, Queue};

use crate::style::{Color, Gradient, GradientHandle, GradientStop};

const ATLAS_WIDTH: u32 = 256;
const ATLAS_ROWS: u32 = 64;

/// Bakes gradient color ramps into rows of one texture; the shader samples a row by index.
pub(super) struct GradientAtlas {
    texture: wgpu::Texture,
    pub(super) texture_view: wgpu::TextureView,
    pub(super) sampler: wgpu::Sampler,
    rows_used: u32,
    cache: HashMap<u64, GradientHandle>,
}

impl GradientAtlas {
    pub(super) fn new(device: &Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gradient ramp atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_WIDTH,
                height: ATLAS_ROWS,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        GradientAtlas {
            texture,
            texture_view,
            sampler,
            rows_used: 0,
            cache: HashMap::new(),
        }
    }

    /// Returns the cached row for this gradient, baking a new one if it's the first time.
    pub(super) fn bake_cached(&mut self, queue: &Queue, gradient: &Gradient) -> GradientHandle {
        let key = hash_gradient(gradient);
        if let Some(&handle) = self.cache.get(&key) {
            return handle;
        }
        let handle = self.bake_ramp(queue, &gradient.stops);
        self.cache.insert(key, handle);
        handle
    }

    fn bake_ramp(&mut self, queue: &Queue, stops: &[GradientStop]) -> GradientHandle {
        let row = self.rows_used % ATLAS_ROWS;
        let mut pixels = [0u8; ATLAS_WIDTH as usize * 4];

        for x in 0..ATLAS_WIDTH as usize {
            let position = x as f32 / (ATLAS_WIDTH - 1) as f32;
            let bytes = sample_stops(stops, position).to_rgba_bytes();
            pixels[x * 4..x * 4 + 4].copy_from_slice(&bytes);
        }

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y: row, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_WIDTH * 4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: ATLAS_WIDTH,
                height: 1,
                depth_or_array_layers: 1,
            },
        );

        self.rows_used += 1;
        GradientHandle::Ramp { row }
    }
}

// cpu copy of the shader's gradient mixing, used to bake the ramp texture
fn sample_stops(stops: &[GradientStop], position: f32) -> Color {
    if stops.is_empty() {
        return Color::TRANSPARENT;
    }
    if position <= stops[0].position {
        return stops[0].color;
    }
    for window in stops.windows(2) {
        let (a, b) = (window[0], window[1]);
        if position >= a.position && position <= b.position {
            let local_position = (position - a.position) / (b.position - a.position).max(0.0001);
            return a.color.lerp(b.color, local_position);
        }
    }
    stops.last().unwrap().color
}

fn hash_gradient(gradient: &Gradient) -> u64 {
    let mut hasher = DefaultHasher::new();
    for stop in &gradient.stops {
        stop.position.to_bits().hash(&mut hasher);
        stop.color.r.to_bits().hash(&mut hasher);
        stop.color.g.to_bits().hash(&mut hasher);
        stop.color.b.to_bits().hash(&mut hasher);
        stop.color.a.to_bits().hash(&mut hasher);
    }
    hasher.finish()
}
