//! GPU-rendered, immediate-mode UI library.

#![allow(dead_code)] // temporary, nothing calls the new core yet

mod alignment;
mod axis;
mod column;
mod edges;
mod engine;
mod flex;
mod geometry;
mod hit_map;
mod id;
mod interaction;
mod layout;
mod length;
mod mouse;
mod row;
mod runner;
mod store;
mod tree;
mod widget;

#[cfg(test)]
mod test_util;

pub use alignment::{Align, Justify};
pub use column::Column;
pub use edges::{Edges, IntoEdges};
pub use geometry::{Constraints, Point, Rect, Size};
pub use id::{Id, IntoId};
pub use interaction::Interaction;
pub use layout::LayoutProps;
pub use length::Length;
pub use row::Row;
pub use widget::{AccessibilityContext, LayoutContext, PaintContext, Widget};
