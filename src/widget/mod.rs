mod axis;
mod button;
mod checkbox;
mod column;
mod label;
mod placement;
mod row;

pub use button::{Button, ButtonStyle};
pub use checkbox::{Checkbox, CheckboxState, CheckboxStyle};
pub use column::Column;
pub use label::Label;
pub use row::Row;

pub(crate) use placement::root_rect;

use std::time::Duration;

use crate::advanced::Capabilities;
use crate::draw_queue::{DrawElement, DrawQueue, Layer, ShapeElement, TextElement};
use crate::geometry::{Constraints, Rect, Size};
use crate::id::Id;
use crate::input::HitMap;
use crate::input::Mouse;
use crate::input::{Interaction, Pointer};
use crate::store::Store;
use crate::text::{TextMeasurer, TextStyle};
use crate::{Point, Theme};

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

#[derive(Clone, Copy)]
pub(crate) struct FrameInfo {
    pub(crate) dt: f32,
    pub(crate) scale_factor: f32,
    pub(crate) theme: Theme,
}

fn clip_edges(clip: Option<Rect>, edges: [f32; 4]) -> [f32; 4] {
    let Some(rect) = clip else { return edges };
    [
        edges[0].max(rect.x()),
        edges[1].max(rect.y()),
        edges[2].min(rect.right()),
        edges[3].min(rect.bottom()),
    ]
}

pub struct PaintContext<'a> {
    store: &'a mut Store,
    pointer: &'a Pointer,
    mouse: &'a Mouse,
    hit_map: &'a mut HitMap,
    draw_queue: &'a mut DrawQueue,
    id: Id,
    frame_info: FrameInfo,
    pub(crate) wants_frame: bool,
    pub(crate) wake_after: Option<Duration>,
    child_offset: [f32; 2],
    clip: Option<Rect>,
    child_clip: Option<Rect>,
    pub(crate) hidden_ids: Vec<Id>,
    disabled: bool,
    pub(crate) disabled_ids: Vec<Id>,
}

impl<'a> PaintContext<'a> {
    pub(crate) fn new(
        store: &'a mut Store,
        pointer: &'a Pointer,
        mouse: &'a Mouse,
        hit_map: &'a mut HitMap,
        draw_queue: &'a mut DrawQueue,
        frame_info: FrameInfo,
    ) -> Self {
        PaintContext {
            store,
            pointer,
            mouse,
            hit_map,
            draw_queue,
            id: Id::new(""),
            wants_frame: false,
            wake_after: None,
            child_offset: [0.0, 0.0],
            frame_info,
            clip: None,
            child_clip: None,
            hidden_ids: Vec::new(),
            disabled: false,
            disabled_ids: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn id(&self) -> Id {
        self.id
    }

    pub fn theme(&self) -> Theme {
        self.frame_info.theme
    }

    pub fn is_disabled(&self) -> bool {
        self.disabled
    }

    pub(crate) fn set_disabled(&mut self, disabled: bool) {
        self.disabled = disabled;
    }

    pub(crate) fn keep_hidden(&mut self, id: Id) {
        self.hidden_ids.push(id);
    }

    pub(crate) fn set_id(&mut self, id: Id) {
        self.id = id;
    }

    pub fn offset_children(&mut self, offset: [f32; 2]) {
        self.child_offset = offset;
    }

    pub(crate) fn take_child_offset(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.child_offset)
    }

    pub fn scale_factor(&self) -> f32 {
        self.frame_info.scale_factor
    }

    /// This widget's state, created with `init` if absent
    pub fn state_or_init<S: 'static>(&mut self, init: impl FnOnce() -> S) -> &mut S {
        self.store.get_or_insert_with(self.id, init)
    }

    fn add_hit(&mut self, rect: Rect) {
        let visible = match self.clip {
            Some(clip) => clip.intersect(rect),
            None => Some(rect),
        };
        if let Some(rect) = visible {
            self.hit_map.add(self.id, rect);
            if self.disabled {
                self.disabled_ids.push(self.id);
            }
        }
    }

    pub fn interaction(&mut self, rect: Rect) -> Interaction {
        self.add_hit(rect);
        let interaction = self.pointer.interaction(self.id, self.mouse);
        if self.disabled {
            interaction.as_disabled()
        } else {
            interaction
        }
    }

    pub fn dt(&self) -> f32 {
        self.frame_info.dt
    }

    pub(crate) fn set_clip(&mut self, rect: Option<Rect>) {
        self.clip = rect;
    }

    pub(crate) fn clip(&self) -> Option<Rect> {
        self.clip
    }

    pub fn clip_children(&mut self, rect: Rect) {
        self.child_clip = Some(rect);
    }

    pub(crate) fn take_child_clip(&mut self) -> Option<Rect> {
        std::mem::take(&mut self.child_clip)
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

    pub fn draw_text(&mut self, mut element: TextElement) {
        let bounds = clip_edges(self.clip, element.bounds);
        if bounds[2] <= bounds[0] || bounds[3] <= bounds[1] {
            return;
        }
        element.bounds = bounds;
        self.draw_queue
            .push(Layer::BASE, DrawElement::Text(element));
    }

    pub fn draw_shape(&mut self, mut element: ShapeElement) {
        let clip = clip_edges(self.clip, element.clip);
        if clip[2] <= clip[0] || clip[3] <= clip[1] {
            return; // fully clipped away
        }
        element.clip = clip;
        self.draw_queue
            .push(Layer::BASE, DrawElement::Shape(element));
    }

    /// Makes the current widget hit-testable, for explicit ids that never call `interaction`
    pub(crate) fn register_hit(&mut self, rect: Rect) {
        self.add_hit(rect);
    }

    fn visible(&self, rect: Rect) -> Option<Rect> {
        match self.clip {
            Some(clip) => clip.intersect(rect),
            None => Some(rect),
        }
    }

    /// Wheel movement for this widget this frame
    pub fn scroll_delta(&mut self, rect: Rect) -> Point {
        if let Some(rect) = self.visible(rect) {
            self.hit_map.add_scroll(self.id, rect);
        }
        self.pointer.scroll_delta(self.id)
    }
}

/// Passed to `accessibility`.
pub struct AccessibilityContext {}

pub trait Widget: Capabilities {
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_frame_in_keeps_the_shortest() {
        let mut store = Store::default();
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
            FrameInfo {
                dt: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );

        cx.request_frame_in(Duration::from_millis(500));
        cx.request_frame_in(Duration::from_millis(100));
        cx.request_frame_in(Duration::from_millis(300));

        assert_eq!(cx.wake_after, Some(Duration::from_millis(100)));
    }

    #[test]
    fn clip_edges_without_a_clip_changes_nothing() {
        assert_eq!(clip_edges(None, [1.0, 2.0, 3.0, 4.0]), [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn clip_edges_keeps_the_overlap() {
        let clip = Some(Rect::new(10.0, 10.0, 20.0, 20.0)); // 10..30
        assert_eq!(
            clip_edges(clip, [0.0, 15.0, 20.0, 100.0]),
            [10.0, 15.0, 20.0, 30.0]
        );
    }

    #[test]
    fn clip_edges_gives_an_inverted_rect_when_nothing_overlaps() {
        let clip = Some(Rect::new(10.0, 10.0, 20.0, 20.0));
        let out = clip_edges(clip, [50.0, 50.0, 60.0, 60.0]);
        assert!(out[2] <= out[0] || out[3] <= out[1]);
    }
}
