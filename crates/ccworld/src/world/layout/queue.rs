//! Who takes which number: the queue for the two docks, the overflow into the anchorage and
//! the closing of gaps in every area.
//!
//! A dock holds its first n numbers. A ship that does not fit the dock it wants waits in the
//! anchorage with its rank, and when a berth frees the best of the waiting takes it: the
//! highest rank, then the highest anchorage number. Rank is what the caller says a ship is
//! worth on the day it arrives; it is kept from then on and never looked at again.
//!
//! Must not know: sessions, activities, where the slots lie.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use super::{Area, Layout, Slot, slots};

/// What one ship holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Held {
    /// Where it lies.
    pub(super) area: Area,
    /// The number of its slot there.
    pub(super) number: usize,
    /// The area it is to lie in when there is room: `area`, unless it waits in the anchorage.
    pub(super) want: Area,
    /// Its rank on arrival at `want`; the higher, the sooner it is served.
    pub(super) rank: u8,
}

/// One ship of a call, with the area it wants settled.
struct Wish<'a> {
    /// The ship's id.
    id: &'a str,
    /// The area it wants.
    want: Area,
    /// Its rank if it arrives now.
    rank: u8,
    /// The call named no area: the ship keeps its place and is not moved for anyone.
    fixed: bool,
}

/// One ship asking for a berth: a ship that waits in the anchorage, or one that arrives.
struct Turn<'a> {
    /// The ship's id.
    id: &'a str,
    /// Its rank.
    rank: u8,
    /// The anchorage number it waits at; `None` for a ship that arrives.
    waiting_at: Option<usize>,
    /// Its place in the call.
    order: usize,
}

/// The docks.
const DOCKS: [Area; 2] = [Area::Calm, Area::Pier];
/// Every area.
const AREAS: [Area; 4] = [Area::Fishing, Area::Anchorage, Area::Pier, Area::Calm];

impl Layout {
    /// Slots for `ships` (id, wanted area and rank), in the same order. `None` keeps the held
    /// area, or the anchorage for a new id. After the call the n ids holding a slot of an area
    /// hold its first n.
    ///
    /// In this order: ids missing from the call, or wanting another area than before, release
    /// their slots. Arrivals are then served by rank, then in call order. One for a dock takes
    /// the lowest free number; at a full dock a ship of higher rank than one seated moves that
    /// one, the highest number of those of lower rank, out to the anchorage and takes its number;
    /// otherwise it waits in the anchorage. A dock that has a free number gives it to the
    /// waiting and the arriving together, highest rank first, a waiting ship before an arriving
    /// one, the highest anchorage number first. While a gap remains in an area the highest
    /// number moves into the lowest gap. So a departure moves one ship, the one that takes the
    /// berth or the one that closes the gap, and one that stays moves for nothing else. An id
    /// with no slot, because its area and the anchorage are both full, gets `None`.
    pub fn place_ranked(&mut self, ships: &[(&str, Option<Area>, u8)]) -> Vec<Option<Slot>> {
        let wishes: Vec<Wish> = ships
            .iter()
            .map(|&(id, area, rank)| Wish {
                id,
                want: area.or_else(|| self.wants(id)).unwrap_or(Area::Anchorage),
                rank,
                fixed: area.is_none(),
            })
            .collect();
        // Releases before arrivals, so a newcomer can take any slot freed in the same call.
        self.held
            .retain(|id, h| wishes.iter().any(|w| w.id == id && w.want == h.want));
        let mut arrivals: Vec<(usize, &Wish)> = wishes
            .iter()
            .enumerate()
            .filter(|(_, w)| !self.held.contains_key(w.id))
            .collect();
        arrivals.sort_by_key(|&(_, w)| Reverse(w.rank));
        for &(_, w) in arrivals.iter().filter(|(_, w)| !DOCKS.contains(&w.want)) {
            self.seat(w, w.want);
        }
        for dock in DOCKS {
            self.serve(dock, &wishes, &arrivals);
        }
        for area in AREAS {
            self.fill_gaps(area);
        }
        ships
            .iter()
            .map(|&(id, _, _)| self.held.get(id).map(|h| self.slot(h.area, h.number)))
            .collect()
    }

