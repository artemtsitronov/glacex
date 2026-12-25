use std::cell::Cell;

#[cfg(feature = "accessibility")]
use super::AccessibilityContext;
use super::axis::Axis;
use super::placement::{constraints_inside, measure_child, rect_in_slot, size_around};
use super::{LayoutContext, PaintContext, ScrollFrame, Widget};
use crate::Theme;
use crate::advanced::{State, Style, StyleMask, Widget as WidgetDerive};
use crate::animation::{Motion, animate_towards};
use crate::draw_queue::ShapeElement;
use crate::geometry::{
    Constraints, MeasurablePath, Point, Rect, Size, snap_rect_to_device_pixels,
    snap_to_device_pixel,
};
use crate::id::Id;
use crate::input::{Movement, ScrollRoom};
use crate::layout::{Edges, LayoutProps, Length};
use crate::scrolling::{
    ScrollAnim, ScrollAxisState, compute_geometry, handle_drag, nearest_offset_showing,
    offset_showing,
};
use crate::store::Store;
use crate::style::{Color, Fill, StateWeights, Stateful};

const PAGE: f32 = 0.9;
const LINE: f32 = 40.0;

#[derive(State, Debug, Clone, Default)]
pub struct ScrollViewState {
    #[state(copy)]
    offset: Point,
    #[state(readonly, copy)]
    max_offset: Point,
}

impl ScrollViewState {
    pub(super) fn jump_to(&mut self, offset: Point) {
        self.offset = offset;
    }
}

#[derive(Style, Debug, Clone)]
pub struct ScrollViewStyle {
    track_fill: Stateful<Fill>,
    thumb_fill: Stateful<Fill>,
    set: StyleMask,
}

impl ScrollViewStyle {
    pub fn from_theme(theme: Theme) -> Self {
        let thumb = |alpha| Fill::Solid(theme.text_primary.with_alpha(alpha));
        ScrollViewStyle {
            track_fill: Stateful::new(Fill::Solid(Color::TRANSPARENT)),
            thumb_fill: Stateful::new(thumb(0.35))
                .hovered(thumb(0.6))
                .pressed(thumb(0.75)),
            set: StyleMask::NONE,
        }
    }
}

struct Scroller {
    position: ScrollAxisState,
    before_input: f32,
    shown: f32,
    visibility: ScrollAnim,
}

impl Scroller {
    fn new() -> Scroller {
        Scroller {
            position: ScrollAxisState::default(),
            before_input: 0.0,
            shown: 0.0,
            visibility: ScrollAnim::new(),
        }
    }
}

struct Scrollers {
    horizontal: Scroller,
    vertical: Scroller,
}

struct AxisScroll {
    axis: Axis,
    start: f32,
    limit: f32,
    wheel: f32,
    precise_wheel: f32,
    end_gap: f32,
}

struct AxisOffset {
    shown: f32,
    target: f32,
}

#[derive(WidgetDerive)]
pub struct ScrollView {
    id: Option<Id>,
    disabled: bool,
    focusable: bool,
    default_focused: bool,
    layout: LayoutProps,
    style: ScrollViewStyle,
    vertical: bool,
    horizontal: bool,
    default_offset: Point,
    content_size: Cell<Size>,
    children: Vec<Box<dyn Widget>>,
}

impl ScrollView {
    pub fn new(content: impl Widget + 'static) -> Self {
        ScrollView {
            id: None,
            disabled: false,
            focusable: true,
            default_focused: false,
            layout: LayoutProps::default(),
            style: ScrollViewStyle::new(),
            vertical: true,
            horizontal: false,
            default_offset: Point::default(),
            content_size: Cell::default(),
            children: vec![Box::new(content)],
        }
    }

    pub fn vertical(mut self, vertical: bool) -> Self {
        self.vertical = vertical;
        self
    }

    pub fn horizontal(mut self, horizontal: bool) -> Self {
        self.horizontal = horizontal;
        self
    }

    pub fn default_offset(mut self, offset: Point) -> Self {
        self.default_offset = offset;
        self
    }

    fn content_padding(&self) -> Edges {
        self.layout.padding_or(Edges::default())
    }

