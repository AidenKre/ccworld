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
/// one line of ships tied up. `label_above` is true for a berth on the near (north) side of its
/// dock.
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

/// World units from one berth of the gray dock to the next along it, and about as far between
/// the neighbouring slots of the anchorage's rows (41, and 40 between the last two). A ship's
/// label there may be as wide as that, so the labels of a row of ships lie side by side.
pub const PITCH: i32 = 41;

/// The gray dock's berths, in number order: the island side from the shore end east, then
/// the outer side the same way, `PITCH` units apart. The first lies as near the shore as a
/// three-master's hull can without touching the stone that runs up to it.
pub const CALM: [Slot; 6] = [
    berth(118, MOLE_NEAR, 2, true),
    berth(118 + PITCH, MOLE_NEAR, 2, true),
    berth(118 + 2 * PITCH, MOLE_NEAR, 2, true),
    berth(118, MOLE_FAR, 3, false),
    berth(118 + PITCH, MOLE_FAR, 3, false),
    berth(118 + 2 * PITCH, MOLE_FAR, 3, false),
];

/// The wooden docks' berths, in number order: the north side of the west wharf, of the east
/// one, then the south side of the west wharf and of the east one.
pub const PIER: [Slot; 4] = [
    berth(53, WHARF_NEAR, 1, true),
    berth(228, WHARF_NEAR, 1, true),
    berth(53, WHARF_FAR, 2, false),
    berth(228, WHARF_FAR, 2, false),
];
