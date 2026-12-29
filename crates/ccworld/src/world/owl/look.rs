//! Which of its pictures an owl shows: the way it flies and where its wings are, or how it sits
//! on the roof.
//!
//! Must not know: pixels, or where an owl is.

/// One wing position of the flying bird, from the top of a beat to the bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wings {
    /// Raised high: the top of a beat.
    Up,
    /// Held a little raised: the glide, and the way into and out of a beat.
    Raised,
    /// Level with the body.
    Level,
    /// Lowered.
    Low,
    /// Down: the bottom of a beat.
    Down,
}

/// Every wing position, from the top of a beat to the bottom.
pub const WINGS: [Wings; 5] = [
    Wings::Up,
    Wings::Raised,
    Wings::Level,
    Wings::Low,
    Wings::Down,
];

/// The eight directions of travel on screen, counter-clockwise from right; `N` is up the
/// screen, away from the viewer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heading {
    /// Right.
    E,
    /// Up and right.
    NE,
    /// Up, away from the viewer.
    N,
    /// Up and left.
    NW,
    /// Left.
    W,
    /// Down and left.
    SW,
    /// Down, towards the viewer.
    S,
    /// Down and right.
    SE,
}

/// Every heading, counter-clockwise from right.
pub const HEADINGS: [Heading; 8] = [
    Heading::E,
    Heading::NE,
    Heading::N,
    Heading::NW,
    Heading::W,
    Heading::SW,
    Heading::S,
    Heading::SE,
];

impl Heading {
    /// The heading nearest the screen direction `(dx, dy)`, y down.
    pub fn of(dx: i64, dy: i64) -> Heading {
        // Sector edges at 22.5 degrees: tan(22.5) is 106/256.
        let (ax, ay) = (dx.abs(), dy.abs());
        let side = ax * 106 >= ay * 256;
        let upright = ay * 106 >= ax * 256;
        match (side, upright, dx >= 0, dy <= 0) {
            (true, _, true, _) => Heading::E,
            (true, _, false, _) => Heading::W,
            (_, true, _, true) => Heading::N,
            (_, true, _, false) => Heading::S,
            (_, _, true, true) => Heading::NE,
            (_, _, false, true) => Heading::NW,
            (_, _, false, false) => Heading::SW,
            (_, _, true, false) => Heading::SE,
        }
    }

    /// The heading one eighth of a turn from this one towards `to`, the shorter way round, or
    /// counter-clockwise, the way the track turns, when `to` is straight behind. An owl that
    /// turns this way a tick passes every picture between two headings and never skips one.
    #[must_use]
    pub fn toward(self, to: Heading) -> Heading {
        let at = |h: Heading| HEADINGS.iter().position(|&x| x == h).unwrap_or(0);
        let step = match (at(to) + 8 - at(self)) % 8 {
            0 => 0,
            1..=4 => 1,
            _ => 7,
        };
        HEADINGS[(at(self) + step) % 8]
    }
}

/// What the bird is doing, which picks its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// In the air, flying `Heading` with its wings so.
    Flying(Heading, Wings),
    /// Sitting with folded wings, facing the viewer.
    Perched,
    /// Sitting with its wings half open.
    Spread,
}
