//! Tests of the fair's season, of its skaters' visits and of what it works out anew.

use std::collections::BTreeSet;

use super::ground::plus;
use super::*;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;

/// The fair of a limit hit at 0 that ends at `ends_ms`, at `now_ms`.
fn season(ends_ms: u64, now_ms: u64) -> Option<Season> {
    Season::at(0, ends_ms, now_ms)
}

/// How many tents stand with `left_ms` until they are all down.
fn tents(left_ms: u64) -> usize {
    Season {
        open_ms: 0,
        left_ms,
    }
    .tents()
}

/// The view of a small window with its water and no ship.
fn plot() -> (View, Water) {
    let view = View::sized(136, 40);
    (view, Water::for_view(&view))
}

#[test]
fn it_opens_ten_minutes_after_the_limit_and_closes_a_minute_before_the_reset() {
    let ends = 5 * HOUR;
    let at = |now| season(ends, now).map(|h| (h.open_ms, h.left_ms));
    assert_eq!(at(0), None);
    assert_eq!(at(10 * MINUTE - 1), None);
    assert_eq!(at(10 * MINUTE), Some((0, ends - 11 * MINUTE)));
    assert_eq!(at(11 * MINUTE), Some((MINUTE, ends - 12 * MINUTE)));
    assert_eq!(at(ends - MINUTE - 1), Some((ends - 11 * MINUTE - 1, 1)));
    assert_eq!(at(ends - MINUTE), None);
    assert_eq!(at(ends), None);
    assert_eq!(at(ends + HOUR), None);
    let hit_later = Season::at(HOUR, ends, HOUR + 10 * MINUTE);
    assert_eq!(hit_later.map(|h| h.open_ms), Some(0));
}

#[test]
fn a_limit_too_short_or_already_past_and_a_wild_time_have_no_fair() {
    assert_eq!(season(11 * MINUTE, 10 * MINUTE), None);
    assert!(season(11 * MINUTE + 1, 10 * MINUTE).is_some());
    assert_eq!(season(0, HOUR), None);
    assert_eq!(Season::at(u64::MAX, u64::MAX, HOUR), None);
    // The clock was set back to before the limit was hit.
    assert_eq!(Season::at(HOUR, 5 * HOUR, 1), None);
    let endless = season(u64::MAX, HOUR).unwrap();
    assert_eq!(endless.tents(), MAX_TENTS);
}

#[test]
fn a_tent_stands_for_each_half_hour_begun_and_never_more_than_eight() {
    for (left, stand) in [
        (1, 1),
        (30 * MINUTE, 1),
        (30 * MINUTE + 1, 2),
        (2 * HOUR, 4),
        (2 * HOUR + 1, 5),
        (4 * HOUR - 30 * MINUTE, 7),
        (4 * HOUR, 8),
        (4 * HOUR + 1, 8),
        (7 * 24 * HOUR, 8),
    ] {
        assert_eq!(tents(left), stand, "{left}");
    }
}

#[test]
fn four_to_six_skaters_are_out_by_the_tents_that_stand() {
    assert_eq!([1, 2, 3, 4, 8].map(skaters_at), [4, 5, 6, 6, 6]);
}

#[test]
fn no_skater_goes_or_comes_when_a_tent_falls_in_the_middle_of_a_visit() {
    let mut fair = open_fair();
    for stand in 1..8 {
        // Two minutes into a visit, just before the tent falls and just after.
        let mut out = |left_ms| {
            let open_ms = 2 * MINUTE;
            let pieces = fair.skaters(Season { open_ms, left_ms });
            let mut all: Vec<_> = pieces.iter().map(|p| (p.key.1, p.foot)).collect();
            all.sort_unstable();
            all
        };
        let left_ms = stand * TENT_MS;
        let before = out(left_ms + 1);
        assert_eq!(before.len(), skaters_at(usize::try_from(stand).unwrap()));
        assert_eq!(out(left_ms), before, "{stand}");
    }
}

#[test]
fn the_skaters_visit_for_four_minutes_in_ten() {
    let step = |open_ms, left_ms| Season { open_ms, left_ms }.step();
    let long = HOUR;
    assert_eq!(step(0, long), Some(0));
    assert_eq!(step(199, long), Some(0));
    assert_eq!(step(200, long), Some(1));
    assert_eq!(step(4 * MINUTE - 1, long), Some(1199));
    assert_eq!(step(4 * MINUTE, long), None);
    assert_eq!(step(10 * MINUTE - 1, long), None);
    assert_eq!(step(10 * MINUTE, long), Some(0));
    assert_eq!(step(30 * MINUTE + 1_000, long), Some(5));
    // A visit the end would cut short is not begun.
    assert_eq!(step(0, 4 * MINUTE), Some(0));
    assert_eq!(step(0, 4 * MINUTE - 1), None);
    assert_eq!(step(3 * MINUTE, MINUTE), Some(900));
    assert_eq!(step(3 * MINUTE, MINUTE - 1), None);
}

