//! Tests of the fair in small windows full of ships, some of them still at work with their
//! dories out: that the tents keep to their ring and the skaters have ways to go.

use std::collections::BTreeSet;

use super::*;

/// The smallest windows, and some that are wide and low.
const SIZES: [(u16, u16); 6] = [
    (136, 40),
    (136, 41),
    (150, 40),
    (156, 41),
    (160, 40),
    (204, 41),
];

/// `count` ships, every fourth one at work with `dories` out and the others stopped.
fn busy(count: usize, dories: u32) -> FleetView {
    let ship = |i: usize| {
        let model = ["opus", "sonnet", "haiku"][i % 3];
        let stopped = Activity::Limited {
            resets_at_s: HIT_MS / 1000 + 18_000,
            since_ms: HIT_MS,
        };
        let works = i.is_multiple_of(4);
        let activity = if works { Activity::Working } else { stopped };
        Session {
            subagents: if works { dories } else { 0 },
            ..session(&format!("s{i}"), model, activity)
        }
    };
    limited((0..count).map(ship).collect(), 5 * HOUR)
}

/// The box of a sprite, its right and bottom left out.
fn reach(s: &Sprite) -> (i32, i32, i32, i32) {
    let (w, h) = (i32::from(s.picture.width), i32::from(s.picture.height));
    (s.x, s.y, s.x + w, s.y + h)
}

#[test]
fn skaters_have_ways_to_go_in_any_small_window_full_of_ships() {
    for size in SIZES {
        // With the squares of the ice, 16 pixels wide, that they come by at least.
        for (count, wide) in [(5, 24), (8, 24), (10, 15), (12, 7)] {
            for dories in [2, 4] {
                let view = busy(count, dories);
                let mut rig = Rig::new(size);
                rig.composer.settle();
                let what = format!("{size:?}, {count} ships, {dories} dories");
                let (mut most, mut squares) = (0, BTreeSet::new());
                for second in (0..230).step_by(10) {
                    rig.frame(&view, 10 * MINUTE + second * 1_000);
                    let skaters = rig.skaters();
                    most = most.max(skaters.len());
                    squares.extend(skaters.iter().map(|s| (s.x / 16, s.y / 16)));
                }
                assert_eq!((rig.standing().len(), most), (8, 6), "{what}");
                assert!(squares.len() >= wide, "{what}: {}", squares.len());
            }
        }
    }
}

#[test]
fn two_ships_at_work_leave_tents_on_every_side_of_the_smallest_window() {
    for count in [5, 8] {
        let mut rig = Rig::new(SIZE);
        let mut tents = rig.tents(&busy(count, 2), HOUR);
        tents.sort_by_key(|t| t.1);
        // From the middle of the sea, clockwise from the lowest.
        let from = |t: &Tent| (t.0.0 + 8 - 136, t.0.1 + 9 - 88);
        for (right, below) in [(false, false), (true, false), (false, true), (true, true)] {
            let there = |t: &&Tent| (from(t).0 > 0, from(t).1 > 0) == (right, below);
            let n = tents.iter().filter(there).count();
            assert!((1..=3).contains(&n), "{count}: {n} at {right} {below}");
        }
        for (a, b) in tents.iter().zip(tents.iter().cycle().skip(1)) {
            let (a, b) = (from(a), from(b));
            assert!(a.0 * b.1 - a.1 * b.0 > 0, "{count}: {a:?} {b:?}");
        }
    }
}

#[test]
fn no_tent_or_skater_meets_a_dory_on_its_way_out_and_back() {
    for (size, dories) in [(SIZE, 2), (SIZE, 4), ((160, 40), 3)] {
        let (out, home) = (busy(9, dories), busy(9, 0));
        let mut rig = Rig::new(size);
        let mut seen = 0;
        for tick in 0..90 {
            // Out, home, and out again before all are aboard.
            let view = if (50..55).contains(&tick) {
                &home
            } else {
                &out
            };
            rig.frame(view, 11 * MINUTE + tick * 200);
            let tents = rig.standing();
            let tents = tents.iter().map(|&((x, y), _)| (x, y, x + 16, y + 18));
            let skaters = rig.skaters();
            let fair: Vec<_> = tents.chain(skaters.iter().map(reach)).collect();
            for sprite in rig.composer.sprites() {
                // The ships are never small, and a skater is known by the key.
                if sprite.key.0 == KEY || sprite.picture.width > 16 {
                    continue;
                }
                seen += 1;
                let b = reach(&sprite);
                for a in &fair {
                    let apart = a.0 >= b.2 || b.0 >= a.2 || a.1 >= b.3 || b.1 >= a.3;
                    assert!(apart, "{size:?} {dories} {tick}: {a:?} {b:?}");
                }
            }
        }
        assert!(seen > 200, "{size:?} {dories}: {seen}");
    }
}

/// The most steps on end, and in all, that the feet in `a` and `b` are so near each other that
/// one skater hides the other.
fn hidden(a: &[Option<(i32, i32)>], b: &[Option<(i32, i32)>]) -> (usize, usize) {
    let (mut run, mut longest, mut all) = (0, 0, 0);
    for (a, b) in a.iter().zip(b) {
        let over =
            |(a, b): ((i32, i32), (i32, i32))| (a.0 - b.0).abs() < 5 && (a.1 - b.1).abs() < 6;
        run = if a.zip(*b).is_some_and(over) {
            run + 1
        } else {
            0
        };
        longest = longest.max(run);
        all += usize::from(run > 0);
    }
    (longest, all)
}

#[test]
fn no_two_skaters_travel_as_one() {
    // The steps, of 1200, for which one may hide another on end, and in all.
    let roomy = [(160, 48), (204, 60), (272, 80), (340, 100), (680, 200)];
    let roomy = roomy.map(|size| (size, [0, 5, 8], (25, 50)));
    let small = [(136, 40), (160, 40)].map(|size| (size, [4, 8, 10], (100, 330)));
    for (size, counts, most) in roomy.into_iter().chain(small) {
        for count in counts {
            let mut rig = Rig::new(size);
            rig.composer.settle();
            rig.frame(&busy(count, 2), 11 * MINUTE);
            for (stay, visit) in (1..=8).flat_map(|stay| (0..3).map(move |v| (stay, v))) {
                let feet = rig.composer.afloat.fair.feet(stay, visit);
                assert_eq!(feet.len(), (stay + 3).min(6));
                for (i, a) in feet.iter().enumerate() {
                    for (j, b) in feet[..i].iter().enumerate() {
                        let (longest, all) = hidden(a, b);
                        let what = format!("{size:?}, {count} ships, {stay} tents, visit {visit}");
                        assert!(
                            longest <= most.0 && all <= most.1,
                            "{what}: {j} and {i} for {longest}, {all} in all"
                        );
                    }
                }
            }
        }
    }
}
