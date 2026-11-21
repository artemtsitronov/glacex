#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// What `.padding(...)` and `.margin(...)` accept.
pub trait IntoEdges {
    fn into_edges(self) -> Edges;
}

impl IntoEdges for Edges {
    fn into_edges(self) -> Edges {
        self
    }
}
impl IntoEdges for f32 {
    // all 4 sides
    fn into_edges(self) -> Edges {
        Edges {
            top: self,
            right: self,
            bottom: self,
            left: self,
        }
    }
}
impl IntoEdges for u32 {
    fn into_edges(self) -> Edges {
        Edges {
            top: self as f32,
            right: self as f32,
            bottom: self as f32,
            left: self as f32,
        }
    }
}
impl IntoEdges for [f32; 2] {
    // [vertical, horizontal]
    fn into_edges(self) -> Edges {
        let [vertical, horizontal] = self;
        Edges {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }
}
impl IntoEdges for [u32; 2] {
    fn into_edges(self) -> Edges {
        let [vertical, horizontal] = self;
        Edges {
            top: vertical as f32,
            right: horizontal as f32,
            bottom: vertical as f32,
            left: horizontal as f32,
        }
    }
}
impl IntoEdges for [f32; 4] {
    // [top, right, bottom, left]
    fn into_edges(self) -> Edges {
        let [top, right, bottom, left] = self;
        Edges {
            top,
            right,
            bottom,
            left,
        }
    }
}
impl IntoEdges for [u32; 4] {
    fn into_edges(self) -> Edges {
        let [top, right, bottom, left] = self;
        Edges {
            top: top as f32,
            right: right as f32,
            bottom: bottom as f32,
            left: left as f32,
        }
    }
}

impl Edges {
    pub fn horizontal(&self) -> f32 {
        self.left + self.right
    }
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
}
