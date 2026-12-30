//! What the caller has the scene show beside its ships: the catch on the fish rack, the prints
//! in the snow and the tents on the ice.
//!
//! Must not know: what any of them stands for, sessions, files, cells.

use super::super::extent::Rect;
use super::super::fair::Tent;
use super::super::fleet_draw::Piece;
use super::super::ice::ICE_FULL;
use super::super::things::racks::Catch;
use super::super::wharfman::Print;
use super::Scene;

/// The tents a scene was given and those in its base picture.
#[derive(Debug, Default)]
pub(super) struct Pitched {
    /// The tents to show once the ice is full.
    given: Vec<Tent>,
    /// The tents the base picture is to hold.
    standing: Vec<Tent>,
}

impl Pitched {
    /// Brings the tents that stand to those given, or to none unless the ice shown is full;
    /// returns whether they changed.
    pub(super) fn take_changed(&mut self, ice: u16) -> bool {
        let want: &[Tent] = if ice == ICE_FULL { &self.given } else { &[] };
        let changed = self.standing != want;
        if changed {
            self.standing.clear();
            self.standing.extend_from_slice(want);
        }
        changed
    }

    /// The tents the base picture is to hold.
    pub(super) fn standing(&self) -> &[Tent] {
        &self.standing
    }
}

impl Scene {
    /// Has the fish rack show `catch` from the next `paint` on.
    pub fn set_catch(&mut self, catch: &Catch) {
        self.rack.show(catch);
    }

    /// Has the snow of the land show exactly `prints` from the next `paint` on.
    pub fn set_prints(&mut self, prints: &[Print]) {
        self.prints.clear();
        self.prints.extend_from_slice(prints);
    }

    /// The picture of the fish rack in the last `paint`; `None` while it is in the frame.
    pub fn rack(&self) -> Option<&Piece> {
        self.rack.piece()
    }

    /// The box the fish rack stands in, which reaches out over the sea behind the island.
    pub fn rack_reach(&self) -> Rect {
        self.rack.reach()
    }

    /// Has `tents` stand on the ice from the next `paint` on, while the ice shown is full.
    pub fn set_tents(&mut self, tents: &[Tent]) {
        if self.fair.given != tents {
            self.fair.given.clear();
            self.fair.given.extend_from_slice(tents);
        }
    }

    /// The tents that stood in the last `paint`.
    pub fn tents(&self) -> &[Tent] {
        self.fair.standing()
    }
}

#[cfg(test)]
mod tests {
    use super::super::SceneInput;
    use super::*;
    use crate::world::geo::View;

    const TWO: [Tent; 2] = [((4, 40), 0), ((24, 44), 1)];

    #[test]
    fn tents_stand_on_full_ice_only_and_a_change_is_told_once() {
        let mut fair = Pitched {
            given: TWO.to_vec(),
            standing: Vec::new(),
        };
        assert!(!fair.take_changed(ICE_FULL - 1));
        assert_eq!(fair.standing(), []);
        assert!(fair.take_changed(ICE_FULL));
        assert_eq!(fair.standing(), TWO);
        assert!(!fair.take_changed(ICE_FULL));
        fair.given.truncate(1);
        assert!(fair.take_changed(ICE_FULL));
        assert_eq!(fair.standing(), &TWO[..1]);
        assert!(fair.take_changed(0));
        assert_eq!(fair.standing(), []);
    }

    #[test]
    fn a_tent_is_in_the_picture_from_the_next_paint_on_until_it_is_taken_away() {
        for size in [(136, 40), (300, 100)] {
            let mut scene = Scene::for_view(View::sized(size.0, size.1));
            // All in one step of the sea, so nothing else has the picture painted anew.
            let input = SceneInput {
                t_ms: 1_000,
                ships: &[],
                spotlight: None,
                alarm: false,
                ice: ICE_FULL,
            };
            let bare = scene.paint(&input).0.clone();
            scene.set_tents(&TWO);
            assert_eq!(scene.tents(), [], "{size:?}: not painted yet");
            let with = scene.paint(&input).0.clone();
            assert_eq!(scene.tents(), TWO);
            for y in 0..with.height() {
                for x in 0..with.width() {
                    let inside = TWO.iter().any(|((tx, ty), _)| {
                        (*tx..tx + 16).contains(&x) && (*ty..ty + 18).contains(&y)
                    });
                    let same = with.get(x, y) == bare.get(x, y);
                    assert!(same || inside, "{size:?}: {x} {y}");
                }
            }
            assert_ne!(with.get(12, 52), bare.get(12, 52), "{size:?}");
            scene.set_tents(&[]);
            assert!(*scene.paint(&input).0 == bare, "{size:?}");
        }
    }
}
