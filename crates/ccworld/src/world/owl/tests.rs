//! Tests of the owls: the flock is stepped through whole trips and every frame of them is
//! checked for where the owls are, which way they face and how they move, and their pictures
//! for what they hold and what hides them.

use std::sync::Arc;

use ccworld_term::Picture;

use super::flock::{Flock, Stage};
use super::sprite::{self, FLAME, FLAME_LIGHT, feathers};
use super::tower::Tower;
use super::track::{LIFT, Leg, Site};
use super::turn_tests::sector;
use super::*;
use crate::world::canvas::Canvas;
use crate::world::geo::BODY;

/// The windows the owls are checked in: the owner's, a large one and a small one.
fn views() -> Vec<View> {
    vec![
        View::sized(136, 40),
        View::sized(272, 80),
        View::sized(100, 30),
    ]
}

/// Every frame of a story in `view`: `want(tick)` owls wanted, stepped for `ticks` ticks.
pub(super) fn story(
    view: &View,
    want: &dyn Fn(i64) -> usize,
    ticks: i64,
) -> Vec<(Flock, Vec<(usize, Pose)>)> {
    let site = Site::of(view);
    let mut flock = Flock::new();
    (0..ticks)
        .map(|t| {
            flock.step(&site, want(t));
            (flock, flock.poses(&site))
        })
        .collect()
}

/// Six owls sent out, left to settle, then all called home.
pub(super) fn six_then_none(t: i64) -> usize {
    if t < 1100 { 6 } else { 0 }
}

/// The angle of `(dx, dy)` on screen, y down, counter-clockwise from right, in degrees.
fn degrees(dx: i32, dy: i32) -> f64 {
    f64::from(-dy).atan2(f64::from(dx)).to_degrees()
}

/// Every picture of the bird.
pub(super) fn looks() -> Vec<Look> {
    let mut all = vec![Look::Perched, Look::Spread];
    for h in HEADINGS {
        all.extend(WINGS.map(|w| Look::Flying(h, w)));
    }
    all
}

#[test]
fn a_flying_owl_faces_the_way_it_moves() {
    let view = View::sized(136, 40);
    let frames = story(&view, &six_then_none, 2200);
    let place = |i: usize, slot: usize| {
        let (flock, poses) = &frames[i];
        let flying = matches!(flock.stages()[slot], Stage::Flying(_));
        poses
            .iter()
            .find(|(s, _)| *s == slot && flying)
            .map(|(_, p)| *p)
    };
    let mut checked = 0;
    for i in 3..frames.len() - 3 {
        for slot in 0..MAX_OWLS {
            let (Some(a), Some(p), Some(b)) =
                (place(i - 3, slot), place(i, slot), place(i + 3, slot))
            else {
                continue;
            };
            let Look::Flying(heading, _) = p.look else {
                panic!("a flying owl is drawn flying");
            };
            let (dx, dy) = (b.at.0 - a.at.0, b.at.1 - a.at.1);
            if dx.abs() + dy.abs() < 4 {
                continue;
            }
            let faces = 45.0 * f64::from(u8::try_from(sector(heading)).unwrap());
            let diff = (degrees(dx, dy) - faces).rem_euclid(360.0);
            assert!(
                diff.min(360.0 - diff) <= 80.0,
                "tick {i} slot {slot}: moves at {:.0} but faces {heading:?}",
                degrees(dx, dy)
            );
            checked += 1;
        }
    }
    assert!(checked > 5000, "only {checked} frames were checked");
}

#[test]
fn owls_on_the_circle_keep_apart_and_spread_out() {
    let view = View::sized(136, 40);
    let frames = story(&view, &six_then_none, 2200);
    for (i, (flock, poses)) in frames.iter().enumerate() {
        let on_circle = |slot: usize| flock.stages()[slot] == Stage::Flying(Leg::Circle);
        let mut least = i32::MAX;
        for (n, (sa, a)) in poses.iter().enumerate() {
            for (sb, b) in &poses[n + 1..] {
                if on_circle(*sa) && on_circle(*sb) {
                    least = least.min((a.at.0 - b.at.0).abs().max((a.at.1 - b.at.1).abs()));
                }
            }
        }
        assert!(least >= 6, "tick {i}: two owls {least} px apart");
        if (900..1100).contains(&i) {
            assert_eq!(
                flock.stages(),
                [Stage::Flying(Leg::Circle); MAX_OWLS],
                "tick {i}"
            );
            assert!(least >= 14, "tick {i}: settled owls {least} px apart");
        }
    }
    let (last, _) = frames.last().unwrap();
    assert_eq!(last.out(), 0, "every owl is home at the end");
}

