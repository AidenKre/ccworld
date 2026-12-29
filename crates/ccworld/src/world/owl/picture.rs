//! An owl as a picture to place over the cells: the pixels it paints, without those the
//! lighthouse or the roof hides (docs/decisions/0180). A picture that nothing hides is made
//! once for each look and kept, so the terminal is sent it once.
//!
//! Must not know: where an owl flies, what text lies over it, how a picture reaches a screen.

use std::sync::Arc;

use ccworld_term::Picture;

use super::tower::Tower;
use super::{Look, Pose, sprite};
use crate::world::cutout::cutout;
use crate::world::geo::View;

/// Room round a bird's anchor, more than any look and its lantern's light reach.
const AROUND: i32 = 10;

/// One owl's picture and where it goes.
#[derive(Clone, Debug)]
pub struct Aloft {
    /// Which of the flock it is: the same while it is out.
    pub slot: usize,
    /// The picture pixel of the picture's top left.
    pub at: (i32, i32),
    /// What is shown.
    pub picture: Arc<Picture>,
}

/// A look's picture and where its top left lies from the bird's anchor.
type Kept = (Look, Arc<Picture>, (i32, i32));

/// The pictures of the looks shown so far.
#[derive(Debug, Default)]
pub struct Pictures {
    kept: Vec<Kept>,
}

impl Pictures {
    /// The picture of the owl `slot` in `pose` over `view`; `None` when all of it is hidden.
    pub fn of(&mut self, view: &View, slot: usize, pose: Pose) -> Option<Aloft> {
        let tower = Tower::of(view);
        let hidden = |x: i32, y: i32| {
            let (x, y) = (pose.at.0 + x - AROUND, pose.at.1 + y - AROUND);
            (pose.far && tower.covers(x, y)) || pose.floor.is_some_and(|row| y >= row)
        };
        let side = 2 * AROUND;
        let cut = (0..side).any(|y| (0..side).any(|x| hidden(x, y)));
        let kept = self.kept.iter().find(|k| !cut && k.0 == pose.look);
        let (picture, from) = if let Some((_, picture, from)) = kept {
            (Arc::clone(picture), *from)
        } else {
            let paint = |c: &mut _| sprite::paint(c, (AROUND, AROUND), pose.look, &hidden);
            let (picture, (x, y)) = cutout((side, side), &paint)?;
            let made = (Arc::new(picture), (x - AROUND, y - AROUND));
            if !cut {
                self.kept.push((pose.look, Arc::clone(&made.0), made.1));
            }
            made
        };
        Some(Aloft {
            slot,
            at: (pose.at.0 + from.0, pose.at.1 + from.1),
            picture,
        })
    }
}
