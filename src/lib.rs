#![allow(dead_code)]

mod animation;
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

pub use geometry::*;
pub use id::*;
pub use input::*;
pub use layout::*;
pub use runtime::run_view;
pub use widget::*;

// temp for example
pub use draw_queue::ShapeElement;
pub use style::{Color, Fill};