    fn measure_content(&self, context: &mut LayoutContext, viewport: Size) -> Size {
        let content = self.children[0].as_ref();
        let inside = constraints_inside(Constraints::loose(viewport), self.content_padding()).max;
        let along = |scrolls: bool, length: f32| if scrolls { f32::INFINITY } else { length };
        let mut size = measure_child(
            content,
            context,
            Constraints::loose(Size {
                width: along(self.horizontal, inside.width),
                height: along(self.vertical, inside.height),
            }),
        );
        let layout = content.layout_props();
        if layout.width == Length::Fill && inside.width.is_finite() {
            size.width = size.width.max(inside.width);
        }
        if layout.height == Length::Fill && inside.height.is_finite() {
            size.height = size.height.max(inside.height);
        }
        size
    }

    fn max_offset(&self, viewport: Size, scale_factor: f32) -> Point {
        let content = self.content_size.get();
        let along = |scrolls: bool, content: f32, viewport: f32| {
            let overflow = content - viewport;
            if scrolls && overflow * scale_factor >= 0.5 {
                overflow
            } else {
                0.0
            }
        };
        Point {
            x: along(self.horizontal, content.width, viewport.width),
            y: along(self.vertical, content.height, viewport.height),
        }
    }

    fn scroll_axis(
        &self,
        context: &mut PaintContext<'_>,
        rect: Rect,
        style: &ScrollViewStyle,
        scroll: AxisScroll,
    ) -> AxisOffset {
        let AxisScroll { axis, limit, .. } = scroll;
        let metrics = context.theme().metrics;
        let (thickness, inset) = (metrics.scrollbar_thumb, metrics.scrollbar_inset);
        let viewport = axis.main(rect.size);
        let content = viewport + limit;
        let track_start = axis.along(rect.origin) + inset;
        let track_length = (viewport - inset * 2.0 - scroll.end_gap).max(0.0);
        let input = context.scrollbar_input(axis);
        let pointer = axis.along(input.pointer);
        let movements = context.key_movements(axis);
        let delta_time = context.delta_time();
        let scale_factor = context.scale_factor();

        let scrollers = context.state_or_init(|| Scrollers {
            horizontal: Scroller::new(),
            vertical: Scroller::new(),
        });
        let scroller = match axis {
            Axis::Horizontal => &mut scrollers.horizontal,
            Axis::Vertical => &mut scrollers.vertical,
        };
        let position = &mut scroller.position;
        let shown = &mut scroller.shown;
        if scroll.start != *shown {
            *shown = scroll.start;
            position.scroll_to(scroll.start, limit);
        }
        scroller.before_input = position.offset();
        position.scroll_to(position.offset() - scroll.wheel, limit);
        *shown = (*shown - scroll.precise_wheel).clamp(0.0, limit);
        for movement in movements {
            let target = match movement {
                Movement::Lines(count) => position.offset() + count * LINE,
                Movement::Pages(count) => position.offset() + count * viewport * PAGE,
                Movement::Start => 0.0,
                Movement::End => limit,
            };
            position.scroll_to(target, limit);
        }

        let geometry = compute_geometry(viewport, content, track_length, *shown);
        let thumb_start = track_start + geometry.thumb_position_along_track;
        let thumb = thumb_start..thumb_start + geometry.thumb_size;
        let pressed_at = input.pressed_at.map(|point| axis.along(point));
        if pressed_at.is_some_and(|press| thumb.contains(&press)) {
            position.scroll_to(*shown, limit);
        }
        handle_drag(
            position,
            &geometry,
            track_start,
            pointer,
            pressed_at.is_some(),
            input.pressed,
            pressed_at.is_some_and(|press| thumb.contains(&press)),
        );
        if let Some(press) = pressed_at
            && !thumb.contains(&press)
        {
            let page = (viewport * PAGE).copysign(press - thumb_start);
            position.scroll_to(position.offset() + page, limit);
        }

        let target = position.offset();
        let dragging = position.dragging();
        *shown = if dragging || (*shown - target).abs() * scale_factor < 0.5 {
            target
        } else {
            animate_towards(*shown, target, delta_time, Motion::SNAPPY)
        };
        let offset = AxisOffset {
            shown: *shown,
            target,
        };
        let moving = offset.shown != target;
        let active = position.take_activity() || moving || dragging || input.view_hovered;
        let visibility =
            scroller
                .visibility
                .update(limit > 0.0 && active, delta_time, Motion::SNAPPY);
        if moving || !scroller.visibility.is_settled() {
            context.request_frame();
        }
        if limit <= 0.0 {
            return offset;
        }

        let far_edge = match axis {
            Axis::Horizontal => rect.bottom(),
            Axis::Vertical => rect.right(),
        };
        let bar = |start: f32, length: f32| Rect {
            origin: axis.point(start, far_edge - inset - thickness),
            size: axis.size(length, thickness),
        };
        let zone = bar(track_start, track_length).inflate(inset);
        context.hit_above_children(context.scrollbar_id(axis), zone);
        if visibility <= 0.0 {
            return offset;
        }

        let geometry = compute_geometry(viewport, content, track_length, offset.shown);
        let thumb_start = track_start + geometry.thumb_position_along_track;
        let on_thumb = (thumb_start..thumb_start + geometry.thumb_size).contains(&pointer);
        let weights = |hovered: bool| {
            StateWeights::IDLE
                .hovered(StateWeights::when(hovered))
                .pressed(StateWeights::when(dragging))
        };
        for (start, length, fill) in [
            (
                track_start,
                track_length,
                style.track_fill.resolve(weights(input.bar_hovered)),
            ),
            (
                thumb_start,
                geometry.thumb_size,
                style
                    .thumb_fill
                    .resolve(weights(input.bar_hovered && on_thumb)),
            ),
        ] {
            let path = MeasurablePath::rect(
                snap_rect_to_device_pixels(bar(start, length), scale_factor),
                [thickness / 2.0; 4],
            );
            context.draw_above_children(ShapeElement::new(path, fill.fade(visibility)));
        }
        offset
    }
}