#[test]
fn no_owl_leaves_the_picture_or_touches_the_keepers_label() {
    for view in views() {
        let axis = i32::try_from(Site::of(&view).axis).unwrap();
        // Decision 0070: the label lies on the cell row through the middle of the island or
        // the row below it, centred on the island; "keeper 2.4k/min" is 15 cells wide.
        let top = view.to_screen(BODY.cx, BODY.cy).1 / 4 * 4;
        let label = |x: i32, y: i32| (top..top + 8).contains(&y) && (x - axis).abs() <= 15;
        let mut pictures = Pictures::default();
        let mut seen = 0;
        for (i, (_, poses)) in story(&view, &six_then_none, 2200).iter().enumerate() {
            for &(slot, pose) in poses {
                let Some(owl) = pictures.of(&view, slot, pose) else {
                    continue;
                };
                let (w, h) = (i32::from(owl.picture.width), i32::from(owl.picture.height));
                let (x0, y0) = owl.at;
                assert!(
                    x0 >= 0 && y0 >= 0 && x0 + w <= view.w && y0 + h <= view.h,
                    "tick {i} slot {slot}: {x0},{y0} {w} x {h} is outside"
                );
                let on = (y0..y0 + h).any(|y| (x0..x0 + w).any(|x| label(x, y)));
                assert!(!on, "tick {i} slot {slot}: on the label at {x0},{y0}");
                seen += 1;
            }
        }
        assert!(seen > 6000, "only {seen} pictures were checked");
    }
}

#[test]
fn an_owl_comes_out_at_the_top_of_the_lighthouse_and_goes_in_there() {
    let view = View::sized(136, 40);
    let site = Site::of(&view);
    let roof = (
        i32::try_from(site.axis).unwrap(),
        i32::try_from(site.perch).unwrap(),
    );
    let frames = story(&view, &|t| usize::from(t < 400), 1200);
    let shown: Vec<&Pose> = frames
        .iter()
        .filter_map(|(_, poses)| poses.first().map(|(_, p)| p))
        .collect();
    for end in [shown.first().unwrap(), shown.last().unwrap()] {
        // Below the roof's peak and hidden by it: it comes up through the roof and sinks into it.
        assert_eq!(end.look, Look::Perched);
        assert_eq!(end.at.0, roof.0);
        assert!(end.at.1 > roof.1 + 3, "{:?}", end.at);
        assert_eq!(end.floor, Some(roof.1 + 1));
    }
    let stages: Vec<Stage> = frames.iter().map(|(f, _)| f.stages()[0]).collect();
    let first = |want: &dyn Fn(Stage) -> bool| stages.iter().position(|&s| want(s)).unwrap();
    let order = [
        first(&|s| matches!(s, Stage::Rising(_))),
        first(&|s| matches!(s, Stage::Waking(_))),
        first(&|s| matches!(s, Stage::Lifting(_))),
        first(&|s| s == Stage::Flying(Leg::Down)),
        first(&|s| s == Stage::Flying(Leg::Circle)),
        first(&|s| s == Stage::Flying(Leg::Up)),
        first(&|s| matches!(s, Stage::Settling(_))),
        first(&|s| matches!(s, Stage::Resting(_))),
        first(&|s| matches!(s, Stage::Sinking(_))),
    ];
    assert!(order.is_sorted(), "{order:?}");
    assert_eq!(*stages.last().unwrap(), Stage::Inside);
    // No frame moves it more than a few pixels: nothing appears or vanishes in mid air.
    for pair in shown.windows(2) {
        let step = (pair[0].at.0 - pair[1].at.0).abs() + (pair[0].at.1 - pair[1].at.1).abs();
        assert!(step <= 4, "{:?} to {:?}", pair[0].at, pair[1].at);
    }
    // The way down and the way home both reach the air over the roof.
    let over = (roof.0, roof.1 - i32::try_from(LIFT).unwrap());
    assert!(shown.iter().filter(|p| p.at == over).count() >= 2);
}

