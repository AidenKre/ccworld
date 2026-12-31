//! Tests of the skaters' rounds and the lanterns, in open harbours and in one that is cut in
//! two.

use std::collections::BTreeSet;

use super::*;
use crate::world::dory::Water;
use crate::world::fair::MAX_SKATERS;
use crate::world::fair::ground;
use crate::world::geo::View;

/// The steps of a visit.
const STEPS: usize = 1_200;

/// A harbour with its tents.
struct Harbour {
    water: Water,
    taken: Vec<Rect>,
    tents: Vec<Tent>,
}

impl Harbour {
    fn new(size: (u16, u16), taken: Vec<Rect>) -> Harbour {
        let view = View::sized(size.0, size.1);
        let water = Water::for_view(&view);
        let mut harbour = Harbour {
            water,
            taken,
            tents: Vec::new(),
        };
        harbour.tents = ground::tents(&view, harbour.ice());
        harbour
    }

    fn ice(&self) -> Ice<'_> {
        Ice {
            water: &self.water,
            taken: &self.taken,
        }
    }

    fn ways(&self) -> Ways {
        Ways::find(self.ice(), &self.tents)
    }

    /// The places of the first `up` tents.
    fn places(&self, up: usize) -> Vec<usize> {
        self.tents[..up].iter().map(|t| t.1).collect()
    }

    /// The doorsteps of the first `up` tents.
    fn doors(&self, up: usize) -> Vec<Spot> {
        self.tents[..up]
            .iter()
            .map(|t| plus(t.0, (6, 17)))
            .collect()
    }

    /// Checks all that holds of any round while `up` tents stand.
    fn check(&self, round: &[Spot], up: usize) {
        let doors = self.doors(up);
        let (first, last) = (round[0], round[round.len() - 1]);
        assert!(doors.contains(&first), "comes out at {first:?}");
        assert!(doors.contains(&last), "goes in at {last:?}");
        assert!(round.len() <= STEPS, "{}", round.len());
        for pair in round.windows(2) {
            let step = ((pair[0].0 - pair[1].0).abs(), (pair[0].1 - pair[1].1).abs());
            assert!(step.0.max(step.1) <= 1, "{pair:?}");
        }
        // Between the doorway they came out of and the one they go in at.
        let inside = |at: &Spot| {
            doors
                .iter()
                .any(|d| (d.0 - at.0).abs() <= 6 && (0..6).contains(&(at.1 - d.1)))
        };
        let begins = round.iter().position(|p| !inside(p)).unwrap();
        let ends = round.iter().rposition(|p| !inside(p)).unwrap();
        for &(x, y) in &round[begins..=ends] {
            assert!(self.ice().holds((x, y)), "{x} {y}");
            for ((tx, ty), _) in &self.tents {
                let apart = x + 3 < *tx || x - 3 > tx + 15 || y < *ty || y - 5 > ty + 15;
                assert!(apart, "{x} {y} is on the tent at {tx} {ty}");
            }
        }
    }
}

/// The usual round of skater `who` between the doors of the places `up`.
fn usual(ways: &Ways, who: usize, up: &[usize], visit: usize, steps: usize) -> Vec<Spot> {
    ways.round((who, 0), &ways.open(up.to_vec()), visit, steps)
}

#[test]
fn every_round_of_every_fair_goes_from_door_to_door_over_free_ice() {
    for size in [(136, 40), (150, 47), (204, 60), (272, 80), (680, 200)] {
        let harbour = Harbour::new(size, Vec::new());
        let ways = harbour.ways();
        for up in 1..=8 {
            for (who, visit) in (0..MAX_SKATERS).flat_map(|w| [(w, 0), (w, 1)]) {
                let places = harbour.places(up);
                let round = usual(&ways, who, &places, visit, STEPS);
                harbour.check(&round, up);
                assert!(
                    round.len() > STEPS / 2,
                    "{size:?} {up} {who}: {}",
                    round.len()
                );
                let door = harbour.doors(up)[(who + visit) % up];
                assert_eq!(round[0], door, "{size:?} {up} {who}");
            }
        }
    }
}

#[test]
fn each_manner_is_a_round_of_its_own_from_the_same_door() {
    let harbour = Harbour::new((204, 60), Vec::new());
    let ways = harbour.ways();
    let doors = ways.open(harbour.places(8));
    let round = |manner| ways.round((2, manner), &doors, 0, STEPS);
    let all: Vec<_> = (0..MANNERS).map(round).collect();
    for round in &all {
        harbour.check(round, 8);
        assert_eq!(round[0], all[0][0]);
        assert!(round.len() > STEPS / 2, "{}", round.len());
    }
    assert_eq!(all.iter().collect::<BTreeSet<_>>().len(), MANNERS);
    // How long the first two halts last, and to which side of the door they set out.
    let halts = |round: &[Spot]| -> Vec<usize> {
        let all = round.chunk_by(|a, b| a == b).map(<[Spot]>::len);
        all.filter(|&n| n > 1).map(|n| n - 1).take(2).collect()
    };
    for about in 0..6 {
        for round in &all[about * 6..][..6] {
            assert_eq!(halts(round), [HALT * (1 + about / 2), HALT], "{about}");
            assert_eq!(round[1].0 > round[0].0, about % 2 == 0, "{about}");
        }
    }
}

