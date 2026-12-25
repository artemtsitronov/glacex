use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use glyphon::cosmic_text::{Fallback, PlatformFallback};
use glyphon::{
    Cache, ColorMode, FontSystem, Metrics, Resolution, Shaping, SwashCache, TextArea, TextAtlas,
    TextBounds, TextRenderer, Viewport,
};
use unicode_script::Script;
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

enum LabelText {
    Cached(u64),
    LaidOut(Arc<glyphon::Buffer>),
}

type Label = (LabelText, [f32; 2], [f32; 4], Color);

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

fn text_area<'a>(
    cache: &'a HashMap<u64, CachedText>,
    label: &'a Label,
    scale: f32,
) -> TextArea<'a> {
    let (text, position, bounds, color) = label;
    TextArea {
        buffer: match text {
            LabelText::Cached(key) => &cache[key].buffer,
            LabelText::LaidOut(buffer) => buffer,
        },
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

struct ColorEmojiFirst {
    common: Vec<&'static str>,
}

impl ColorEmojiFirst {
    fn new() -> ColorEmojiFirst {
        let mut common = PlatformFallback.common_fallback().to_vec();
        common.sort_by_key(|name| !name.contains("Emoji"));
        common.insert(0, "Geist");
        ColorEmojiFirst { common }
    }
}

impl Fallback for ColorEmojiFirst {
    fn common_fallback(&self) -> &[&'static str] {
        &self.common
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        PlatformFallback.forbidden_fallback()
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        PlatformFallback.script_fallback(script, locale)
    }
}

struct TextShaper {
    font_system: FontSystem,
    cache: HashMap<u64, CachedText>,
    frame_count: u64,
}

impl TextShaper {
    fn new() -> TextShaper {
        let (locale, fonts) = FontSystem::new().into_locale_and_db();
        let mut font_system =
            FontSystem::new_with_locale_and_db_and_fallback(locale, fonts, ColorEmojiFirst::new());
        load_font!(font_system, "../../assets/fonts/Geist-Regular.ttf");
        load_font!(font_system, "../../assets/fonts/Geist-Medium.ttf");
        load_font!(font_system, "../../assets/fonts/Geist-SemiBold.ttf");
        load_font!(font_system, "../../assets/fonts/Geist-Bold.ttf");
        load_font!(font_system, "../../assets/fonts/GeistMono-Regular.ttf");

        TextShaper {
            font_system,
            cache: HashMap::new(),
            frame_count: 0,
        }
    }

    fn measure(&mut self, text: &str, style: &TextStyle) -> f32 {
        let key = self.shape(text, style);
        self.cache[&key].width
    }

    fn shape(&mut self, text: &str, style: &TextStyle) -> u64 {
        let key = hash_text_key(
            text,
            style.font_size,
            style.line_height,
            style.weight,
            style.font_family,
        );
        if let Some(cached) = self.cache.get_mut(&key) {
            cached.last_used_frame = self.frame_count;
            return key;
        }

        let mut buffer = glyphon::Buffer::new(&mut self.font_system, style.to_metrics());
        buffer.set_size(None, None);

        buffer.set_text(text, &style.to_attributes(), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);

        let width = buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max);

        self.cache.insert(
            key,
            CachedText {
                buffer,
                width,
                last_used_frame: self.frame_count,
            },
        );
        key
    }

    fn begin_frame(&mut self) {
        self.frame_count += 1;
        self.cache.retain(|_, cached| {
            self.frame_count - cached.last_used_frame <= TEXT_CACHE_EVICTION_FRAME
        });
    }
}

/// Font, shaped-text cache, two glyphon renderers(norm + over)
pub(crate) struct TextLayer {
    shaper: TextShaper,
    swash_cache: SwashCache,
    viewport: Viewport,
    text_atlas: TextAtlas,
    text_renderer: TextRenderer,
    overlay_text_renderer: TextRenderer,
    metrics: Metrics,
    labels: Vec<Label>,
    overlay_labels: Vec<Label>,
}

