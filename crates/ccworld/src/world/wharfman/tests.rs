//! Tests of the men: when each sets out, stands, lights a fire and
//! goes home, and what they leave in the snow.

use super::*;
use crate::world::canvas::Canvas;

/// Windows the composer draws: the smallest, one with its rows cut otherwise, and large ones.
const SIZES: [(u16, u16); 5] = [(136, 40), (137, 43), (150, 45), (272, 80), (680, 200)];

fn view() -> View {
    View::sized(136, 40)
}

/// A moored ship that has waited `waited_ms`.
fn call(ship: u64, waited_ms: u64) -> Call {
    Call {
        ship,
        waited_ms,
        moored: true,
    }
}

const NOBODY: [Option<Call>; PLACES] = [None; PLACES];

/// Men who have been seen with nobody calling, so that the next called sets out on foot.
fn at_home() -> Wharfmen {
    let mut men = Wharfmen::default();
    men.walk(&NOBODY, 0);
    men
}

/// Walks `men` for `calls` a step at a time from step `from` to `until`, both walked.
fn run(men: &mut Wharfmen, calls: &[Option<Call>; PLACES], from: u64, until: u64) {
    for step in from..=until {
        men.walk(calls, step * STEP_MS);
    }
}

fn steps(men: &Wharfmen) -> [usize; PLACES] {
    men.men.map(|m| m.steps)
}

fn length(place: usize) -> usize {
    Ground::new().way(place).len()
}

#[test]
fn a_man_comes_out_once_the_ship_is_moored_and_walks_a_pixel_a_step() {
    let mut men = at_home();
    let sailing = [
        Some(Call {
            ship: 7,
            waited_ms: 0,
            moored: false,
        }),
        None,
        None,
        None,
    ];
    run(&mut men, &sailing, 1, 10);
    assert_eq!(steps(&men), [0; 4]);
    assert_eq!(men.shown(&view()).0, []);
    let calls = [Some(call(7, 4_000)), None, None, None];
    for n in 1..=40 {
        men.walk(&calls, (10 + n) * STEP_MS);
        let want = usize::try_from(n).unwrap().min(length(0));
        assert_eq!(steps(&men), [want, 0, 0, 0]);
        // Between two steps he keeps still.
        men.walk(&calls, (10 + n) * STEP_MS + STEP_MS - 1);
        assert_eq!(steps(&men), [want, 0, 0, 0]);
    }
}

#[test]
fn a_man_under_way_goes_on_when_his_ship_changes_berths() {
    let mut men = at_home();
    run(&mut men, &[Some(call(7, 0)), None, None, None], 1, 5);
    // Another ship takes the berth and is still sailing to it.
    let other = Some(Call {
        ship: 8,
        waited_ms: 0,
        moored: false,
    });
    run(&mut men, &[other, None, None, None], 6, 8);
    assert_eq!(steps(&men), [8, 0, 0, 0]);
}

#[test]
fn an_answered_ship_sends_him_home_from_where_he_is_and_a_new_wait_turns_him_back() {
    let mut men = at_home();
    let calls = [None, Some(call(7, 0)), None, None];
    run(&mut men, &calls, 1, 12);
    assert_eq!(steps(&men)[1], 12);
    assert!(men.men[1].right);
    run(&mut men, &NOBODY, 13, 17);
    assert_eq!(steps(&men)[1], 7);
    assert!(!men.men[1].right, "he looks where he goes");
    run(&mut men, &calls, 18, 20);
    assert_eq!(steps(&men)[1], 10);
    run(&mut men, &NOBODY, 21, 29);
    assert_eq!(steps(&men)[1], 1);
    assert_eq!(men.shown(&view()).0.len(), 1);
    run(&mut men, &NOBODY, 30, 31);
    assert_eq!(steps(&men), [0; 4]);
    assert_eq!(men.shown(&view()).0, []);
}

#[test]
fn a_man_who_stands_looks_at_the_ship() {
    let mut men = at_home();
    let calls = [
        Some(call(1, 0)),
        Some(call(2, 0)),
        Some(call(3, 0)),
        Some(call(4, 0)),
    ];
    run(&mut men, &calls, 1, 60);
    assert_eq!(steps(&men), [30, 28, 24, 23]);
    assert_eq!(men.men.map(|m| m.right), [false, true, false, true]);
    assert_eq!(men.men.map(|m| m.walking), [false; 4]);
}

