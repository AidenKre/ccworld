//! Tests of the places: that they are evenly round the harbour in every window, and what a
//! tent keeps off with nothing in the way and with much.

use super::*;

/// Windows from the smallest the harbour fills to a very large one.
const SIZES: [(u16, u16); 7] = [
    (136, 40),
    (137, 43),
    (150, 41),
    (204, 60),
    (272, 80),
    (400, 90),
    (680, 200),
];

/// The box of the tent at `at`.
fn tent_box(at: Spot) -> Rect {
    Rect {
        x0: at.0,
        y0: at.1,
        x1: at.0 + 15,
        y1: at.1 + 17,
    }
}

fn meet(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && a.x1 >= b.x0 && a.y0 <= b.y1 && a.y1 >= b.y0
}

/// Checks all that holds of any fair, and returns its tents.
fn checked(size: (u16, u16), taken: &[Rect]) -> Vec<Tent> {
    let view = View::sized(size.0, size.1);
    let water = Water::for_view(&view);
    let ice = Ice {
        water: &water,
        taken,
    };
    let tents = tents(&view, ice);
    let boxes: Vec<Rect> = tents.iter().map(|t| tent_box(t.0)).collect();
    for (i, b) in boxes.iter().enumerate() {
        assert_eq!((b.x0 % 2, b.y0 % 4), (0, 0), "{size:?}: whole cells");
        assert!(!water.covered((b.x0 - 3, b.y0 - 3, b.x1 + 3, b.y1 + 3)));
        assert!(!taken.iter().any(|t| meet(t, b)), "{size:?} tent {i}");
        for other in &boxes[..i] {
            let apart = Rect {
                x0: other.x0 - 4,
                y0: other.y0 - 4,
                x1: other.x1 + 4,
                y1: other.y1 + 4,
            };
            assert!(!meet(&apart, b), "{size:?}: {i} stands on another");
        }
    }
    let mut numbers: Vec<usize> = tents.iter().map(|t| t.1).collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), tents.len());
    tents
}

/// The tents by place, clockwise from the lowest.
fn round_the_oval(mut tents: Vec<Tent>) -> Vec<Spot> {
    tents.sort_by_key(|t| t.1);
    tents.into_iter().map(|t| t.0).collect()
}

/// How far each of `ring` is from the next, the last from the first.
fn gaps(ring: &[Spot]) -> Vec<i32> {
    let next = ring.iter().cycle().skip(1);
    let far = |(a, b): (&Spot, &Spot)| round(hypot(fx(b.0 - a.0), fx(b.1 - a.1)));
    ring.iter().zip(next).map(far).collect()
}

#[test]
fn an_empty_harbour_has_all_eight_round_the_island_with_even_gaps() {
    for size in SIZES {
        let view = View::sized(size.0, size.1);
        let tents = checked(size, &[]);
        let order: Vec<usize> = tents.iter().map(|t| t.1).collect();
        assert_eq!(order, ORDER, "{size:?}");
        let ring = round_the_oval(tents);
        let gaps = gaps(&ring);
        let (least, most) = (*gaps.iter().min().unwrap(), *gaps.iter().max().unwrap());
        assert!(2 * most <= 5 * least, "{size:?}: {gaps:?}");
        // The island's middle is inside, and each goes on clockwise about it.
        let from = |s: &Spot| (s.0 + 8 - view.w / 2, s.1 + 9 - view.anchor_y);
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (a, b) = (from(a), from(b));
            assert!(a.0 * b.1 - a.1 * b.0 > 0, "{size:?}: {a:?} {b:?}");
        }
    }
}

#[test]
fn the_oval_goes_out_to_the_edges_of_the_sea_or_as_far_as_it_is_seen_as_one() {
    for size in SIZES {
        let view = View::sized(size.0, size.1);
        let ring = round_the_oval(checked(size, &[]));
        let (left, right) = (
            ring.iter().map(|s| s.0).min().unwrap(),
            ring.iter().map(|s| s.0 + 16).max().unwrap(),
        );
        let wide = right - left;
        assert!(wide >= (view.w * 3 / 4).min(760), "{size:?}: {wide}");
        assert!(wide <= 2 * WIDEST.0 + 16 + 40, "{size:?}: {wide}");
    }
}

#[test]
fn the_places_of_the_widest_oval_are_an_eighth_of_the_way_round_apart() {
    let view = View::sized(204, 60);
    let half_a_gap_on = places(&view, 16, 4);
    let on_the_axes = places(&view, 16, 0);
    // The lowest, the leftmost, the highest and the rightmost.
    assert_eq!(
        [0, 2, 4, 6].map(|n| on_the_axes[n]),
        [(196, 196), (6, 112), (196, 28), (386, 112)]
    );
    // Between two of those, and the same on every side.
    let across = |s: Spot| (s.0 + 8 - 204, s.1 + 12 - 124);
    for (n, spot) in half_a_gap_on.into_iter().enumerate() {
        let (a, b) = (across(spot), across(half_a_gap_on[(n + 4) % 8]));
        assert!((a.0 + b.0).abs() <= 2 && (a.1 + b.1).abs() <= 4, "{n}");
    }
    let smaller = places(&view, 8, 0);
    assert_eq!((smaller[2].0, smaller[6].0), (100, 290));
}

#[test]
fn every_second_and_every_fourth_tent_left_is_a_ring_again() {
    let ring: Vec<usize> = checked((204, 60), &[]).iter().map(|t| t.1).collect();
    let gaps = |up: usize| {
        let mut up: Vec<usize> = ring[..up].to_vec();
        up.sort_unstable();
        let next = up.iter().cycle().skip(1);
        up.iter()
            .zip(next)
            .map(|(a, b)| (b + 8 - a) % 8)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        (gaps(2), gaps(4), gaps(8)),
        (vec![4; 2], vec![2; 4], vec![1; 8])
    );
}

