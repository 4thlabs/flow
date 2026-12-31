//! The points, the sizes and the boxes of a map, in pixels from its top left corner.

/// A point of the map.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// From the left edge of the map.
    pub x: f32,
    /// From the top edge of the map.
    pub y: f32,
}

/// The size of a box, or of the whole map.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    /// Its width.
    pub width: f32,
    /// Its height.
    pub height: f32,
}

/// A box of the map.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Its top left corner.
    pub top_left: Point,
    /// Its size.
    pub size: Size,
}

impl Rect {
    /// The x of its left edge.
    #[must_use]
    pub fn left(&self) -> f32 {
        self.top_left.x
    }

    /// The x of its right edge.
    #[must_use]
    pub fn right(&self) -> f32 {
        self.top_left.x + self.size.width
    }

    /// The y of its top edge.
    #[must_use]
    pub fn top(&self) -> f32 {
        self.top_left.y
    }

    /// The y of its bottom edge.
    #[must_use]
    pub fn bottom(&self) -> f32 {
        self.top_left.y + self.size.height
    }

    /// Its centre.
    #[must_use]
    pub fn centre(&self) -> Point {
        Point {
            x: self.top_left.x + self.size.width / 2.0,
            y: self.top_left.y + self.size.height / 2.0,
        }
    }
}
