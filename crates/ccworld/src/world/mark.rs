//! The marks a frame leaves between its parts, so that a caller can time them. With none set
//! a mark costs one `Option` test (docs/decisions/0106).
//!
//! Must not know: the clock, or what the marks are used for.

use std::fmt;

/// A part of a frame, in the order a frame runs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Repainting the sky and sea.
    Sea,
    /// Rebuilding the base: the sea with the ice and the statics over it.
    Base,
    /// Copying the base into the frame.
    Copy,
    /// The fleet.
    Fleet,
    /// The spotlight and the lamp.
    Light,
    /// The snowfall.
    Snow,
    /// Labels and shading.
    Labels,
    /// Encoding the picture to cells.
    Encode,
    /// The text over the cells.
    Overlay,
    /// The diff against the frame before: marked by whoever diffs.
    Diff,
}

/// What a mark says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// The part has just run. Every part gets this or [`Mark::Skipped`] once a frame.
    Ran(Part),
    /// The part did not run in this frame.
    Skipped(Part),
    /// What ran since the mark before is work the part needs, done ahead of its turn.
    Ahead(Part),
}

impl Mark {
    /// [`Mark::Ran`] if `ran`, else [`Mark::Skipped`].
    pub fn of(ran: bool, part: Part) -> Mark {
        if ran {
            Mark::Ran(part)
        } else {
            Mark::Skipped(part)
        }
    }
}

/// Who is told of the marks; by default nobody.
#[derive(Default)]
pub struct Marks(Option<Box<dyn FnMut(Mark)>>);

impl Marks {
    /// Marks that are handed to `take`.
    pub fn new(take: impl FnMut(Mark) + 'static) -> Marks {
        Marks(Some(Box::new(take)))
    }

    /// Leaves `mark`.
    pub fn mark(&mut self, mark: Mark) {
        if let Some(take) = &mut self.0 {
            take(mark);
        }
    }
}

impl fmt::Debug for Marks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Marks({})", self.0.is_some())
    }
}