impl TextLayer {
    pub(super) fn new(device: &Device, queue: &Queue, format: TextureFormat) -> TextLayer {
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
            shaper: TextShaper::new(),
            swash_cache,
            viewport,
            text_atlas,
            text_renderer,
            overlay_text_renderer,
            metrics: Metrics {
                font_size: 14.0,
                line_height: 20.0,
            },
            labels: Vec::new(),
            overlay_labels: Vec::new(),
        }
    }

    #[expect(dead_code, reason = "custom fonts (ui.add_font) are not written yet")]
    pub(super) fn load_font_bytes(&mut self, data: Vec<u8>) -> Result<(), FontError> {
        let before = self.shaper.font_system.db().len();
        self.shaper.font_system.db_mut().load_font_data(data);
        if self.shaper.font_system.db().len() == before {
            return Err(FontError::Invalid); // fontdb ignores bad data silently
        }
        Ok(())
    }

    pub(super) fn font_system(&mut self) -> &mut FontSystem {
        &mut self.shaper.font_system
    }

    pub(super) fn line_height(&self) -> f32 {
        self.metrics.line_height
    }

    pub(super) fn measure(&mut self, text: &str, text_style: &TextStyle) -> f32 {
        self.shaper.measure(text, text_style)
    }

    pub(super) fn begin_frame(&mut self) {
        self.shaper.begin_frame();
        self.labels.clear();
        self.overlay_labels.clear();
    }

    pub(super) fn draw(
        &mut self,
        text: &str,
        style: &TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        let key = self.shaper.shape(text, style);
        let color = style.color.unwrap_or(Color::WHITE);
        self.labels
            .push((LabelText::Cached(key), position, bounds, color));
    }

    pub(super) fn draw_laid_out(
        &mut self,
        buffer: Arc<glyphon::Buffer>,
        color: Option<Color>,
        position: [f32; 2],
        bounds: [f32; 4],
        overlay: bool,
    ) {
        let color = color.unwrap_or(Color::WHITE);
        let labels = if overlay {
            &mut self.overlay_labels
        } else {
            &mut self.labels
        };
        labels.push((LabelText::LaidOut(buffer), position, bounds, color));
    }

    pub(super) fn draw_overlay(
        &mut self,
        text: &str,
        style: &TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        let key = self.shaper.shape(text, style);
        let color = style.color.unwrap_or(Color::WHITE);
        self.overlay_labels
            .push((LabelText::Cached(key), position, bounds, color));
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

        let cache = &self.shaper.cache;

        let text_areas = self
            .labels
            .iter()
            .map(|label| text_area(cache, label, scale));

        self.text_renderer
            .prepare(
                device,
                queue,
                &mut self.shaper.font_system,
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
                &mut self.shaper.font_system,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::TextLayout;

    fn lines(shaper: &mut TextShaper, text: &str) -> Vec<(f32, f32)> {
        let key = shaper.shape(text, &TextStyle::new());
        shaper.cache[&key]
            .buffer
            .layout_runs()
            .map(|run| (run.line_top, run.line_w))
            .collect()
    }

    fn families(shaper: &mut TextShaper, text: &str, style: &TextStyle) -> Vec<String> {
        let key = shaper.shape(text, style);
        let run = shaper.cache[&key].buffer.layout_runs().next().unwrap();
        run.glyphs
            .iter()
            .map(|glyph| {
                let face = shaper.font_system.db().face(glyph.font_id).unwrap();
                face.families[0].0.clone()
            })
            .collect()
    }

    #[test]
    fn a_color_emoji_font_is_used_before_a_symbol_font() {
        let mut shaper = TextShaper::new();
        let installed = |name: &str| {
            let mut faces = shaper.font_system.db().faces();
            faces.any(|face| face.families[0].0 == name)
        };
        let fallback = ColorEmojiFirst::new();
        let emoji = fallback.common.iter().find(|name| name.contains("Emoji"));
        let Some(emoji) = emoji.filter(|name| installed(name)) else {
            return;
        };

        assert_eq!(
            families(&mut shaper, "\u{1f600}", &TextStyle::new()),
            [*emoji]
        );
    }

    #[test]
    fn digits_in_a_font_that_is_not_installed_come_from_the_bundled_font() {
        let mut shaper = TextShaper::new();
        let style = TextStyle::new().font_family(FontFamily::Custom("Not Installed"));

        assert_eq!(families(&mut shaper, "10", &style), ["Geist", "Geist"]);
    }

    #[test]
    fn a_text_layout_has_the_glyphs_that_the_painter_would_shape() {
        let mut shaper = TextShaper::new();
        let glyphs = |buffer: &glyphon::Buffer| {
            let runs = buffer.layout_runs();
            runs.flat_map(|run| {
                let top = run.line_y;
                let glyphs = run.glyphs.iter();
                glyphs.map(move |glyph| (glyph.physical((0.0, top), 1.25).cache_key, glyph.x, top))
            })
            .collect::<Vec<_>>()
        };
        let mono = TextStyle::new().font_family(FontFamily::Mono);
        for style in [TextStyle::new(), TextStyle::new().font_size(21.0), mono] {
            let mut layout = TextLayout::new(&style);
            for text in [
                "caf\u{e9} AV",
                "ab \u{5d0}\u{5d1}\u{5d2} cd",
                "\u{5d0} a\tb ",
            ] {
                layout.update(&mut shaper.font_system, text, &style, None);
                let key = shaper.shape(text, &style);
                let painted = glyphs(&shaper.cache[&key].buffer);
                assert!(!painted.is_empty());
                assert_eq!(glyphs(&layout.buffer()), painted);
            }
        }
    }

    #[test]
    fn a_long_line_is_not_wrapped() {
        let mut shaper = TextShaper::new();
        let word = shaper.measure("long ", &TextStyle::new());
        let lines = lines(&mut shaper, &"long ".repeat(200));

        assert_eq!(lines.len(), 1);
        assert!(lines[0].1 > 1000.0);
        assert!((lines[0].1 - word * 200.0).abs() < 10.0);
    }

    #[test]
    fn text_taller_than_a_thousand_pixels_keeps_every_line() {
        let mut shaper = TextShaper::new();
        let lines = lines(&mut shaper, &["line"; 100].join("\n"));

        assert_eq!(lines.len(), 100);
        assert_eq!(lines[99].0, 1980.0);
    }

    #[test]
    fn right_to_left_text_is_laid_out_from_right_to_left() {
        let mut shaper = TextShaper::new();
        let key = shaper.shape("\u{5d0}\u{5d1}\u{5d2}", &TextStyle::new());
        let run = shaper.cache[&key].buffer.layout_runs().next().unwrap();
        let left_edge = |start: usize| {
            let glyph = run.glyphs.iter().find(|glyph| glyph.start == start);
            glyph.unwrap().x
        };

        assert!(run.rtl);
        assert_eq!(left_edge(4), 0.0);
        assert!(left_edge(4) < left_edge(2));
        assert!(left_edge(2) < left_edge(0));
    }
}
