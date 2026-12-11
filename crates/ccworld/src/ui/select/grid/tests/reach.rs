//! How far across a key goes, where the corners of a harbour lead, and that a wide window keeps
//! every ship reachable (docs/decisions/0095).

use super::*;

#[test]
fn a_ship_off_the_line_is_taken_up_to_three_times_as_far_across_as_along() {
    // The ship at (0, 50) is where coming round from the far edge lands.
    let up = |x| nearest(0, Dir::Up, &[(0, 0), (x, -10), (0, 50)]);
    assert_eq!(up(15), Some(1));
    assert_eq!(up(20), Some(1));
    assert_eq!(up(21), Some(1));
    assert_eq!(up(30), Some(1));
    assert_eq!(up(-30), Some(1));
    assert_eq!(up(31), Some(2));
    assert_eq!(up(-31), Some(2));
    let left = |y| nearest(0, Dir::Left, &[(0, 0), (-10, y), (50, 0)]);
    assert_eq!((left(20), left(30), left(31)), (Some(1), Some(1), Some(2)));
}

#[test]
fn k_on_the_north_anchored_ship_of_a_wide_window_comes_round_to_the_one_below() {
    // The only ship drawn higher lies 355 pixels west and 33 up.
    let h = harbour(&View::sized(400, 120), (2, 6, 4));
    let id = |s: &str| Some(s.to_string());
    let (from, west) = (id("Anchorage0"), id("Fishing2"));
    assert_eq!(along_across(h.at(&from), h.at(&west), Dir::Up), (33, 355));
    let below = id("Anchorage3");
    assert_eq!(along_across(h.at(&from), h.at(&below), Dir::Down), (81, 0));
    assert_eq!(h.step(&from, Dir::Up), below);
}

#[test]
fn the_top_left_and_bottom_right_corners_lead_to_the_far_ends_of_their_row_and_column() {
    let h = harbour(&View::new(1), (2, 6, 4));
    let id = |s: &str| Some(s.to_string());
    let (north_west, south_east) = (id("Fishing2"), id("Fishing3"));
    assert_eq!(h.step(&north_west, Dir::Left), id("Fishing0"));
    // Anchorage4 lies 25 up and 57 across, within three times as far across as along, so Up
    // goes there and does not come round to the bottom of the column.
    let anchorage = id("Anchorage4");
    assert_eq!(
        along_across(h.at(&north_west), h.at(&anchorage), Dir::Up),
        (25, 57)
    );
    assert_eq!(h.step(&north_west, Dir::Up), anchorage);
    assert_eq!(h.step(&south_east, Dir::Right), id("Fishing1"));
    assert_eq!(h.step(&south_east, Dir::Down), id("Fishing0"));
}

#[test]
fn every_ship_of_a_wide_window_is_reachable_from_every_start() {
    for &filling in fillings().iter().step_by(11) {
        let h = harbour(&View::sized(400, 120), filling);
        for start in h.cells() {
            let got = h.reached(on(&start), None);
            let all = h.ships.len() == 1 || h.cells().iter().all(|c| got.contains(c));
            assert!(all, "{filling:?}: {start:?} reaches only {got:?}");
        }
    }
}