#[test]
fn each_way_between_the_roof_and_the_circle_is_one_turn_that_only_sinks_or_only_climbs() {
    for view in views() {
        let axis = i32::try_from(Site::of(&view).axis).unwrap();
        let frames = story(&view, &|t| usize::from(t < 400), 1200);
        for (leg, sinks) in [(Leg::Down, 1), (Leg::Up, -1)] {
            let way: Vec<Pose> = frames
                .iter()
                .filter(|(f, _)| f.stages()[0] == Stage::Flying(leg))
                .map(|(_, poses)| poses[0].1)
                .collect();
            for pair in way.windows(2) {
                let rows = (pair[1].at.1 - pair[0].at.1) * sinks;
                assert!(rows >= 0, "{leg:?}: {:?} to {:?}", pair[0].at, pair[1].at);
            }
            // Behind the tower once and no more, and out to both sides of it.
            let behind = way.windows(2).filter(|p| !p[0].far && p[1].far).count();
            assert_eq!(behind, 1, "{leg:?}");
            assert!(way.iter().any(|p| p.at.0 < axis - 6), "{leg:?}");
            assert!(way.iter().any(|p| p.at.0 > axis + 6), "{leg:?}");
        }
    }
}

#[test]
fn owls_going_the_same_way_stay_well_apart() {
    let view = View::sized(136, 40);
    for leg in [Leg::Down, Leg::Up] {
        let mut pairs = 0;
        for (i, (flock, poses)) in story(&view, &six_then_none, 2200).iter().enumerate() {
            let way: Vec<(i32, i32)> = poses
                .iter()
                .filter(|(slot, _)| flock.stages()[*slot] == Stage::Flying(leg))
                .map(|(_, p)| p.at)
                .collect();
            for (n, a) in way.iter().enumerate() {
                for b in &way[n + 1..] {
                    let apart = (a.0 - b.0).abs().max((a.1 - b.1).abs());
                    assert!(apart >= 14, "tick {i} {leg:?}: {a:?} and {b:?}");
                    pairs += 1;
                }
            }
        }
        assert!(pairs > 50, "{leg:?}: only {pairs} pairs were checked");
    }
}

/// The picture of an owl looking `look` at `at`, in the open.
fn picture(view: &View, look: Look, at: (i32, i32)) -> Aloft {
    let pose = Pose {
        at,
        look,
        far: false,
        floor: None,
    };
    Pictures::default().of(view, 3, pose).unwrap()
}

/// The colour and alpha of the picture pixel `(x, y)` of the window.
fn pixel(owl: &Aloft, (x, y): (i32, i32)) -> [u8; 4] {
    let p: &Picture = &owl.picture;
    let (col, row) = (x - owl.at.0, y - owl.at.1);
    if !(0..i32::from(p.width)).contains(&col) || !(0..i32::from(p.height)).contains(&row) {
        return [0; 4];
    }
    let i = usize::try_from(row * i32::from(p.width) + col).unwrap() * 4;
    p.rgba[i..i + 4].try_into().unwrap()
}

#[test]
fn a_picture_holds_the_feathers_as_drawn_the_orange_lantern_and_an_edge_outside_the_bird() {
    let view = View::sized(136, 40);
    for look in looks() {
        let at = (100, 60);
        let owl = picture(&view, look, at);
        assert_eq!(owl.slot, 3);
        let body = feathers(look);
        // No line crosses the bird: every feather is its own colour, unmixed.
        for &(x, y, rgb) in &body {
            let got = pixel(&owl, (at.0 + x, at.1 + y));
            assert_eq!(got, [rgb.r, rgb.g, rgb.b, 255], "{look:?} {x},{y}");
        }
        for (dx, dy, rgb) in [(0, 2, FLAME_LIGHT), (0, 3, FLAME)] {
            let got = pixel(&owl, (at.0 + dx, at.1 + dy));
            assert_eq!(got, [rgb.r, rgb.g, rgb.b, 255], "{look:?}");
        }
        // Over the top of the head the edge is faint and dark.
        let top = body.iter().map(|p| p.1).min().unwrap();
        let x = body.iter().find(|p| p.1 == top).unwrap().0;
        let edge = pixel(&owl, (at.0 + x, at.1 + top - 1));
        assert!((100..180).contains(&edge[3]), "{look:?}: {edge:?}");
        assert!(edge[2] < 100, "{look:?}: {edge:?}");
        assert_eq!(pixel(&owl, (at.0 + x, at.1 + top - 2))[3], 0, "{look:?}");
    }
}

