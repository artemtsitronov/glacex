use crate::alignment::{Align, Justify};
use crate::flex::{FlexItem, align, distribute, justify};
use crate::geometry::{Constraints, Point, Rect, Size};
use crate::widget::{LayoutContext, Widget};

pub(crate) fn measure_flex(
    axis: Axis,
    children: &[Box<dyn Widget>],
    gap: f32,
    cx: &mut LayoutContext,
    constraints: Constraints,
) -> Size {
    let child_constraints = Constraints::loose(constraints.max);
    let sizes: Vec<Size> = children
        .iter()
        .map(|c| c.measure(cx, child_constraints))
        .collect();
    let gaps = children.len().saturating_sub(1) as f32 * gap;

    let main = sizes.iter().map(|size| axis.main(*size)).sum::<f32>() + gaps;
    let cross = sizes
        .iter()
        .map(|size| axis.cross(*size))
        .fold(0.0, f32::max);

    constraints.constrain(axis.size(main, cross))
}

pub(crate) fn arrange_flex(
    axis: Axis,
    children: &[Box<dyn Widget>],
    gap: f32,
    cross_align: Align,
    main_justify: Justify,
    cx: &mut LayoutContext,
    rect: Rect,
) -> Vec<Rect> {
    let child_constraints = Constraints::loose(rect.size);
    let natural: Vec<Size> = children
        .iter()
        .map(|c| c.measure(cx, child_constraints))
        .collect();

    let items: Vec<FlexItem> = children
        .iter()
        .zip(&natural)
        .map(|(child, size)| FlexItem {
            size: axis.main(*size),
            flex: child.layout_props().flex,
        })
        .collect();

    let main_available = axis.main(rect.size);
    let cross_available = axis.cross(rect.size);

    let mains = distribute(&items, main_available, gap);
    let offsets = justify(&mains, main_available, gap, main_justify);

    natural
        .iter()
        .zip(mains.iter().zip(&offsets))
        .map(|(size, (&main, &offset))| {
            let (cross_offset, cross) = align(axis.cross(*size), cross_available, cross_align);
            let at = axis.point(offset, cross_offset);
            Rect {
                origin: Point {
                    x: rect.origin.x + at.x,
                    y: rect.origin.y + at.y,
                },
                size: axis.size(main, cross),
            }
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    /// Size along main axis
    pub(crate) fn main(self, size: Size) -> f32 {
        match self {
            Axis::Horizontal => size.width,
            Axis::Vertical => size.height,
        }
    }

    /// Size along cross axis
    pub(crate) fn cross(self, size: Size) -> f32 {
        match self {
            Axis::Horizontal => size.height,
            Axis::Vertical => size.width,
        }
    }

    /// Size from main and cross axis
    pub(crate) fn size(self, main: f32, cross: f32) -> Size {
        match self {
            Axis::Horizontal => Size {
                width: main,
                height: cross,
            },
            Axis::Vertical => Size {
                width: cross,
                height: main,
            },
        }
    }

    /// Point from main and cross axis
    pub(crate) fn point(self, main: f32, cross: f32) -> Point {
        match self {
            Axis::Horizontal => Point { x: main, y: cross },
            Axis::Vertical => Point { x: cross, y: main },
        }
    }
}
