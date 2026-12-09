mod axis;
mod button;
mod checkbox;
mod column;
mod label;
mod row;

pub use button::{Button, ButtonStyle};
pub use checkbox::Checkbox;
pub use column::Column;
pub use label::Label;
pub use row::Row;

use std::time::Duration;

use crate::Theme;
use crate::draw_queue::{DrawElement, DrawQueue, Layer, ShapeElement, TextElement};
use crate::geometry::{Constraints, Rect, Size};
use crate::id::Id;
use crate::input::HitMap;
use crate::input::Mouse;
use crate::input::{Interaction, Pointer};
use crate::layout::LayoutProps;
use crate::store::Store;
use crate::text::{TextMeasurer, TextStyle};

/// Passed to `measure` and `arrange`. Field as layout needs it.
pub struct LayoutContext<'a> {
    text: &'a mut dyn TextMeasurer,
    theme: Theme,
}

impl<'a> LayoutContext<'a> {
    pub(crate) fn new(text: &'a mut dyn TextMeasurer, theme: Theme) -> Self {
        LayoutContext { text, theme }
    }

    /// Width of text (logical pixels)
    pub fn measure(&mut self, text: &str, style: &TextStyle) -> f32 {
        self.text.measure(text, style)
    }

    /// Line height (logical pixels)
    pub fn line_height(&self) -> f32 {
        self.text.line_height()
    }

    pub fn theme(&self) -> Theme {
        self.theme
    }
}

pub struct PaintContext<'a> {
    store: &'a mut Store,
    pointer: &'a Pointer,
    mouse: &'a Mouse,
    hit_map: &'a mut HitMap,
    draw_queue: &'a mut DrawQueue,
    id: Id,
    dt: f32,
    pub(crate) wants_frame: bool,
    pub(crate) wake_after: Option<Duration>,
    child_offset: [f32; 2],
    scale_factor: f32,
    theme: Theme,
}

impl<'a> PaintContext<'a> {
    pub(crate) fn new(
        store: &'a mut Store,
        pointer: &'a Pointer,
        mouse: &'a Mouse,
        hit_map: &'a mut HitMap,
        draw_queue: &'a mut DrawQueue,
        dt: f32,
        scale_factor: f32,
        theme: Theme,
    ) -> Self {
        PaintContext {
            store,
            pointer,
            mouse,
            hit_map,
            draw_queue,
            id: Id::new(""),
            dt,
            scale_factor,
            wants_frame: false,
            wake_after: None,
            child_offset: [0.0, 0.0],
            theme,
        }
    }

    pub fn theme(&self) -> Theme {
        self.theme
    }

    pub(crate) fn set_id(&mut self, id: Id) {
        self.id = id;
    }
    pub(crate) fn id(&self) -> Id {
        self.id
    }

    pub fn offset_children(&mut self, offset: [f32; 2]) {
        self.child_offset = offset;
    }

    pub(crate) fn take_child_offset(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.child_offset)
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale_factor
    }

    /// This widget's state, created with `init` if absent
    pub fn state_or_init<S: 'static>(&mut self, init: impl FnOnce() -> S) -> &mut S {
        self.store.get_or_insert_with(self.id, init)
    }

    pub fn interaction(&mut self, rect: Rect) -> Interaction {
        self.hit_map.add(self.id, rect);
        self.pointer.interaction(self.id, self.mouse)
    }

    pub fn dt(&self) -> f32 {
        self.dt
    }

    /// Paint again next frame (ex. animations)
    pub fn request_frame(&mut self) {
        self.wants_frame = true;
    }

    /// Paint again after a duration (ex. cursor)
    pub fn request_frame_in(&mut self, delay: Duration) {
        self.wake_after = Some(match self.wake_after {
            Some(existing) => existing.min(delay),
            None => delay,
        });
    }

    pub fn draw_text(&mut self, element: TextElement) {
        self.draw_queue
            .push(Layer::BASE, DrawElement::Text(element));
    }

    pub fn draw_shape(&mut self, element: ShapeElement) {
        self.draw_queue
            .push(Layer::BASE, DrawElement::Shape(element));
    }

    /// Makes the current widget hit-testable, for explicit ids that never call `interaction`
    pub(crate) fn register_hit(&mut self, rect: Rect) {
        self.hit_map.add(self.id, rect);
    }
}

/// Passed to `accessibility`.
pub struct AccessibilityContext {}

pub trait Widget {
    /// The id the app gave this widget with `.id(..)`, if any
    fn explicit_id(&self) -> Option<Id> {
        None
    }
    /// Size
    fn measure(&self, cx: &mut LayoutContext, constraints: Constraints) -> Size;

    /// Draw widget inside `rect`
    fn paint(&self, cx: &mut PaintContext<'_>, rect: Rect);

    /// Children if any
    fn children(&self) -> &[Box<dyn Widget>] {
        &[]
    }

    /// Where each child goes inside `rect` (same order as children)
    /// Leaf widgets keep default
    fn arrange(&self, _cx: &mut LayoutContext, _rect: Rect) -> Vec<Rect> {
        Vec::new()
    }

    /// Description to screen readers (opt)
    fn accessibility(&self, _cx: &mut AccessibilityContext) {}

    /// Layout setting the parent reads
    fn layout_props(&self) -> LayoutProps {
        LayoutProps::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_frame_in_keeps_the_shortest() {
        let mut store = Store::new();
        let pointer = Pointer::default();
        let mouse = Mouse::default();
        let mut hit_map = HitMap::default();
        let mut draw_queue = DrawQueue::default();
        let mut cx = PaintContext::new(
            &mut store,
            &pointer,
            &mouse,
            &mut hit_map,
            &mut draw_queue,
            0.016,
            1.0,
            Theme::default(),
        );

        cx.request_frame_in(Duration::from_millis(500));
        cx.request_frame_in(Duration::from_millis(100));
        cx.request_frame_in(Duration::from_millis(300));

        assert_eq!(cx.wake_after, Some(Duration::from_millis(100)));
    }
}
