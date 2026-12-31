use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::geometry::Rect;
use crate::id::Id;

pub(crate) struct Duplicate {
    pub(crate) id: Id,
    first: String,
    second: String,
}

impl Duplicate {
    pub(crate) fn warning(&self) -> String {
        let id = match self.id.name() {
            Some(name) => format!("{name:?}"),
            None => format!("{:?}", self.id),
        };
        format!(
            "glacex: two widgets declare the explicit id {id} in one frame: {} and {}. They share one state; give each its own id.",
            self.first, self.second
        )
    }
}

#[derive(Default)]
pub(crate) struct ExplicitIds {
    path: Vec<usize>,
    places: HashMap<Id, String>,
    pub(crate) duplicates: Vec<Duplicate>,
}

impl ExplicitIds {
    pub(crate) fn enter(&mut self, index: usize) {
        self.path.push(index);
    }

    pub(crate) fn leave(&mut self) {
        self.path.pop();
    }

    pub(crate) fn place_in_tree(&self) -> Vec<usize> {
        self.path.clone()
    }

    pub(crate) fn go_to(&mut self, place: Vec<usize>) {
        self.path = place;
    }

    pub(crate) fn declare(&mut self, id: Id, rect: Option<Rect>) {
        let place = self.place(rect);
        match self.places.entry(id) {
            Entry::Occupied(first) => self.duplicates.push(Duplicate {
                id,
                first: first.get().clone(),
                second: place,
            }),
            Entry::Vacant(slot) => {
                slot.insert(place);
            }
        }
    }

    pub(crate) fn path(&self) -> String {
        std::iter::once("root".to_string())
            .chain(self.path.iter().map(|index| format!("child {index}")))
            .collect::<Vec<_>>()
            .join(" › ")
    }

    fn place(&self, rect: Option<Rect>) -> String {
        let path = self.path();
        match rect {
            Some(rect) => format!(
                "the one at {path} ({}×{} at {}, {})",
                rect.size.width, rect.size.height, rect.origin.x, rect.origin.y
            ),
            None => format!("the hidden one at {path}"),
        }
    }
}
