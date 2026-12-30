//! Tests of the plot: what it keeps off, how close together it stays, and where the skaters
//! can go, with nothing in the way and with much.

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

/// Checks all that holds of any plot, and returns it.
fn checked(size: (u16, u16), taken: &[Rect]) -> Ground {
    let view = View::sized(size.0, size.1);
    let water = Water::for_view(&view);
    let ground = Ground::find(&view, &water, taken);
    let boxes: Vec<Rect> = ground.tents.iter().map(|t| tent_box(t.0)).collect();
    for (i, b) in boxes.iter().enumerate() {
        assert_eq!((b.x0 % 2, b.y0 % 4), (0, 0), "{size:?}: whole cells");
        assert!(!water.covered((b.x0 - 3, b.y0 - 3, b.x1 + 3, b.y1 + 3)));
        assert!(!taken.iter().any(|t| meet(t, b)), "{size:?} tent {i}");
        for other in &boxes[..i] {
            let apart = Rect {
                x0: other.x0 - 2,
                x1: other.x1 + 2,
                ..*other
            };
            assert!(!meet(&apart, b), "{size:?}: {i} stands on another");
        }
    }
    let mut numbers: Vec<usize> = ground.tents.iter().map(|t| t.1).collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), ground.tents.len());
    let front = |t: &&Tent| t.1 >= BACK;
    let fronts: Vec<Rect> = ground
        .tents
        .iter()
        .filter(front)
        .map(|t| tent_box(t.0))
        .collect();
    for (who, way) in &ground.ways {
        let door = plus(ground.tents[0].0, (6, 17));
        let whole = way.out.iter().chain(&way.round).chain(&way.round[..1]);
        let whole: Vec<Spot> = whole.copied().collect();
        assert_eq!(whole[0], door, "{size:?} {who}");
        for pair in whole.windows(2) {
            let step = ((pair[0].0 - pair[1].0).abs(), (pair[0].1 - pair[1].1).abs());
            assert!(step.0.max(step.1) == 1, "{size:?} {who}: {pair:?}");
        }
        for &(x, y) in &whole {
            let feet = Rect {
                x0: x - 3,
                y0: y - 5,
                x1: x + 3,
                y1: y,
            };
            assert!(!water.covered((feet.x0, feet.y0, feet.x1, feet.y1)));
            assert!(!taken.iter().chain(&fronts).any(|t| meet(t, &feet)));
        }
    }
    ground
}

#[test]
fn an_empty_harbour_has_room_for_all_of_it_in_every_window() {
    for size in SIZES {
        let ground = checked(size, &[]);
        assert_eq!((ground.tents.len(), ground.ways.len()), (8, 6), "{size:?}");
        let who: Vec<usize> = ground.ways.iter().map(|w| w.0).collect();
        assert_eq!(who, [0, 1, 2, 3, 4, 5]);
        assert!(ground.tents[0].1 < BACK, "the last tent opens on the rink");
        // It is one fair, not eight tents about the sea.
        for t in &ground.tents {
            let far = (
                (t.0.0 - ground.tents[0].0.0).abs(),
                (t.0.1 - ground.tents[0].0.1).abs(),
            );
            assert!(far.0 <= 90 && far.1 <= 60, "{size:?}: {far:?}");
        }
    }
}

#[test]
fn with_room_for_it_the_fair_lies_south_west_of_the_island() {
    for size in [(204, 60), (272, 80), (680, 200)] {
        let view = View::sized(size.0, size.1);
        for (at, _) in checked(size, &[]).tents {
            let from = (at.0 - view.w / 2, at.1 - view.anchor_y);
            assert!((-150..-10).contains(&from.0), "{size:?}: {from:?}");
            assert!((-40..90).contains(&from.1), "{size:?}: {from:?}");
        }
    }
}