#[test]
fn the_skaters_go_in_only_at_tents_that_outlast_their_visit() {
    let stay = |open_ms, left_ms| Season { open_ms, left_ms }.stay_up();
    assert_eq!(stay(0, 60 * MINUTE), 2);
    // The second comes down in the middle of the visit, and is counted out from its start.
    assert_eq!(stay(0, 32 * MINUTE), 1);
    assert_eq!(stay(MINUTE, 31 * MINUTE), 1);
    assert_eq!(stay(0, 34 * MINUTE), 1);
    assert_eq!(stay(0, 34 * MINUTE + 1), 2);
    assert_eq!(stay(20 * MINUTE + MINUTE, 33 * MINUTE + 1), 2);
    assert_eq!(stay(0, 4 * MINUTE), 1, "the last stands a moment longer");
}

#[test]
fn a_skater_faces_the_side_the_next_step_across_goes_to() {
    let round = [
        (0, 0),
        (1, 1),
        (2, 2),
        (2, 3),
        (1, 3),
        (1, 3),
        (1, 3),
        (1, 4),
    ];
    let all: Vec<_> = (0..9).map(|step| place(&round, step)).collect();
    let (right, left) = (true, false);
    let want = [
        Some(((0, 0), right, true)),
        Some(((1, 1), right, true)),
        Some(((2, 2), left, true)),
        Some(((2, 3), left, true)),
        // Halted, and then straight down: still the way of the last step across.
        Some(((1, 3), left, false)),
        Some(((1, 3), left, false)),
        Some(((1, 3), left, true)),
        Some(((1, 4), left, false)),
        None,
    ];
    assert_eq!(all, want);
    let tall = |down: i32| {
        let mut round: Vec<Spot> = (0..down).map(|y| (5, y)).collect();
        round.push((4, down));
        place(&round, 0).unwrap().1
    };
    assert_eq!((tall(6), tall(7)), (left, right), "six steps ahead");
}

/// Every skater's feet at each step of a visit, by skater, read from the pictures.
fn visit(fair: &mut Fair) -> Vec<Vec<Option<Spot>>> {
    let mut all = vec![Vec::new(); MAX_SKATERS];
    for step in 0..=STAY_MS / STEP_MS {
        let season = Season {
            open_ms: step * STEP_MS,
            left_ms: 9 * HOUR,
        };
        let pieces = fair.skaters(season);
        for (who, feet) in (0..).zip(&mut all) {
            let mine = pieces.iter().find(|p| p.key == (KEY, who));
            feet.push(mine.map(|p| (p.at.0, p.foot)));
        }
    }
    all
}

/// A fair with all its tents up in a small empty harbour.
fn open_fair() -> Fair {
    let (view, water) = plot();
    let mut fair = Fair::default();
    let season = season(9 * HOUR, HOUR).unwrap();
    let stands = fair.stands(&view, &water, Vec::new(), season);
    assert_eq!((stands.tents.len(), stands.lights.is_empty()), (8, false));
    fair
}

#[test]
fn a_whole_visit_begins_and_ends_at_the_doors_of_tents() {
    let mut fair = open_fair();
    let doors: Vec<i32> = fair.tents.iter().map(|t| t.0.1 + 17).collect();
    for (who, feet) in visit(&mut fair).iter().enumerate() {
        let first = feet.iter().position(Option::is_some).unwrap();
        assert_eq!(first, 5 * who, "they come out one after the other");
        let last = feet.iter().rposition(Option::is_some).unwrap();
        assert!(last < feet.len() - 1, "{who} is home when the visit ends");
        assert!(last > 1_000, "{who} stays for most of it: {last}");
        assert!(feet[first..=last].iter().all(Option::is_some), "{who}");
        assert_eq!(feet[first].unwrap().1, doors[who], "{who}");
        assert!(doors.contains(&feet[last].unwrap().1), "{who}");
        // The left edge of a picture also moves with the pose, by five pixels at most.
        for pair in feet[first..=last].windows(2) {
            let (a, b) = (pair[0].unwrap(), pair[1].unwrap());
            assert!((a.0 - b.0).abs() <= 6 && (a.1 - b.1).abs() <= 1, "{who}");
        }
    }
}

#[test]
fn skaters_from_one_tent_come_out_well_apart_and_go_in_there() {
    let fair = open_fair();
    let rounds = fair.rounds_of((1, 0));
    let late: Vec<usize> = rounds.iter().map(|r| r.late).collect();
    assert_eq!(late, [0, 65, 130, 195]);
    let door = plus(fair.tents[0].0, (6, 17));
    for round in &rounds {
        assert_eq!((round.spots[0], round.spots.last()), (door, Some(&door)));
        assert!(round.late + round.spots.len() <= 1_200);
    }
    let late: Vec<usize> = fair.rounds_of((4, 0)).iter().map(|r| r.late).collect();
    assert_eq!(late, [0, 5, 10, 15, 80, 85]);
    // The next visit begins at other tents.
    let first = |number| fair.rounds_of((8, number))[0].spots[0];
    assert_ne!(first(0), first(1));
    assert_eq!(fair.rounds_of((0, 0))[0].spots, []);
}