pub(crate) fn delta_showing(viewport: Rect, rect: Rect) -> (Point, Rect) {
    let show = |axis: Axis| {
        let size = axis.main(viewport.size);
        let origin = axis.along(viewport.origin);
        let start = axis.along(rect.origin) - origin;
        let end = start + axis.main(rect.size);
        let delta = -nearest_offset_showing(start, end, 0.0, size);
        let inside = |edge: f32| (edge + delta).clamp(0.0, size);
        (delta, origin + inside(start), inside(end) - inside(start))
    };
    let (delta_x, x, width) = show(Axis::Horizontal);
    let (delta_y, y, height) = show(Axis::Vertical);
    let delta = Point {
        x: delta_x,
        y: delta_y,
    };
    let shown = Rect {
        origin: Point { x, y },
        size: Size { width, height },
    };
    (delta, shown)
}

pub(crate) fn show_in_view(store: &mut Store, frame: &ScrollFrame, rect: Rect) -> Rect {
    let Some(scrollers) = store.get::<Scrollers>(frame.id) else {
        return rect;
    };
    let show = |axis: Axis, scroller: &mut Scroller| {
        let position = &mut scroller.position;
        let origin = axis.along(frame.rect.origin);
        let viewport = axis.main(frame.rect.size);
        let limit = axis.along(frame.max_offset);
        let start = axis.along(rect.origin) - origin + axis.along(frame.offset);
        let end = start + axis.main(rect.size);
        let before = scroller.before_input.clamp(0.0, limit);
        let revealing = offset_showing(start, end, before, viewport, limit);
        position.scroll_to(position.offset() + revealing - before, limit);
        let inside = |edge: f32| (edge - revealing).clamp(0.0, viewport);
        (origin + inside(start), inside(end) - inside(start))
    };
    let (x, width) = show(Axis::Horizontal, &mut scrollers.horizontal);
    let (y, height) = show(Axis::Vertical, &mut scrollers.vertical);
    Rect {
        origin: Point { x, y },
        size: Size { width, height },
    }
}

pub(super) fn stop_at(store: &mut Store, id: Id, offset: Point) {
    store
        .get_or_insert_with(id, ScrollViewState::default)
        .jump_to(offset);
    if let Some(scrollers) = store.get::<Scrollers>(id) {
        let Scrollers {
            horizontal,
            vertical,
        } = scrollers;
        for (scroller, offset) in [(horizontal, offset.x), (vertical, offset.y)] {
            scroller.shown = offset;
            scroller.position.scroll_to(offset, f32::INFINITY);
        }
    }
}

fn clamp_offset(offset: Point, max_offset: Point) -> Point {
    Point {
        x: offset.x.max(0.0).min(max_offset.x),
        y: offset.y.max(0.0).min(max_offset.y),
    }
}

impl Widget for ScrollView {
    fn measure(&self, context: &mut LayoutContext, constraints: Constraints) -> Size {
        let content = self.measure_content(context, constraints.max);
        constraints.constrain(size_around(content, self.content_padding()))
    }

