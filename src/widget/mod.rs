mod axis;
mod button;
mod checkbox;
mod column;
mod label;
mod optional;
mod placement;
mod row;
mod scroll_view;
mod text_area;
mod text_field;
mod text_input;

pub use button::{Button, ButtonStyle};
pub use checkbox::{Checkbox, CheckboxState, CheckboxStyle};
pub use column::Column;
pub use label::Label;
pub use row::Row;
pub use scroll_view::{ScrollView, ScrollViewState, ScrollViewStyle};
pub use text_area::{TextArea, TextAreaState, TextAreaStyle};
pub use text_input::{TextInput, TextInputState, TextInputStyle};

pub(crate) use axis::Axis;
pub(crate) use placement::root_rect;
pub(crate) use text_field::{EditContext, FieldStep, FieldWheel, TextField};

use std::sync::Arc;
use std::time::Duration;

use glyphon::{Buffer, FontSystem};

use crate::advanced::Capabilities;
use crate::draw_queue::{DrawElement, DrawQueue, Layer, QueuedText, ShapeElement, TextElement};
use crate::geometry::{Constraints, MeasurablePath, Rect, Size};
use crate::id::Id;
use crate::input::HitMap;
use crate::input::Mouse;
use crate::input::{
    Activation, Focus, FocusFrame, HitEntry, Interaction, KeyPress, Movement, Platform, Pointer,
    ScrollRoom,
};
#[cfg(debug_assertions)]
use crate::layout::{LayoutProps, Length};
use crate::store::Store;
use crate::style::{Border, CursorIcon, Fill};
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