#[test]
fn the_skaters_come_the_farthest_first_and_under_every_ship() {
    let mut fair = open_fair();
    let mut poses = BTreeSet::new();
    for second in 10..200 {
        let season = Season {
            open_ms: second * 1_000,
            left_ms: 9 * HOUR,
        };
        let pieces = fair.skaters(season);
        assert_eq!(pieces.len(), 6);
        assert!(pieces.windows(2).all(|p| p[0].foot <= p[1].foot));
        let orders: Vec<i32> = pieces.iter().map(|p| p.order).collect();
        assert_eq!(orders, [0, 0, 1, 1, 2, 2]);
        let who: BTreeSet<_> = pieces.iter().map(|p| p.key).collect();
        assert_eq!(who.len(), 6);
        poses.extend(pieces.iter().map(|p| Arc::as_ptr(&p.picture) as usize));
    }
    // Two sides and two strokes for each skater, however long they go.
    assert_eq!((poses.len(), fair.kept.len()), (24, 24));
}

#[test]
fn a_stroke_lasts_a_second() {
    let mut fair = open_fair();
    let first = |fair: &mut Fair, step: u64| {
        let season = Season {
            open_ms: step * STEP_MS,
            left_ms: HOUR,
        };
        Arc::as_ptr(&fair.skaters(season)[0].picture)
    };
    let standing = first(&mut fair, 0);
    assert_eq!(first(&mut fair, 4), standing);
    assert_ne!(first(&mut fair, 5), standing);
    assert_eq!(first(&mut fair, 9), first(&mut fair, 5));
    assert_ne!(first(&mut fair, 10), first(&mut fair, 9));
}

#[test]
fn a_tent_that_comes_down_moves_no_other() {
    let (view, water) = plot();
    let mut fair = Fair::default();
    let mut at = |stand: u64| {
        let season = Season {
            open_ms: 0,
            left_ms: stand * TENT_MS,
        };
        fair.stands(&view, &water, Vec::new(), season).clone()
    };
    let all = at(8);
    for stand in 1..8 {
        let left = at(stand);
        assert_eq!(left.tents, all.tents[..usize::try_from(stand).unwrap()]);
        assert_eq!(left.lights, all.lights, "the ring stays lit");
    }
}

#[test]
fn it_is_set_out_again_when_the_view_or_a_ship_changes_and_only_then() {
    let (view, water) = plot();
    let season = season(9 * HOUR, HOUR).unwrap();
    let mut fair = Fair::default();
    let first = fair.stands(&view, &water, Vec::new(), season).clone();
    // A mark that a fair set out again would not have.
    fair.stands.lights.clear();
    assert_eq!(fair.stands(&view, &water, Vec::new(), season).lights, []);
    let (x, y) = first.tents[0].0;
    let ship = Rect {
        x0: x,
        y0: y,
        x1: x,
        y1: y,
    };
    let moved = fair.stands(&view, &water, vec![ship], season).clone();
    assert_ne!(moved.lights, []);
    assert!(moved.tents.iter().all(|t| t.0 != (x, y)));
    assert_eq!(*fair.stands(&view, &water, Vec::new(), season), first);
    let wide = View::sized(204, 60);
    let there = fair.stands(&wide, &Water::for_view(&wide), Vec::new(), season);
    assert_ne!(there.tents, first.tents);
}

#[test]
fn two_rounds_count_as_together_by_the_steps_they_are_near_and_nearer() {
    let along = |late, y, xs: std::ops::Range<i32>| Round {
        late,
        spots: xs.map(|x| (x, y)).collect(),
    };
    let beside = |a: &Round, b: &Round| {
        assert_eq!(a.beside(b), b.beside(a));
        a.beside(b)
    };
    let one = along(0, 50, 0..100);
    // Side by side all the way: a pair up to 15 pixels apart, and hard to tell from 7 on.
    assert_eq!(beside(&one, &along(0, 66, 0..100)), 0);
    assert_eq!(beside(&one, &along(0, 65, 0..100)), 100);
    assert_eq!(beside(&one, &along(0, 58, 0..100)), 100);
    assert_eq!(beside(&one, &along(0, 57, 0..100)), 400);
    // The same way later on: as many pixels behind, and while both are out.
    assert_eq!(beside(&one, &along(16, 50, 0..100)), 0);
    assert_eq!(beside(&one, &along(15, 50, 0..100)), 85);
    assert_eq!(beside(&one, &along(20, 50, 20..100)), 320);
    // Past each other they are near for a moment only.
    let back = Round {
        late: 0,
        spots: (0..100).rev().map(|x| (x, 50)).collect(),
    };
    assert_eq!(beside(&one, &back), 16 + 3 * 8);
    // Of two times near each other the longer one counts.
    let mut twice = along(0, 60, 0..100);
    for spot in &mut twice.spots[30..40] {
        spot.1 = 90;
    }
    assert_eq!(beside(&one, &twice), 60);
}