    fn paint(&self, context: &mut PaintContext<'_>, rect: Rect) {
        let scale_factor = context.scale_factor();
        let max_offset = self.max_offset(rect.size, scale_factor);
        let wheel = context.wheel_delta();
        let precise_wheel = context.precise_wheel_delta();
        let default_offset = self.default_offset;

        let state = context.state_or_init(|| ScrollViewState {
            offset: default_offset,
            ..ScrollViewState::default()
        });
        let before = clamp_offset(state.offset, max_offset);
        let style = self
            .style
            .clone()
            .merge_onto(ScrollViewStyle::from_theme(context.theme()));
        let metrics = context.theme().metrics;
        let end_gap = if max_offset.x > 0.0 && max_offset.y > 0.0 {
            metrics.scrollbar_thumb + metrics.scrollbar_inset
        } else {
            0.0
        };
        let [x, y] = [Axis::Horizontal, Axis::Vertical].map(|axis| {
            let scroll = AxisScroll {
                axis,
                start: axis.along(before),
                limit: axis.along(max_offset),
                wheel: axis.along(wheel),
                precise_wheel: axis.along(precise_wheel),
                end_gap,
            };
            self.scroll_axis(context, rect, &style, scroll)
        });
        let offset = Point {
            x: x.shown,
            y: y.shown,
        };
        let state = context.state_or_init(ScrollViewState::default);
        state.offset = offset;
        state.max_offset = max_offset;
        if offset != before {
            context.request_frame();
        }

        context.ignore_activation();
        context.add_scroll_region(
            rect,
            ScrollRoom {
                left: x.target > 0.0,
                right: x.target < max_offset.x,
                up: y.target > 0.0,
                down: y.target < max_offset.y,
            },
            !context.is_disabled(),
        );
        #[cfg(debug_assertions)]
        context.scroll_content(self.horizontal, self.vertical);
        context.clip_children(rect);
        let offset = Point {
            x: snap_to_device_pixel(offset.x, scale_factor),
            y: snap_to_device_pixel(offset.y, scale_factor),
        };
        context.add_scroll_frame(rect, offset, max_offset);
        context.offset_children(Point {
            x: -offset.x,
            y: -offset.y,
        });
    }

    fn children(&self) -> &[Box<dyn Widget>] {
        &self.children
    }

    fn arrange(&self, context: &mut LayoutContext, rect: Rect) -> Vec<Rect> {
        let padding = self.content_padding();
        let size = self.measure_content(context, rect.size);
        self.content_size.set(size_around(size, padding));
        let slot = Rect {
            origin: Point {
                x: rect.origin.x + padding.left,
                y: rect.origin.y + padding.top,
            },
            size,
        };
        vec![rect_in_slot(self.children[0].as_ref(), slot)]
    }

    #[cfg(feature = "accessibility")]
    fn accessibility(&self, context: &mut AccessibilityContext) {
        if let Some(state) = context.state::<ScrollViewState>() {
            let (offset, max_offset) = (state.offset, state.max_offset);
            context.set_scroll(offset, max_offset);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Theme;
    use crate::test_util::{FakeText, fixed, rect};
    use crate::widget::{Column, Row};

    fn content_rect(view: &ScrollView) -> Rect {
        let mut text = FakeText::new();
        let mut context = LayoutContext::new(&mut text, Theme::default());
        view.arrange(&mut context, rect(0.0, 0.0, 50.0, 50.0))[0]
    }

    #[test]
    fn wrapped_content_wraps_at_the_viewport_and_grows_along_the_scroll_axis() {
        let boxes = || (0..5).map(|_| fixed(20.0, 20.0));
        let row = Row::new().gap(0).wrap(true).children(boxes());
        assert_eq!(
            content_rect(&ScrollView::new(row)).size,
            Size {
                width: 40.0,
                height: 60.0
            }
        );
        let column = Column::new().gap(0).wrap(true).children(boxes());
        let view = ScrollView::new(column).horizontal(true).vertical(false);
        assert_eq!(
            content_rect(&view).size,
            Size {
                width: 60.0,
                height: 40.0
            }
        );
    }

    #[test]
    fn filling_content_fills_the_viewport_but_never_shrinks() {
        let height = |natural: f32| {
            let content = fixed(10.0, natural).height(Length::Fill);
            content_rect(&ScrollView::new(content)).height()
        };
        assert_eq!(height(20.0), 50.0);
        assert_eq!(height(80.0), 80.0);
    }
}
