#![allow(dead_code)]

mod draw_queue;
mod geometry;
mod id;
mod input;
mod layout;
mod render;
mod runtime;
mod scrolling;
mod store;
mod style;
mod text;
mod widget;

#[cfg(test)]
mod test_util;

pub use geometry::{Constraints, Point, Rect, Size};
pub use id::{Id, IntoId};
pub use input::{ButtonState, Interaction};
pub use layout::{Align, Edges, IntoEdges, Justify, LayoutProps, Length};
pub use runtime::run_view;
pub use widget::{AccessibilityContext, Column, Label, LayoutContext, PaintContext, Row, Widget};

// temp for example
pub use draw_queue::ShapeElement;
pub use geometry::MeasurablePath;
pub use style::{Color, Fill};
