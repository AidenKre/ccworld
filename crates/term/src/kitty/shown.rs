//! How the Kitty adapter finds what a frame changes on screen, and remembers what it showed.
//!
//! Must not know: the app's types, how bytes reach the terminal.

use crate::Caps;
use crate::Frame;
use crate::diff::{diff, diff_damaged};

/// Appends to `buf` the bytes that show `frame` over `prev`, the copy of what is on screen, as
/// [`diff`] does. Returns how many cells were written and whether `frame` was read from the
/// cells written since `prev` was settled with it, not whole; the bytes are the same.
pub(super) fn bytes(
    prev: Option<&Frame>,
    frame: &Frame,
    caps: Caps,
    buf: &mut Vec<u8>,
) -> (usize, bool) {
    if let Some(cells) = prev.and_then(|prev| diff_damaged(prev, frame, caps, buf)) {
        return (cells, true);
    }
    (diff(prev, frame, caps, buf), false)
}

/// Makes `prev` a copy of `frame`, which was just shown over it, and settles the two so the next
/// frame written into `frame` can be shown from its own cells. `by_damage` is what [`bytes`]
/// answered: the marked cells are all that differ, so only they are copied.
pub(super) fn remember(prev: &mut Option<Frame>, frame: &Frame, by_damage: bool) {
    let Some(shown) = prev else {
        let mut shown = frame.clone();
        frame.settle(&mut shown);
        *prev = Some(shown);
        return;
    };
    if !(by_damage && frame.copy_damaged_into(shown)) {
        shown.clone_from(frame);
    }
    frame.settle(shown);
}
