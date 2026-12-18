use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use glyphon::{
    Attrs, Cache, ColorMode, FontSystem, Metrics, Resolution, Shaping, SwashCache, TextArea,
    TextAtlas, TextBounds, TextRenderer, Viewport,
};
use wgpu::{Device, MultisampleState, Queue, RenderPass, TextureFormat};

use crate::style::Color;
use crate::text::{FontError, FontFamily, FontWeight, TextStyle};

const TEXT_CACHE_EVICTION_FRAME: u64 = 180;

macro_rules! load_font {
    ($font_system:expr, $path:literal) => {
        $font_system
            .db_mut()
            .load_font_data(include_bytes!($path).to_vec());
    };
}

pub struct CachedText {
    buffer: glyphon::Buffer,
    width: f32,
    last_used_frame: u64,
}

type Label = (u64, [f32; 2], [f32; 4], Color);

pub fn hash_text_key(
    text: &str,
    font_size: f32,
    line_height: f32,
    weight: FontWeight,
    font_family: FontFamily,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    font_size.to_bits().hash(&mut hasher);
    line_height.to_bits().hash(&mut hasher);
    weight.hash(&mut hasher);
    font_family.hash(&mut hasher);
    hasher.finish()
}

fn text_area<'a>(cache: &'a HashMap<u64, CachedText>, label: &Label, scale: f32) -> TextArea<'a> {
    let (key, position, bounds, color) = label;
    TextArea {
        buffer: &cache[key].buffer,
        left: position[0] * scale,
        top: position[1] * scale,
        scale,
        bounds: TextBounds {
            left: (bounds[0] * scale) as i32,
            top: (bounds[1] * scale) as i32,
            right: (bounds[2] * scale) as i32,
            bottom: (bounds[3] * scale) as i32,
        },
        default_color: glyphon::Color::rgba(
            (color.r * 255.0).round().clamp(0.0, 255.0) as u8,
            (color.g * 255.0).round().clamp(0.0, 255.0) as u8,
            (color.b * 255.0).round().clamp(0.0, 255.0) as u8,
            (color.a * 255.0).round().clamp(0.0, 255.0) as u8,
        ),
        custom_glyphs: &[],
    }
}

/// Font, shaped-text cache, two glyphon renderers(norm + over)
pub(crate) struct TextLayer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    text_atlas: TextAtlas,
    text_renderer: TextRenderer,
    overlay_text_renderer: TextRenderer,
    shape_cache: HashMap<u64, CachedText>,
    metrics: Metrics,
    labels: Vec<Label>,
    overlay_labels: Vec<Label>,
    frame_count: u64,
}

impl TextLayer {
    pub(super) fn new(device: &Device, queue: &Queue, format: TextureFormat) -> TextLayer {
        let mut font_system = FontSystem::new();
        load_font!(font_system, "../../assets/fonts/Geist-Regular.ttf");
        load_font!(font_system, "../../assets/fonts/Geist-Medium.ttf");
        load_font!(font_system, "../../assets/fonts/Geist-SemiBold.ttf");
        load_font!(font_system, "../../assets/fonts/Geist-Bold.ttf");
        load_font!(font_system, "../../assets/fonts/GeistMono-Regular.ttf");

        let swash_cache = SwashCache::new();
        let cache = Cache::new(device);
        let viewport = Viewport::new(device, &cache);
        let mut text_atlas =
            TextAtlas::with_color_mode(device, queue, &cache, format, ColorMode::Web);
        let text_renderer =
            TextRenderer::new(&mut text_atlas, device, MultisampleState::default(), None);
        let overlay_text_renderer =
            TextRenderer::new(&mut text_atlas, device, MultisampleState::default(), None);

        TextLayer {
            font_system,
            swash_cache,
            viewport,
            text_atlas,
            text_renderer,
            overlay_text_renderer,
            shape_cache: HashMap::new(),
            metrics: Metrics {
                font_size: 14.0,
                line_height: 20.0,
            },
            labels: Vec::new(),
            overlay_labels: Vec::new(),
            frame_count: 0,
        }
    }