#[test]
fn two_men_of_one_wharf_come_out_one_after_the_other() {
    let mut men = at_home();
    let calls = [Some(call(1, 0)), Some(call(2, 0)), Some(call(3, 0)), None];
    for step in 1..=60 {
        run(&mut men, &calls, step, step);
        let [west, east, far, _] = steps(&men);
        // The door of one wharf's men does not keep the other's in.
        assert_eq!(west.min(28), east, "step {step}");
        let behind = usize::try_from(step).unwrap().saturating_sub(6);
        assert_eq!(far, behind.min(24), "step {step}");
    }
}

#[test]
fn men_nobody_has_seen_are_where_the_wait_puts_them() {
    for (waited, stands) in [(0, 0), (399, 0), (400, 1), (4_100, 10), (3_600_000, 30)] {
        let mut men = Wharfmen::default();
        men.walk(&[Some(call(7, waited)), None, None, None], 5_000);
        assert_eq!(steps(&men), [stands, 0, 0, 0], "{waited}");
        assert!(!men.men[0].walking && !men.men[0].right, "{waited}");
        assert_eq!(men.shown(&view()).1, [], "no print of a walk nobody saw");
    }
}

#[test]
fn after_a_time_out_of_sight_the_men_are_in_their_places_at_once() {
    let mut men = at_home();
    run(
        &mut men,
        &[Some(call(1, 0)), Some(call(2, 0)), None, None],
        1,
        15,
    );
    men.settle();
    // The west ship was answered meanwhile. The clock on the wall was set back, so the east
    // one seems to have waited no time at all: its man still does not go back.
    men.walk(
        &[None, Some(call(2, 0)), None, Some(call(4, 900_000))],
        15 * STEP_MS,
    );
    assert_eq!(steps(&men), [0, 15, 0, 23]);
    // It is asked for once.
    run(&mut men, &NOBODY, 16, 16);
    assert_eq!(steps(&men), [0, 14, 0, 22]);
}

#[test]
fn a_clock_that_steps_back_moves_nobody_and_one_that_jumps_ahead_walks_them_on() {
    let mut men = at_home();
    let calls = [Some(call(7, 0)), None, None, None];
    run(&mut men, &calls, 100, 110);
    let there = steps(&men);
    assert_eq!(there, [30, 0, 0, 0], "ahead from step 0 to 100");
    run(&mut men, &NOBODY, 111, 113);
    men.walk(&NOBODY, 3 * STEP_MS);
    assert_eq!(steps(&men), [27, 0, 0, 0]);
    men.walk(&NOBODY, 4 * STEP_MS);
    assert_eq!(steps(&men), [26, 0, 0, 0]);
    // Its prints are not from the future: they fade from now on.
    assert!(men.prints.iter().all(|p| p.1 <= 4), "{:?}", men.prints);
    men.walk(&NOBODY, u64::MAX);
    assert_eq!(steps(&men), [0; 4]);
}

/// Whether a fire burns on the west and on the east wharf.
fn fires(men: &mut Wharfmen) -> [bool; 2] {
    let pieces = men.shown(&view()).0;
    [4, 5].map(|slot| pieces.iter().any(|p| p.key == (KEY, slot)))
}

#[test]
fn a_fire_is_lit_after_ten_minutes_by_a_man_who_has_arrived() {
    let mut men = at_home();
    let calls = |ms: u64| [None, Some(call(7, ms)), None, None];
    run(&mut men, &calls(FIRE_MS), 1, 27);
    assert_eq!(fires(&mut men), [false, false], "he is still walking");
    run(&mut men, &calls(FIRE_MS - 1), 28, 40);
    assert_eq!(fires(&mut men), [false, false], "it is not time");
    men.walk(&calls(FIRE_MS), 40 * STEP_MS);
    assert_eq!(
        fires(&mut men),
        [false, true],
        "at once, not at the next step"
    );
    // The wall clock steps back.
    run(&mut men, &calls(0), 41, 42);
    assert_eq!(fires(&mut men), [false, true]);
    // Another ship has the berth now.
    run(&mut men, &[None, Some(call(8, 1_000)), None, None], 43, 43);
    assert_eq!(fires(&mut men), [false, false]);
    run(
        &mut men,
        &[None, Some(call(8, FIRE_MS)), None, None],
        44,
        44,
    );
    assert_eq!(fires(&mut men), [false, true]);
    run(&mut men, &NOBODY, 45, 45);
    assert_eq!(fires(&mut men), [false, false], "it is out as he leaves");
}

