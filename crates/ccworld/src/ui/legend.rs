//! The legend: a box that says what the picture's signs mean and lists the keys, drawn over an
//! already composed frame.
//!
//! Must not know: sessions, what a key does, terminal bytes.

use ccworld_term::{Frame, Key};

use crate::ui::keys::listed;
use crate::ui::settings::{clear_blocks, draw_box, put};
use crate::ui::text::Tone;

#[cfg(test)]
mod tests;

/// The box while it is open.
#[derive(Clone, Copy, Debug)]
pub struct Open {
    /// Whether the porthole's keys are listed: only where the terminal can open one.
    pub porthole: bool,
}

/// Box width in cells.
const BOX_W: u16 = 100;
/// Left edge of the text inside the box, from the box's left edge.
const INSET: u16 = 2;
/// Cells the sign or key of a row takes, so the meanings line up.
const LABEL_W: u16 = 28;
/// The key line.
const KEYS: &str = "esc, q or ? close";

/// The signs of the picture and what each means.
const SIGNS: [(&str, &str); 17] = [
    ("ship with sails set", "working"),
    (
        "limp sails, no wake",
        "working, but no sign of life for ten minutes",
    ),
    (
        "net with corks at the stern",
        "edited a file that the ship with the same corks edited too",
    ),
    (
        "at the pier, yellow flag",
        "needs you: a permission, an answer or a plan",
    ),
    (
        "man with a lantern there",
        "meets that ship; his fire: it has waited ten minutes",
    ),
    ("red flag, flare, flames", "a turn failed"),
    (
        "lantern at the masthead",
        "finished its turn and not yet looked at",
    ),
    (
        "furled sails, no lantern",
        "idle, or stopped by the plan limit",
    ),
    (
        "ship in a block of ice",
        "its prompt cache is going or gone cold",
    ),
    ("lit gun ports", "how full its context is; red from 90%"),
    (
        "three, two or one mast",
        "Opus or Fable, another model, Haiku",
    ),
    (
        "fish and gulls",
        "tokens a minute: more of them, more tokens",
    ),
    ("dories", "its subagents (at most six drawn in all)"),
    (
        "owls at the lighthouse",
        "the keeper's subagents (at most six)",
    ),
    (
        "fish rack on the crest",
        "tokens in each of the last eight hours",
    ),
    (
        "sea ice, then a red lamp",
        "your plan limit: closing in as you reach it, then hit",
    ),
    (
        "tents on the ice",
        "each is half an hour until the limit resets (at most eight)",
    ),
];

/// Whether `key` closes the box.
#[must_use]
pub fn closes(key: Key) -> bool {
    matches!(key, Key::Esc | Key::Char('q' | '?'))
}

/// Draws the box `open` centred over `frame`, or nothing when the frame cannot hold it. Returns
/// the box drawn, as left column, top row, columns and rows.
pub fn draw(frame: &mut Frame, open: Open) -> Option<(u16, u16, u16, u16)> {
    let signs = u16::try_from(SIGNS.len()).ok()?;
    let keys = u16::try_from(listed(open.porthole).count()).ok()?;
    // Two borders, two titles, a gap between the parts and one before the key line.
    let h = signs + keys + 8;
    if frame.cols() < BOX_W || frame.rows() < h {
        return None;
    }
    let (x, y) = ((frame.cols() - BOX_W) / 2, (frame.rows() - h) / 2);
    clear_blocks(frame, (x, y), (BOX_W, h));
    draw_box(frame, (x, y), (BOX_W, h));
    let at = x + INSET;
    put(frame, at, y + 1, "What you see", Tone::Bright);
    let mut row = y + 2;
    for (sign, meaning) in SIGNS {
        put(frame, at, row, sign, Tone::Alert);
        put(frame, at + LABEL_W, row, meaning, Tone::Text);
        row += 1;
    }
    put(frame, at, row + 1, "Keys", Tone::Bright);
    row += 2;
    for b in listed(open.porthole) {
        put(frame, at, row, b.keys, Tone::Alert);
        put(frame, at + LABEL_W, row, b.does, Tone::Text);
        row += 1;
    }
    put(frame, at, row + 1, KEYS, Tone::Quiet);
    Some((x, y, BOX_W, h))
}
