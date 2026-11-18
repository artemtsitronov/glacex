use crate::border::Border;
use crate::color::Color;
use crate::fill::Fill;
use crate::geometry::{MeasurablePath, Shape};
use crate::painter::Painter;
use crate::text::{FontError, FontWeight};
use crate::theme::Theme;
use crate::widget::{Accessible, FocusId, Widget, is_anonymous};
use crate::{DrawElement, DrawQueue, ImageHandle, Layer, ShapeElement, TextStyle};
use accesskit::{Node, NodeId};
use image::ImageError;
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use winit::keyboard::{Key, PhysicalKey};
use winit::window::{CursorIcon, Window};

fn intersect_rects(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

const CLIP_BORDER_OVERDRAW: f32 = 2.0;
const ANONYMOUS_STATE_LIFETIME_FRAMES: u64 = 120;

fn inflate_rect(rect: [f32; 4], amount: f32) -> [f32; 4] {
    [
        rect[0] - amount,
        rect[1] - amount,
        rect[2] + amount,
        rect[3] + amount,
    ]
}

pub struct Ui {
    window: Arc<Window>,
    painter: Painter,
    persistent_state: HashMap<String, Box<dyn Any>>,
    anonymous_last_used: HashMap<String, u64>,
    frame_index: u64,
    mouse_position: [f32; 2],
    mouse_pressed: bool,
    mouse_released: bool,
    mouse_pressed_this_frame: bool,
    mouse_released_this_frame: bool,
    start_time: Instant,
    last_frame_time: Instant,
    dt: f32,
    typed_text: String,
    keys_pressed_this_frame: HashSet<Key>,
    physical_keys_pressed_this_frame: HashSet<PhysicalKey>,
    shift_held: bool,
    ctrl_held: bool,
    last_click_time: Option<Instant>,
    last_click_position: [f32; 2],
    clipboard: Option<arboard::Clipboard>,
    focused: Option<FocusId>,
    focus_requested_this_frame: bool,
    focus_order: Vec<FocusId>,
    clip_stack: Vec<[f32; 4]>,
    scroll_delta_x: f32,
    scroll_delta_y: f32,
    scroll_consumed: bool,
    input_block_stack: Vec<[f32; 4]>,
    selected: HashMap<String, String>,
    click_count: u32,
    cursor_icon: CursorIcon,
    cursor_icon_set_this_frame: bool,
    mouse_right_pressed: bool,
    mouse_right_released: bool,
    mouse_right_pressed_this_frame: bool,
    mouse_right_released_this_frame: bool,
    mouse_middle_pressed: bool,
    mouse_middle_released: bool,
    mouse_middle_pressed_this_frame: bool,
    mouse_middle_released_this_frame: bool,
    pending_tooltip: Option<(String, [f32; 2])>,
    theme: Theme,
    accessibility_nodes: Vec<(NodeId, Node)>,
    draw_queue: DrawQueue,
    layer_stack: Vec<Layer>,
}

impl Ui {
    pub async fn new(window: Arc<Window>) -> Ui {
        let painter = Painter::new(window.clone()).await;
        Ui {
            painter,
            window,
            theme: Theme::default(),
            persistent_state: HashMap::new(),
            anonymous_last_used: HashMap::new(),
            frame_index: 0,
            mouse_position: [0.0, 0.0],
            mouse_pressed: false,
            mouse_released: false,
            mouse_pressed_this_frame: false,
            mouse_released_this_frame: false,
            start_time: Instant::now(),
            last_frame_time: Instant::now(),
            dt: 1.0 / 60.0,
            typed_text: String::new(),
            keys_pressed_this_frame: HashSet::new(),
            physical_keys_pressed_this_frame: HashSet::new(),
            shift_held: false,
            ctrl_held: false,
            last_click_time: None,
            last_click_position: [0.0, 0.0],
            clipboard: match arboard::Clipboard::new() {
                Ok(c) => Some(c),
                Err(error) => {
                    eprintln!("failed to initialize clipboard: {error}");
                    None
                }
            },
            focused: None,
            focus_requested_this_frame: false,
            focus_order: Vec::new(),
            clip_stack: Vec::new(),
            scroll_delta_x: 0.0,
            scroll_delta_y: 0.0,
            scroll_consumed: false,
            input_block_stack: Vec::new(),
            selected: HashMap::new(),
            click_count: 0,
            cursor_icon: CursorIcon::Default,
            cursor_icon_set_this_frame: false,
            mouse_right_pressed: false,
            mouse_right_released: false,
            mouse_right_pressed_this_frame: false,
            mouse_right_released_this_frame: false,
            mouse_middle_pressed: false,
            mouse_middle_released: false,
            mouse_middle_pressed_this_frame: false,
            mouse_middle_released_this_frame: false,
            pending_tooltip: None,
            accessibility_nodes: Vec::new(),
            draw_queue: DrawQueue::default(),
            layer_stack: Vec::new(),
        }
    }

    pub fn load_image(&mut self, path: &str) -> Result<ImageHandle, ImageError> {
        self.painter.load_image(path)
    }

    pub fn load_font(&mut self, path: impl AsRef<Path>) -> Result<(), FontError> {
        let data = fs::read(path).map_err(FontError::Io)?;
        self.load_font_bytes(data)
    }

    pub fn load_font_bytes(&mut self, data: Vec<u8>) -> Result<(), FontError> {
        self.painter.load_font_bytes(data)
    }

    pub fn accessibility_nodes(&self) -> Vec<(NodeId, Node)> {
        self.accessibility_nodes.clone()
    }

    pub fn accessibility_focus(&self) -> Option<accesskit::NodeId> {
        self.focused.map(|id| NodeId(id.as_u64()))
    }

    pub fn register_accessible<W: Accessible>(&mut self, widget: &W, bounds: [f32; 4]) {
        let mut node = accesskit::Node::new(widget.accessibility_role());
        if let Some(label) = widget.accessibility_label() {
            node.set_label(label);
        }
        node.set_bounds(accesskit::Rect {
            x0: bounds[0] as f64,
            y0: bounds[1] as f64,
            x1: bounds[2] as f64,
            y1: bounds[3] as f64,
        });
        self.accessibility_nodes
            .push((widget.accessibility_id(), node));
    }

    pub fn select(&mut self, group_id: &str, option_id: &str) {
        self.touch_state(group_id);
        self.selected
            .insert(group_id.to_string(), option_id.to_string());
    }

    pub fn is_selected(&self, group_id: &str, option_id: &str) -> bool {
        self.selected.get(group_id).map(|s| s.as_str()) == Some(option_id)
    }

    pub fn selected_option(&self, group_id: &str) -> Option<&str> {
        self.selected.get(group_id).map(|s| s.as_str())
    }

    pub fn push_input_block(&mut self, rect: [f32; 4]) {
        self.input_block_stack.push(rect);
    }

    pub fn pop_input_block(&mut self) {
        self.input_block_stack.pop();
    }

    pub fn is_input_blocked(&self, point: [f32; 2]) -> bool {
        self.input_block_stack.iter().any(|rect| {
            point[0] >= rect[0] && point[0] <= rect[2] && point[1] >= rect[1] && point[1] <= rect[3]
        })
    }

    pub fn point_in_current_clip(&self, point: [f32; 2]) -> bool {
        let clip = self.current_clip();
        point[0] >= clip[0] && point[0] <= clip[2] && point[1] >= clip[1] && point[1] <= clip[3]
    }

    fn touch_state(&mut self, id: &str) {
        if is_anonymous(id) {
            self.anonymous_last_used
                .insert(id.to_string(), self.frame_index);
        }
    }

    fn prune_anonymous_state(&mut self) {
        let frame_index = self.frame_index;
        self.anonymous_last_used
            .retain(|_, last_used| frame_index - *last_used <= ANONYMOUS_STATE_LIFETIME_FRAMES);
        let live = &self.anonymous_last_used;
        self.persistent_state
            .retain(|id, _| !is_anonymous(id) || live.contains_key(id));
        self.selected
            .retain(|id, _| !is_anonymous(id) || live.contains_key(id));
    }

    pub fn widget_state<T: Default + 'static>(&mut self, id: &str) -> &mut T {
        self.touch_state(id);
        self.persistent_state
            .entry(id.to_string())
            .or_insert_with(|| Box::new(T::default()))
            .downcast_mut::<T>()
            .expect("widget id reused with a different state type")
    }

    pub fn widget_state_or<T: 'static>(&mut self, id: &str, initial: T) -> &mut T {
        self.touch_state(id);
        self.persistent_state
            .entry(id.to_string())
            .or_insert_with(|| Box::new(initial))
            .downcast_mut::<T>()
            .unwrap()
    }

    pub fn take_widget_state<T: Default + 'static>(&mut self, id: &str) -> T {
        self.touch_state(id);
        self.persistent_state
            .remove(id)
            .and_then(|b| b.downcast::<T>().ok())
            .map(|b| *b)
            .unwrap_or_default()
    }

    pub fn take_widget_state_or<T: 'static>(&mut self, id: &str, initial: T) -> T {
        self.touch_state(id);
        self.persistent_state
            .remove(id)
            .and_then(|b| b.downcast::<T>().ok())
            .map(|b| *b)
            .unwrap_or(initial)
    }

    pub fn put_widget_state<T: 'static>(&mut self, id: &str, state: T) {
        self.touch_state(id);
        self.persistent_state
            .insert(id.to_string(), Box::new(state));
    }

    pub fn scroll_delta_x(&self) -> f32 {
        self.scroll_delta_x
    }
    pub fn scroll_delta_y(&self) -> f32 {
        self.scroll_delta_y
    }

    pub fn set_scroll_delta_x(&mut self, delta: f32) {
        self.scroll_delta_x = delta;
    }
    pub fn set_scroll_delta_y(&mut self, delta: f32) {
        self.scroll_delta_y = delta;
    }

    // true once a scrollable widget has claimed this frame's wheel event
    pub fn scroll_consumed(&self) -> bool {
        self.scroll_consumed
    }

    pub fn consume_scroll(&mut self) {
        self.scroll_consumed = true;
    }

    pub fn push_clip(&mut self, rect: [f32; 4]) {
        let current = self.current_clip();
        let rect = inflate_rect(rect, CLIP_BORDER_OVERDRAW);
        self.clip_stack.push(intersect_rects(current, rect));
    }

    pub fn pop_clip(&mut self) {
        self.clip_stack.pop();
    }

    fn current_clip(&self) -> [f32; 4] {
        self.clip_stack.last().copied().unwrap_or_else(|| {
            let window = self.painter.window_size();
            [0.0, 0.0, window[0], window[1]]
        })
    }

    pub fn request_focus(&mut self, id: FocusId) {
        // focus Artem, focus... aaah, it's not working! Why is it so easy here and so hard in reality?
        self.focused = Some(id);
        self.focus_requested_this_frame = true;
    }

    pub fn is_focused(&self, id: FocusId) -> bool {
        self.focused == Some(id)
    }

    pub fn clear_focus(&mut self) {
        // doomscrolling alternative
        self.focused = None;
    }

    pub fn focused_id(&self) -> Option<FocusId> {
        self.focused
    }

    pub fn focus_requested_this_frame(&self) -> bool {
        self.focus_requested_this_frame
    }

    pub fn register_focusable(&mut self, id: FocusId) {
        self.focus_order.push(id);
    }

    pub fn advance_focus(&mut self, backward: bool) {
        if self.focus_order.is_empty() {
            return;
        }

        let current_index = self
            .focused
            .and_then(|id| self.focus_order.iter().position(|&fid| fid == id));

        let next_index = match current_index {
            Some(i) => {
                if backward {
                    (i + self.focus_order.len() - 1) % self.focus_order.len()
                } else {
                    (i + 1) % self.focus_order.len()
                }
            }
            None => 0,
        };

        self.focused = Some(self.focus_order[next_index]);
        // tab counts as a focus request too, keeps it from fighting the empty click clear check
        self.focus_requested_this_frame = true;
    }

    pub fn copy_to_clipboard(&mut self, text: &str) {
        if let Some(clipboard) = self.clipboard.as_mut() {
            let _ = clipboard.set_text(text);
        } else {
            eprintln!("copy requested but clipboard is unavailable");
        }
    }

    pub fn paste_from_clipboard(&mut self) -> Option<String> {
        if self.clipboard.is_none() {
            eprintln!("paste requested but clipboard is unavailable");
        }
        match self.clipboard.as_mut()?.get_text() {
            Ok(text) => Some(text),
            Err(error) => {
                eprintln!("failed to paste from clipboard: {error}");
                None
            }
        }
    }

    pub fn elapsed_seconds(&self) -> f32 {
        self.start_time.elapsed().as_secs_f32()
    }

    pub fn dt(&self) -> f32 {
        self.dt
    }

    pub fn current_layer(&self) -> Layer {
        self.layer_stack.last().copied().unwrap_or(Layer::BASE)
    }

    pub fn begin_frame(&mut self) {
        let now = Instant::now();
        let frame_elapsed = now.duration_since(self.last_frame_time).as_secs_f32();
        self.dt = frame_elapsed.clamp(0.001, 0.1);
        self.last_frame_time = now;

        self.painter.begin_frame();
        self.focus_order.clear();
        self.draw_queue.clear();
        self.clip_stack.clear();
        self.input_block_stack.clear();
        self.accessibility_nodes.clear();
    }

    pub fn update_mouse_position(&mut self, x: f64, y: f64) {
        self.mouse_position = [x as f32, y as f32];
    }

    pub fn mouse_pressed(&self) -> bool {
        self.mouse_pressed
    }

    pub fn mouse_released(&self) -> bool {
        self.mouse_released
    }

    pub fn set_mouse_pressed(&mut self, pressed: bool) {
        self.mouse_pressed_this_frame = pressed && !self.mouse_pressed;
        self.mouse_pressed = pressed;

        if self.mouse_pressed_this_frame {
            let now = Instant::now();
            let position = self.mouse_position;

            const DOUBLE_CLICK_TIME: f32 = 0.4; // seconds
            const DOUBLE_CLICK_DISTANCE: f32 = 5.0; // pixels

            let is_repeat_click = match self.last_click_time {
                Some(last_time) => {
                    let elapsed = now.duration_since(last_time).as_secs_f32();
                    let dx = position[0] - self.last_click_position[0];
                    let dy = position[1] - self.last_click_position[1];
                    let distance = (dx * dx + dy * dy).sqrt();
                    elapsed < DOUBLE_CLICK_TIME && distance < DOUBLE_CLICK_DISTANCE
                }
                None => false,
            };

            self.click_count = if is_repeat_click {
                self.click_count + 1
            } else {
                1
            };
            self.last_click_time = Some(now);
            self.last_click_position = position;
        }
    }

    pub fn set_mouse_released(&mut self, released: bool) {
        self.mouse_released_this_frame = released && !self.mouse_released;
        self.mouse_released = released;
    }

    pub fn mouse_right_pressed(&self) -> bool {
        self.mouse_right_pressed
    }

    pub fn mouse_right_released(&self) -> bool {
        self.mouse_right_released
    }

    pub fn mouse_right_pressed_this_frame(&self) -> bool {
        self.mouse_right_pressed_this_frame
    }

    pub fn mouse_right_released_this_frame(&self) -> bool {
        self.mouse_right_released_this_frame
    }

    pub fn set_mouse_right_pressed(&mut self, pressed: bool) {
        self.mouse_right_pressed_this_frame = pressed && !self.mouse_right_pressed;
        self.mouse_right_pressed = pressed;
    }

    pub fn set_mouse_right_released(&mut self, released: bool) {
        self.mouse_right_released_this_frame = released && !self.mouse_right_released;
        self.mouse_right_released = released;
    }

    pub fn mouse_middle_pressed(&self) -> bool {
        self.mouse_middle_pressed
    }

    pub fn mouse_middle_released(&self) -> bool {
        self.mouse_middle_released
    }

    pub fn mouse_middle_pressed_this_frame(&self) -> bool {
        self.mouse_middle_pressed_this_frame
    }

    pub fn mouse_middle_released_this_frame(&self) -> bool {
        self.mouse_middle_released_this_frame
    }

    pub fn set_mouse_middle_pressed(&mut self, pressed: bool) {
        self.mouse_middle_pressed_this_frame = pressed && !self.mouse_middle_pressed;
        self.mouse_middle_pressed = pressed;
    }

    pub fn set_mouse_middle_released(&mut self, released: bool) {
        self.mouse_middle_released_this_frame = released && !self.mouse_middle_released;
        self.mouse_middle_released = released;
    }

    pub fn set_cursor_icon(&mut self, icon: CursorIcon) {
        self.cursor_icon = icon;
        self.cursor_icon_set_this_frame = true;
        self.window.set_cursor(icon);
    }

    pub fn cursor_icon(&self) -> CursorIcon {
        self.cursor_icon
    }

    pub fn show_tooltip(&mut self, text: impl Into<String>) {
        self.pending_tooltip = Some((text.into(), self.mouse_position));
    }

    pub fn show_tooltip_at(&mut self, text: impl Into<String>, position: [f32; 2]) {
        self.pending_tooltip = Some((text.into(), position));
    }

    pub fn mouse_position(&self) -> [f32; 2] {
        self.mouse_position
    }

    pub fn mouse_pressed_this_frame(&self) -> bool {
        self.mouse_pressed_this_frame
    }

    pub fn mouse_released_this_frame(&self) -> bool {
        self.mouse_released_this_frame
    }

    pub fn push_typed_text(&mut self, s: &str) {
        self.typed_text.push_str(s);
    }

    pub fn typed_text(&self) -> &str {
        &self.typed_text
    }

    pub fn click_count(&self) -> u32 {
        self.click_count
    }

    pub fn physical_key_pressed(&self, key: PhysicalKey) -> bool {
        self.physical_keys_pressed_this_frame.contains(&key)
    }

    pub fn key_pressed(&self, key: Key) -> bool {
        self.keys_pressed_this_frame.contains(&key)
    }

    pub fn mark_physical_key_pressed(&mut self, key: PhysicalKey) {
        self.physical_keys_pressed_this_frame.insert(key);
    }

    pub fn mark_key_pressed(&mut self, key: Key) {
        self.keys_pressed_this_frame.insert(key);
    }

    pub fn ctrl_held(&self) -> bool {
        self.ctrl_held
    }
    pub fn shift_held(&self) -> bool {
        self.shift_held
    }

    pub fn set_ctrl_held(&mut self, held: bool) {
        self.ctrl_held = held;
    }
    pub fn set_shift_held(&mut self, held: bool) {
        self.shift_held = held;
    }

    pub fn end_frame(&mut self) {
        self.mouse_pressed_this_frame = false;
        self.mouse_released_this_frame = false;
        self.mouse_right_pressed_this_frame = false;
        self.mouse_right_released_this_frame = false;
        self.mouse_middle_pressed_this_frame = false;
        self.mouse_middle_released_this_frame = false;
        self.typed_text.clear();
        self.keys_pressed_this_frame.clear();
        self.physical_keys_pressed_this_frame.clear();
        self.focus_requested_this_frame = false;
        self.scroll_delta_x = 0.0;
        self.scroll_delta_y = 0.0;
        self.scroll_consumed = false;

        if !self.cursor_icon_set_this_frame && self.cursor_icon != CursorIcon::Default {
            self.cursor_icon = CursorIcon::Default;
            self.window.set_cursor(CursorIcon::Default);
        }
        self.cursor_icon_set_this_frame = false;
        self.pending_tooltip = None;

        if self
            .frame_index
            .is_multiple_of(ANONYMOUS_STATE_LIFETIME_FRAMES)
        {
            self.prune_anonymous_state();
        }
        self.frame_index += 1;
    }

    pub fn line_height(&self) -> f32 {
        self.painter.line_height()
    }

    pub fn set_bgcolor(&mut self, color: Color) {
        self.painter.set_bgcolor(color);
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.set_bgcolor(theme.bg_canvas);
        self.theme = theme;
    }

    pub fn window_size(&self) -> [f32; 2] {
        self.painter.window_size()
    }

    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    pub fn draw_shape(
        &mut self,
        path: MeasurablePath,
        fill: Fill,
        border: Border,
        blur_radius: f32,
        sharp: bool,
        rotation: f32,
    ) {
        let element = ShapeElement {
            path,
            fill,
            border,
            blur_radius,
            sharp,
            rotation,
            reveal: 1.0,
            clip: self.current_clip(),
        };
        let layer = self.current_layer();
        self.draw_queue.push(layer, DrawElement::Shape(element));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_open_shape(
        &mut self,
        path: MeasurablePath,
        fill: Fill,
        border: Border,
        blur_radius: f32,
        sharp: bool,
        rotation: f32,
        reveal: f32,
    ) {
        let clip = self.current_clip();
        let shape = Shape { path, fill };
        self.painter.draw_open_shape(
            shape,
            border,
            blur_radius,
            if sharp { 1.0 } else { 0.0 },
            clip,
            rotation,
            reveal,
        );
    }

    pub fn measure_text(&mut self, text: &str, text_style: TextStyle) -> f32 {
        self.painter.measure_text(text, &text_style)
    }

    pub fn draw_text(
        &mut self,
        text: &str,
        text_style: TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        let clipped = intersect_rects(bounds, self.current_clip());
        let text_style = text_style.or_color(self.theme.text_primary);
        self.painter.draw_text(text, &text_style, position, clipped);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_overlay_shape(
        &mut self,
        path: MeasurablePath,
        fill: Fill,
        border: Border,
        blur_radius: f32,
        sharp: bool,
        clip: [f32; 4],
        rotation: f32,
    ) {
        let shape = Shape { path, fill };
        self.painter.draw_overlay_shape(
            shape,
            border,
            blur_radius,
            if sharp { 1.0 } else { 0.0 },
            clip,
            rotation,
        );
    }

    pub fn draw_overlay_text(
        &mut self,
        text: &str,
        text_style: TextStyle,
        position: [f32; 2],
        bounds: [f32; 4],
    ) {
        let text_style = text_style.or_color(self.theme.text_primary);
        self.painter
            .draw_overlay_text(text, &text_style, position, bounds);
    }

    pub fn add<W: Widget>(&mut self, widget: &mut W) -> W::Output {
        widget.ui(self)
    }

    pub fn render(&mut self) {
        if let Some((text, pos)) = self.pending_tooltip.take() {
            let style = TextStyle::new()
                .color(self.theme.text_primary)
                .size(12.0, 18.0)
                .weight(FontWeight::Medium);
            let text_width = self.painter.measure_text(&text, &style);
            let pad_x = 10.0;
            let pad_y = 6.0;
            let width = (text_width + pad_x * 2.0).max(60.0);
            let height = 18.0 + pad_y * 2.0;

            let window_size = self.painter.window_size();
            let mut tooltip_pos = [pos[0] + 10.0, pos[1] + 20.0];
            if tooltip_pos[0] + width > window_size[0] - 6.0 {
                tooltip_pos[0] = (pos[0] - width - 8.0).max(6.0);
            }
            if tooltip_pos[1] + height > window_size[1] - 6.0 {
                tooltip_pos[1] = (pos[1] - height - 10.0).max(6.0);
            }

            let full_clip = [0.0, 0.0, window_size[0], window_size[1]];

            let shadow_shape = Shape {
                path: MeasurablePath::rect(
                    [tooltip_pos[0] - 4.0, tooltip_pos[1] - 4.0],
                    [width + 8.0, height + 8.0],
                    [12.0; 4],
                ),
                fill: Fill::Solid(Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: if self.theme.is_dark { 0.55 } else { 0.12 },
                }),
            };
            self.painter
                .draw_overlay_shape(shadow_shape, Border::NONE, 14.0, 0.0, full_clip, 0.0);

            let card_shape = Shape {
                path: MeasurablePath::rect(tooltip_pos, [width, height], [8.0; 4]),
                fill: Fill::Solid(self.theme.surface_elevated),
            };
            self.painter.draw_overlay_shape(
                card_shape,
                Border::new(1.0, self.theme.border_strong),
                0.0,
                0.0,
                full_clip,
                0.0,
            );

            self.painter.draw_overlay_text(
                &text,
                &style,
                [tooltip_pos[0] + pad_x, tooltip_pos[1] + pad_y],
                [
                    tooltip_pos[0] + pad_x,
                    tooltip_pos[1],
                    tooltip_pos[0] + width - pad_x,
                    tooltip_pos[1] + height,
                ],
            );
        }

        self.painter.present();
    }

    pub fn set_scale_factor(&mut self, scale: f64) {
        self.painter.set_scale_factor(scale);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.painter.resize(width, height);
    }
}
