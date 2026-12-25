#![warn(unused_crate_dependencies)]

extern crate self as glacex;

#[cfg(feature = "accessibility")]
mod accessibility;
pub mod advanced;
mod animation;
mod clipboard;
mod draw_queue;
mod error;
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
mod text_edit;
mod theme;
mod ui;
mod widget;

#[cfg(test)]
mod test_util;

pub use error::Error;
pub use geometry::{Angle, Point};
pub use id::{Id, IntoId};
pub use input::{Interaction, Key, Modifiers};
pub use layout::{Align, Edges, IntoEdges, IntoPixels, Justify, Length};
pub use style::{
    Border, Color, CursorIcon, Fill, Gradient, GradientKind, GradientStop, ImageHandle,
    ShadowStyle, Stateful,
};
pub use text::{FontFamily, FontWeight, TextStyle};
pub use theme::{Metrics, Theme, Typography};
pub use ui::{App, Ui};
pub use widget::{
    Button, ButtonStyle, Checkbox, CheckboxState, CheckboxStyle, Column, Label, Row, ScrollView,
    ScrollViewState, ScrollViewStyle, TextArea, TextAreaState, TextAreaStyle, TextInput,
    TextInputState, TextInputStyle, Widget,
};
