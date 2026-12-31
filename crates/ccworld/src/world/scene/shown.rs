//! What the caller has the scene show beside its ships: the catch on the fish rack, the prints
//! in the snow and the fair on the ice.
//!
//! Must not know: what any of them stands for, sessions, files, cells.

use super::super::extent::Rect;
use super::super::fair::Stands;
use super::super::fleet_draw::Piece;
use super::super::ice::ICE_FULL;
use super::super::things::racks::Catch;
use super::super::wharfman::Print;
use super::Scene;

/// The fair a scene was given and what of it is in its base picture.
#[derive(Debug, Default)]
pub(super) struct Pitched {
    /// What to show once the ice is full.
    given: Stands,
    /// What the base picture is to hold.
    standing: Stands,
}

impl Pitched {
    /// Brings what stands to what was given, or to nothing unless the ice shown is full;
    /// returns whether it changed.
    pub(super) fn take_changed(&mut self, ice: u16) -> bool {
        let none = Stands::default();
        let want = if ice == ICE_FULL { &self.given } else { &none };
        let changed = self.standing != *want;
        if changed {
            self.standing.clone_from(want);
        }
        changed
    }

    /// What the base picture is to hold.
    pub(super) fn standing(&self) -> &Stands {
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

    /// Has `fair` stand on the ice from the next `paint` on, while the ice shown is full.
    pub fn set_fair(&mut self, fair: &Stands) {
        if self.fair.given != *fair {
            self.fair.given.clone_from(fair);
        }
    }

    /// What stood on the ice in the last `paint`.
    pub fn stands(&self) -> &Stands {
        self.fair.standing()
    }
}

#[cfg(test)]
mod tests {
    use super::super::SceneInput;
    use super::*;
    use crate::world::geo::View;

    const TWO: [((i32, i32), usize); 2] = [((4, 40), 0), ((24, 44), 1)];

    /// Two tents with a lantern beside them.
    fn two() -> Stands {
        Stands {
            tents: TWO.to_vec(),
            lights: vec![(50, 60)],
        }
    }

    #[test]
    fn tents_stand_on_full_ice_only_and_a_change_is_told_once() {
        let mut fair = Pitched {
            given: two(),
            standing: Stands::default(),
        };
        assert!(!fair.take_changed(ICE_FULL - 1));
        assert_eq!(*fair.standing(), Stands::default());
        assert!(fair.take_changed(ICE_FULL));
        assert_eq!(*fair.standing(), two());
        assert!(!fair.take_changed(ICE_FULL));
        fair.given.tents.truncate(1);
        assert!(fair.take_changed(ICE_FULL));
        assert_eq!(fair.standing().tents, TWO[..1]);
        assert!(fair.take_changed(0));
        assert_eq!(*fair.standing(), Stands::default());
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
            scene.set_fair(&two());
            assert_eq!(
                *scene.stands(),
                Stands::default(),
                "{size:?}: not painted yet"
            );
            let with = scene.paint(&input).0.clone();
            assert_eq!(*scene.stands(), two());
            for y in 0..with.height() {
                for x in 0..with.width() {
                    let inside = TWO.iter().any(|((tx, ty), _)| {
                        (*tx..tx + 16).contains(&x) && (*ty..ty + 18).contains(&y)
                    });
                    let inside = inside || ((49..=52).contains(&x) && (58..=61).contains(&y));
                    let same = with.get(x, y) == bare.get(x, y);
                    assert!(same || inside, "{size:?}: {x} {y}");
                }
            }
            assert_ne!(with.get(12, 52), bare.get(12, 52), "{size:?}");
            assert_ne!(with.get(50, 60), bare.get(50, 60), "{size:?}");
            scene.set_fair(&Stands::default());
            assert!(*scene.paint(&input).0 == bare, "{size:?}");
        }
    }
}
