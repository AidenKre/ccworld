//! Every walk key is judged only from where the ships are drawn at that moment: the keys
//! pressed before it change nothing (docs/decisions/0095).

use super::*;

/// The cell after the keys are pressed one after another on one selection, as the app does.
fn run(h: &Harbour, start: &Cell, keys: &[Dir]) -> Cell {
    let mut s = on(start);
    for &key in keys {
        s.step_dir(key, &h.ships, None, None);
    }
    s.get().map(str::to_owned)
}

/// A working ship east of the island, idle ones north and south of it, and working ships west
/// and south-west, roughly to the scale of a window of 167 x 54 cells.
fn ring() -> Harbour {
    let ships = [
        ("east", 2250, 600),
        ("south", 1345, 1065),
        ("north", 1185, 515),
        ("west", 310, 690),
        ("south-west", 270, 1255),
    ];
    Harbour {
        ships: ships.map(|(s, x, y)| (s.to_owned(), x, y)).to_vec(),
    }
}

#[test]
fn h_straight_after_l_goes_by_the_picture_not_back_to_the_ship_l_left() {
    let h = ring();
    let id = |s: &str| Some(s.to_owned());
    assert_eq!(h.step(&id("east"), Dir::Left), id("north"));
    let keys = [Dir::Down, Dir::Right, Dir::Left];
    assert_eq!(run(&h, &id("east"), &keys[..1]), id("south"));
    assert_eq!(run(&h, &id("east"), &keys[..2]), id("east"));
    assert_eq!(run(&h, &id("east"), &keys), id("north"));
}

#[test]
fn k_straight_after_j_goes_to_the_ship_above_not_back_to_the_ship_j_left() {
    let id = |s: &str| Some(s.to_owned());
    let keys = [Dir::Down, Dir::Up];
    assert_eq!(run(&ring(), &id("east"), &keys), id("north"));
}

#[test]
fn every_press_of_a_run_is_the_press_a_fresh_selection_would_make() {
    let mut rng = Rng::new(11);
    let mut longest = 0;
    for (n, h) in harbours().iter().enumerate().step_by(3) {
        for from in h.cells() {
            let mut s = on(&from);
            for step in 0..=rng.below(12) {
                let before = s.get().map(str::to_owned);
                let key = DIRS[usize::try_from(rng.below(4)).unwrap_or(0)];
                s.step_dir(key, &h.ships, None, None);
                let fresh = h.step(&before, key);
                assert_eq!(s, on(&fresh), "{n}: {key:?} from {before:?}");
                longest = longest.max(step);
            }
        }
    }
    assert!(longest >= 10, "{longest}");
}

#[test]
fn after_a_resize_the_next_key_goes_by_the_new_picture() {
    let (wide, small) = (
        harbour(&View::sized(400, 120), (0, 0, 7)),
        harbour(&View::new(1), (0, 0, 7)),
    );
    for from in wide.cells() {
        for first in DIRS {
            for second in DIRS {
                let mut s = on(&from);
                s.step_dir(first, &wide.ships, None, None);
                let there = s.get().map(str::to_owned);
                s.step_dir(second, &small.ships, None, None);
                let fresh = small.step(&there, second);
                assert_eq!(s, on(&fresh), "{first:?} from {from:?}, then {second:?}");
            }
        }
    }
}
