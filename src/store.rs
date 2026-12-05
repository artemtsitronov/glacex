use std::any::{Any, TypeId};
use std::collections::HashMap;

use crate::id::Id;

#[derive(Default)]
pub(crate) struct Store {
    map: HashMap<(Id, TypeId), Box<dyn Any>>,
}

impl Store {
    pub fn new() -> Store {
        Store::default()
    }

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

    /// Remove every state associated with the ID
    pub fn remove(&mut self, id: Id) {
        self.map.retain(|(key_id, _), _| *key_id != id);
    }

    /// Keep only the states of type `S` whose id passes `keep`; other types are untouched
    pub(crate) fn retain_type<S: 'static>(&mut self, keep: impl Fn(Id) -> bool) {
        let wanted = TypeId::of::<S>();
        self.map
            .retain(|(id, type_id), _| *type_id != wanted || keep(*id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_is_none() {
        let mut store = Store::new();
        assert!(store.get::<i32>(Id::new("a")).is_none());
    }

    #[test]
    fn insert_then_get() {
        let mut store = Store::new();
        *store.get_or_insert_with(Id::new("a"), || 5i32) += 1;
        assert_eq!(store.get::<i32>(Id::new("a")), Some(&mut 6));
    }

    #[test]
    fn init_runs_once() {
        let mut store = Store::new();
        store.get_or_insert_with(Id::new("a"), || 1i32);
        let again = store.get_or_insert_with(Id::new("a"), || 9i32);
        assert_eq!(*again, 1);
    }

    #[test]
    fn same_id_different_types_are_separate() {
        let mut store = Store::new();
        store.get_or_insert_with(Id::new("a"), || 1i32);
        store.get_or_insert_with(Id::new("a"), || "text");
        assert_eq!(store.get::<i32>(Id::new("a")), Some(&mut 1));
        assert_eq!(store.get::<&str>(Id::new("a")), Some(&mut "text"));
    }

    #[test]
    fn remove_drops_all_types_under_an_id() {
        let mut store = Store::new();
        store.get_or_insert_with(Id::new("a"), || 1i32);
        store.get_or_insert_with(Id::new("a"), || "text");
        store.get_or_insert_with(Id::new("b"), || 2i32);
        store.remove(Id::new("a"));
        assert!(store.get::<i32>(Id::new("a")).is_none());
        assert!(store.get::<&str>(Id::new("a")).is_none());
        assert_eq!(store.get::<i32>(Id::new("b")), Some(&mut 2));
    }

    #[test]
    fn retain_type_keeps_only_the_wanted_ids_of_that_type() {
        let mut store = Store::new();
        store.get_or_insert_with(Id::new("a"), || 1i32);
        store.get_or_insert_with(Id::new("b"), || 2i32);
        store.get_or_insert_with(Id::new("b"), || "other");

        store.retain_type::<i32>(|id| id == Id::new("a"));

        assert_eq!(store.get::<i32>(Id::new("a")), Some(&mut 1));
        assert!(store.get::<i32>(Id::new("b")).is_none());
        assert_eq!(store.get::<&str>(Id::new("b")), Some(&mut "other"));
    }
}
