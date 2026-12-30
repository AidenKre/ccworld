//! Tests of the fair's season, of its skaters' visits and of what it works out anew.

use std::collections::BTreeSet;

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
    let at = |stand: u64| {
        Season {
            open_ms: 0,
            left_ms: stand * TENT_MS,
        }
        .skaters()
    };
    assert_eq!([1, 2, 3, 4, 8].map(at), [4, 5, 6, 6, 6]);
}

#[test]
fn the_skaters_visit_for_two_minutes_in_ten() {
    let step = |open_ms, left_ms| Season { open_ms, left_ms }.step();
    let long = HOUR;
    assert_eq!(step(0, long), Some(0));
    assert_eq!(step(199, long), Some(0));
    assert_eq!(step(200, long), Some(1));
    assert_eq!(step(2 * MINUTE - 1, long), Some(599));
    assert_eq!(step(2 * MINUTE, long), None);
    assert_eq!(step(10 * MINUTE - 1, long), None);
    assert_eq!(step(10 * MINUTE, long), Some(0));
    assert_eq!(step(30 * MINUTE + 1_000, long), Some(5));
    // A visit the end would cut short is not begun.
    assert_eq!(step(0, 2 * MINUTE), Some(0));
    assert_eq!(step(0, 2 * MINUTE - 1), None);
    assert_eq!(step(MINUTE, MINUTE), Some(300));
    assert_eq!(step(MINUTE, MINUTE - 1), None);
}

/// A way of two steps out and three about.
fn small_way() -> Way {
    Way {
        out: vec![(0, 0), (1, 1)],
        round: vec![(2, 2), (3, 2), (2, 3)],
    }
}

#[test]
fn a_skater_goes_out_about_and_home_the_same_way() {
    let way = small_way();
    let all = |steps| {
        (0..30)
            .map_while(|s| way.spot(s, steps))
            .collect::<Vec<_>>()
    };
    let (out, lap, home) = ([(0, 0), (1, 1)], [(2, 2), (3, 2), (2, 3)], [(1, 1), (0, 0)]);
    let twice = [&out[..], &lap, &lap, &home].concat();
    assert_eq!(all(10), twice);
    // Two steps over are not enough for a third time about.
    assert_eq!(all(12), twice);
    assert_eq!(all(13).len(), 13);
    assert_eq!(all(7).len(), 7);
    assert_eq!(all(6), [], "no time to go about once");
    assert_eq!(all(3), []);
    assert_eq!(way.spot(usize::MAX, 10), None);
    assert_eq!(Way::default().spot(0, 10), None);
}

#[test]
fn a_skater_faces_the_side_the_next_step_across_goes_to() {
    let way = small_way();
    let faces = |step| way.at(step, 7).map(|(_, right)| right);
    let all: Vec<_> = (0..8).map(faces).collect();
    let (right, left) = (Some(true), Some(false));
    // The last stands at the door with nowhere to go.
    assert_eq!(all, [right, right, right, left, left, left, right, None]);
    let tall = Way {
        out: vec![(5, 0), (5, 1), (5, 2), (5, 3), (5, 4), (4, 5)],
        round: vec![(4, 6)],
    };
    assert_eq!(tall.at(0, 13), Some(((5, 0), false)), "five steps ahead");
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
    assert_eq!(fair.tents(&view, &water, Vec::new(), season).len(), 8);
    fair
}

#[test]
fn a_whole_visit_begins_and_ends_at_the_door_of_the_last_tent() {
    let mut fair = open_fair();
    let door = fair.ground.tents[0].0.1 + 17;
    for (who, feet) in visit(&mut fair).iter().enumerate() {
        let first = feet.iter().position(Option::is_some).unwrap();
        assert_eq!(first, 15 * who, "they come out one after the other");
        let last = feet.iter().rposition(Option::is_some).unwrap();
        assert!(last < feet.len() - 1, "{who} is home when the visit ends");
        assert!(last > 400, "{who} stays for most of it: {last}");
        assert!(feet[first..=last].iter().all(Option::is_some), "{who}");
        let rows = [feet[first].unwrap().1, feet[last].unwrap().1];
        assert_eq!(rows, [door; 2], "{who}");
        // The left edge of a picture also moves with the pose, by five pixels at most.
        for pair in feet[first..=last].windows(2) {
            let (a, b) = (pair[0].unwrap(), pair[1].unwrap());
            assert!((a.0 - b.0).abs() <= 6 && (a.1 - b.1).abs() <= 1, "{who}");
        }
    }
}

#[test]
fn the_skaters_come_the_farthest_first_and_under_every_ship() {
    let mut fair = open_fair();
    let mut poses = BTreeSet::new();
    for second in 20..80 {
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
    assert_eq!(first(&mut fair, 10), standing);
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
        fair.tents(&view, &water, Vec::new(), season).to_vec()
    };
    let all = at(8);
    for stand in 1..8 {
        assert_eq!(at(stand), all[..usize::try_from(stand).unwrap()]);
    }
}

#[test]
fn the_plot_is_worked_out_again_when_the_view_or_a_ship_changes_and_only_then() {
    let (view, water) = plot();
    let season = season(9 * HOUR, HOUR).unwrap();
    let mut fair = Fair::default();
    let first = fair.tents(&view, &water, Vec::new(), season).to_vec();
    // A mark that a plot worked out again would not have.
    fair.ground.tents[0].1 = 99;
    assert_eq!(fair.tents(&view, &water, Vec::new(), season)[0].1, 99);
    let (x, y) = first[0].0;
    let ship = Rect {
        x0: x,
        y0: y,
        x1: x,
        y1: y,
    };
    let moved = fair.tents(&view, &water, vec![ship], season).to_vec();
    assert!(moved.iter().all(|t| t.0 != (x, y) && t.1 != 99));
    assert_eq!(fair.tents(&view, &water, Vec::new(), season), first);
    let wide = View::sized(204, 60);
    let there = fair.tents(&wide, &Water::for_view(&wide), Vec::new(), season);
    assert_ne!(there, first);
}
