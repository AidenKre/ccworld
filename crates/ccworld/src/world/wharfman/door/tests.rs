//! Tests of the door: the men of both wharves go out and come home by it one at a time, and
//! nobody waits for ever.

use super::*;
use crate::world::geo::View;
use crate::world::wharfman::{Call, FIRE_MS, KEY, Piece, STEP_MS, Wharfmen};

/// Steps in which all four have gone out or come home, one after the other.
const ALL: u64 = 70;

/// How strongly each pixel `p` paints shows, with where it is.
fn painted(p: &Piece) -> impl Iterator<Item = ((i32, i32), u8)> {
    let wide = i32::from(p.picture.width);
    let pixels = p.picture.rgba.as_chunks::<4>().0;
    let at = p.at;
    (0..)
        .zip(pixels)
        .map(move |(i, px)| ((at.0 + i % wide, at.1 + i / wide), px[3]))
        .filter(|&(_, alpha)| alpha > 0)
}

/// Whether one of two men is painted over the other: a pixel of the one's body lies where the
/// other, his edge or his lantern's light is.
fn meet(a: &Piece, b: &Piece) -> bool {
    let near =
        |a: i32, long: u16, b: i32, wide: u16| a < b + i32::from(wide) && b < a + i32::from(long);
    let (p, q) = (&a.picture, &b.picture);
    if !near(a.at.0, p.width, b.at.0, q.width) || !near(a.at.1, p.height, b.at.1, q.height) {
        return false;
    }
    painted(a).any(|(at, alpha)| {
        painted(b).any(|(to, beta)| at == to && (alpha == u8::MAX || beta == u8::MAX))
    })
}

/// The calls of the ships whose berths `asks` says wait.
fn calls(asks: impl Fn(usize) -> bool) -> [Option<Call>; PLACES] {
    [0, 1, 2, 3].map(|place| {
        asks(place).then_some(Call {
            ship: 7,
            waited_ms: 0,
            moored: true,
        })
    })
}

/// Whether a man of the west wharf is painted where one of the east wharf is.
fn wharves_meet(men: &mut Wharfmen) -> bool {
    let pieces = men.shown(&View::sized(136, 40)).0;
    let of = |west: bool| {
        let slot = move |p: &&Piece| p.key.0 == KEY && p.key.1.is_multiple_of(2) == west;
        pieces.iter().filter(slot)
    };
    of(true).any(|w| of(false).any(|e| meet(w, e)))
}

/// Whether two men are out: one alone meets nobody, and his picture need not be made.
fn both_out(men: &Wharfmen) -> bool {
    men.men.iter().filter(|m| m.steps > 0).count() == 2
}

/// Men who have been seen with nobody calling.
fn at_home() -> Wharfmen {
    let mut men = Wharfmen::default();
    men.walk(&calls(|_| false), 0);
    men
}

#[test]
fn men_of_two_wharves_never_stand_in_each_other_whenever_their_ships_call_and_go() {
    // Long enough for the second to arrive after waiting for the first.
    const STAY: u64 = 45;
    let mut men = at_home();
    let mut clock = 0;
    for (first, second) in [(0, 1), (3, 2)] {
        for late in 0..32 {
            // The second is called `late` steps after the first, and answered as much later.
            for step in 1..=2 * STAY + late {
                let asks = |from: u64| (from..from + STAY).contains(&step);
                let now = calls(|p| p == first && asks(1) || p == second && asks(1 + late));
                men.walk(&now, (clock + step) * STEP_MS);
                assert!(
                    !both_out(&men) || !wharves_meet(&mut men),
                    "{first} then {second}, {late} later, at {step}"
                );
            }
            clock += 2 * STAY + late;
            assert_eq!(men.shown(&View::sized(136, 40)).0, [], "both are home");
        }
    }
}

#[test]
fn a_man_called_as_another_comes_home_does_not_walk_into_him() {
    // The first stands at his place by then, and any who is out gets home in that time.
    const STAY: u64 = 32;
    let mut men = at_home();
    let mut clock = 0;
    for (home, out) in [(0, 1), (1, 0), (2, 0), (1, 3)] {
        for late in 1..32 {
            for step in 1..=5 * STAY {
                let answered = STAY + late;
                let called = answered..answered + 2 * STAY;
                let now =
                    calls(|p| p == home && step <= STAY || p == out && called.contains(&step));
                men.walk(&now, (clock + step) * STEP_MS);
                if both_out(&men)
                    && let [a, b] = men.shown(&View::sized(136, 40)).0
                {
                    assert!(
                        !meet(a, b),
                        "{home} home, {out} out {late} later, at {step}"
                    );
                }
                if step == answered + 2 * STAY - 1 {
                    let there = men.men.map(|m| m.steps > 0);
                    assert_eq!(there, [0, 1, 2, 3].map(|p| p == out), "{home} {out} {late}");
                }
            }
            clock += 5 * STAY;
            assert_eq!(men.shown(&View::sized(136, 40)).0, [], "both are home");
        }
    }
}

