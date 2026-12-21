use std::any::{Any, TypeId};
use std::collections::HashMap;

use crate::id::Id;

#[derive(Default)]
pub(crate) struct Store {
    map: HashMap<(Id, TypeId), Box<dyn Any>>,
}

impl Store {
    /// Look up a state
    pub fn get<S: 'static>(&mut self, id: Id) -> Option<&mut S> {
        self.map
            .get_mut(&(id, TypeId::of::<S>()))?
            .downcast_mut::<S>()
    }

    /// Look for it, if it doesn't exist, init it.
    pub fn get_or_insert_with<S: 'static>(&mut self, id: Id, init: impl FnOnce() -> S) -> &mut S {
        self.map
            .entry((id, TypeId::of::<S>()))
            .or_insert_with(|| Box::new(init()))
            .downcast_mut::<S>()
            .unwrap()
    }

    #[cfg(debug_assertions)]
    pub(crate) fn ids_of<S: 'static>(&self) -> impl Iterator<Item = Id> + '_ {
        let wanted = TypeId::of::<S>();
        self.map
            .keys()
            .filter(move |(_, type_id)| *type_id == wanted)
            .map(|(id, _)| *id)
    }

    pub(crate) fn retain_ids(&mut self, keep: impl Fn(Id) -> bool) {
        self.map.retain(|(id, _), _| keep(*id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_is_none() {
        let mut store = Store::default();
        assert!(store.get::<i32>(Id::new("a")).is_none());
    }

    #[test]
    fn insert_then_get() {
        let mut store = Store::default();
        *store.get_or_insert_with(Id::new("a"), || 5i32) += 1;
        assert_eq!(store.get::<i32>(Id::new("a")), Some(&mut 6));
    }

    #[test]
    fn init_runs_once() {
        let mut store = Store::default();
        store.get_or_insert_with(Id::new("a"), || 1i32);
        let again = store.get_or_insert_with(Id::new("a"), || 9i32);
        assert_eq!(*again, 1);
    }

    #[test]
    fn same_id_different_types_are_separate() {
        let mut store = Store::default();
        store.get_or_insert_with(Id::new("a"), || 1i32);
        store.get_or_insert_with(Id::new("a"), || "text");
        assert_eq!(store.get::<i32>(Id::new("a")), Some(&mut 1));
        assert_eq!(store.get::<&str>(Id::new("a")), Some(&mut "text"));
    }

    #[test]
    fn retain_ids_drops_every_type_stored_under_an_unkept_id() {
        let mut store = Store::default();
        store.get_or_insert_with(Id::new("a"), || 1i32);
        store.get_or_insert_with(Id::new("a"), || "kept");
        store.get_or_insert_with(Id::new("b"), || 2i32);
        store.get_or_insert_with(Id::new("b"), || "dropped");

        store.retain_ids(|id| id == Id::new("a"));

        assert_eq!(store.get::<i32>(Id::new("a")), Some(&mut 1));
        assert_eq!(store.get::<&str>(Id::new("a")), Some(&mut "kept"));
        assert!(store.get::<i32>(Id::new("b")).is_none());
        assert!(store.get::<&str>(Id::new("b")).is_none());
    }
}
