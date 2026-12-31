use super::Ui;
use crate::geometry::Point;
use crate::id::{Id, IntoId};
use crate::input::Interaction;

impl Ui {
    pub fn clicked(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).clicked()
    }

    pub fn double_clicked(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).double_clicked()
    }

    pub fn right_clicked(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).right_clicked()
    }

    pub fn pressed(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).pressed()
    }

    pub fn released(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).released()
    }

    pub fn hovered(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).hovered()
    }

    pub fn held(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).held()
    }

    pub fn dragging(&self, id: impl IntoId) -> bool {
        self.interaction_of(id.into_id()).dragging()
    }

    pub fn drag_delta(&self, id: impl IntoId) -> Point {
        self.interaction_of(id.into_id()).drag_delta()
    }

    fn interaction_of(&self, id: Id) -> Interaction {
        let store = self.store.borrow();
        let found = store.peek::<Interaction>(id).copied();
        #[cfg(debug_assertions)]
        if let Some(message) = self.typo_warning(&store, id, found.is_some()) {
            log::warn!("{message}");
        }
        found.unwrap_or_default()
    }

    #[cfg(debug_assertions)]
    fn typo_warning(&self, store: &crate::store::Store, id: Id, is_known: bool) -> Option<String> {
        let mut checked = self.checked_ids.borrow_mut();
        if is_known {
            checked.insert(id);
        }
        if checked.contains(&id) {
            return None;
        }
        let message = super::store::typo_message::<Interaction>(store, id)?;
        checked.insert(id);
        Some(message)
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;

    fn warning(ui: &Ui, name: &'static str) -> Option<String> {
        let store = ui.store.borrow();
        let is_known = store.peek::<Interaction>(Id::new(name)).is_some();
        ui.typo_warning(&store, Id::new(name), is_known)
    }

    #[test]
    fn a_typo_is_reported_once_and_only_if_a_similar_id_exists() {
        let mut ui = Ui::default();
        assert_eq!(warning(&ui, "chekbox"), None);
        for name in ["checkbox", "button"] {
            let store = ui.store.get_mut();
            store.get_or_insert_with(Id::new(name), Interaction::default);
        }
        assert_eq!(warning(&ui, "slider"), None);
        assert_eq!(
            warning(&ui, "chekbox").as_deref(),
            Some("no Interaction with id 'chekbox'. Did you mean 'checkbox'?")
        );
        assert_eq!(warning(&ui, "chekbox"), None);

        assert!(!ui.clicked("buton") && !ui.held("slider"));
        assert_eq!(ui.drag_delta("slider"), Point::default());
        assert_eq!(warning(&ui, "buton"), None);
        assert!(!ui.checked_ids.borrow().contains(&Id::new("slider")));
    }

    #[test]
    fn a_widget_that_left_the_tree_is_not_a_typo() {
        let mut ui = Ui::default();
        for name in ["save", "safe"] {
            let store = ui.store.get_mut();
            store.get_or_insert_with(Id::new(name), Interaction::default);
        }
        assert!(!ui.clicked("save"));
        ui.store.get_mut().retain_ids(|id| id == Id::new("safe"));
        assert_eq!(warning(&ui, "save"), None);
        assert!(warning(&ui, "sale").is_some());
    }
}
