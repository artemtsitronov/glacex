use std::ops::Range;

use crate::layout::{Align, Justify};

/// One child along the main axis.
#[derive(Clone, Copy, Debug)]
pub struct FlexItem {
    pub size: f32,
    pub flex: f32, // 0.0 = keep its size
}

/// Final size of every child along the main axis.
pub fn distribute(items: &[FlexItem], available: f32, gap: f32) -> Vec<f32> {
    let total_flex: f32 = items.iter().map(|i| i.flex).sum();
    if total_flex == 0.0 || available.is_infinite() {
        return items.iter().map(|i| i.size).collect();
    }

    let fixed_size: f32 = items.iter().filter(|i| i.flex == 0.0).map(|i| i.size).sum();
    let gaps_size = gap * (items.len().saturating_sub(1) as f32);
    let leftover = (available - fixed_size - gaps_size).max(0.0);

    items
        .iter()
        .map(|i| {
            if i.flex == 0.0 {
                i.size
            } else {
                leftover * i.flex / total_flex
            }
        })
        .collect()
}

/// Each child starts along main axis
pub fn justify(sizes: &[f32], available: f32, gap: f32, justify: Justify) -> Vec<f32> {
    let count = sizes.len();
    let total = sizes.iter().sum::<f32>() + gap * count.saturating_sub(1) as f32;
    let free = if available.is_infinite() {
        0.0
    } else {
        (available - total).max(0.0)
    };
    let (start, extra) = match justify {
        Justify::Start => (0.0, 0.0),
        Justify::Center => (free / 2.0, 0.0),
        Justify::End => (free, 0.0),
        Justify::SpaceBetween => {
            if count > 1 {
                (0.0, free / (count - 1) as f32)
            } else {
                (0.0, 0.0)
            }
        }
        Justify::SpaceAround => {
            if count > 0 {
                let around = free / count as f32;
                (around / 2.0, around)
            } else {
                (0.0, 0.0)
            }
        }
    };
    let mut cursor = start;
    let mut positions = Vec::with_capacity(count);
    for size in sizes {
        positions.push(cursor);
        cursor += size + gap + extra
    }
    positions
}

pub fn break_lines(sizes: &[f32], available: f32, gap: f32) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut used = 0.0;
    for (index, size) in sizes.iter().enumerate() {
        if index > start && used + gap + size > available {
            lines.push(start..index);
            start = index;
            used = *size;
        } else if index == start {
            used = *size;
        } else {
            used += gap + size;
        }
    }
    if start < sizes.len() {
        lines.push(start..sizes.len());
    }
    lines
}

/// Offset & size of one child across main axis
pub fn align(child: f32, available: f32, align: Align) -> (f32, f32) {
    let free = if available.is_infinite() {
        0.0
    } else {
        (available - child).max(0.0)
    };

    match align {
        Align::Start => (0.0, child),
        Align::Center => (free / 2.0, child),
        Align::End => (free, child),
        Align::Stretch => {
            if available.is_infinite() {
                (0.0, child)
            } else {
                (0.0, available)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(size: f32, flex: f32) -> FlexItem {
        FlexItem { size, flex }
    }

    fn close(a: &[f32], b: &[f32]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.001)
    }

    #[test]
    fn flex_shares_what_is_left() {
        let items = [item(100.0, 0.0), item(0.0, 1.0), item(0.0, 2.0)];
        assert!(close(
            &distribute(&items, 400.0, 0.0),
            &[100.0, 100.0, 200.0]
        ));
    }

    #[test]
    fn gaps_come_off_the_leftover() {
        let items = [item(100.0, 0.0), item(0.0, 1.0), item(0.0, 2.0)];
        // 400 - 100 - 2 gaps of 10 = 280, split 1:2
        assert!(close(
            &distribute(&items, 400.0, 10.0),
            &[100.0, 93.333, 186.667]
        ));
    }

    #[test]
    fn no_flex_keeps_sizes() {
        let items = [item(30.0, 0.0), item(40.0, 0.0)];
        assert!(close(&distribute(&items, 400.0, 5.0), &[30.0, 40.0]));
    }

    #[test]
    fn infinite_space_keeps_sizes() {
        let items = [item(30.0, 0.0), item(40.0, 1.0)];
        assert!(close(
            &distribute(&items, f32::INFINITY, 0.0),
            &[30.0, 40.0]
        ));
    }

    #[test]
    fn no_room_gives_flex_nothing() {
        let items = [item(300.0, 0.0), item(0.0, 1.0)];
        assert!(close(&distribute(&items, 200.0, 0.0), &[300.0, 0.0]));
    }

    #[test]
    fn justify_moves_children_along_the_axis() {
        let sizes = [10.0, 10.0];
        assert!(close(
            &justify(&sizes, 100.0, 0.0, Justify::Start),
            &[0.0, 10.0]
        ));
        assert!(close(
            &justify(&sizes, 100.0, 0.0, Justify::Center),
            &[40.0, 50.0]
        ));
        assert!(close(
            &justify(&sizes, 100.0, 0.0, Justify::End),
            &[80.0, 90.0]
        ));
        assert!(close(
            &justify(&sizes, 100.0, 0.0, Justify::SpaceBetween),
            &[0.0, 90.0]
        ));
    }

    #[test]
    fn justify_edge_cases() {
        // one child: SpaceBetween must not divide by zero
        assert!(close(
            &justify(&[10.0], 100.0, 0.0, Justify::SpaceBetween),
            &[0.0]
        ));
        assert!(close(
            &justify(&[10.0, 10.0], f32::INFINITY, 0.0, Justify::Center),
            &[0.0, 10.0]
        ));
    }

    #[test]
    fn space_around_puts_half_a_share_before_the_first_and_after_the_last_child() {
        assert!(close(
            &justify(&[10.0, 10.0], 100.0, 0.0, Justify::SpaceAround),
            &[20.0, 70.0]
        ));
        assert!(close(
            &justify(&[10.0], 100.0, 0.0, Justify::SpaceAround),
            &[45.0]
        ));
    }

    #[test]
    fn a_child_that_no_longer_fits_starts_a_new_line() {
        assert_eq!(
            break_lines(&[40.0, 40.0, 40.0], 100.0, 10.0),
            vec![0..2, 2..3]
        );
        assert_eq!(break_lines(&[45.0, 45.0], 100.0, 10.0), vec![0..2]);
    }

    #[test]
    fn a_child_longer_than_the_line_gets_a_line_of_its_own() {
        assert_eq!(break_lines(&[150.0, 20.0], 100.0, 0.0), vec![0..1, 1..2]);
        assert_eq!(break_lines(&[20.0, 150.0], 100.0, 0.0), vec![0..1, 1..2]);
        assert!(break_lines(&[], 100.0, 0.0).is_empty());
    }

    #[test]
    fn align_places_one_child_across() {
        assert_eq!(align(20.0, 100.0, Align::Start), (0.0, 20.0));
        assert_eq!(align(20.0, 100.0, Align::Center), (40.0, 20.0));
        assert_eq!(align(20.0, 100.0, Align::End), (80.0, 20.0));
        assert_eq!(align(20.0, 100.0, Align::Stretch), (0.0, 100.0));
        assert_eq!(align(20.0, f32::INFINITY, Align::Stretch), (0.0, 20.0));
    }
}
