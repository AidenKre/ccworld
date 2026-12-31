//! Who gives way at the lighthouse door. Every way begins there, so a man goes out or comes home
//! past it only while no other is near it, and two of one wharf keep their distance on the way
//! home. That is what tells two men apart who would else walk in one spot.
//!
//! Must not know: ships, pixels, what a man looks like.

use super::way::{PLACES, is_west};

#[cfg(test)]
mod tests;

/// How many steps of every way belong to the door, and how many a man keeps behind the next:
/// one who stands a step farther is clear of all who pass there.
const APART: usize = 14;

/// Where the men are, by place.
#[derive(Clone, Copy, Debug)]
pub struct Traffic {
    /// How many steps each is from the lighthouse: 0 is inside.
    pub steps: [usize; PLACES],
    /// Whether each has nobody left to wait for.
    pub homeward: [bool; PLACES],
}

impl Traffic {
    /// Whether the man of `place`, who is inside, can come out: nobody is at the door, and
    /// nobody of his wharf comes towards him on the way they share.
    pub fn may_leave(&self, place: usize) -> bool {
        self.others(place).all(|(other, steps)| {
            let towards = self.homeward[other] && is_west(other) == is_west(place);
            !at_door(steps) && !towards
        })
    }

    /// Whether the man of `place` can take a step home. He lets one who is at the door go
    /// first, and one of his wharf who is on his way home before him.
    pub fn may_return(&self, place: usize) -> bool {
        let at = self.steps[place];
        self.others(place).all(|(other, steps)| {
            let door_taken = at == APART && at_door(steps);
            let ahead = (steps, other) < (at, place) && at - steps < APART;
            let follows = self.homeward[other] && is_west(other) == is_west(place) && ahead;
            !door_taken && !follows
        })
    }

    /// Whether the man of `place` would be put at the door where one before him already is.
    pub fn crowds(&self, place: usize) -> bool {
        at_door(self.steps[place])
            && self
                .others(place)
                .any(|(other, steps)| other < place && at_door(steps))
    }

    /// The other men who are out, with their steps.
    fn others(&self, place: usize) -> impl Iterator<Item = (usize, usize)> {
        let all = self.steps.into_iter().enumerate();
        all.filter(move |&(other, steps)| other != place && steps > 0)
    }
}

/// Whether a man `steps` from the lighthouse is out and at the door.
fn at_door(steps: usize) -> bool {
    (1..APART).contains(&steps)
}
