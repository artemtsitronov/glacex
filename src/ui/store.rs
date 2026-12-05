use super::Ui;
use crate::id::IntoId;

impl Ui {
    /// The state of type `S` bound to `id`, or None
    pub fn state<S: 'static>(&mut self, id: impl IntoId) -> Option<&mut S> {
        self.store.get_mut().get::<S>(id.into_id())
    }

    /// The state of type `S` bound to `id`, or panics if there is none.
    #[track_caller]
    pub fn expect<S: 'static>(&mut self, id: impl IntoId) -> &mut S {
        let id = id.into_id();
        match self.store.get_mut().get::<S>(id) {
            Some(state) => state,
            None => panic!("no {} with id {id:?}", std::any::type_name::<S>()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Id;

    #[test]
    fn state_finds_by_id_and_type_and_never_creates() {
        let mut ui = Ui::default();
        ui.store.get_mut().get_or_insert_with(Id::new("a"), || 5i32);

        assert_eq!(ui.state::<i32>("a"), Some(&mut 5));
        assert!(ui.state::<i32>("b").is_none()); // unknown id
        assert!(ui.state::<u8>("a").is_none()); // known id, other type
        assert!(ui.state::<i32>("b").is_none()); // still nothing: a lookup creates nothing
    }

    #[test]
    fn expect_gives_the_bound_state_for_writing() {
        let mut ui = Ui::default();
        ui.store.get_mut().get_or_insert_with(Id::new("a"), || 5i32);

        *ui.expect::<i32>("a") += 1;

        assert_eq!(ui.state::<i32>("a"), Some(&mut 6));
    }

    #[test]
    #[should_panic(expected = "no i32 with id")]
    fn expect_panics_when_the_id_is_unknown() {
        Ui::default().expect::<i32>("missing");
    }

    #[test]
    #[should_panic(expected = "no u8 with id")]
    fn expect_panics_when_the_id_holds_another_type() {
        let mut ui = Ui::default();
        ui.store.get_mut().get_or_insert_with(Id::new("a"), || 5i32);
        ui.expect::<u8>("a");
    }
}