    #[expect(dead_code, reason = "custom fonts (ui.add_font) are not written yet")]
    pub(super) fn load_font_bytes(&mut self, data: Vec<u8>) -> Result<(), FontError> {
        let before = self.font_system.db().len();
        self.font_system.db_mut().load_font_data(data);
        if self.font_system.db().len() == before {
            return Err(FontError::Invalid); // fontdb ignores bad data silently
        }
        Ok(())
    }

    pub(super) fn line_height(&self) -> f32 {
        self.metrics.line_height
    }

    pub(super) fn measure(&mut self, text: &str, text_style: &TextStyle) -> f32 {
        let key = self.shape(text, text_style);
        self.shape_cache[&key].width
    }

    pub(super) fn shape(&mut self, text: &str, style: &TextStyle) -> u64 {
        let key = hash_text_key(
            text,
            style.font_size,
            style.line_height,
            style.weight,
            style.font_family,
        );
        if let Some(cached) = self.shape_cache.get_mut(&key) {
            cached.last_used_frame = self.frame_count;
            return key;
        }

        let mut buffer = glyphon::Buffer::new(
            &mut self.font_system,
            Metrics::new(style.font_size, style.line_height),
        );
        buffer.set_size(Some(1000.0), Some(1000.0));

        let attrs = Attrs::new()
            .weight(style.weight.to_glyphon())
            .family(style.font_family.to_glyphon());
        buffer.set_text(text, &attrs, Shaping::Basic, None);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let width = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max);

        self.shape_cache.insert(
            key,
            CachedText {
                buffer,
                width,
                last_used_frame: self.frame_count,
            },
        );
        key
    }

    pub(super) fn begin_frame(&mut self) {
        self.frame_count += 1;

        self.labels.clear();
        self.overlay_labels.clear();
        self.shape_cache.retain(|_, cached| {
            self.frame_count - cached.last_used_frame <= TEXT_CACHE_EVICTION_FRAME
        });
    }

    pub(super) fn draw(
        &mut self,
        text: &str,
        style: &TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        let key = self.shape(text, style);
        let color = style.color.unwrap_or(Color::WHITE);
        self.labels.push((key, position, bounds, color));
    }

    pub(super) fn draw_overlay(
        &mut self,
        text: &str,
        style: &TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        let key = self.shape(text, style);
        let color = style.color.unwrap_or(Color::WHITE);
        self.overlay_labels.push((key, position, bounds, color));
    }

    /// Upload frame glyphs (call before render pass)
    pub(super) fn prepare(
        &mut self,
        device: &Device,
        queue: &Queue,
        width: u32,
        height: u32,
        scale: f32,
    ) {
        self.viewport.update(queue, Resolution { width, height });

        let cache = &self.shape_cache;

        let text_areas = self
            .labels
            .iter()
            .map(|label| text_area(cache, label, scale));

        self.text_renderer
            .prepare(
                device,
                queue,
                &mut self.font_system,
                &mut self.text_atlas,
                &self.viewport,
                text_areas,
                &mut self.swash_cache,
            )
            .expect("failed to prepare text");

        let overlay_text_areas = self
            .overlay_labels
            .iter()
            .map(|label| text_area(cache, label, scale));

        self.overlay_text_renderer
            .prepare(
                device,
                queue,
                &mut self.font_system,
                &mut self.text_atlas,
                &self.viewport,
                overlay_text_areas,
                &mut self.swash_cache,
            )
            .expect("failed to prepare overlay text");
    }

    pub(super) fn render(&self, pass: &mut RenderPass<'_>) {
        self.text_renderer
            .render(&self.text_atlas, &self.viewport, pass)
            .expect("failed to render text")
    }

    pub(super) fn render_overlay(&self, pass: &mut RenderPass<'_>) {
        self.overlay_text_renderer
            .render(&self.text_atlas, &self.viewport, pass)
            .expect("failed to render overlay text")
    }
}