#[test]
fn four_men_come_home_one_behind_the_other() {
    let mut men = Wharfmen::default();
    let long = |c: Call| Call {
        waited_ms: FIRE_MS,
        ..c
    };
    men.walk(&calls(|_| true).map(|c| c.map(long)), 0);
    for step in 1..=ALL {
        men.walk(&calls(|_| false), step * STEP_MS);
        let pieces = men.shown(&View::sized(136, 40)).0;
        let pairs = (0..pieces.len()).flat_map(|i| (0..i).map(move |j| (i, j)));
        for (i, j) in pairs {
            assert!(!meet(&pieces[i], &pieces[j]), "at {step}");
        }
    }
    assert_eq!(men.shown(&View::sized(136, 40)).0, [], "the last is in");
}

#[test]
fn men_found_at_the_door_when_ccworld_starts_come_out_one_after_the_other() {
    let waited = |ms: u64| calls(|p| p < 2).map(|c| c.map(|c| Call { waited_ms: ms, ..c }));
    for ms in (0..20).map(|n| n * STEP_MS) {
        let mut men = Wharfmen::default();
        for step in 0..=45 {
            men.walk(&waited(ms), step * STEP_MS);
            assert!(
                !both_out(&men) || !wharves_meet(&mut men),
                "waited {ms}, at {step}"
            );
        }
        assert_eq!(men.shown(&View::sized(136, 40)).0.len(), 2);
    }
}

/// Traffic with the men `steps` out, and those of `homeward` on their way home.
fn traffic(steps: [usize; PLACES], homeward: [usize; 2]) -> Traffic {
    Traffic {
        steps,
        homeward: [0, 1, 2, 3].map(|p| homeward.contains(&p)),
    }
}

/// No place: nobody.
const NONE: usize = PLACES;

#[test]
fn a_man_leaves_when_the_door_is_free_and_none_of_his_wharf_comes_towards_him() {
    let leaves = |steps, homeward| traffic(steps, homeward).may_leave(0);
    assert!(leaves([0; 4], [0, 2]), "those inside are in nobody's way");
    for other in 1..4 {
        let at = |s: usize| [0, 1, 2, 3].map(|p| if p == other { s } else { 0 });
        assert!(!leaves(at(1), [NONE; 2]) && !leaves(at(13), [NONE; 2]));
        assert!(leaves(at(14), [NONE; 2]), "{other}");
        assert_eq!(leaves(at(14), [other, NONE]), other != 2, "{other}");
    }
}

#[test]
fn a_man_goes_home_when_none_before_him_is_near() {
    let returns = |steps, homeward| traffic(steps, homeward).may_return(0);
    // Before the door he waits for whoever is there, and beside it for nobody.
    for other in 1..4 {
        let at = |own, s| {
            [0, 1, 2, 3]
                .map(|p| [own, s, 0][usize::from(p != 0) + usize::from(p != 0 && p != other)])
        };
        assert!(!returns(at(14, 13), [0, NONE]) && !returns(at(14, 1), [0, NONE]));
        assert!(returns(at(14, 14), [0, NONE]) && returns(at(14, 0), [0, NONE]));
        assert!(returns(at(15, 13), [0, NONE]) && returns(at(13, 5), [0, NONE]));
        // On the way he keeps behind a man of his wharf who goes home too.
        assert_eq!(returns(at(25, 12), [0, other]), other != 2, "{other}");
        assert!(returns(at(26, 12), [0, other]), "{other}");
        assert!(returns(at(20, 21), [0, other]), "{other} is behind him");
    }
    // Of two side by side one goes, and the other after him.
    let both = traffic([16, 0, 16, 0], [0, 2]);
    assert!(both.may_return(0) && !both.may_return(2));
}

#[test]
fn of_men_put_at_the_door_together_the_first_stays() {
    let crowds = |steps| [0, 1, 2, 3].map(|p| traffic(steps, [NONE; 2]).crowds(p));
    assert_eq!(crowds([5, 13, 1, 14]), [false, true, true, false]);
    assert_eq!(crowds([0, 14, 3, 0]), [false; 4]);
}
