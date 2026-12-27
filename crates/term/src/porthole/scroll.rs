//! Scrolling another program's own view: the steps that can be asked, how steps still waiting
//! add up into one send, and what each sends. The set is closed, so that looking at a window
//! can never type into it.
//!
//! Must not know: windows, sockets, the app's types.

/// Lines one send moves at most: a flick's steps beyond it are dropped.
pub(super) const MOST_LINES: i32 = 30;
/// Pages one send moves at most.
pub(super) const MOST_PAGES: i32 = 8;
/// The key, as kitty names it, that takes Claude Code's fullscreen view to its live end.
pub(super) const TO_END: &str = "ctrl+end";

/// One scroll asked of the program in a window that is on the alternate screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    /// One line towards the start.
    LineUp,
    /// One line towards the live end.
    LineDown,
    /// A page towards the start.
    PageUp,
    /// A page towards the live end.
    PageDown,
    /// Back to the live end.
    End,
}

/// Steps waiting to go in one send; a count above 0 is towards the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pending {
    Lines(i32),
    Pages(i32),
    End,
}

impl Pending {
    pub(super) fn of(step: Scroll) -> Pending {
        match step {
            Scroll::LineUp => Pending::Lines(1),
            Scroll::LineDown => Pending::Lines(-1),
            Scroll::PageUp => Pending::Pages(1),
            Scroll::PageDown => Pending::Pages(-1),
            Scroll::End => Pending::End,
        }
    }

    /// Adds `step` to what waits, if the two can go as one; up and down cancel out, and the
    /// live end undoes whatever waited before it.
    pub(super) fn take(&mut self, step: Scroll) -> bool {
        let sum = |a: i32, b: i32, most: i32| (a + b).clamp(-most, most);
        *self = match (*self, Pending::of(step)) {
            (_, Pending::End) => Pending::End,
            (Pending::Lines(a), Pending::Lines(b)) => Pending::Lines(sum(a, b, MOST_LINES)),
            (Pending::Pages(a), Pending::Pages(b)) => Pending::Pages(sum(a, b, MOST_PAGES)),
            _ => return false,
        };
        true
    }

    /// Whether the steps cancelled out.
    pub(super) fn is_nothing(self) -> bool {
        matches!(self, Pending::Lines(0) | Pending::Pages(0))
    }

    /// Whether this moves towards the start, the only way a view at its live end can go.
    pub(super) fn is_up(self) -> bool {
        matches!(self, Pending::Lines(1..) | Pending::Pages(1..))
    }
}

/// `count` turns of a mouse wheel, above 0 towards the start, as the SGR reports a program
/// reading the mouse gets; the pointer is in column 2 of `row`, counted from 1.
pub(super) fn wheel(count: i32, row: usize) -> String {
    let button = if count > 0 { 64 } else { 65 };
    let turns = usize::try_from(count.unsigned_abs()).unwrap_or(0);
    format!("\x1b[<{button};2;{row}M").repeat(turns)
}

/// The page key, as kitty names it, once for each of `count` pages.
pub(super) fn page_keys(count: i32) -> Vec<&'static str> {
    let key = if count > 0 { "page_up" } else { "page_down" };
    let presses = usize::try_from(count.unsigned_abs()).unwrap_or(0);
    vec![key; presses]
}
