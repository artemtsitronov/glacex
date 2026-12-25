use crate::animation::Fade;

const MIN_THUMB: f32 = 20.0;
const LINGER_SECONDS: f32 = 0.5;

pub(crate) struct ScrollAnim {
    visibility: Fade,
}

impl ScrollAnim {
    pub(crate) fn new() -> Self {
        ScrollAnim {
            visibility: Fade::holding(LINGER_SECONDS),
        }
    }

    pub(crate) fn update(&mut self, active: bool, delta_time: f32, half_life: f32) -> f32 {
        self.visibility.update(active, delta_time, half_life)
    }

    pub(crate) fn is_settled(&self) -> bool {
        self.visibility.is_settled()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ScrollAxisState {
    offset: f32,
    drag_grab: Option<f32>,
    activity: bool,
}

impl ScrollAxisState {
    pub(crate) fn offset(&self) -> f32 {
        self.offset
    }
    pub(crate) fn dragging(&self) -> bool {
        self.drag_grab.is_some()
    }
    pub(crate) fn mark_activity(&mut self) {
        self.activity = true;
    }
    pub(crate) fn take_activity(&mut self) -> bool {
        std::mem::take(&mut self.activity)
    }
    pub(crate) fn scroll_to(&mut self, offset: f32, max_scroll: f32) {
        let clamped = offset.clamp(0.0, max_scroll);
        if clamped != self.offset {
            self.offset = clamped;
            self.mark_activity();
        }
    }
}

pub(crate) fn offset_showing(
    start: f32,
    end: f32,
    offset: f32,
    viewport: f32,
    max_scroll: f32,
) -> f32 {
    nearest_offset_showing(start, end, offset, viewport).clamp(0.0, max_scroll)
}

pub(crate) fn offset_showing_with_margin(
    start: f32,
    end: f32,
    offset: f32,
    viewport: f32,
    max_scroll: f32,
    margin: f32,
) -> f32 {
    let free = (viewport - (end - start)) / 2.0;
    let margin = margin.min(viewport / 4.0).min(free).max(0.0);
    offset_showing(start - margin, end + margin, offset, viewport, max_scroll)
}

pub(crate) fn nearest_offset_showing(start: f32, end: f32, offset: f32, viewport: f32) -> f32 {
    let viewport_end = offset + viewport;
    let fits_inside = start >= offset && end <= viewport_end;
    let covers_viewport = start <= offset && end >= viewport_end;
    if fits_inside || covers_viewport {
        offset
    } else if start < offset || end - start > viewport {
        start
    } else {
        end - viewport
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollGeometry {
    pub max_scroll: f32,
    pub thumb_size: f32,
    pub thumb_travel: f32,
    pub thumb_position_along_track: f32, // 0 at start of track
}

pub fn compute_geometry(
    box_size: f32,
    content_size: f32,
    track_length: f32,
    offset: f32,
) -> ScrollGeometry {
    if content_size <= 0.0 {
        return ScrollGeometry {
            max_scroll: 0.0,
            thumb_size: track_length,
            thumb_travel: 0.0,
            thumb_position_along_track: 0.0,
        };
    }

    let max_scroll = (content_size - box_size).max(0.0);
    let thumb_size = (box_size / content_size * track_length)
        .max(MIN_THUMB)
        .min(track_length);
    let thumb_travel = (track_length - thumb_size).max(0.0);
    let thumb_position_along_track = if max_scroll > 0.0 {
        (offset / max_scroll) * thumb_travel
    } else {
        0.0
    };
    ScrollGeometry {
        max_scroll,
        thumb_size,
        thumb_travel,
        thumb_position_along_track,
    }
}

pub(crate) fn handle_drag(
    state: &mut ScrollAxisState,
    geometry: &ScrollGeometry,
    track_start: f32,      // screen space
    mouse_along_axis: f32, // screen space
    pressed_this_frame: bool,
    pressed: bool,
    thumb_hovered: bool,
) {
    if !pressed {
        state.drag_grab = None;
    } else if pressed_this_frame && thumb_hovered {
        let thumb_start = track_start + geometry.thumb_position_along_track;
        state.drag_grab = Some(mouse_along_axis - thumb_start);
    }

    if let Some(grab) = state.drag_grab
        && geometry.thumb_travel > 0.0
    {
        let ratio =
            ((mouse_along_axis - track_start - grab) / geometry.thumb_travel).clamp(0.0, 1.0);
        state.scroll_to(ratio * geometry.max_scroll, geometry.max_scroll);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }

    fn geometry(box_size: f32, content: f32, track: f32, offset: f32) -> ScrollGeometry {
        compute_geometry(box_size, content, track, offset)
    }

    #[test]
    fn showing_something_moves_as_little_as_possible() {
        let from_100 = |start, end| offset_showing(start, end, 100.0, 50.0, 400.0);
        assert_eq!(from_100(110.0, 130.0), 100.0);
        assert_eq!(from_100(80.0, 95.0), 80.0);
        assert_eq!(from_100(140.0, 160.0), 110.0);
        assert_eq!(from_100(90.0, 200.0), 100.0);
        assert_eq!(from_100(120.0, 200.0), 120.0);
        assert_eq!(from_100(20.0, 90.0), 20.0);
        assert_eq!(from_100(440.0, 453.0), 400.0);
        assert_eq!(offset_showing(-3.0, 10.0, 20.0, 50.0, 400.0), 0.0);
    }

    #[test]
    fn content_that_fits_cannot_scroll() {
        let g = geometry(100.0, 80.0, 90.0, 0.0);
        assert_eq!(g.max_scroll, 0.0);
        assert_eq!(g.thumb_size, 90.0);
        assert_eq!(g.thumb_travel, 0.0);
        assert_eq!(g.thumb_position_along_track, 0.0);
    }

    #[test]
    fn thumb_is_proportional_and_tracks_offset() {
        let g = geometry(100.0, 400.0, 100.0, 150.0);
        close(g.max_scroll, 300.0);
        close(g.thumb_size, 25.0);
        close(g.thumb_travel, 75.0);
        close(g.thumb_position_along_track, 37.5);
    }

    #[test]
    fn thumb_never_shrinks_below_min_thumb() {
        let g = geometry(10.0, 1000.0, 100.0, 0.0);
        assert_eq!(g.thumb_size, MIN_THUMB);
    }

    #[test]
    fn track_shorter_than_min_thumb_does_not_overflow() {
        let g = geometry(10.0, 1000.0, 15.0, 0.0);
        assert_eq!(g.thumb_size, 15.0);
        assert_eq!(g.thumb_travel, 0.0);
    }

    #[test]
    fn scroll_to_clamps_and_reports_activity_only_when_it_moves() {
        let mut state = ScrollAxisState::default();
        state.scroll_to(500.0, 300.0);
        assert_eq!(state.offset(), 300.0);
        assert!(state.take_activity());
        state.scroll_to(900.0, 300.0); // already at the end
        assert!(!state.take_activity());
        state.scroll_to(-5.0, 300.0);
        assert_eq!(state.offset(), 0.0);
    }

    // track 100 at screen y=10, thumb 25 long, at offset 150 its top is at 10 + 37.5
    fn drag_fixture() -> (ScrollAxisState, ScrollGeometry) {
        let mut state = ScrollAxisState::default();
        state.scroll_to(150.0, 300.0);
        state.take_activity();
        (state, geometry(100.0, 400.0, 100.0, 150.0))
    }

    #[test]
    fn dragging_keeps_the_grab_point_under_the_cursor() {
        let (mut state, g) = drag_fixture();
        let grab_y = 10.0 + 37.5 + 5.0; // pressed 5px below the thumb's top
        handle_drag(&mut state, &g, 10.0, grab_y, true, true, true);
        assert!(state.dragging());
        assert_eq!(state.offset(), 150.0); // pressing alone does not move it

        handle_drag(&mut state, &g, 10.0, 10.0 + 75.0 + 5.0, false, true, true);
        close(state.offset(), 300.0); // thumb's top at the end of the travel
        handle_drag(&mut state, &g, 10.0, 500.0, false, true, true);
        close(state.offset(), 300.0); // clamped past the end
        handle_drag(&mut state, &g, 10.0, -50.0, false, true, true);
        close(state.offset(), 0.0); // clamped past the start
    }

    #[test]
    fn pressing_off_the_thumb_does_not_start_a_drag() {
        let (mut state, g) = drag_fixture();
        handle_drag(&mut state, &g, 10.0, 12.0, true, true, false);
        assert!(!state.dragging());
        assert_eq!(state.offset(), 150.0);
    }

    #[test]
    fn releasing_the_button_ends_the_drag() {
        let (mut state, g) = drag_fixture();
        handle_drag(&mut state, &g, 10.0, 52.5, true, true, true);
        handle_drag(&mut state, &g, 10.0, 52.5, false, false, true);
        assert!(!state.dragging());
    }
}
