//! Tests of the ground the men walk on: each way keeps to the snow in every window, and what
//! hides a man is what the scene paints there.

use super::*;
use crate::world::canvas::Canvas;
use crate::world::cutout::cutout;
use crate::world::geo::LandMask;
use crate::world::shore::{WHARVES, paint_harbour, paint_snow, wharf_pixels};
use crate::world::things::paint_things;
use crate::world::wharfman::AROUND;
use crate::world::wharfman::grids::{FLAMES, WALK};
use crate::world::wharfman::sprite::{self, Facing, Look, Pose};

/// Windows the composer draws: the smallest, one with its rows cut otherwise, and large ones.
const SIZES: [(u16, u16); 5] = [(136, 40), (137, 43), (150, 45), (272, 80), (680, 200)];

fn view() -> View {
    View::sized(136, 40)
}

#[test]
fn a_way_leads_from_the_door_to_its_wharf_a_pixel_a_step() {
    let ground = Ground::new();
    let ends = [(-25, -2), (26, 1), (-11, -2), (14, -1)];
    let lengths = [30, 29, 16, 19];
    for place in 0..PLACES {
        let way = ground.way(place);
        assert_eq!(way[0].at, (0, 0), "place {place}");
        assert_eq!(way[way.len() - 1].at, ends[place], "place {place}");
        assert_eq!(way.len(), lengths[place], "place {place}");
        for pair in way.windows(2) {
            let (dx, dy) = (pair[1].at.0 - pair[0].at.0, pair[1].at.1 - pair[0].at.1);
            assert_eq!(dx.abs().max(dy.abs()), 1, "place {place}: {pair:?}");
        }
    }
    assert_eq!(ground.way(PLACES), []);
}

#[test]
fn nobody_walks_on_water_or_through_a_house_or_a_tree_in_any_window() {
    let ground = Ground::new();
    for size in SIZES {
        let view = View::sized(size.0, size.1);
        let mask = LandMask::new(&view);
        let foot = view.to_screen(LIGHT.0, LIGHT.1);
        for place in 0..PLACES {
            for step in ground.way(place) {
                let (x, y) = (foot.0 + step.at.0, foot.1 + step.at.1);
                assert!(mask.is_land(x, y), "{size:?} place {place} at {x} {y}");
                for h in HOUSES {
                    let (left, base) = view.to_screen(h.x, h.y);
                    let walls = left..left + view.len(h.w, 4);
                    let inside = walls.contains(&x) && (base - 1..=base).contains(&y);
                    assert!(!inside, "{size:?} place {place} in a house at {x} {y}");
                }
                for (px, py) in PINES {
                    assert_ne!(view.to_screen(px, py), (x, y), "{size:?} place {place}");
                }
            }
        }
        for (x, y) in FIRES {
            assert!(mask.is_land(foot.0 + x, foot.1 + y), "{size:?}: a fire");
        }
    }
}

#[test]
fn the_men_stand_at_the_landward_ends_of_the_wharves() {
    let view = view();
    let foot = view.to_screen(LIGHT.0, LIGHT.1);
    let ground = Ground::new();
    for place in 0..PLACES {
        let deck = wharf_pixels(&view, WHARVES[usize::from(!is_west(place))]);
        let at = ground.way(place).last().unwrap().at;
        let (x, y) = (foot.0 + at.0, foot.1 + at.1);
        let near = deck.iter().map(|d| (d.0 - x).abs().max((d.1 - y).abs()));
        let apart = near.min().unwrap();
        // The far man of a wharf has the fire and the near man before him.
        let most = if place < 2 { 9 } else { 20 };
        assert!(
            apart <= most,
            "place {place}: {apart} pixels from its wharf"
        );
    }
}

/// The land with nothing standing on it, and with everything.
fn painted(view: &View) -> (Canvas, Canvas) {
    let mask = LandMask::new(view);
    let mut bare = Canvas::new(view.w, view.h);
    paint_snow(&mut bare, view, &mask);
    paint_harbour(&mut bare, view, &mask);
    let mut full = bare.clone();
    paint_things(&mut full, view, &mask);
    (bare, full)
}

#[test]
fn what_hides_a_man_is_what_is_painted_on_the_land() {
    let view = view();
    let foot = view.to_screen(LIGHT.0, LIGHT.1);
    let (bare, full) = painted(&view);
    let ground = Ground::new();
    let mut covered = 0;
    for y in -20..20 {
        for x in -40..40 {
            // From far behind, everything is nearer.
            if ground.hidden((x, y), -100) {
                covered += 1;
                let at = (foot.0 + x, foot.1 + y);
                let (was, is) = (bare.get(at.0, at.1), full.get(at.0, at.1));
                assert_ne!(was, is, "nothing stands at {x} {y}");
            }
        }
    }
    assert!(covered > 400, "{covered}");
}

