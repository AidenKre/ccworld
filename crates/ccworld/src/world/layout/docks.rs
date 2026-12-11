//! The berths of the two docks, each against the dock it is tied to.
//!
//! The gray dock is the breakwater south of the island (`shore::BREAKWATER`) and the wooden
//! docks the two wharves west and east of it (`shore::WHARVES`). Each has berths on both sides:
//! a hull on the near (north) side lies a pixel or two from the dock, and a ship on the far
//! (south) side lies so that a three-master's masthead stands just below it. The waterlines are worked
//! out from the picture, not from the dock's own line.
//!
//! Must not know: sessions, which area wants which ships.

use super::super::fixed::{Fx, fx};
use super::{ROWS, Slot};

/// A berth at world `(x, y)`, with `y` in 1/256 units because a ship must stand a pixel or two
/// from the drawn dock, which no whole number of units gives at both zooms. `row` is the row of
/// `ROWS` the walk keys count the berth in. All face the same way, so a dock's row reads as
/// one line of ships tied up.
const fn berth(x: i32, y: Fx, row: usize, label_above: bool) -> Slot {
    Slot {
        x: fx(x),
        y,
        mirror: false,
        label_above,
        row: fx(ROWS[row]),
    }
}

/// The waterline of the berths on the north side of the breakwater: 125.25. A hull stands 1
/// to 3 pixels from the stone at both zooms from 125 to 125.375 only.
const MOLE_NEAR: Fx = fx(125) + 64;
/// The waterline of the berths on the south side of the breakwater: 169.5. From 168 to 169.5,
/// measured, a three-master's masthead has one row of water between it and the stone in the
/// smallest window; 169.5 is where the owner's picture has it.
const MOLE_FAR: Fx = fx(169) + 128;
/// The waterline of the berths on the north side of a wharf: 73.25. The window is 73.125 to
/// 73.375.
const WHARF_NEAR: Fx = fx(73) + 64;
/// The waterline of the berths on the south side of a wharf: 113.5. From 112 to 113.5,
/// measured, a three-master's masthead has one row of water between it and the deck in the
/// smallest window.
const WHARF_FAR: Fx = fx(113) + 128;

/// The gray dock's berths, in number order: the island side from the shore end east, then
/// the outer side the same way, 41 units apart. The first lies as near the shore as a
/// three-master's hull can without touching the stone that runs up to it. A label goes on the
/// side away from the dock.
pub const CALM: [Slot; 6] = [
    berth(118, MOLE_NEAR, 2, true),
    berth(159, MOLE_NEAR, 2, true),
    berth(200, MOLE_NEAR, 2, true),
    berth(118, MOLE_FAR, 3, false),
    berth(159, MOLE_FAR, 3, false),
    berth(200, MOLE_FAR, 3, false),
];

/// The wooden docks' berths, in number order: the north side of the west wharf, of the east
/// one, then the south side of the west wharf and of the east one. A label goes on the side
/// away from the wharf.
pub const PIER: [Slot; 4] = [
    berth(53, WHARF_NEAR, 1, true),
    berth(228, WHARF_NEAR, 1, true),
    berth(53, WHARF_FAR, 2, false),
    berth(228, WHARF_FAR, 2, false),
];
