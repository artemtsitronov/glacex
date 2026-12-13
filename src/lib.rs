extern crate self as glacex;

pub mod advanced;
mod animation;
mod draw_queue;
mod error;
mod geometry;
mod id;
mod input;
mod layout;
mod render;
mod runtime;
#[expect(dead_code, reason = "ScrollView not written yet")]
mod scrolling;
mod store;
mod style;
mod text;
mod theme;
mod ui;
mod widget;

#[cfg(test)]
mod test_util;

pub use error::*;
pub use geometry::*;
pub use id::*;
pub use input::*;
pub use layout::*;
pub use theme::*;
pub use ui::*;
pub use widget::*;

// temp for example
pub use draw_queue::ShapeElement;
pub use style::{Color, Fill};
