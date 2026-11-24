//! GPU-rendered, immediate-mode UI library.

#![allow(dead_code)] // temporary, nothing calls the new core yet

mod alignment;
mod axis;
mod color;
mod column;
mod edges;
mod engine;
mod fill;
mod flex;
mod geometry;
mod gpu;
mod hit_map;
mod id;
mod interaction;
mod layout;
mod length;
mod mouse;
mod path_sdf_atlas;
mod row;
mod runner;
mod scrolling;
mod sdf;
mod shapes;
mod store;
mod tessellate;
mod text;
mod tree;
mod widget;

#[cfg(test)]
mod test_util;

pub use alignment::{Align, Justify};
pub use color::Color;
pub use column::Column;
pub use edges::{Edges, IntoEdges};
pub use geometry::{Constraints, Point, Rect, Size};
pub use id::{Id, IntoId};
pub use interaction::Interaction;
pub use layout::LayoutProps;
pub use length::Length;
pub use row::Row;
pub use runner::run_view;
pub use shapes::*;
pub use widget::{AccessibilityContext, LayoutContext, PaintContext, Widget};
