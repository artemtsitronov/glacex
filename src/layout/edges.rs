#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Edges {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

pub trait IntoPixels {
    fn into_pixels(self) -> f32;
}

impl IntoPixels for f32 {
    fn into_pixels(self) -> f32 {
        self
    }
}

impl IntoPixels for i32 {
    fn into_pixels(self) -> f32 {
        self as f32
    }
}

impl IntoPixels for u32 {
    fn into_pixels(self) -> f32 {
        self as f32
    }
}

pub trait IntoEdges {
    fn into_edges(self) -> Edges;
}

impl IntoEdges for Edges {
    fn into_edges(self) -> Edges {
        self
    }
}

impl<Pixels: IntoPixels> IntoEdges for Pixels {
    fn into_edges(self) -> Edges {
        let all = self.into_pixels();
        Edges {
            top: all,
            right: all,
            bottom: all,
            left: all,
        }
    }
}

impl<Pixels: IntoPixels> IntoEdges for [Pixels; 2] {
    fn into_edges(self) -> Edges {
        let [vertical, horizontal] = self.map(IntoPixels::into_pixels);
        Edges {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }
}

impl<Pixels: IntoPixels> IntoEdges for [Pixels; 4] {
    fn into_edges(self) -> Edges {
        let [top, right, bottom, left] = self.map(IntoPixels::into_pixels);
        Edges {
            top,
            right,
            bottom,
            left,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_and_float_literals_give_the_same_edges() {
        assert_eq!(8.into_edges(), 8.0.into_edges());
        assert_eq!(8u32.into_edges(), 8.0.into_edges());
        assert_eq!([4, 8].into_edges(), [4.0, 8.0].into_edges());
        assert_eq!([4u32, 8].into_edges(), [4.0, 8.0].into_edges());
        assert_eq!([1, 2, 3, 4].into_edges(), [1.0, 2.0, 3.0, 4.0].into_edges());
        assert_eq!(
            [1u32, 2, 3, 4].into_edges(),
            [1.0, 2.0, 3.0, 4.0].into_edges()
        );
    }

    #[test]
    fn pairs_are_vertical_then_horizontal_and_quads_go_clockwise_from_the_top() {
        assert_eq!(
            [4, 8].into_edges(),
            Edges {
                top: 4.0,
                right: 8.0,
                bottom: 4.0,
                left: 8.0
            }
        );
        assert_eq!(
            [1, 2, 3, 4].into_edges(),
            Edges {
                top: 1.0,
                right: 2.0,
                bottom: 3.0,
                left: 4.0
            }
        );
    }
}