/// How many of the places of `harbour` a round comes by.
fn calls(harbour: &Harbour, round: &[Spot]) -> usize {
    let near = |t: &&Tent| {
        let middle = plus(t.0, (8, 11));
        round
            .iter()
            .any(|p| (p.0 - middle.0).abs() <= 24 && (p.1 - middle.1).abs() <= 24)
    };
    harbour.tents.iter().filter(near).count()
}

#[test]
fn a_round_goes_past_many_tents_and_halts_at_some() {
    let harbour = Harbour::new((204, 60), Vec::new());
    let ways = harbour.ways();
    let mut seen = BTreeSet::new();
    for who in 0..MAX_SKATERS {
        let round = usual(&ways, who, &harbour.places(8), 0, STEPS);
        assert!(calls(&harbour, &round) >= 5, "{who}");
        let still = round.windows(2).filter(|p| p[0] == p[1]).count();
        assert!(still.is_multiple_of(HALT), "{who}: {still}");
        assert!((2..=8).contains(&(still / HALT)), "{who}: {still}");
        seen.extend(round);
    }
    // Between them they go out to every side.
    let across = seen.iter().map(|p| p.0);
    let down = seen.iter().map(|p| p.1);
    assert!(across.clone().min().unwrap() < 60 && across.max().unwrap() > 340);
    assert!(down.clone().min().unwrap() < 60 && down.max().unwrap() > 190);
}

#[test]
fn the_skaters_are_spread_over_the_ice() {
    let harbour = Harbour::new((204, 60), Vec::new());
    let ways = harbour.ways();
    let places = harbour.places(8);
    let rounds: Vec<_> = (0..MAX_SKATERS)
        .map(|who| usual(&ways, who, &places, 0, STEPS))
        .collect();
    let (mut close, mut all) = (0, 0);
    for step in 0..900 {
        for (i, a) in rounds.iter().enumerate() {
            for b in &rounds[..i] {
                let (a, b) = (a[step], b[step]);
                all += 1;
                close += i32::from((a.0 - b.0).abs() < 8 && (a.1 - b.1).abs() < 8);
            }
        }
    }
    assert!(close * 40 < all, "{close} of {all}");
}

#[test]
fn a_wall_across_the_ice_keeps_the_skaters_on_their_side() {
    // Right through the harbour, from the horizon to the bars.
    let wall = Rect {
        x0: 190,
        y0: 0,
        x1: 218,
        y1: 240,
    };
    let harbour = Harbour::new((204, 60), vec![wall]);
    assert_eq!(harbour.tents.len(), 8);
    let ways = harbour.ways();
    let places = harbour.places(8);
    assert_eq!(ways.open(places.clone()).up, places);
    let mut sides = [0, 0];
    for who in 0..MAX_SKATERS {
        let round = usual(&ways, who, &places, 0, STEPS);
        harbour.check(&round, 8);
        let right = round[0].0 > 204;
        sides[usize::from(right)] += 1;
        assert!(round.iter().all(|p| (p.0 > 204) == right), "{who}");
        assert!(calls(&harbour, &round) >= 3, "{who}");
    }
    assert!(sides[0] >= 2 && sides[1] >= 2, "{sides:?}");
}

/// Two tents with free ice between them, and one with a wall all round it and the ice before
/// it, whose sides are at `left` and `right`.
fn walled(left: i32, right: i32) -> Harbour {
    let side = |x0, y0, x1, y1| Rect { x0, y0, x1, y1 };
    let mut harbour = Harbour::new((204, 60), Vec::new());
    harbour.tents = vec![((40, 60), 0), ((40, 120), 1), ((300, 60), 5)];
    harbour.taken = vec![
        side(left - 20, 30, left, 110),
        side(right, 30, right + 20, 110),
        side(left, 30, right, 50),
        side(left, 90, right, 110),
    ];
    harbour
}

#[test]
fn a_tent_with_no_way_to_another_has_its_skaters_go_out_over_its_own_ice() {
    let harbour = walled(284, 332);
    let ways = harbour.ways();
    assert_eq!(ways.open(vec![5, 0, 1]).up, [5, 0, 1]);
    let round = usual(&ways, 0, &[5], 0, STEPS);
    harbour.check(&round, 3);
    assert_eq!(round[0], (306, 77));
    assert!(round.len() > STEPS / 2, "{}", round.len());
    assert!(round.iter().all(|p| (288..=329).contains(&p.0)));
    let sides = [290, 325].map(|x| round.iter().any(|p| (p.0 - x).abs() <= 4));
    assert_eq!(sides, [true, true]);
    // With another to go to, they go there.
    let away = usual(&ways, 0, &[0, 1], 0, STEPS);
    let halts = [83, 143].map(|y| away.iter().any(|p| p.1 == y && (40..=54).contains(&p.0)));
    assert_eq!(halts, [true, true]);
}

