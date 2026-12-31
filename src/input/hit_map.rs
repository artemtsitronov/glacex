use crate::geometry::{Point, Rect};
use crate::id::Id;
use crate::input::Movement;
use crate::widget::Axis;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Target {
    interactive: Option<Id>,
    passive: Option<Id>,
}

impl Target {
    pub(crate) fn contains(&self, id: Id) -> bool {
        self.interactive == Some(id) || self.passive == Some(id)
    }

    pub(crate) fn is_some(&self) -> bool {
        self.interactive.is_some() || self.passive.is_some()
    }

    pub(crate) fn innermost_first(&self) -> impl Iterator<Item = Id> {
        self.passive.into_iter().chain(self.interactive)
    }

    pub(crate) fn common(&self, other: Target) -> Target {
        Target {
            interactive: self
                .interactive
                .filter(|_| self.interactive == other.interactive),
            passive: self.passive.filter(|_| self.passive == other.passive),
        }
    }

    pub(crate) fn without(&self, ids: &HashSet<Id>) -> Target {
        Target {
            interactive: self.interactive.filter(|id| !ids.contains(id)),
            passive: self.passive.filter(|id| !ids.contains(id)),
        }
    }

    pub(crate) fn within(&self, ids: &HashSet<Id>) -> Target {
        Target {
            interactive: self.interactive.filter(|id| ids.contains(id)),
            passive: self.passive.filter(|id| ids.contains(id)),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct HitEntry {
    pub(crate) id: Id,
    pub(crate) rect: Rect,
    pub(crate) interactive: bool,
    pub(crate) owner: Option<Id>,
    pub(crate) focus_target: Option<Id>,
    pub(crate) is_scrollbar: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScrollRoom {
    pub(crate) left: bool,
    pub(crate) right: bool,
    pub(crate) up: bool,
    pub(crate) down: bool,
}

impl ScrollRoom {
    pub(crate) const EVERYWHERE: ScrollRoom = ScrollRoom {
        left: true,
        right: true,
        up: true,
        down: true,
    };

    fn accepts_horizontal(&self, wheel: f32) -> bool {
        (wheel > 0.0 && self.left) || (wheel < 0.0 && self.right)
    }

    fn accepts_vertical(&self, wheel: f32) -> bool {
        (wheel > 0.0 && self.up) || (wheel < 0.0 && self.down)
    }
}

struct ScrollRegion {
    id: Id,
    rect: Rect,
    room: ScrollRoom,
    takes_keys: bool,
    parent: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScrollTargets {
    pub(crate) horizontal: Option<Id>,
    pub(crate) vertical: Option<Id>,
}

/// Who's under the pointer? Good questions.
/// Filled while painting, read next frame
#[derive(Default)]
pub(crate) struct HitMap {
    // TODO: non-rect widgets
    entries: Vec<HitEntry>,
    clipped: Vec<Id>,
    scroll_regions: Vec<ScrollRegion>,
    focus_regions: Vec<(Id, usize)>,
}

impl HitMap {
    pub(crate) fn new() -> HitMap {
        HitMap::default()
    }

    pub(crate) fn add_scroll(
        &mut self,
        id: Id,
        rect: Rect,
        room: ScrollRoom,
        takes_keys: bool,
        parent: Option<usize>,
    ) -> usize {
        self.scroll_regions.push(ScrollRegion {
            id,
            rect,
            room,
            takes_keys,
            parent,
        });
        self.scroll_regions.len() - 1
    }

    pub(crate) fn add_focus_region(&mut self, id: Id, region: usize) {
        self.focus_regions.push((id, region));
    }

    pub(crate) fn key_target(&self, focused: Id, axis: Axis, movement: Movement) -> Option<Id> {
        let start = self
            .focus_regions
            .iter()
            .find(|(id, _)| *id == focused)
            .map(|(_, region)| *region);
        let forward = movement.is_forward();
        self.innermost_scroll(start, |region| {
            let room = region.room;
            region.takes_keys
                && match (axis, forward) {
                    (Axis::Horizontal, false) => room.left,
                    (Axis::Horizontal, true) => room.right,
                    (Axis::Vertical, false) => room.up,
                    (Axis::Vertical, true) => room.down,
                }
        })
    }

    pub(crate) fn scroll_targets(&self, point: Point, wheel: Point) -> ScrollTargets {
        let topmost = self.topmost_scroll(point);
        ScrollTargets {
            horizontal: self
                .innermost_scroll(topmost, |region| region.room.accepts_horizontal(wheel.x)),
            vertical: self
                .innermost_scroll(topmost, |region| region.room.accepts_vertical(wheel.y)),
        }
    }

    pub(crate) fn hovered_scroll(&self, point: Point) -> ScrollTargets {
        let topmost = self.topmost_scroll(point);
        ScrollTargets {
            horizontal: self
                .innermost_scroll(topmost, |region| region.room.left || region.room.right),
            vertical: self.innermost_scroll(topmost, |region| region.room.up || region.room.down),
        }
    }

    fn topmost_scroll(&self, point: Point) -> Option<usize> {
        self.scroll_regions
            .iter()
            .rposition(|region| region.rect.contains(point))
    }

    fn innermost_scroll(
        &self,
        start: Option<usize>,
        accepts: impl Fn(&ScrollRegion) -> bool,
    ) -> Option<Id> {
        std::iter::successors(start.map(|index| &self.scroll_regions[index]), |region| {
            region.parent.map(|index| &self.scroll_regions[index])
        })
        .find(|region| accepts(region))
        .map(|region| region.id)
    }

    /// Add a widget
    pub(crate) fn add_entry(&mut self, entry: HitEntry) {
        if let Some(last) = self.entries.last_mut()
            && last.id == entry.id
            && last.rect == entry.rect
        {
            last.interactive |= entry.interactive;
            return;
        }
        self.entries.push(entry);
    }

    #[cfg(test)]
    pub(crate) fn add(&mut self, id: Id, rect: Rect) {
        self.add_entry(HitEntry {
            id,
            rect,
            interactive: true,
            owner: None,
            focus_target: None,
            is_scrollbar: false,
        });
    }

    pub(crate) fn add_clipped(&mut self, id: Id) {
        self.clipped.push(id);
    }

    pub(crate) fn cover(&mut self, id: Id, rect: Rect) {
        self.add_scroll(id, rect, ScrollRoom::default(), false, None);
        self.add_entry(HitEntry {
            id,
            rect,
            interactive: false,
            owner: None,
            focus_target: None,
            is_scrollbar: false,
        });
    }

    /// Topmost widget in a point
    fn topmost(&self, point: Point) -> Option<&HitEntry> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.rect.contains(point))
    }

    #[cfg(test)]
    pub(crate) fn hit(&self, point: Point) -> Option<Id> {
        self.topmost(point).map(|entry| entry.id)
    }

    pub(crate) fn target(&self, point: Point) -> Target {
        match self.topmost(point) {
            Some(entry) if entry.interactive => Target {
                interactive: Some(entry.id),
                passive: None,
            },
            Some(entry) => Target {
                interactive: entry.owner,
                passive: Some(entry.id),
            },
            None => Target::default(),
        }
    }

    pub(crate) fn is_scrollbar(&self, point: Point) -> bool {
        self.topmost(point).is_some_and(|entry| entry.is_scrollbar)
    }

    pub(crate) fn focus_target(&self, point: Point) -> Option<Id> {
        self.topmost(point).and_then(|entry| entry.focus_target)
    }

    /// Every id registered this frame, in paint order
    pub(crate) fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.entries.iter().map(|entry| entry.id)
    }

    pub(crate) fn clipped_ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.clipped.iter().copied()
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
