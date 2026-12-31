use super::Ui;
use crate::id::{Id, IntoId};
use crate::store::Store;
use std::any::TypeId;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Missing {
    Panic,
    Dummy,
}

const fn missing_policy(debug: bool, strict: bool) -> Missing {
    if debug || strict {
        Missing::Panic
    } else {
        Missing::Dummy
    }
}

const MISSING: Missing = missing_policy(cfg!(debug_assertions), cfg!(feature = "strict"));

const DUMMY: Id = Id::new("dummy");

impl Ui {
    /// The state of type `S` bound to `id`, or None
    pub fn state<S: 'static>(&mut self, id: impl IntoId) -> Option<&mut S> {
        self.store.get_mut().get::<S>(id.into_id())
    }

    /// The state of type S bound to id. If there is none, debug builds and the strict feature panic; other release builds log once and return a default value that is not stored.
    #[track_caller]
    pub fn expect<S: Default + 'static>(&mut self, id: impl IntoId) -> &mut S {
        self.expect_or(id.into_id(), MISSING)
    }

    #[track_caller]
    fn expect_or<S: Default + 'static>(&mut self, id: Id, missing: Missing) -> &mut S {
        let store = self.store.get_mut();
        if store.get::<S>(id).is_none() {
            let message = missing_message::<S>(store, id);
            match missing {
                Missing::Panic => panic!("{message}"),
                Missing::Dummy => {
                    if self.reported_misses.insert((id, TypeId::of::<S>())) {
                        log::warn!("{message}; using a throw-away default instead");
                    }
                    let dummy = self.dummies.get_or_insert_with(DUMMY, S::default);
                    *dummy = S::default();
                    return dummy;
                }
            }
        }
        store.get_or_insert_with(id, S::default)
    }
}

fn type_label<S: 'static>() -> &'static str {
    let full = std::any::type_name::<S>();
    if full.contains('<') {
        full
    } else {
        full.rsplit("::").next().unwrap_or(full)
    }
}

fn id_label(id: Id) -> String {
    match id.name() {
        Some(name) => format!("'{name}'"),
        None => format!("{id:?}"),
    }
}

fn missing_message<S: 'static>(store: &Store, id: Id) -> String {
    #[cfg(debug_assertions)]
    if let Some(message) = typo_message::<S>(store, id) {
        return message;
    }
    #[cfg(not(debug_assertions))]
    let _ = store;
    unknown_message::<S>(id)
}

fn unknown_message<S: 'static>(id: Id) -> String {
    format!("no {} with id {}", type_label::<S>(), id_label(id))
}

#[cfg(debug_assertions)]
pub(super) fn typo_message<S: 'static>(store: &Store, id: Id) -> Option<String> {
    let known_names = store.ids_of::<S>().filter_map(|known| known.name());
    let suggestion = nearest(id.name()?, known_names)?;
    let message = unknown_message::<S>(id);
    Some(format!("{message}. Did you mean '{suggestion}'?"))
}

#[cfg(debug_assertions)]
fn nearest<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (name.chars().count() / 3).max(1);
    candidates
        .map(|candidate| (edit_distance(name, candidate), candidate))
        .filter(|(distance, _)| *distance <= limit)
        .min()
        .map(|(_, candidate)| candidate)
}