#[test]
fn one_fire_does_for_both_men_of_a_wharf() {
    let mut men = Wharfmen::default();
    men.walk(
        &[Some(call(1, FIRE_MS)), None, Some(call(3, 60_000)), None],
        0,
    );
    let pieces = men.shown(&view()).0;
    let keys: Vec<u32> = pieces.iter().map(|p| p.key.1).collect();
    // The farthest first: the man at the back, the fire, the man in front.
    assert_eq!(keys, [2, 4, 0]);
    let orders: Vec<i32> = pieces.iter().map(|p| p.order).collect();
    assert_eq!(orders, [0, 1, 2]);
    // Neither holds his lantern while it burns.
    assert_eq!((pieces[0].picture.width, pieces[2].picture.width), (3, 3));
}

#[test]
fn each_wharf_stacks_its_own_pieces_below_every_ship() {
    let mut men = Wharfmen::default();
    men.walk(&[1, 2, 3, 4].map(|ship| Some(call(ship, FIRE_MS))), 0);
    let pieces = men.shown(&view()).0.to_vec();
    assert_eq!(pieces.len(), 6);
    assert!(pieces.iter().all(|p| (0..3).contains(&p.order)));
    let mut keys: Vec<_> = pieces.iter().map(|p| p.key).collect();
    keys.sort_unstable();
    assert_eq!(keys, (0..SLOTS).map(|slot| (KEY, slot)).collect::<Vec<_>>());
    let of = |slot: u32| pieces.iter().find(|p| p.key.1 == slot).unwrap().order;
    // East: the near man on row 0, the far one on row 1, the fire on row 2.
    // The fish rack, which has order 0, is behind them all.
    assert_eq!([of(1), of(3), of(5)], [1, 2, 2]);
    assert_eq!([of(2), of(4), of(0)], [0, 1, 2]);
}

#[test]
fn the_flames_flicker_and_a_man_who_stands_costs_nothing() {
    let mut men = Wharfmen::default();
    let still = [None, None, Some(call(3, 60_000)), None];
    men.walk(&still, 0);
    men.shown(&view());
    men.walk(&still, 10 * STEP_MS);
    assert!(men.foot.is_some(), "nothing is laid out anew");
    let burning = [None, None, Some(call(3, FIRE_MS)), None];
    let shapes: Vec<Arc<Picture>> = (11..18)
        .map(|step| {
            men.walk(&burning, step * STEP_MS);
            let pieces = men.shown(&view()).0;
            Arc::clone(&pieces.iter().find(|p| p.key.1 == 4).unwrap().picture)
        })
        .collect();
    assert!(!Arc::ptr_eq(&shapes[0], &shapes[1]) && !Arc::ptr_eq(&shapes[1], &shapes[2]));
    // Each shape is made once, so the terminal is sent it once.
    assert!((0..4).all(|i| Arc::ptr_eq(&shapes[i], &shapes[i + 3])));
}

#[test]
fn he_strides_every_other_step_with_his_lantern_out() {
    let mut men = at_home();
    let calls = [None, Some(call(7, 0)), None, None];
    let mut widths = Vec::new();
    let mut looks: Vec<Arc<Picture>> = Vec::new();
    for step in 1..=4 {
        run(&mut men, &calls, step, step);
        let piece = &men.shown(&view()).0[0];
        widths.push(piece.picture.width);
        looks.push(Arc::clone(&piece.picture));
    }
    // Three pixels of man, his lantern and its light.
    assert_eq!(widths, [5; 4]);
    assert!(!Arc::ptr_eq(&looks[0], &looks[1]));
    assert!(Arc::ptr_eq(&looks[0], &looks[2]) && Arc::ptr_eq(&looks[1], &looks[3]));
}

#[test]
fn a_man_behind_a_tree_is_painted_without_what_it_hides() {
    let mut men = at_home();
    let calls = [None, Some(call(7, 0)), None, None];
    let solid = |men: &mut Wharfmen| {
        let piece = &men.shown(&view()).0[0];
        let pixels = piece.picture.rgba.as_chunks::<4>().0;
        pixels.iter().filter(|p| p[3] == u8::MAX).count()
    };
    let mut seen = Vec::new();
    for step in 1..=28 {
        run(&mut men, &calls, step, step);
        seen.push(solid(&mut men));
    }
    let ground = Ground::new();
    let cut: Vec<usize> = (0..28).filter(|&i| ground.way(1)[i].cut).collect();
    let whole = seen[27];
    assert!(
        !cut.is_empty() && cut.iter().any(|&i| seen[i] < whole - 1),
        "{seen:?}"
    );
    for i in (0..28).filter(|i| !cut.contains(i)) {
        assert!(seen[i] >= whole, "{i}: {seen:?}");
    }
}