#[test]
fn a_tent_with_no_ice_to_go_on_has_no_skaters() {
    let ways = walled(297, 317).ways();
    assert_eq!(ways.open(vec![5, 0, 1]).up, [0, 1]);
    assert_eq!(usual(&ways, 0, &[5], 0, STEPS), []);
    assert_eq!(usual(&ways, 0, &[], 0, STEPS), []);
    assert_eq!(
        usual(&ways, 0, &[0, 1], 0, 20),
        [],
        "no time to go anywhere"
    );
    assert_eq!(usual(&Ways::default(), 0, &[0], 0, STEPS), []);
    assert_eq!(Ways::default().open(vec![0, 3]).up, []);
}

#[test]
fn where_the_next_tent_is_cut_off_the_way_leads_to_the_one_beyond() {
    let mut harbour = walled(284, 332);
    harbour.tents.push(((300, 140), 6));
    harbour.tents[0].1 = 7;
    harbour.tents[1].1 = 4;
    let ways = harbour.ways();
    // The fifth place, between the fourth and the sixth, is the one behind walls.
    let leads = |stand: Stand| {
        ways.onward(stand)
            .filter(|on| !on.turned)
            .map(|on| on.to.place().0)
    };
    assert!(leads(Stand::Door(4, 0)).count() > 0);
    assert!(leads(Stand::Door(4, 0)).all(|n| n == 6));
    assert!(leads(Stand::Door(6, 1)).count() > 0);
    assert!(leads(Stand::Door(6, 1)).all(|n| n == 4));
    assert!(leads(Stand::Door(5, 0)).all(|n| n == 5));
}

#[test]
fn a_skater_passes_outside_one_tent_and_inside_the_next() {
    let tents = [
        (0, (200, 200)),
        (2, (20, 116)),
        (4, (200, 40)),
        (6, (380, 116)),
    ];
    let mut at = [None; MAX_TENTS];
    for (n, spot) in tents {
        at[n] = Some(spot);
    }
    let by = |n, turn| pass(&at, n, turn, &|_| true).unwrap();
    // Three pixels off the cloth, the skater's own three and five left out.
    assert_eq!(by(4, 0), ((208, 36), (256, 0)));
    assert_eq!(by(4, 1), ((208, 64), (-256, 0)));
    assert_eq!(by(0, 0), ((208, 224), (-256, 0)));
    assert_eq!(by(2, 0).0, (13, 127));
    assert_eq!(by(2, 1).0, (42, 127));
    // On the other side where the usual one is taken, and nowhere where both are.
    let inside = pass(&at, 4, 0, &|p| p.1 > 50).unwrap();
    assert_eq!(inside.0, (208, 64));
    assert_eq!(pass(&at, 4, 0, &|_| false), None);
    assert_eq!(pass(&at, 3, 0, &|_| true), None);
    // The places between two that stand are passed over.
    assert_eq!((next(&at, 0, 0), next(&at, 0, 1)), (Some(2), Some(6)));
    assert_eq!((next(&at, 6, 0), next(&at, 1, 1)), (Some(0), Some(0)));
    assert_eq!(next(&[None; MAX_TENTS], 0, 0), None);
}

#[test]
fn lanterns_join_the_tents_all_round_and_stand_on_nothing() {
    let ship = Rect {
        x0: 180,
        y0: 28,
        x1: 215,
        y1: 60,
    };
    for taken in [Vec::new(), vec![ship]] {
        let harbour = Harbour::new((204, 60), taken);
        let lights = lights(harbour.ice(), &harbour.tents);
        assert!((40..75).contains(&lights.len()), "{}", lights.len());
        for at in &lights {
            assert!(harbour.ice().holds_light(*at), "{at:?}");
            for ((x, y), _) in &harbour.tents {
                let on =
                    at.0 + 2 >= *x && at.0 - 1 <= x + 15 && at.1 + 1 >= *y && at.1 - 2 <= y + 17;
                assert!(!on, "{at:?} is on the tent at {x} {y}");
            }
        }
        for pair in lights.windows(2) {
            let far = (pair[0].0 - pair[1].0).pow(2) + (pair[0].1 - pair[1].1).pow(2);
            assert!(far >= 12 * 12, "{pair:?}");
        }
        for (dx, dy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let there = |p: &&Spot| (p.0 - 204) * dx > 0 && (p.1 - 128) * dy > 0;
            assert!(lights.iter().filter(there).count() >= 6);
        }
    }
    let harbour = Harbour::new((204, 60), Vec::new());
    assert_eq!(super::lights(harbour.ice(), &harbour.tents[..1]), []);
}