pub(crate) type ClickAction = fn(&mut Store, Id);
type FontPaint = Box<dyn FnOnce(&mut PaintContext<'_>, &mut FontSystem)>;
pub(crate) type FindTextField = fn(&mut Store, Id) -> Option<&mut TextField>;

struct Appeared;

#[derive(Clone, Copy, Default)]
pub(crate) struct Ancestors {
    pointer_owner: Option<Id>,
    focus_target: Option<Id>,
    scroll_region: Option<usize>,
    scroll_frame: Option<usize>,
    #[cfg(debug_assertions)]
    unbounded_width: bool,
    #[cfg(debug_assertions)]
    unbounded_height: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct ScrollFrame {
    pub(crate) id: Id,
    pub(crate) rect: Rect,
    pub(crate) offset: Point,
    pub(crate) max_offset: Point,
    scrolls_itself: bool,
    parent: Option<usize>,
}

struct FocusOutline {
    rect: Rect,
    corner_radius: [f32; 4],
}

#[derive(Default)]
pub(crate) struct AboveChildren {
    hits: Vec<(Id, Rect)>,
    shapes: Vec<ShapeElement>,
}

pub(crate) struct ScrollbarInput {
    pub(crate) pointer: Point,
    pub(crate) pressed_at: Option<Point>,
    pub(crate) pressed: bool,
    pub(crate) bar_hovered: bool,
    pub(crate) view_hovered: bool,
}

pub struct PaintContext<'a> {
    store: &'a mut Store,
    pointer: &'a Pointer,
    mouse: &'a Mouse,
    hit_map: &'a mut HitMap,
    draw_queue: &'a mut DrawQueue,
    layer: Layer,
    raised_children: Vec<usize>,
    id: Id,
    frame_info: FrameInfo,
    pub(crate) wants_frame: bool,
    pub(crate) wake_after: Option<Duration>,
    child_offset: Point,
    clip: Option<Rect>,
    child_clip: Option<Rect>,
    above_children: AboveChildren,
    pub(crate) hidden_ids: Vec<Id>,
    pub(crate) live_ids: Vec<Id>,
    #[cfg(debug_assertions)]
    pub(crate) explicit_ids: crate::runtime::ExplicitIds,
    disabled: bool,
    pub(crate) disabled_ids: Vec<Id>,
    focus: Option<&'a Focus>,
    pub(crate) window_inactive: bool,
    pub(crate) composition_area: Option<(Id, Rect)>,
    pub(crate) focus_frame: FocusFrame,
    pub(crate) click_actions: Vec<(Id, ClickAction)>,
    pub(crate) text_fields: Vec<(Id, FindTextField)>,
    ancestors: Ancestors,
    is_interactive: bool,
    is_hit_testable: bool,
    cursor_icon: Option<CursorIcon>,
    pub(crate) cursor_icons: Vec<(Id, CursorIcon)>,
    #[cfg(debug_assertions)]
    pub(crate) unreachable_cursors: Vec<(Id, String)>,
    #[cfg(debug_assertions)]
    pub(crate) unscrollable_views: Vec<(Id, String)>,
    #[cfg(debug_assertions)]
    pub(crate) unnamed_fields: Vec<(Id, String)>,
    focus_outline: Option<FocusOutline>,
    focus_ring: Option<(Layer, FocusOutline)>,
    font_paint: Option<FontPaint>,
    scroll_frames: Vec<ScrollFrame>,
    #[cfg(feature = "accessibility")]
    pub(crate) accessibility: Option<crate::accessibility::NodeList>,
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
            layer: Layer::BASE,
            raised_children: Vec::new(),
            id: Id::new(""),
            wants_frame: false,
            wake_after: None,
            child_offset: Point::default(),
            frame_info,
            clip: None,
            child_clip: None,
            above_children: AboveChildren::default(),
            hidden_ids: Vec::new(),
            live_ids: Vec::new(),
            #[cfg(debug_assertions)]
            explicit_ids: crate::runtime::ExplicitIds::default(),
            disabled: false,
            disabled_ids: Vec::new(),
            focus: None,
            window_inactive: false,
            composition_area: None,
            focus_frame: FocusFrame::default(),
            click_actions: Vec::new(),
            text_fields: Vec::new(),
            ancestors: Ancestors::default(),
            is_interactive: false,
            is_hit_testable: false,
            cursor_icon: None,
            cursor_icons: Vec::new(),
            #[cfg(debug_assertions)]
            unreachable_cursors: Vec::new(),
            #[cfg(debug_assertions)]
            unscrollable_views: Vec::new(),
            #[cfg(debug_assertions)]
            unnamed_fields: Vec::new(),
            focus_outline: None,
            focus_ring: None,
            font_paint: None,
            scroll_frames: Vec::new(),
            #[cfg(feature = "accessibility")]
            accessibility: None,
        }
    }

    pub(crate) fn widget_id(&self) -> Id {
        self.id
    }

    #[cfg(feature = "accessibility")]
    pub(crate) fn store_mut(&mut self) -> &mut Store {
        self.store
    }

    pub(crate) fn set_focus(&mut self, focus: &'a Focus) {
        self.focus = Some(focus);
    }

    pub(crate) fn ancestors(&self) -> Ancestors {
        self.ancestors
    }

    pub(crate) fn set_ancestors(&mut self, ancestors: Ancestors) {
        self.ancestors = ancestors;
    }

    pub(crate) fn begin_widget(&mut self, id: Id) {
        self.id = id;
        self.is_interactive = false;
        self.is_hit_testable = false;
        self.cursor_icon = None;
        self.focus_outline = None;
    }

    pub(crate) fn declare_focusable(&mut self, default_focused: bool) {
        let mut is_new = false;
        self.state_or_init(|| {
            is_new = true;
            Appeared
        });
        if self.disabled {
            return;
        }
        self.ancestors.focus_target = Some(self.id);
        self.focus_frame.order.push(self.id);
        if is_new && default_focused && self.focus_frame.first_default.is_none() {
            self.focus_frame.first_default = Some(self.id);
        }
    }

    pub(crate) fn finish_widget(&mut self, rect: Rect, focusable: bool) {
        if self.is_interactive {
            self.ancestors.pointer_owner = Some(self.id);
        }
        self.finish_cursor_icon();
        if focusable
            && !self.disabled
            && let Some(region) = self.ancestors.scroll_region
        {
            self.hit_map.add_focus_region(self.id, region);
        }
        let outline = self.focus_outline.take().unwrap_or(FocusOutline {
            rect,
            corner_radius: [self.theme().metrics.radius_sm; 4],
        });
        let metrics = self.theme().metrics;
        let gap = metrics.focus_ring_offset;
        let outer = outline.rect.inflate(gap + metrics.focus_ring_width);
        if self.focus.is_some_and(|focus| focus.reveals(self.id)) {
            self.scroll_into_view(outer);
        }
        let shows_ring = self.focus.is_some_and(|focus| focus.shows_ring(self.id));
        if focusable && !self.disabled && shows_ring && self.visible(rect).is_some() {
            self.focus_ring = self.visible(outer).map(|rect| {
                let corner_radius = outline.corner_radius.map(|radius| radius + gap);
                let ring = FocusOutline {
                    rect,
                    corner_radius,
                };
                (self.layer, ring)
            });
        }
    }

    fn finish_cursor_icon(&mut self) {
        let Some(icon) = self.cursor_icon.take() else {
            return;
        };
        if !self.is_hit_testable {
            #[cfg(debug_assertions)]
            self.unreachable_cursors
                .push((self.id, self.explicit_ids.path()));
        } else if !self.disabled || icon == CursorIcon::NotAllowed {
            self.cursor_icons.push((self.id, icon));
        }
    }

    #[cfg(debug_assertions)]
    fn expect_name(&mut self, name: Option<&str>) {
        if name.is_none() {
            self.unnamed_fields
                .push((self.id, self.explicit_ids.path()));
        }
    }

    #[cfg(not(debug_assertions))]
    fn expect_name(&mut self, _name: Option<&str>) {}

    fn scroll_into_view(&mut self, mut rect: Rect) {
        let mut next = self.ancestors.scroll_frame;
        while let Some(frame) = next.map(|index| self.scroll_frames[index]) {
            next = frame.parent;
            if frame.id == self.id {
                continue;
            }
            if frame.scrolls_itself {
                let (delta, shown) = scroll_view::delta_showing(frame.rect, rect);
                rect = shown;
                if delta != Point::default() {
                    self.focus_frame.reveal_deltas.push((frame.id, delta));
                }
            } else {
                rect = scroll_view::show_in_view(self.store, &frame, rect);
            }
            self.request_frame();
        }
    }

    pub(crate) fn draw_focus_ring(&mut self, window: Rect) {
        let Some((layer, ring)) = self.focus_ring.take() else {
            return;
        };
        let Some(outer) = ring.rect.intersect(window) else {
            return;
        };
        let theme = self.theme();
        let width = theme.metrics.focus_ring_width;
        let mut shape = ShapeElement::new(
            MeasurablePath::rect(outer.inflate(-width), ring.corner_radius),
            Fill::Solid(theme.focus_border.with_alpha(0.0)),
        );
        shape.border = Border::new(width, theme.focus_border);
        self.draw_queue.push(layer, DrawElement::Shape(shape));
    }

    pub(crate) fn outline_focus(&mut self, rect: Rect, corner_radius: [f32; 4]) {
        self.focus_outline = Some(FocusOutline {
            rect,
            corner_radius,
        });
    }

    pub(crate) fn on_click(&mut self, action: ClickAction) {
        if !self.click_actions.iter().any(|(id, _)| *id == self.id) {
            self.click_actions.push((self.id, action));
        }
    }

    pub(crate) fn paint_with_fonts(
        &mut self,
        paint: impl FnOnce(&mut PaintContext<'_>, &mut FontSystem) + 'static,
    ) {
        self.font_paint = Some(Box::new(paint));
    }

    pub(crate) fn finish_font_paint(&mut self, context: &mut LayoutContext) {
        if let Some(paint) = self.font_paint.take() {
            paint(self, context.text.font_system());
        }
    }

    pub(crate) fn add_text_field(&mut self, find: FindTextField, single_line: bool) {
        self.text_fields.push((self.id, find));
        self.focus_frame.text_fields.push(self.id);
        self.focus_frame.composing_fields.push(self.id);
        self.take_keys(move |press| text_field::takes(press, Platform::CURRENT, single_line));
    }

    pub(crate) fn set_composition_area(&mut self, field: Id, area: Rect) {
        self.composition_area = Some((field, area));
    }

    pub(crate) fn add_read_only_text_field(&mut self, find: FindTextField, single_line: bool) {
        self.text_fields.push((self.id, find));
        self.focus_frame.text_fields.push(self.id);
        self.take_keys(move |press| {
            text_field::takes_read_only(press, Platform::CURRENT, single_line)
        });
    }

    pub fn is_focused(&self) -> bool {
        self.focus
            .is_some_and(|focus| focus.focused() == Some(self.id))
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

    pub fn offset_children(&mut self, offset: Point) {
        self.child_offset = offset;
    }

    #[cfg_attr(not(test), expect(dead_code, reason = "Popup and Modal come next"))]
    pub(crate) fn raise_child(&mut self, index: usize) {
        self.raised_children.push(index);
    }

    pub(crate) fn take_raised_children(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.raised_children)
    }

    pub(crate) fn cover_below(&mut self, id: Id, rect: Rect) {
        self.hit_map.cover(id, rect);
    }

    pub(crate) fn enter_layer_above(&mut self) {
        self.layer = Layer(self.layer.0 + 1);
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

    fn add_hit(&mut self, rect: Rect, interactive: bool) {
        self.is_hit_testable = true;
        let visible = match self.clip {
            Some(clip) => clip.intersect(rect),
            None => Some(rect),
        };
        if let Some(rect) = visible {
            self.hit_map.add_entry(HitEntry {
                id: self.id,
                rect,
                interactive,
                owner: self.ancestors.pointer_owner,
                focus_target: self.ancestors.focus_target,
                is_scrollbar: false,
            });
        } else {
            self.hit_map.add_clipped(self.id);
        }
        if self.disabled {
            self.disabled_ids.push(self.id);
        }
    }

    pub fn interaction(&mut self, rect: Rect) -> Interaction {
        self.is_interactive = true;
        self.add_hit(rect, true);
        let activation = self
            .focus
            .map_or(Activation::default(), |focus| focus.activation(self.id));
        let interaction = self
            .pointer
            .interaction(self.id, self.mouse)
            .with_activation(activation);
        if self.disabled {
            interaction.as_disabled()
        } else {
            interaction
        }
    }

    pub fn set_cursor_icon(&mut self, icon: CursorIcon) {
        self.cursor_icon = Some(icon);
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

    pub(crate) fn take_above_children(&mut self) -> AboveChildren {
        std::mem::take(&mut self.above_children)
    }

    pub(crate) fn paint_above_children(&mut self, above: AboveChildren) {
        for (id, rect) in above.hits {
            if let Some(rect) = self.visible(rect) {
                self.hit_map.add_entry(HitEntry {
                    id,
                    rect,
                    interactive: true,
                    owner: None,
                    focus_target: self.ancestors.focus_target,
                    is_scrollbar: true,
                });
            }
        }
        for shape in above.shapes {
            self.draw_shape(shape);
        }
    }

    pub(crate) fn hit_above_children(&mut self, id: Id, rect: Rect) {
        self.above_children.hits.push((id, rect));
    }

    pub(crate) fn draw_above_children(&mut self, shape: ShapeElement) {
        self.above_children.shapes.push(shape);
    }

    pub(crate) fn scrollbar_id(&self, axis: Axis) -> Id {
        self.id.child(match axis {
            Axis::Vertical => 1,
            Axis::Horizontal => 2,
        })
    }

    pub(crate) fn scrollbar_input(&self, axis: Axis) -> ScrollbarInput {
        let id = self.scrollbar_id(axis);
        let interaction = self.pointer.interaction(id, self.mouse);
        let hovered = self.pointer.hovered_scroll();
        ScrollbarInput {
            pointer: self.mouse.position(),
            pressed_at: self.pointer.pressed_at(id),
            pressed: interaction.held(),
            bar_hovered: interaction.hovered(),
            view_hovered: Some(self.id)
                == match axis {
                    Axis::Vertical => hovered.vertical,
                    Axis::Horizontal => hovered.horizontal,
                },
        }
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
        self.queue_text(element, None);
    }

    pub(crate) fn draw_laid_out_text(&mut self, element: TextElement, laid_out: Arc<Buffer>) {
        self.queue_text(element, Some(laid_out));
    }

    fn queue_text(&mut self, element: TextElement, laid_out: Option<Arc<Buffer>>) {
        let Some(bounds) = clipped(self.clip, element.bounds) else {
            return;
        };
        let text = QueuedText {
            text: element.text,
            style: element.style,
            position: element.position,
            bounds,
            laid_out,
        };
        self.draw_queue.push(self.layer, DrawElement::Text(text));
    }

    pub fn draw_shape(&mut self, mut element: ShapeElement) {
        element.clip = match (self.clip, element.clip) {
            (Some(clip), Some(own)) => match clip.intersect(own) {
                Some(visible) => Some(visible),
                None => return,
            },
            (clip, own) => clip.or(own),
        };
        if element
            .clip
            .is_some_and(|clip| clip.intersect(element.painted_bounds()).is_none())
        {
            return;
        }
        self.draw_queue
            .push(self.layer, DrawElement::Shape(element));
    }

    /// Makes the current widget hit-testable, for explicit ids that never call `interaction`
    pub(crate) fn register_hit(&mut self, rect: Rect) {
        self.add_hit(rect, false);
    }

    fn visible(&self, rect: Rect) -> Option<Rect> {
        match self.clip {
            Some(clip) => clip.intersect(rect),
            None => Some(rect),
        }
    }

    /// Wheel movement for this widget this frame
    pub fn scroll_delta(&mut self, rect: Rect) -> Point {
        self.add_scroll_region(rect, ScrollRoom::EVERYWHERE, false);
        self.pointer.unturned_scroll_delta(self.id)
    }

    pub fn reveal_delta(&mut self, rect: Rect) -> Point {
        self.push_scroll_frame(ScrollFrame {
            id: self.id,
            rect,
            offset: Point::default(),
            max_offset: Point::default(),
            scrolls_itself: true,
            parent: self.ancestors.scroll_frame,
        });
        self.focus
            .map_or(Point::default(), |focus| focus.reveal_delta(self.id))
    }

    pub fn take_keys(&mut self, takes: impl Fn(&KeyPress) -> bool + 'static) -> Vec<KeyPress> {
        if self.disabled {
            return Vec::new();
        }
        let id = self.id;
        let rules = &mut self.focus_frame.key_rules;
        let rule = rules.iter().filter(|(owner, _)| *owner == id).count();
        rules.push((id, Box::new(takes)));
        self.focus
            .map(|focus| focus.taken_presses(id, rule))
            .unwrap_or_default()
    }

    pub(crate) fn ignore_activation(&mut self) {
        self.focus_frame.without_activation.push(self.id);
    }

    pub(crate) fn key_movements(&self, axis: Axis) -> Vec<Movement> {
        self.focus
            .map(|focus| focus.scrolls(self.id, axis).collect())
            .unwrap_or_default()
    }

    pub(crate) fn wheel_delta(&self) -> Point {
        self.pointer.scroll_delta(self.id)
    }

    pub(crate) fn field_wheel(&self) -> FieldWheel {
        let whole = self.pointer.wheel();
        let sideways = whole.x.abs() > whole.y.abs();
        let along = |wheel: Point| if sideways { wheel.x } else { wheel.y };
        FieldWheel {
            sideways,
            delta: along(self.wheel_delta()),
            precise: along(self.precise_wheel_delta()),
        }
    }
    pub(crate) fn precise_wheel_delta(&self) -> Point {
        self.pointer.precise_scroll_delta(self.id)
    }

    #[cfg(test)]
    pub(crate) fn scroll_delta_within(&mut self, rect: Rect, room: ScrollRoom) -> Point {
        self.add_scroll_region(rect, room, false);
        self.wheel_delta()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn limit_by(&mut self, layout: &LayoutProps) {
        self.ancestors.unbounded_width &= !matches!(layout.width, Length::Fixed(_));
        self.ancestors.unbounded_height &= !matches!(layout.height, Length::Fixed(_));
    }

    #[cfg(debug_assertions)]
    pub(crate) fn scroll_content(&mut self, horizontal: bool, vertical: bool) {
        let Ancestors {
            unbounded_width,
            unbounded_height,
            ..
        } = self.ancestors;
        let stuck = (horizontal || vertical)
            && (!horizontal || unbounded_width)
            && (!vertical || unbounded_height);
        if stuck {
            self.unscrollable_views
                .push((self.id, self.explicit_ids.path()));
        }
        self.ancestors.unbounded_width |= horizontal;
        self.ancestors.unbounded_height |= vertical;
    }

    pub(crate) fn add_scroll_frame(&mut self, rect: Rect, offset: Point, max_offset: Point) {
        self.push_scroll_frame(ScrollFrame {
            id: self.id,
            rect,
            offset,
            max_offset,
            scrolls_itself: false,
            parent: self.ancestors.scroll_frame,
        });
    }

    fn push_scroll_frame(&mut self, frame: ScrollFrame) {
        self.scroll_frames.push(frame);
        self.ancestors.scroll_frame = Some(self.scroll_frames.len() - 1);
    }

    pub(crate) fn add_scroll_region(&mut self, rect: Rect, room: ScrollRoom, takes_keys: bool) {
        if let Some(rect) = self.visible(rect) {
            let parent = self.ancestors.scroll_region;
            self.ancestors.scroll_region = Some(
                self.hit_map
                    .add_scroll(self.id, rect, room, takes_keys, parent),
            );
        }
    }
}

/// Passed to `accessibility`.
pub struct AccessibilityContext<'a> {
    #[cfg(feature = "accessibility")]
    pub(crate) store: &'a mut Store,
    #[cfg(feature = "accessibility")]
    pub(crate) id: Id,
    #[cfg(feature = "accessibility")]
    pub(crate) description: crate::accessibility::Description,
    #[cfg(not(feature = "accessibility"))]
    lifetime: std::marker::PhantomData<&'a ()>,
}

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

    #[test]
    fn a_shape_is_skipped_only_when_the_clip_hides_its_soft_edge_too() {
        let drawn = |x: f32| drawn_clips(Some(Rect::new(x, 0.0, 5.0, 5.0)), None).len();
        assert_eq!(drawn(13.0), 1);
        assert_eq!(drawn(15.0), 0);
    }
}
