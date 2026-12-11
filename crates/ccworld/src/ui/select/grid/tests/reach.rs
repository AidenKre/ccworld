//! How far across a key goes, where the corners of a harbour lead, and when the opposite key
//! still goes back after the picture has changed (docs/decisions/0095).

use super::*;

/// Hand-placed ships, named `s0`, `s1` and so on.
fn placed(at: &[(i32, i32)]) -> Harbour {
    let ships = at.iter().enumerate();
    Harbour {
        ships: ships.map(|(i, p)| (format!("s{i}"), p.0, p.1)).collect(),
    }
}

/// The ship `s` stands on after `key` over `h`.
fn press<'a>(s: &'a mut Selection, h: &Harbour, key: Dir) -> &'a str {
    s.step_dir(key, &h.ships, None);
    s.get().expect("a ship")
}

#[test]
fn a_ship_off_the_line_is_taken_up_to_twice_as_far_across_as_along() {
    // The ship at (0, 50) is where coming round from the far edge lands.
    let up = |x| nearest(0, Dir::Up, &[(0, 0), (x, -10), (0, 50)]);
    assert_eq!(up(15), Some(1));
    assert_eq!(up(20), Some(1));
    assert_eq!(up(-20), Some(1));
    assert_eq!(up(21), Some(2));
    assert_eq!(up(-21), Some(2));
    let left = |y| nearest(0, Dir::Left, &[(0, 0), (-10, y), (50, 0)]);
    assert_eq!((left(20), left(21)), (Some(1), Some(2)));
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
    assert_eq!(h.step(&north_west, Dir::Up), id("Fishing1"));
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

#[test]
fn after_a_resize_the_opposite_key_goes_back_only_if_the_ship_still_lies_its_way() {
    let (wide, small) = (
        harbour(&View::sized(400, 120), (0, 0, 7)),
        harbour(&View::new(1), (0, 0, 7)),
    );
    let id = |s: &str| Some(s.to_string());
    let (from, to) = (id("Fishing1"), id("Fishing6"));
    // East of the start in the wide window, west of it in the small one.
    assert!(wide.at(&to).0 > wide.at(&from).0);
    assert!(small.at(&to).0 < small.at(&from).0);
    let mut s = on(&from);
    assert_eq!(press(&mut s, &wide, Dir::Right), "Fishing6");
    let want = small.step(&to, Dir::Left);
    assert_ne!(want, from);
    assert_eq!(Some(press(&mut s, &small, Dir::Left).to_string()), want);
    // The run ended there: only that last step is there to go back along.
    assert_eq!(s.trail.len(), 1);
    assert_eq!(press(&mut s, &small, Dir::Right), "Fishing6");

    let mut s = on(&from);
    press(&mut s, &small, Dir::Up);
    assert_eq!(press(&mut s, &wide, Dir::Down), "Fishing1", "still below");
}

#[test]
fn a_ship_that_has_drifted_far_to_the_side_is_not_gone_back_to() {
    let before = placed(&[(0, 100), (0, 0), (0, 40)]);
    let mut s = on(&Some("s0".to_string()));
    assert_eq!(press(&mut s, &before, Dir::Up), "s2");
    assert_eq!(press(&mut s, &before, Dir::Up), "s1");
    // s2 is still lower than s1, but now far more across than down.
    let after = placed(&[(0, 100), (0, 0), (90, 40)]);
    assert_eq!(press(&mut s, &after, Dir::Down), "s0");
    assert_eq!(s.trail.len(), 1, "the older step is forgotten");
}

#[test]
fn a_ship_arriving_in_between_does_not_stop_the_way_back() {
    let before = placed(&[(0, 100), (0, 0)]);
    let mut s = on(&Some("s0".to_string()));
    assert_eq!(press(&mut s, &before, Dir::Up), "s1");
    let after = placed(&[(0, 100), (0, 0), (0, 40)]);
    assert_eq!(press(&mut s, &after, Dir::Down), "s0");
}

#[test]
fn an_arrival_ends_the_way_back_round_the_edge_once_the_key_would_go_elsewhere() {
    let before = placed(&[(0, 0), (0, 100)]);
    let start = Some("s0".to_string());
    // k at the top comes round to s1; a ship arriving far below leaves that as it is.
    let mut s = on(&start);
    assert_eq!(press(&mut s, &before, Dir::Up), "s1");
    let aside = placed(&[(0, 0), (0, 100), (300, 90)]);
    assert_eq!(press(&mut s, &aside, Dir::Down), "s0");
    // One arriving above s0 is where k would go now, so j does not jump up to s0.
    let mut s = on(&start);
    press(&mut s, &before, Dir::Up);
    let above = placed(&[(0, 0), (0, 100), (0, -50)]);
    assert_eq!(press(&mut s, &above, Dir::Down), "s2");
    assert_eq!(press(&mut s, &above, Dir::Up), "s1", "a fresh run");
}

#[test]
fn a_held_key_remembers_only_the_latest_steps() {
    let h = placed(&[(0, 0), (10, 0), (20, 0)]);
    let mut s = on(&Some("s0".to_string()));
    for _ in 0..100 {
        press(&mut s, &h, Dir::Right);
    }
    assert_eq!(s.trail.len(), 32);
    for _ in 0..32 {
        press(&mut s, &h, Dir::Left);
    }
    assert_eq!(s.trail.len(), 0);
}
