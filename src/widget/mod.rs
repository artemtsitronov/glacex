mod axis;
mod button;
mod checkbox;
mod column;
mod label;
mod optional;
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

fn clipped(clip: Option<Rect>, rect: Rect) -> Option<Rect> {
    match clip {
        Some(clip) => clip.intersect(rect),
        None => Some(rect),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct FrameInfo {
    pub(crate) delta_time: f32,
    pub(crate) scale_factor: f32,
    pub(crate) theme: Theme,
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
    child_offset: Point,
    clip: Option<Rect>,
    child_clip: Option<Rect>,
    pub(crate) hidden_ids: Vec<Id>,
    pub(crate) live_ids: Vec<Id>,
    #[cfg(debug_assertions)]
    pub(crate) explicit_ids: crate::runtime::ExplicitIds,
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
            child_offset: Point::default(),
            frame_info,
            clip: None,
            child_clip: None,
            hidden_ids: Vec::new(),
            live_ids: Vec::new(),
            #[cfg(debug_assertions)]
            explicit_ids: crate::runtime::ExplicitIds::default(),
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

    pub(crate) fn forget_interaction(&mut self, id: Id) {
        if let Some(interaction) = self.store.get::<Interaction>(id) {
            *interaction = Interaction::default();
        }
    }

    pub(crate) fn keep_live(&mut self, id: Id) {
        self.live_ids.push(id);
    }

    pub(crate) fn set_id(&mut self, id: Id) {
        self.id = id;
    }

    pub fn offset_children(&mut self, offset: Point) {
        self.child_offset = offset;
    }

    pub(crate) fn take_child_offset(&mut self) -> Point {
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

    pub fn delta_time(&self) -> f32 {
        self.frame_info.delta_time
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
        let Some(bounds) = clipped(self.clip, element.bounds) else {
            return;
        };
        element.bounds = bounds;
        self.draw_queue
            .push(Layer::BASE, DrawElement::Text(element));
    }

    pub fn draw_shape(&mut self, mut element: ShapeElement) {
        element.clip = match (self.clip, element.clip) {
            (Some(clip), Some(own)) => match clip.intersect(own) {
                Some(visible) => Some(visible),
                None => return,
            },
            (clip, own) => clip.or(own),
        };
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
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size;

    /// Draw widget inside `rect`
    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect);

    /// Children if any
    fn children(&self) -> &[Box<dyn Widget>] {
        &[]
    }

    /// Where each child goes inside `rect` (same order as children)
    /// Leaf widgets keep default
    fn arrange(&self, _context: &mut LayoutContext, _rect: Rect) -> Vec<Rect> {
        Vec::new()
    }

    /// Description to screen readers (opt)
    fn accessibility(&self, _context: &mut AccessibilityContext) {}

    #[doc(hidden)]
    fn is_absent(&self) -> bool {
        false
    }

    #[doc(hidden)]
    fn child_id(&self, id: Id, index: usize) -> Id {
        id.child(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::MeasurablePath;
    use crate::style::{Color, Fill};

    #[test]
    fn request_frame_in_keeps_the_shortest() {
        let mut store = Store::default();
        let pointer = Pointer::default();
        let mouse = Mouse::default();
        let mut hit_map = HitMap::default();
        let mut draw_queue = DrawQueue::default();
        let mut context = PaintContext::new(
            &mut store,
            &pointer,
            &mouse,
            &mut hit_map,
            &mut draw_queue,
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );

        context.request_frame_in(Duration::from_millis(500));
        context.request_frame_in(Duration::from_millis(100));
        context.request_frame_in(Duration::from_millis(300));

        assert_eq!(context.wake_after, Some(Duration::from_millis(100)));
    }

    fn drawn_clips(context_clip: Option<Rect>, own_clip: Option<Rect>) -> Vec<Option<Rect>> {
        let mut store = Store::default();
        let pointer = Pointer::default();
        let mouse = Mouse::default();
        let mut hit_map = HitMap::default();
        let mut draw_queue = DrawQueue::default();
        let mut context = PaintContext::new(
            &mut store,
            &pointer,
            &mouse,
            &mut hit_map,
            &mut draw_queue,
            FrameInfo {
                delta_time: 0.016,
                scale_factor: 1.0,
                theme: Theme::default(),
            },
        );
        context.set_clip(context_clip);
        let mut shape = ShapeElement::new(
            MeasurablePath::rect(Rect::new(0.0, 0.0, 10.0, 10.0), [0.0; 4]),
            Fill::Solid(Color::RED),
        );
        shape.clip = own_clip;
        context.draw_shape(shape);
        draw_queue
            .iter()
            .map(|(_, element)| match element {
                DrawElement::Shape(shape) => shape.clip,
                DrawElement::Text(_) => panic!("expected a shape"),
            })
            .collect()
    }

    #[test]
    fn a_shape_keeps_whichever_clip_is_set() {
        let clip = Rect::new(0.0, 0.0, 5.0, 5.0);
        assert_eq!(drawn_clips(None, None), vec![None]);
        assert_eq!(drawn_clips(Some(clip), None), vec![Some(clip)]);
        assert_eq!(drawn_clips(None, Some(clip)), vec![Some(clip)]);
    }

    #[test]
    fn a_shape_is_clipped_to_the_overlap_of_both_clips_and_dropped_without_one() {
        let context_clip = Rect::new(0.0, 0.0, 20.0, 20.0);
        assert_eq!(
            drawn_clips(Some(context_clip), Some(Rect::new(10.0, 10.0, 20.0, 20.0))),
            vec![Some(Rect::new(10.0, 10.0, 10.0, 10.0))]
        );
        assert!(drawn_clips(Some(context_clip), Some(Rect::new(30.0, 30.0, 5.0, 5.0))).is_empty());
    }
}
