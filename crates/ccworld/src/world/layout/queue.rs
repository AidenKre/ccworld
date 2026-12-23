//! Who takes which number: the queue for the two docks, the overflow into the anchorage, the
//! closing of gaps at the docks and the anchorage, and the way back to sea.
//!
//! A dock holds its first n numbers. A ship that finds the dock it wants full waits in the
//! anchorage, and when a berth frees the waiting ship with the highest anchorage number takes
//! it, so the anchorage keeps its own numbers without a gap.
//!
//! Must not know: sessions, activities, where the slots lie.

use std::collections::BTreeSet;

use super::{Area, Layout, Slot, quadrants, slots};

/// What one ship holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Held {
    /// Where it lies.
    pub(super) area: Area,
    /// The number of its slot there.
    pub(super) number: usize,
    /// The area it is to lie in when there is room: `area`, unless it waits in the anchorage.
    pub(super) want: Area,
}

/// What one call asks for one ship.
struct Wish<'a> {
    /// The ship.
    id: &'a str,
    /// The area it is to lie in.
    want: Area,
    /// Whether the call named an area, and `want` was not kept from before.
    told: bool,
}

/// The docks: the areas whose ships wait in the anchorage when they find them full.
const DOCKS: [Area; 2] = [Area::Calm, Area::Pier];
/// The areas that close their gaps. The fishing grounds keep theirs, so that a ship that
/// leaves them moves nobody.
const CLOSING: [Area; 3] = [Area::Anchorage, Area::Pier, Area::Calm];

impl Layout {
    /// Slots for `ships` (id and wanted area), in the same order. `None` keeps the area the
    /// ship wants already, or the gray dock for a new id; such a ship is not moved out of the
    /// anchorage for a berth. After the call the n ids holding a slot of the anchorage or a
    /// dock hold its first n; the fishing numbers may have gaps.
    ///
    /// In this order: ids missing from the call, or wanting another area than before, release
    /// their slots, except a ship waiting in the anchorage that is sent to a dock or the
    /// anchorage, which keeps its number there. Each dock gives its free numbers, lowest first, to the ships waiting for it,
    /// highest anchorage number first. New and moved ids then take a number of the area they
    /// want, in call order: the lowest free one, but at sea a ship that has fished before goes
    /// back to its slot or as near it as there is room (`quadrants::back`). One that finds its
    /// dock full waits in the anchorage. While a gap remains in the anchorage or a dock the
    /// highest number moves into the lowest gap. So a working ship never moves, a stopped one
    /// that stays moves only for a departure no arrival made up for, and an id with no slot,
    /// because what it wants is full, gets `None`. An id missing from a call is forgotten.
    pub fn place(&mut self, ships: &[(&str, Option<Area>)]) -> Vec<Option<Slot>> {
        let wishes: Vec<Wish<'_>> = ships
            .iter()
            .map(|&(id, area)| {
                let kept = self.held.get(id).map(|h| h.want);
                Wish {
                    id,
                    want: area.or(kept).unwrap_or(Area::Calm),
                    told: area.is_some(),
                }
            })
            .collect();
        // A waiting ship sent to the other dock, or to the anchorage itself, keeps its place
        // there rather than leave it and queue again at another number.
        for (id, h) in &mut self.held {
            let sent = wishes.iter().find(|w| w.id == id).map(|w| w.want);
            if h.area == Area::Anchorage
                && let Some(want) = sent
                && want != Area::Fishing
            {
                h.want = want;
            }
        }
        // Releases before arrivals, so a newcomer can take any slot freed in the same call.
        self.held
            .retain(|id, h| wishes.iter().any(|w| w.id == id && w.want == h.want));
        self.fished
            .retain(|id, _| wishes.iter().any(|w| w.id == id));
        for dock in DOCKS {
            self.call_in(dock, &wishes);
        }
        for &Wish { id, want, .. } in &wishes {
            if !self.held.contains_key(id) {
                self.arrive(id, want);
            }
        }
        for area in CLOSING {
            self.fill_gaps(area);
        }
        ships
            .iter()
            .map(|&(id, _)| self.held.get(id).map(|h| self.slot(h.area, h.number)))
            .collect()
    }

    /// Gives `dock`'s free numbers, lowest first, to the ships waiting for it that the call
    /// sent there, highest anchorage number first.
    fn call_in(&mut self, dock: Area, wishes: &[Wish<'_>]) {
        while let Some(number) = self.free_number(dock) {
            let sent = |id: &str| wishes.iter().any(|w| w.id == id && w.told);
            let next = self
                .held
                .iter_mut()
                .filter(|(id, h)| h.area == Area::Anchorage && h.want == dock && sent(id))
                .max_by_key(|(_, h)| h.number);
            let Some((_, h)) = next else { break };
            h.area = dock;
            h.number = number;
        }
    }

    /// Seats a new or moved ship that wants `want` at the lowest free number there, or, when
    /// that is a full dock, at the lowest free number of the anchorage to wait; it holds nothing
    /// if neither has room. A ship that has fished before and wants the sea is seated by
    /// `quadrants::back` instead.
    fn arrive(&mut self, id: &str, want: Area) {
        let at = |area: Area, layout: &Layout| layout.free_number(area).map(|n| (area, n));
        let last = self.fished.get(id).filter(|_| want == Area::Fishing);
        let seat = match last {
            Some(&last) => {
                let taken = self.taken(want);
                quadrants::back(last, |n| !taken.contains(&n)).map(|n| (want, n))
            }
            None => at(want, self).or_else(|| {
                DOCKS
                    .contains(&want)
                    .then(|| at(Area::Anchorage, self))
                    .flatten()
            }),
        };
        if let Some((area, number)) = seat {
            if area == Area::Fishing {
                self.fished.insert(id.to_string(), number);
            }
            self.held
                .insert(id.to_string(), Held { area, number, want });
        }
    }

    /// The numbers held in `area`.
    fn taken(&self, area: Area) -> BTreeSet<usize> {
        self.held
            .values()
            .filter(|h| h.area == area)
            .map(|h| h.number)
            .collect()
    }

    /// The lowest number of `area` nobody holds.
    fn free_number(&self, area: Area) -> Option<usize> {
        let taken = self.taken(area);
        (0..slots(area).len()).find(|i| !taken.contains(i))
    }

    /// Moves the highest numbers of `area` down into its gaps, the highest into the lowest.
    fn fill_gaps(&mut self, area: Area) {
        let taken = self.taken(area);
        let gaps = (0..taken.len()).filter(|i| !taken.contains(i));
        for (&from, to) in taken.iter().rev().zip(gaps) {
            for h in self.held.values_mut() {
                if h.area == area && h.number == from {
                    h.number = to;
                }
            }
        }
    }
}