    /// Gives `dock`'s free numbers, and the places of ships it can move out, to the ships
    /// waiting for it and arriving at it, in turn.
    fn serve(&mut self, dock: Area, wishes: &[Wish], arrivals: &[(usize, &Wish)]) {
        let waiting = self.held.iter().filter_map(|(id, h)| {
            let wish = wishes.iter().find(|w| w.id == id)?;
            (h.want == dock && h.area == Area::Anchorage && !wish.fixed).then_some(Turn {
                id: wish.id,
                rank: h.rank,
                waiting_at: Some(h.number),
                order: 0,
            })
        });
        let arriving = arrivals
            .iter()
            .filter(|(_, w)| w.want == dock)
            .map(|&(order, w)| Turn {
                id: w.id,
                rank: w.rank,
                waiting_at: None,
                order,
            });
        let mut turns: Vec<Turn> = waiting.chain(arriving).collect();
        turns.sort_by_key(|t| {
            (
                Reverse(t.rank),
                t.waiting_at.is_none(),
                Reverse(t.waiting_at),
                t.order,
            )
        });
        for turn in turns {
            if let Some(number) = self.free_number(dock) {
                self.take(&turn, dock, number);
            } else if turn.waiting_at.is_none() {
                self.displace_or_wait(&turn, dock, wishes);
            }
        }
    }

    /// A ship arriving at a full dock takes the number of the seated ship of lower rank that
    /// has the highest number, which goes to the anchorage; with none to move, or no room for it
    /// there, it waits in the anchorage itself.
    fn displace_or_wait(&mut self, turn: &Turn, dock: Area, wishes: &[Wish]) {
        let movable = |id: &str| wishes.iter().any(|w| w.id == id && !w.fixed);
        let victim = self
            .held
            .iter()
            .filter(|(id, h)| h.area == dock && h.rank < turn.rank && movable(id))
            .max_by_key(|(_, h)| h.number)
            .map(|(id, h)| (id.clone(), h.number));
        let room = self.free_number(Area::Anchorage);
        match (victim, room) {
            (Some((id, number)), Some(spot)) => {
                if let Some(h) = self.held.get_mut(&id) {
                    h.area = Area::Anchorage;
                    h.number = spot;
                }
                self.take(turn, dock, number);
            }
            (_, Some(spot)) => {
                self.take_as(turn, Area::Anchorage, spot, dock);
            }
            _ => {}
        }
    }

    /// Seats an arriving ship that wants `want`, which is not a dock, at the lowest free number
    /// there; it holds nothing if there is none.
    fn seat(&mut self, wish: &Wish, want: Area) {
        if let Some(number) = self.free_number(want) {
            self.held.insert(
                wish.id.to_string(),
                Held {
                    area: want,
                    number,
                    want,
                    rank: wish.rank,
                },
            );
        }
    }

    /// Puts `turn`'s ship at number `number` of `dock`: a ship that waits moves there, one that
    /// arrives holds a new place.
    fn take(&mut self, turn: &Turn, dock: Area, number: usize) {
        self.take_as(turn, dock, number, dock);
    }

    /// Puts `turn`'s ship at number `number` of `area`, wanting `want`.
    fn take_as(&mut self, turn: &Turn, area: Area, number: usize, want: Area) {
        match self.held.get_mut(turn.id) {
            Some(h) => {
                h.area = area;
                h.number = number;
            }
            None => {
                self.held.insert(
                    turn.id.to_string(),
                    Held {
                        area,
                        number,
                        want,
                        rank: turn.rank,
                    },
                );
            }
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