#[test]
fn a_ship_on_the_plot_sends_the_fair_elsewhere() {
    for size in SIZES {
        let before = checked(size, &[]);
        let ship = |at: Spot| Rect {
            x0: at.0 - 10,
            y0: at.1 - 6,
            x1: at.0 + 26,
            y1: at.1 + 26,
        };
        let taken = [ship(before.tents[0].0)];
        let after = checked(size, &taken);
        assert!(after.tents.len() >= 7, "{size:?}: {}", after.tents.len());
        assert_ne!(after, before);
        // And it comes back when the ship has gone.
        assert_eq!(checked(size, &[]), before);
    }
}

#[test]
fn where_there_is_room_for_few_there_are_few_and_with_none_nobody() {
    let view = View::sized(136, 40);
    let open = checked((136, 40), &[]);
    let (x, y) = open.tents[0].0;
    // Everything is taken but the first tent's box, up to the sides of the window.
    let around = |b: Rect| {
        [
            Rect {
                x0: 0,
                y0: 0,
                x1: view.w,
                y1: b.y0 - 1,
            },
            Rect {
                x0: 0,
                y0: b.y1 + 1,
                x1: view.w,
                y1: view.h,
            },
            Rect {
                x0: 0,
                y0: 0,
                x1: b.x0 - 1,
                y1: view.h,
            },
            Rect {
                x0: b.x1 + 1,
                y0: 0,
                x1: view.w,
                y1: view.h,
            },
        ]
    };
    let one = checked((136, 40), &around(tent_box((x, y))));
    assert_eq!(one.tents.len(), 1);
    assert_eq!((one.tents[0].0, one.ways.len()), ((x, y), 0));
    let small = Rect {
        x1: x + 14,
        ..tent_box((x, y))
    };
    assert_eq!(checked((136, 40), &around(small)), Ground::default());
    let all = Rect {
        x0: 0,
        y0: 0,
        x1: view.w,
        y1: view.h,
    };
    assert_eq!(checked((136, 40), &[all]), Ground::default());
}

#[test]
fn a_ship_on_the_rink_keeps_home_only_those_it_is_in_the_way_of() {
    // Everything but the plot is taken, and one pixel at its right end.
    let open = checked((272, 80), &[]);
    let boxes: Vec<Rect> = open.tents.iter().map(|t| tent_box(t.0)).collect();
    let edge = |pick: fn(&Rect) -> i32| boxes.iter().map(pick);
    let (left, right) = (edge(|b| b.x0).min().unwrap(), edge(|b| b.x1).max().unwrap());
    let (top, bottom) = (edge(|b| b.y0).min().unwrap(), edge(|b| b.y1).max().unwrap());
    let view = View::sized(272, 80);
    let feet = open.ways[2].1.round.iter().max().copied().unwrap();
    let taken = [
        Rect {
            x0: 0,
            y0: 0,
            x1: left - 1,
            y1: view.h,
        },
        Rect {
            x0: right + 1,
            y0: 0,
            x1: view.w,
            y1: view.h,
        },
        Rect {
            x0: 0,
            y0: 0,
            x1: view.w,
            y1: top - 1,
        },
        Rect {
            x0: 0,
            y0: bottom + 1,
            x1: view.w,
            y1: view.h,
        },
        Rect {
            x0: feet.0,
            y0: feet.1,
            x1: feet.0,
            y1: feet.1,
        },
    ];
    let ground = checked((272, 80), &taken);
    let who: Vec<usize> = ground.ways.iter().map(|w| w.0).collect();
    assert!(!who.contains(&2) && who.contains(&0), "{who:?}");
}

#[test]
fn half_the_skaters_go_the_other_way_about() {
    let ground = checked((272, 80), &[]);
    // Twice the area the round encloses, whose sign is the way about.
    let turns = ground.ways.iter().map(|(_, way)| {
        let next = way.round.iter().cycle().skip(1);
        let sum: i32 = way
            .round
            .iter()
            .zip(next)
            .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
            .sum();
        sum > 0
    });
    let turns: Vec<bool> = turns.collect();
    assert_eq!(turns, [true, false, true, false, false, true]);
}