#[test]
fn the_tower_and_the_roof_hide_the_part_of_an_owl_behind_them() {
    let view = View::sized(136, 40);
    let tower = Tower::of(&view);
    let (x, foot) = tower.foot();
    let at = (x, foot - 8);
    let look = Look::Flying(Heading::E, Wings::Raised);
    let before = picture(&view, look, at);
    let mut pictures = Pictures::default();
    let pose = |far, floor| Pose {
        at,
        look,
        far,
        floor,
    };
    let behind = pictures.of(&view, 0, pose(true, None)).unwrap();
    let mut covered = 0;
    for (dx, dy, _) in feathers(look) {
        let p = (at.0 + dx, at.1 + dy);
        if tower.covers(p.0, p.1) {
            covered += 1;
            assert_eq!(pixel(&behind, p)[3], 0, "{p:?}");
        } else {
            assert_eq!(pixel(&behind, p), pixel(&before, p), "{p:?}");
        }
    }
    assert!(covered >= 6, "the tower covers {covered} pixels of the owl");
    // A floor hides its row and all below it.
    let sunk = pictures.of(&view, 0, pose(false, Some(at.1 + 1))).unwrap();
    assert_eq!(sunk.at.1 + i32::from(sunk.picture.height), at.1 + 1);
    assert_eq!(
        pictures.of(&view, 0, pose(false, Some(0))).map(|o| o.at),
        None
    );
    // A picture that lost part of itself is not the one shown in the open afterwards.
    let after = pictures.of(&view, 0, pose(false, None)).unwrap();
    assert_eq!(after.picture, before.picture);
}

#[test]
fn a_look_in_the_open_is_painted_once() {
    let view = View::sized(136, 40);
    let mut pictures = Pictures::default();
    let pose = |x| Pose {
        at: (x, 60),
        look: Look::Perched,
        far: false,
        floor: None,
    };
    let (a, b) = (
        pictures.of(&view, 0, pose(40)).unwrap(),
        pictures.of(&view, 1, pose(90)).unwrap(),
    );
    assert!(Arc::ptr_eq(&a.picture, &b.picture));
    assert_eq!((b.at.0 - a.at.0, b.at.1, b.slot), (50, a.at.1, 1));
}

#[test]
fn a_hidden_pixel_is_left_as_it_was() {
    let mut c = Canvas::new(30, 30);
    sprite::paint(&mut c, (15, 15), Look::Perched, &|_, _| true);
    assert_eq!(c.pixels(), Canvas::new(30, 30).pixels());
}

/// The slots of the pictures `owls` gives at tick `tick`.
fn flown(owls: &mut Owls, view: &View, tick: u64) -> Vec<(usize, (i32, i32))> {
    let all = owls.fly(view, tick * TICK_MS);
    all.iter().map(|o| (o.slot, o.at)).collect()
}

#[test]
fn owls_fly_only_once_wanted_and_the_clock_places_them() {
    let view = View::sized(136, 40);
    let mut owls = Owls::default();
    assert_eq!(flown(&mut owls, &view, 0), []);
    assert_eq!(flown(&mut owls, &view, 900), [], "none until one is wanted");
    owls.want(9);
    for tick in 901..1800 {
        flown(&mut owls, &view, tick);
    }
    let settled = flown(&mut owls, &view, 1800);
    assert_eq!(settled.len(), MAX_OWLS);
    assert_eq!(flown(&mut owls, &view, 1800), settled, "no tick, no step");
    assert_ne!(flown(&mut owls, &view, 1801), settled);
    // A clock that runs backwards starts again from inside the lighthouse.
    assert_eq!(flown(&mut owls, &view, 10), []);
    // A long jump is stepped through, so every owl wanted is out after it.
    assert_eq!(flown(&mut owls, &view, 1_000_000).len(), MAX_OWLS);
}

#[test]
fn the_farthest_owl_comes_first() {
    let view = View::sized(136, 40);
    let mut owls = Owls::default();
    owls.want(6);
    owls.fly(&view, 0);
    let all = owls.fly(&view, 1_200 * TICK_MS);
    let rows: Vec<i32> = all.iter().map(|o| o.at.1).collect();
    assert!(rows[0] < rows[rows.len() - 1], "{rows:?}");
}
