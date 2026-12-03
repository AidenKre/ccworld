//! The screen as a grid of styled cells: `Rgb`, `Style`, `Cell` and `Frame`.
//!
//! Must not know: escape sequences.

/// A 24-bit colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rgb {
    /// Red, 0 to 255.
    pub r: u8,
    /// Green, 0 to 255.
    pub g: u8,
    /// Blue, 0 to 255.
    pub b: u8,
}

impl Rgb {
    /// The colour with these red, green and blue components.
    pub const fn new(r: u8, g: u8, b: u8) -> Rgb {
        Rgb { r, g, b }
    }
}

#[cfg(test)]
mod tests {
    use super::Rgb;

    #[test]
    fn new_puts_each_component_in_its_own_field() {
        let c = Rgb::new(1, 2, 3);
        assert_eq!((c.r, c.g, c.b), (1, 2, 3));
    }
}
