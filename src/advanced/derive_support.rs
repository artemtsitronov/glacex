use super::{PENDING, StyleMask};
use crate::style::Stateful;

pub fn mark_changed() {
    PENDING.set(true);
}

pub fn insert_style_bit(mask: &mut StyleMask, bit: u32) {
    mask.0 |= 1 << bit;
}

pub fn style_bit_is_set(mask: StyleMask, bit: u32) -> bool {
    mask.0 & (1 << bit) != 0
}

pub fn or_disabled_from<Value>(value: Stateful<Value>, base: Stateful<Value>) -> Stateful<Value> {
    value.or_disabled_from(base)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::advanced::{State, take_pending_change};

    #[derive(State, Default)]
    struct BoxState {
        checked: bool,
        #[state(clamp(0.0, 1.0))]
        progress: f32,
    }

    #[test]
    fn a_style_mask_remembers_each_bit_separately() {
        let mut mask = StyleMask::NONE;
        insert_style_bit(&mut mask, 0);
        insert_style_bit(&mut mask, 31);
        assert!(style_bit_is_set(mask, 0));
        assert!(style_bit_is_set(mask, 31));
        assert!(!style_bit_is_set(mask, 1));
    }

    #[test]
    fn a_setter_requests_a_frame_only_when_the_value_changes() {
        let mut state = BoxState::default();
        let _ = take_pending_change();

        state.set_checked(false);
        assert!(!take_pending_change());

        state.set_checked(true);
        assert!(state.checked());
        assert!(take_pending_change());

        state.set_progress(5.0);
        assert_eq!(state.progress(), 1.0);
        assert!(take_pending_change());

        state.set_progress(9.0);
        assert!(!take_pending_change());
    }

    #[test]
    fn marking_a_change_wakes_the_next_frame_once() {
        let _ = take_pending_change();
        assert!(!take_pending_change());
        mark_changed();
        assert!(take_pending_change());
        assert!(!take_pending_change());
    }
}