#[test]
fn a_ship_on_a_place_has_its_tent_stand_aside_and_the_others_stay() {
    for size in SIZES {
        let before = checked(size, &[]);
        let at = before[1].0;
        // Only the corner of the tent, so that there is room beside it.
        let taken = [Rect {
            x0: at.0 - 2,
            y0: at.1,
            x1: at.0 + 1,
            y1: at.1 + 4,
        }];
        let after = checked(size, &taken);
        let moved = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        assert_eq!((after.len(), moved), (8, 1), "{size:?}");
        assert_ne!(after[1], before[1]);
        // And it comes back when the ship has gone.
        assert_eq!(checked(size, &[]), before);
    }
}

#[test]
fn where_there_is_room_for_few_there_are_few_and_with_none_nobody() {
    let view = View::sized(136, 40);
    let (x, y) = checked((136, 40), &[])[0].0;
    // Everything is taken but the first tent's box, up to the sides of the window.
    let around = |b: Rect| {
        let all = Rect {
            x0: 0,
            y0: 0,
            x1: view.w,
            y1: view.h,
        };
        [
            Rect {
                y1: b.y0 - 1,
                ..all
            },
            Rect {
                y0: b.y1 + 1,
                ..all
            },
            Rect {
                x1: b.x0 - 1,
                ..all
            },
            Rect {
                x0: b.x1 + 1,
                ..all
            },
        ]
    };
    // Without the ice before it, too: better a tent with none than no tent.
    let one = checked((136, 40), &around(tent_box((x, y))));
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].0, (x, y));
    let small = Rect {
        x1: x + 14,
        ..tent_box((x, y))
    };
    assert_eq!(checked((136, 40), &around(small)), []);
}

#[test]
fn ice_is_free_up_to_a_box_that_is_taken_and_not_on_it() {
    let view = View::sized(204, 60);
    let water = Water::for_view(&view);
    let taken = [Rect {
        x0: 100,
        y0: 60,
        x1: 110,
        y1: 70,
    }];
    let ice = Ice {
        water: &water,
        taken: &taken,
    };
    // A skater reaches three to either side and five up.
    let skater = [
        (96, 65),
        (97, 65),
        (113, 65),
        (114, 65),
        (105, 75),
        (105, 76),
    ];
    assert_eq!(
        skater.map(|at| ice.holds(at)),
        [true, false, false, true, false, true]
    );
    assert_eq!(
        [(105, 59), (105, 60)].map(|at| ice.holds(at)),
        [true, false]
    );
    // A lantern one to the left, two up, two to the right and one down.
    let light = [
        (97, 65),
        (98, 65),
        (111, 65),
        (112, 65),
        (105, 58),
        (105, 59),
        (105, 72),
        (105, 73),
    ];
    assert_eq!(
        light.map(|at| ice.holds_light(at)),
        [true, false, false, true, true, false, false, true]
    );
    assert!(!ice.holds((204, view.anchor_y)), "the island");
}

#[test]
fn a_tent_leaves_room_for_the_skaters_at_its_door_and_at_the_next_ones() {
    let view = View::sized(204, 60);
    let water = Water::for_view(&view);
    let at = (60, 40);
    let holds = |x: i32, y: i32, tight: bool| {
        let taken = [Rect {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        }];
        let ice = Ice {
            water: &water,
            taken: &taken,
        };
        ice.holds_tent(at, &[], tight)
    };
    // A skater at either halt reaches a pixel past the tent on its left, and stands on the lowest row of the porch.
    let spots = [(58, 60), (59, 60), (75, 60), (76, 60), (66, 63), (66, 64)];
    assert_eq!(
        spots.map(|(x, y)| holds(x, y, false)),
        [true, false, false, true, false, true]
    );
    assert!(spots.iter().all(|&(x, y)| holds(x, y, true)));
    // Not even where it is tight does one stand before the door of another.
    let ice = Ice {
        water: &water,
        taken: &[],
    };
    let below = |down: i32| ice.holds_tent((60, 40 + down), &[(at, 0)], true);
    assert_eq!([23, 24].map(below), [false, true]);
    let beside = |across: i32| ice.holds_tent((60 + across, 40), &[(at, 0)], true);
    assert_eq!([19, 20].map(beside), [false, true]);
}

#[test]
fn tents_that_stood_aside_past_each_other_change_places() {
    let places = places(&View::sized(204, 60), 16, 4);
    let ring = |up: &[usize]| -> Vec<Tent> { up.iter().map(|&n| (places[n], n)).collect() };
    let middle = middle(&View::sized(204, 60));
    let turned = |mut up: Vec<Tent>| {
        in_turn(&mut up, middle, &places);
        up
    };
    // As they are counted, all in turn already: nobody moves.
    assert_eq!(turned(ring(&ORDER)), ring(&ORDER));
    let few = [4, 6, 1];
    assert_eq!(turned(ring(&few)), ring(&few));
    for (a, b) in [(0, 1), (3, 4), (5, 7), (2, 3)] {
        let mut swapped = ring(&ORDER);
        let [i, j] = [a, b].map(|n| ORDER.iter().position(|&k| k == n).unwrap());
        (swapped[i].0, swapped[j].0) = (swapped[j].0, swapped[i].0);
        assert_eq!(turned(swapped), ring(&ORDER), "{a} {b}");
    }
    assert_eq!(turned(Vec::new()), []);
}