#[test]
fn only_what_stands_nearer_hides_a_man() {
    let ground = Ground::new();
    // The pine west of the house by the shore stands on row 1: its trunk is at (-24, 1).
    assert!(ground.hidden((-24, 1), 0));
    assert!(ground.hidden((-24, -2), 0), "its tip");
    assert!(!ground.hidden((-24, 1), 1), "he stands level with it");
    assert!(!ground.hidden((-24, 1), 2), "he stands before it");
    assert!(!ground.hidden((0, 1), 0), "open snow at the door");
}

#[test]
fn a_step_is_cut_exactly_where_something_nearer_reaches_the_man() {
    let ground = Ground::new();
    let (left, up, right, down) = REACH;
    let mut cut = 0;
    for step in (0..PLACES).flat_map(|p| ground.way(p)) {
        let (x, y) = step.at;
        let mut around =
            (y - up..=y + down).flat_map(|r| (x - left..=x + right).map(move |c| (c, r)));
        assert_eq!(step.cut, around.any(|p| ground.hidden(p, y)), "{step:?}");
        cut += usize::from(step.cut);
    }
    assert!(cut > 0 && cut < 105, "{cut}");
    // No look reaches farther than that, so none is cut unnoticed.
    for look in looks() {
        let reach = (left, up, right, down);
        let all = |_: i32, _: i32| false;
        let paint = |c: &mut Canvas| sprite::paint(c, (AROUND, AROUND), look, &all);
        let (picture, (x, y)) = cutout((2 * AROUND, 2 * AROUND), &paint).unwrap();
        let (w, h) = (i32::from(picture.width), i32::from(picture.height));
        assert!(
            x >= AROUND - reach.0 && x + w - 1 <= AROUND + reach.2,
            "{look:?}"
        );
        assert!(
            y >= AROUND - reach.1 && y + h - 1 <= AROUND + reach.3,
            "{look:?}"
        );
    }
}

/// Every picture there is of a man and of the fire.
fn looks() -> Vec<Look> {
    let mut poses: Vec<Pose> = (0..WALK).map(Pose::Walk).collect();
    poses.extend([Pose::Stand, Pose::Lift, Pose::Glance]);
    poses.extend([Pose::Stamp(true), Pose::Stamp(false)]);
    poses.extend([Pose::Warm, Pose::Rub, Pose::WarmStamp]);
    let ways = [Facing::Left, Facing::Right, Facing::Toward, Facing::Away];
    let men = ways
        .iter()
        .flat_map(|&f| poses.iter().map(move |&p| Look::Man(f, p)));
    men.chain((0..FLAMES).map(Look::Fire)).collect()
}

#[test]
fn a_print_is_only_where_snow_is_seen() {
    let (bare, full) = painted(&view());
    let foot = view().to_screen(LIGHT.0, LIGHT.1);
    let ground = Ground::new();
    let mask = LandMask::new(&view());
    for place in 0..PLACES {
        for (x, y) in ground.way(place).iter().filter_map(|s| s.print) {
            let at = (foot.0 + x, foot.1 + y);
            assert!(mask.is_land(at.0, at.1), "{x} {y}");
            // A house's wall or a pine is darker than half of the snow it stands on.
            let sum = |c: &Canvas| {
                c.get(at.0, at.1)
                    .map_or(0, |p| u32::from(p.r) + u32::from(p.b))
            };
            assert!(2 * sum(&full) > sum(&bare), "{x} {y} is not snow");
        }
    }
}

#[test]
fn the_prints_make_a_broken_line_from_the_door_to_the_wharf() {
    let ground = Ground::new();
    // Two pixels of print and two of snow; the pixels missing lie behind a house or a pine.
    let marked: [&[usize]; PLACES] = [
        &[0, 1, 4, 5, 8, 9, 12, 13, 17, 20, 21, 28, 29],
        &[0, 1, 4, 5, 8, 9, 12, 13, 20, 21, 24, 25, 28],
        &[0, 1, 4, 5, 8, 9, 12, 13],
        &[0, 1, 4, 5, 8, 9, 12, 13, 16, 17],
    ];
    for (place, marked) in marked.into_iter().enumerate() {
        let way = ground.way(place);
        let prints: Vec<usize> = (0..way.len()).filter(|&i| way[i].print.is_some()).collect();
        assert_eq!(prints, marked, "place {place}");
        for i in prints {
            let (at, print) = (way[i].at, way[i].print.unwrap());
            let from = (print.0 - at.0, print.1 - at.1);
            let near = i % 8 < 4;
            // Beside him where he goes up or down, else his far boot's a row up.
            let next = way.get(i + 1).map_or(way[way.len() - 2].at, |s| s.at);
            let upright = next.0 == at.0;
            let beside = if near { (1, 0) } else { (-1, 0) };
            let along = if near { (0, 0) } else { (0, -1) };
            assert_eq!(from, if upright { beside } else { along }, "{place} {i}");
        }
    }
}
