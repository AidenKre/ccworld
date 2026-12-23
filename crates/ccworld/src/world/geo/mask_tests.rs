//! Tests for `LandMask`: which pixels of a view are land and crag, and what the mask holds.

use super::*;

/// Land and crag pixels over the whole picture.
fn count(view: &View) -> (usize, usize) {
    let m = LandMask::new(view);
    let mut lands = 0;
    let mut crags = 0;
    for y in 0..view.h {
        for x in 0..view.w {
            lands += usize::from(m.is_land(x, y));
            crags += usize::from(m.is_crag(x, y));
        }
    }
    (lands, crags)
}

#[test]
fn land_pixel_counts_are_pinned() {
    assert_eq!(count(&View::new(1)), (1758, 166));
    assert_eq!(count(&View::new(2)), (7058, 670));
}

#[test]
fn mask_answers_for_targeted_pixels() {
    for k in [1, 2] {
        let v = View::new(k);
        let m = LandMask::new(&v);
        let (lx, ly) = v.to_screen(LIGHT.0, LIGHT.1);
        assert!(m.is_land(lx, ly));
        assert!(m.is_crag(lx, ly));
        assert_eq!(m.landmass(lx, ly), Some(0));
        let (bx, by) = v.to_screen(BAY.cx, BAY.cy);
        assert!(!m.is_land(bx, by));
        assert_eq!(m.landmass(bx, by), None);
        assert!(!m.is_crag(bx, by));
        let (ix, iy) = v.to_screen(ISLETS[2].cx, ISLETS[2].cy);
        assert_eq!(m.landmass(ix, iy), Some(3));
        assert!(!m.is_crag(ix, iy));
    }
}

#[test]
fn mask_is_empty_outside_its_rows_and_columns() {
    let v = View::new(1);
    let m = LandMask::new(&v);
    let (lx, ly) = v.to_screen(LIGHT.0, LIGHT.1);
    assert!(!m.is_land(-1, ly));
    assert!(!m.is_crag(-1, ly));
    assert!(!m.is_land(v.w, ly));
    assert!(!m.is_land(lx, v.hz));
    assert!(!m.is_land(lx, v.bottom + 1));
    assert!(!m.is_crag(lx, v.hz));
    assert_eq!(m.landmass(-1, ly), None);
}

#[test]
fn mask_edges_follow_the_first_and_last_row() {
    let v = View::new(1);
    let m = LandMask::new(&v);
    let rows_with_land: Vec<i32> = (0..v.h)
        .filter(|&y| (0..v.w).any(|x| m.is_land(x, y)))
        .collect();
    assert!(rows_with_land.first().is_some_and(|&y| y > v.hz));
    assert!(rows_with_land.last().is_some_and(|&y| y <= v.bottom));
}

/// Pixels of the home island at k = 1 and k = 2 in the larger island ADR 0039 replaced.
const OLD_HOME: [(i32, usize); 2] = [(1, 1987), (2, 7966)];

#[test]
fn the_home_island_is_well_under_its_old_size() {
    for (k, old) in OLD_HOME {
        let v = View::new(k);
        let m = LandMask::new(&v);
        let home = (0..v.h)
            .flat_map(|y| (0..v.w).map(move |x| (x, y)))
            .filter(|&(x, y)| m.landmass(x, y) == Some(0))
            .count();
        assert!(home * 10 <= old * 7, "k={k}: {home} of the old {old}");
    }
}

#[test]
fn everything_that_stands_on_land_is_on_land() {
    let houses = HOUSES.iter().map(|h| (h.x, h.y));
    let wet: Vec<(Fx, Fx)> = PINES
        .iter()
        .copied()
        .chain(houses)
        .chain([LIGHT, CHURCH])
        .filter(|&(x, y)| land(x, y).is_none())
        .map(|(x, y)| (x / 256, y / 256))
        .collect();
    assert_eq!(wet, []);
}

#[test]
fn the_mask_answers_as_the_world_does_at_every_pixel_of_several_windows() {
    for view in [
        View::new(1),
        View::new(2),
        View::sized(136, 40),
        View::sized(204, 60),
        View::sized(300, 90),
        View::sized(408, 120),
    ] {
        let m = LandMask::new(&view);
        let (mut lands, mut crags) = (0, 0);
        for y in -2..view.h + 2 {
            for x in -2..view.w + 2 {
                let (wx, wy) = view.to_world(x, y);
                let held = x >= 0 && x < view.w && y > view.hz && y <= view.bottom;
                let who = land_in(&view, wx, wy).filter(|_| held);
                let crag = match who {
                    Some(0) => crag(wx, wy),
                    Some(ISLE) => on_ridge(&view, wx, wy),
                    _ => false,
                };
                assert_eq!(m.landmass(x, y), who, "{x},{y}");
                assert_eq!(m.is_crag(x, y), crag, "{x},{y}");
                lands += usize::from(who.is_some());
                crags += usize::from(crag);
            }
        }
        assert!(lands > 1000 && crags > 100, "{lands} {crags}");
    }
}

/// Whether the point is on the rock of the big island of `view` it stands on.
fn on_ridge(view: &View, wx: Fx, wy: Fx) -> bool {
    let mut lookup = isles::Lookup::new(isles::Shown::of(view));
    let ridge = lookup.at(wx, wy).and_then(isles::Isle::ridge);
    ridge.is_some_and(|e| inside(wx, wy, &e, mul(CRAG_WOBBLE, wobble(wx, wy)), 0))
}

/// The runs of one landmass and one crag along every row of `view`'s sea, counted from the
/// land the view shows: the runs of the home island and the islets, and those of the islands.
fn land_runs(view: &View) -> (usize, usize) {
    let (mut fixed, mut isle) = (0, 0);
    for y in view.hz + 1..=view.bottom {
        let mut last = None;
        for x in 0..view.w {
            let (wx, wy) = view.to_world(x, y);
            let now = land_in(view, wx, wy).map(|who| {
                let rock = match who {
                    0 => crag(wx, wy),
                    ISLE => on_ridge(view, wx, wy),
                    _ => false,
                };
                (who, rock)
            });
            match now {
                Some((ISLE, _)) if now != last => isle += 1,
                Some(_) if now != last => fixed += 1,
                _ => {}
            }
            last = now;
        }
    }
    (fixed, isle)
}

#[test]
fn the_mask_keeps_only_the_land_so_it_does_not_grow_with_the_window() {
    let (small_view, big_view) = (View::sized(136, 40), View::sized(408, 120));
    let (small, big) = (LandMask::new(&small_view), LandMask::new(&big_view));
    let (fixed, isle) = land_runs(&big_view);
    assert_eq!(small.stretches.len(), land_runs(&small_view).0);
    assert_eq!(big.stretches.len(), fixed + isle);
    // The home island and the islets take what they take in the smallest window.
    assert_eq!(fixed, small.stretches.len());
    // Each island shown takes at most three runs (rock between two of snow) a row of its box.
    let (lo, hi) = (
        big_view.to_world(0, big_view.hz),
        big_view.to_world(big_view.w, big_view.bottom),
    );
    let most: i32 = isles::around(isles::Shown::of(&big_view), lo, hi)
        .map(|i| 3 * (big_view.len(2 * i.reach.ry, 1) + 1))
        .sum();
    assert!(
        isle > 0 && isle <= usize::try_from(most).unwrap_or(0),
        "{isle} of {most}"
    );
    assert!(small.stretches.len() < 1000);
}
