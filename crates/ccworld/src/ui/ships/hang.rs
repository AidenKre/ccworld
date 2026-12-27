//! Which rule a sailing ship's label is hung by: what the ship left hung it one way and what it
//! is bound for may hang it another, so the label goes from the one to the other along the
//! voyage and never steps across.
//!
//! Must not know: pixels, cells, what a label says.

use std::collections::BTreeMap;

use crate::world::fixed::{Fx, fx};

/// The share of a voyage, or of a rule, that is all of it.
pub const WHOLE: i32 = 1_000;

/// A rule for the left edge of a label, or a mix of the two: from the left edge of a slot as
/// wide as its berth's, or from the left edge of the ship's sprite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hang {
    /// World units of the slot, centred on the ship's middle; 0 for the sprite's rule.
    pub slot: Fx,
    /// The share of the sprite's rule, `0..=WHOLE`.
    pub edge: i32,
}

impl Hang {
    /// The rule of a berth whose slot is `pitch` world units wide, or of one with no slot.
    #[must_use]
    pub fn of(pitch: Option<i32>) -> Hang {
        Hang {
            slot: pitch.map_or(0, fx),
            edge: if pitch.is_some() { 0 } else { WHOLE },
        }
    }

    /// The mix of this rule and `to` with `done` of `WHOLE` of the way gone.
    #[must_use]
    fn toward(self, to: Hang, done: i32) -> Hang {
        let mix = |a: i32, b: i32| a + (b - a) * done / WHOLE;
        Hang {
            slot: mix(self.slot, to.slot),
            edge: mix(self.edge, to.edge),
        }
    }
}

/// One ship's voyage as its label sees it.
#[derive(Clone, Copy, Debug)]
struct Leg {
    /// Where the ship is bound.
    berth: (Fx, Fx),
    /// The rule of that berth.
    to: Hang,
    /// The rule in force when the ship was last bound there.
    from: Hang,
    /// The rule of the last frame.
    now: Hang,
}

/// The voyage of every ship of the last frame, by `ShipDraw::key`.
#[derive(Debug, Default)]
pub struct Hangs(BTreeMap<u64, Leg>);

impl Hangs {
    /// The rule for the label of the ship `key`, bound for `berth` with the rule `to`, with
    /// `done` of `WHOLE` of its voyage gone, or `None` for a ship that is moored: then the
    /// berth's own rule holds. A ship bound somewhere new goes on from the rule it had.
    pub fn sail(&mut self, key: u64, berth: (Fx, Fx), to: Hang, done: Option<i32>) -> Option<Hang> {
        let leg = self.0.entry(key).or_insert(Leg {
            berth,
            to,
            from: to,
            now: to,
        });
        if (leg.berth, leg.to) != (berth, to) {
            (leg.berth, leg.to, leg.from) = (berth, to, leg.now);
        }
        leg.now = done.map_or(to, |done| leg.from.toward(to, done));
        done.map(|_| leg.now)
    }

    /// Forgets the ships `here` does not hold.
    pub fn retain(&mut self, here: impl Fn(u64) -> bool) {
        self.0.retain(|&key, _| here(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEA: (Fx, Fx) = (1, 2);
    const PIER: (Fx, Fx) = (3, 4);

    #[test]
    fn a_rule_is_a_slot_or_the_sprite_s_edge() {
        assert_eq!(
            Hang::of(Some(41)),
            Hang {
                slot: fx(41),
                edge: 0
            }
        );
        assert_eq!(
            Hang::of(None),
            Hang {
                slot: 0,
                edge: WHOLE
            }
        );
    }

    #[test]
    fn a_voyage_goes_from_the_old_rule_to_the_new_one() {
        let (slot, edge) = (Hang::of(Some(40)), Hang::of(None));
        let mut h = Hangs::default();
        assert_eq!(h.sail(7, SEA, slot, None), None);
        assert_eq!(h.sail(7, PIER, edge, Some(0)), Some(slot));
        let half = Hang {
            slot: fx(20),
            edge: 500,
        };
        assert_eq!(h.sail(7, PIER, edge, Some(500)), Some(half));
        assert_eq!(h.sail(7, PIER, edge, Some(WHOLE)), Some(edge));
        assert_eq!(h.sail(7, PIER, edge, None), None);
    }

    #[test]
    fn a_new_berth_part_way_goes_on_from_where_the_label_was() {
        let (slot, edge) = (Hang::of(Some(40)), Hang::of(None));
        let mut h = Hangs::default();
        h.sail(7, SEA, slot, None);
        let half = h.sail(7, PIER, edge, Some(500));
        assert_eq!(h.sail(7, SEA, slot, Some(0)), half);
    }

    #[test]
    fn a_new_ship_is_hung_by_its_berth_and_a_forgotten_one_is_new() {
        let (slot, edge) = (Hang::of(Some(40)), Hang::of(None));
        let mut h = Hangs::default();
        assert_eq!(h.sail(7, SEA, slot, Some(100)), Some(slot));
        h.retain(|key| key != 7);
        assert_eq!(h.sail(7, PIER, edge, Some(0)), Some(edge));
    }
}
