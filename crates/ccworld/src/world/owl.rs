//! Snowy owls: up to six, each carrying a lantern low round the home island. They fly one
//! circle, counter-clockwise on screen, with the lighthouse at its middle, so the near half
//! crosses in front of the tower and the far half passes behind it. An owl that is sent out
//! comes up through the roof of the lighthouse and spirals down round the tower out to the
//! circle; one that is called home climbs once round the tower and goes in at the top
//! (`flock.rs`, `track.rs`). They are not painted into the cells: each is a picture to place
//! over them (`picture.rs`).
//!
//! Must not know: sessions, files, cells, where the number of owls comes from.

mod flock;
#[cfg(test)]
mod golden_tests;
mod grids;
mod look;
mod picture;
mod sprite;
#[cfg(test)]
mod tests;
mod tower;
mod track;
#[cfg(test)]
mod turn_tests;

use super::geo::View;
use flock::Flock;
pub use look::{HEADINGS, Heading, Look, WINGS, Wings};
pub use picture::{Aloft, Pictures};
use track::Site;

/// The most owls drawn.
pub const MAX_OWLS: usize = 6;
/// The owls move once every tick, as everything else in the picture does.
pub const TICK_MS: u64 = 200;
/// The most ticks the flock is stepped for one frame when the clock has jumped ahead: five
/// minutes, well past the time in which every owl is where the wanted number puts it.
const CATCH_UP: u64 = 1_500;

/// Where and how one owl is drawn in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pose {
    /// The picture pixel of the bird's anchor: the feather its lantern hangs under.
    pub at: (i32, i32),
    /// Its picture.
    pub look: Look,
    /// Whether it is on the far half of its turn, behind the tower.
    pub far: bool,
    /// The first hidden row of an owl on the roof or passing through it.
    pub floor: Option<i32>,
}

/// The owls of one picture: the flock, the number wanted out and the tick the flock stands at.
#[derive(Debug, Default)]
pub struct Owls {
    flock: Flock,
    want: usize,
    /// `None` before the first frame.
    tick: Option<u64>,
    /// The track the owls were last placed on.
    site: Option<Site>,
    pictures: Pictures,
}

impl Owls {
    /// The tick the flock stands at; `None` before the first frame.
    #[cfg(test)]
    pub fn tick(&self) -> Option<u64> {
        self.tick
    }

    /// Sets how many owls are wanted out from the next frame on; more than [`MAX_OWLS`] is
    /// taken as that many.
    pub fn want(&mut self, want: usize) {
        self.want = want;
    }

    /// Steps the flock to `t_ms` and gives the pictures of the owls that show in `view`, with
    /// their slots, the farthest first. A clock that runs backwards starts the flock again
    /// from inside the lighthouse. With none wanted and none out nothing is worked out.
    pub fn fly(&mut self, view: &View, t_ms: u64) -> Vec<Aloft> {
        let now = t_ms / TICK_MS;
        let last = self.tick.replace(now);
        if self.want == 0 && self.flock.out() == 0 {
            return Vec::new();
        }
        let site = Site::of(view);
        // A resized window moves the track: the owls are placed on it in this frame, not at
        // the next tick, so none is drawn where the old window had it.
        let moved = self.site.replace(site).is_some_and(|was| was != site);
        match last {
            Some(last) if last <= now => {
                for _ in 0..(now - last).clamp(u64::from(moved), CATCH_UP) {
                    self.flock.step(&site, self.want);
                }
            }
            _ => self.flock = Flock::new(),
        }
        let mut poses = self.flock.poses(&site);
        poses.sort_by_key(|(_, p)| (!p.far, p.at.1));
        poses
            .into_iter()
            .filter_map(|(slot, pose)| self.pictures.of(view, slot, pose))
            .collect()
    }
}
