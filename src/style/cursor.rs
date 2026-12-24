#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CursorIcon {
    #[default]
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    NotAllowed,
    Crosshair,
    Move,
    Wait,
    HorizontalResize,
    VerticalResize,
    RisingDiagonalResize,
    FallingDiagonalResize,
}

impl CursorIcon {
    pub(crate) fn to_window(self) -> winit::window::CursorIcon {
        use winit::window::CursorIcon as WindowIcon;
        match self {
            CursorIcon::Default => WindowIcon::Default,
            CursorIcon::Pointer => WindowIcon::Pointer,
            CursorIcon::Text => WindowIcon::Text,
            CursorIcon::Grab => WindowIcon::Grab,
            CursorIcon::Grabbing => WindowIcon::Grabbing,
            CursorIcon::NotAllowed => WindowIcon::NotAllowed,
            CursorIcon::Crosshair => WindowIcon::Crosshair,
            CursorIcon::Move => WindowIcon::Move,
            CursorIcon::Wait => WindowIcon::Wait,
            CursorIcon::HorizontalResize => WindowIcon::EwResize,
            CursorIcon::VerticalResize => WindowIcon::NsResize,
            CursorIcon::RisingDiagonalResize => WindowIcon::NeswResize,
            CursorIcon::FallingDiagonalResize => WindowIcon::NwseResize,
        }
    }
}
