use crate::geometry::{Point, Rect};
use crate::id::Id;

/// Who's under the pointer? Good questions.
/// Filled while painting, read next frame
#[derive(Default)]
pub struct HitMap {
    // TODO: non-rect widgets
    entries: Vec<(Id, Rect)>,
    scroll_regions: Vec<(Id, Rect)>,
}

impl HitMap {
    pub fn new() -> HitMap {
        HitMap::default()
    }

    /// Frame start - clears last frame's entries
    pub fn clear(&mut self) {
        self.entries.clear();
        self.scroll_regions.clear();
    }

    pub fn add_scroll(&mut self, id: Id, rect: Rect) {
        self.scroll_regions.push((id, rect));
    }

    pub fn hit_scroll(&self, point: Point) -> Option<Id> {
        self.scroll_regions
            .iter()
            .rev()
            .find(|(_, r)| r.contains(point))
            .map(|(id, _)| *id)
    }

    /// Add a widget
    pub fn add(&mut self, id: Id, rect: Rect) {
        if self.entries.last() == Some(&(id, rect)) {
            return;
        }
        self.entries.push((id, rect));
    }

    /// Topmost widget in a point
    pub fn hit(&self, point: Point) -> Option<Id> {
        self.entries
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(point))
            .map(|(id, _)| *id)
    }

    /// Every id registered this frame, in paint order
    pub(crate) fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.entries.iter().map(|(id, _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    #[test]
    fn topmost_wins() {
        let mut map = HitMap::new();
        map.add(Id::new("back"), Rect::new(0.0, 0.0, 100.0, 100.0));
        map.add(Id::new("front"), Rect::new(50.0, 50.0, 100.0, 100.0));

        assert_eq!(map.hit(at(10.0, 10.0)), Some(Id::new("back")));
        assert_eq!(map.hit(at(60.0, 60.0)), Some(Id::new("front")));
        assert_eq!(map.hit(at(500.0, 500.0)), None);
    }

    #[test]
    fn shared_edge_belongs_to_one_widget() {
        let mut map = HitMap::new();
        map.add(Id::new("left"), Rect::new(0.0, 0.0, 10.0, 10.0));
        map.add(Id::new("right"), Rect::new(10.0, 0.0, 10.0, 10.0));

        assert_eq!(map.hit(at(10.0, 5.0)), Some(Id::new("right")));
        assert_eq!(map.hit(at(9.9, 5.0)), Some(Id::new("left")));
    }

    #[test]
    fn registering_the_same_widget_twice_in_a_row_keeps_one_entry() {
        let mut map = HitMap::new();
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        map.add(Id::new("a"), rect);
        map.add(Id::new("a"), rect);
        assert_eq!(map.ids().count(), 1);
    }
}