#[cfg(debug_assertions)]
fn edit_distance(from: &str, to: &str) -> usize {
    let to: Vec<char> = to.chars().collect();
    let mut previous: Vec<usize> = (0..=to.len()).collect();
    for (row, from_char) in from.chars().enumerate() {
        let mut current = vec![row + 1];
        for (column, to_char) in to.iter().enumerate() {
            let substitution = previous[column] + usize::from(from_char != *to_char);
            let deletion = previous[column + 1] + 1;
            let insertion = current[column] + 1;
            current.push(substitution.min(deletion).min(insertion));
        }
        previous = current;
    }
    previous[to.len()]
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

    #[cfg(any(debug_assertions, feature = "strict"))]
    #[test]
    #[should_panic(expected = "no i32 with id")]
    fn expect_panics_when_the_id_is_unknown() {
        Ui::default().expect::<i32>("missing");
    }

    #[cfg(any(debug_assertions, feature = "strict"))]
    #[test]
    #[should_panic(expected = "no u8 with id")]
    fn expect_panics_when_the_id_holds_another_type() {
        let mut ui = Ui::default();
        ui.store.get_mut().get_or_insert_with(Id::new("a"), || 5i32);
        ui.expect::<u8>("a");
    }

    #[test]
    fn debug_builds_and_strict_panic_and_only_plain_release_hands_back_a_dummy() {
        assert_eq!(missing_policy(true, false), Missing::Panic);
        assert_eq!(missing_policy(true, true), Missing::Panic);
        assert_eq!(missing_policy(false, true), Missing::Panic);
        assert_eq!(missing_policy(false, false), Missing::Dummy);
    }

    #[cfg(any(debug_assertions, feature = "strict"))]
    #[test]
    fn this_build_panics_on_a_missing_state() {
        assert_eq!(MISSING, Missing::Panic);
    }

    #[cfg(not(any(debug_assertions, feature = "strict")))]
    #[test]
    fn this_build_hands_back_a_dummy_for_a_missing_state() {
        assert_eq!(MISSING, Missing::Dummy);
    }

    #[test]
    fn a_dummy_starts_from_default_every_time_and_is_never_stored() {
        let mut ui = Ui::default();
        *ui.expect_or::<i32>(Id::new("missing"), Missing::Dummy) = 7;
        assert_eq!(*ui.expect_or::<i32>(Id::new("missing"), Missing::Dummy), 0);
        assert_eq!(*ui.expect_or::<i32>(Id::new("other"), Missing::Dummy), 0);
        assert!(ui.state::<i32>("missing").is_none());
        assert!(ui.state::<i32>("other").is_none());
    }

    #[test]
    fn a_dummy_is_only_used_when_the_state_is_missing() {
        let mut ui = Ui::default();
        ui.store.get_mut().get_or_insert_with(Id::new("a"), || 5i32);
        *ui.expect_or::<i32>(Id::new("a"), Missing::Dummy) += 1;
        assert_eq!(ui.state::<i32>("a"), Some(&mut 6));
    }

    #[cfg(debug_assertions)]
    fn message_for<S: 'static>(store: &Store, name: &'static str) -> String {
        missing_message::<S>(store, Id::new(name))
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_close_typo_gets_the_nearest_id_of_that_state_type() {
        let mut store = Store::default();
        store.get_or_insert_with(Id::new("checkbox"), || 1i32);
        store.get_or_insert_with(Id::new("checkboxes"), || 2i32);
        assert_eq!(
            message_for::<i32>(&store, "chekbox"),
            "no i32 with id 'chekbox'. Did you mean 'checkbox'?"
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn a_far_typo_gets_no_suggestion() {
        let mut store = Store::default();
        store.get_or_insert_with(Id::new("checkbox"), || 1i32);
        assert_eq!(
            message_for::<i32>(&store, "slider"),
            "no i32 with id 'slider'"
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    fn an_id_of_another_state_type_is_never_suggested() {
        let mut store = Store::default();
        store.get_or_insert_with(Id::new("checkbox"), || 1u8);
        store.get_or_insert_with(Id::new("button"), || 1i32);
        assert_eq!(
            message_for::<i32>(&store, "chekbox"),
            "no i32 with id 'chekbox'"
        );
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "no CheckboxState with id 'chekbox'. Did you mean 'checkbox'?")]
    fn the_debug_panic_suggests_the_nearest_id() {
        let mut ui = Ui::default();
        ui.store
            .get_mut()
            .get_or_insert_with(Id::new("checkbox"), crate::CheckboxState::default);
        ui.expect::<crate::CheckboxState>("chekbox");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn edit_distance_counts_insertions_deletions_and_substitutions() {
        assert_eq!(edit_distance("kitten", "sitting"), 3);
        assert_eq!(edit_distance("", "abc"), 3);
        assert_eq!(edit_distance("same", "same"), 0);
        assert_eq!(edit_distance("chekbox", "checkbox"), 1);
    }
}
