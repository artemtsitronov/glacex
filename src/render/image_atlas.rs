use std::collections::HashMap;
use std::path::PathBuf;

use image::error::{LimitError, LimitErrorKind};
use image::{ImageError, ImageReader, RgbaImage};
use wgpu::{Device, Queue};

use super::path_sdf_atlas::ShelfPacker;
use crate::style::ImageHandle;

const MAX_SIZE: u32 = 4096;
const PADDING: u32 = 1;

/// One big texture that all loaded images are packed into.
pub(super) struct ImageAtlas {
    texture: wgpu::Texture,
    pub(super) texture_view: wgpu::TextureView,
    pub(super) sampler: wgpu::Sampler,
    size: u32,
    packer: ShelfPacker,
    cache: HashMap<PathBuf, ImageHandle>,
}

impl ImageAtlas {
    pub(super) fn new(device: &Device) -> Self {
        let size = MAX_SIZE.min(device.limits().max_texture_dimension_2d);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("image atlas"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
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

        ImageAtlas {
            texture,
            texture_view,
            sampler,
            size,
            packer: ShelfPacker::with_size(size),
            cache: HashMap::new(),
        }
    }

    /// Loads an image file into the atlas, or returns the handle from the last time.
    pub(super) fn load(&mut self, queue: &Queue, path: &str) -> Result<ImageHandle, ImageError> {
        let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.into());
        if let Some(handle) = self.cache.get(&key) {
            return Ok(*handle);
        }

        let rgba = ImageReader::open(path)?.decode()?.into_rgba8();
        let handle = self.insert(queue, rgba)?;
        self.cache.insert(key, handle);
        Ok(handle)
    }

    fn insert(&mut self, queue: &Queue, rgba: RgbaImage) -> Result<ImageHandle, ImageError> {
        let (width, height) = rgba.dimensions();
        let max_side = self.size - PADDING * 2;
        let rgba = if width > max_side || height > max_side {
            let scale = max_side as f32 / width.max(height) as f32;
            let new_width = ((width as f32 * scale) as u32).clamp(1, max_side);
            let new_height = ((height as f32 * scale) as u32).clamp(1, max_side);
            image::imageops::resize(
                &rgba,
                new_width,
                new_height,
                image::imageops::FilterType::Triangle,
            )
        } else {
            rgba
        };
        let (width, height) = rgba.dimensions();

        let (x, y) = self
            .packer
            .alloc(width + PADDING * 2, height + PADDING * 2)
            .ok_or_else(|| {
                ImageError::Limits(LimitError::from_kind(LimitErrorKind::InsufficientMemory))
            })?;
        let x = x + PADDING;
        let y = y + PADDING;

        self.write_region(queue, x, y, width, height, rgba.as_raw());

        // half a texel inward so linear filtering never bleeds in the neighbour image
        let size = self.size as f32;
        Ok(ImageHandle {
            atlas_uv: [
                (x as f32 + 0.5) / size,
                (y as f32 + 0.5) / size,
                ((x + width) as f32 - 0.5) / size,
                ((y + height) as f32 - 0.5) / size,
            ],
            width,
            height,
        })
    }

    fn write_region(&self, queue: &Queue, x: u32, y: u32, width: u32, height: u32, rgba: &[u8]) {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
}
