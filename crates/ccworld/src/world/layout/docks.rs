//! The berths of the two docks, each hull against the dock it is tied to.
//!
//! The calm dock is the gray breakwater south of the island (`shore::BREAKWATER`), and the
//! urgent one the wooden wharves west and east of it (`shore::WHARVES`). A berth lies on the
//! side of its dock the hull lies on, a pixel or two from it at every zoom: its waterline is
//! worked out from the picture, not from the dock's own line.
//!
//! Must not know: sessions, which area wants which ships.

use super::super::fixed::{Fx, fx};
use super::{ROWS, Slot};

/// A berth at world `(x, y)`, with `y` in 1/256 units because the hull must stand a pixel or two
/// from the drawn dock, which no whole number of units gives at both zooms. `row` is the row of
/// `ROWS` the walk keys count the berth in.
const fn berth(x: i32, y: Fx, row: usize, mirror: bool, label_above: bool) -> Slot {
    Slot {
        x: fx(x),
        y,
        mirror,
        label_above,
        row: fx(ROWS[row]),
    }
}

/// The waterline of the berths along the north side of the breakwater, in 1/256 units: 125.25.
/// A hull stands 1 to 3 pixels from the stone at both zooms from 125 to 125.375 only.
const MOLE_Y: Fx = fx(125) + 64;
/// The waterline of the berths along the north side of a wharf, in 1/256 units: 73.25. The
/// window is 73.125 to 73.375.
const WHARF_Y: Fx = fx(73) + 64;

/// The calm dock's berths, in number order: along the north side of the breakwater, 40 units
/// apart from its west end, where its first hull clears the stone running up to the shore. Numbers
/// go west, east, middle west, middle east, so the first three lie evenly and the fourth fills
/// the gap.
pub const CALM: [Slot; 3] = [
    berth(168, MOLE_Y, 2, false, true),
    berth(248, MOLE_Y, 2, false, false),
    berth(208, MOLE_Y, 2, true, true),
];

/// The urgent dock's berths, in number order: along the north side of the west wharf and of the
/// east one, in turn. Each wharf has room for one hull: the island's coast shuts the inner end,
/// and the fishing grounds' band of open water the outer.
pub const URGENT: [Slot; 2] = [
    berth(58, WHARF_Y, 1, false, true),
    berth(244, WHARF_Y, 1, false, true),
];

/// Every berth of both docks, the calm dock's first.
pub const PIER: [Slot; 5] = [CALM[0], CALM[1], CALM[2], URGENT[0], URGENT[1]];
