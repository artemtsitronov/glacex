use crate::layout::Edges;
use crate::layout::Length;

/// What a user asked for in layout terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutProps {
    pub width: Length,
    pub height: Length,
    pub padding: Option<Edges>,
    pub margin: Edges,
    pub visible: bool,
    pub flex: f32,
}

impl Default for LayoutProps {
    fn default() -> LayoutProps {
        LayoutProps {
            width: Length::default(),
            height: Length::default(),
            padding: None,
            margin: Edges::default(),
            visible: true,
            flex: 0.0,
        }
    }
}

impl LayoutProps {
    pub(crate) fn padding_or(&self, default: Edges) -> Edges {
        self.padding.unwrap_or(default)
    }
}