#[test]
fn the_men_and_their_prints_lie_by_the_lighthouse_in_every_window() {
    let mut men = at_home();
    run(&mut men, &[None, Some(call(7, 0)), None, None], 1, 10);
    let rel = |men: &mut Wharfmen, size: (u16, u16)| {
        let view = View::sized(size.0, size.1);
        let foot = view.to_screen(LIGHT.0, LIGHT.1);
        let (pieces, prints) = men.shown(&view);
        let man = (pieces[0].at.0 - foot.0, pieces[0].at.1 - foot.1);
        assert_eq!(pieces[0].foot, foot.1 + 2, "{size:?}");
        let prints: Vec<_> = prints
            .iter()
            .map(|p| (p.0 - foot.0, p.1 - foot.1))
            .collect();
        (man, prints)
    };
    let small = rel(&mut men, SIZES[0]);
    assert_eq!(small.0, (9 - 1, 2 - 5));
    assert_ne!(small.1, []);
    for size in SIZES {
        assert_eq!(rel(&mut men, size), small, "{size:?}");
    }
}

#[test]
fn prints_mark_the_snow_both_ways_and_fade_as_it_falls() {
    let mut men = at_home();
    run(&mut men, &[None, Some(call(7, 0)), None, None], 1, 6);
    let foot = view().to_screen(LIGHT.0, LIGHT.1);
    let marks = |men: &mut Wharfmen| -> Vec<(i32, i32, Alpha)> {
        let prints = men.shown(&view()).1;
        prints
            .iter()
            .map(|p| (p.0 - foot.0, p.1 - foot.1, p.2))
            .collect()
    };
    // Left and right foot in turn, a row apart.
    let out = [(0, 1), (1, 0), (2, 1), (3, 1), (4, 2), (5, 1)];
    assert_eq!(marks(&mut men), out.map(|p| (p.0, p.1, 230)));
    // Standing on the spot adds none, and going back presses the same ones again.
    run(&mut men, &NOBODY, 7, 9);
    assert_eq!(marks(&mut men).len(), 6);
    let back: Vec<_> = marks(&mut men)[3..].iter().map(|p| (p.0, p.1)).collect();
    assert_eq!(back, [(4, 2), (3, 1), (2, 1)]);
    run(&mut men, &NOBODY, 10, 12);
    for (step, strength) in [(76, 230), (87, 170), (162, 110), (237, 60)] {
        men.walk(&NOBODY, step * STEP_MS);
        let left = marks(&mut men);
        assert_eq!(
            left.iter().map(|p| p.2).max(),
            Some(strength),
            "step {step}"
        );
    }
    men.walk(&NOBODY, 311 * STEP_MS);
    assert_eq!(marks(&mut men), []);
    assert_eq!(men.prints, [], "and nothing of them is kept");
}

#[test]
fn prints_are_pressed_at_their_strength() {
    let mut c = Canvas::new(2, 1);
    c.rect((0, 0), (1, 0), Rgb::new(200, 200, 200), 256);
    paint_prints(&mut c, &[(1, 0, 128)]);
    assert_eq!(c.get(0, 0), Some(Rgb::new(200, 200, 200)));
    assert_eq!(c.get(1, 0), Some(Rgb::new(135, 144, 166)));
}

#[test]
fn nothing_is_worked_out_until_a_ship_calls() {
    let mut men = Wharfmen::default();
    run(&mut men, &NOBODY, 0, 50);
    assert_eq!(men.shown(&view()), (&[][..], &[][..]));
    assert!(men.ground.is_none() && men.kept.is_empty());
}

#[test]
fn men_made_anew_from_what_must_be_kept_show_the_same() {
    let mut men = at_home();
    run(
        &mut men,
        &[1, 2, 3, 4].map(|ship| Some(call(ship, FIRE_MS))),
        1,
        33,
    );
    let shown = |men: &mut Wharfmen| {
        let (pieces, prints) = men.shown(&view());
        (pieces.to_vec(), prints.to_vec())
    };
    let was = shown(&mut men);
    men.cool();
    men.walk(
        &[1, 2, 3, 4].map(|ship| Some(call(ship, FIRE_MS))),
        33 * STEP_MS,
    );
    assert_eq!(shown(&mut men), was);
}
