use ccworld_term::Rgb;

use super::super::canvas::Canvas;
use super::super::effects::ShipFx;
use super::super::extent::Rect;
use super::super::fixed::{CLOCK_WRAP_MS, Fx};
use super::super::fleet_draw::{DrawnShip, ShipDraw};
use super::super::geo::{LandMask, View};
use super::super::ship::{Rig, Sails, ShipLook, hull_len};
use super::{
    BOB_MS, Crew, Crews, DRIFT_STEP_MS, DoryPhase, FLEET_DORIES, MAX_DORIES, ROW, ROW_MS, SWAY_MS,
    dory_box, dory_margin, dory_size, drift, half_width, paint_dories, paint_dory, spot,
};

const BLACK: Rgb = Rgb::new(0, 0, 0);
const GUNWALE: Rgb = Rgb::new(176, 128, 80);
const SAIL: Rgb = Rgb::new(246, 232, 196);
const FLAME: Rgb = Rgb::new(255, 240, 176);
pub(super) const LOW: DoryPhase = DoryPhase::Lowering { ms: 0 };

fn black(view: &View) -> Canvas {
    Canvas::new(view.w, view.h)
}

pub(super) fn ship(subagents: u32, key: u64) -> ShipDraw {
    ShipDraw {
        look: ShipLook {
            rig: Rig::Brig,
            sails: Sails::Set,
            ports_lit: 0,
            ports_red: false,
            flag: None,
            masthead: None,
            seed: key,
        },
        x: 136 << 8,
        y: 150 << 8,
        mirror: false,
        wake: false,
        cable: false,
        phase: 0,
        key,
        fx: ShipFx {
            subagents,
            ..ShipFx::default()
        },
    }
}

fn phases(draws: &[ShipDraw]) -> [DoryPhase; MAX_DORIES] {
    draws[0].fx.crew.phases
}

pub(super) fn count(draws: &[ShipDraw], want: DoryPhase) -> usize {
    phases(draws).iter().filter(|p| **p == want).count()
}

fn drawn_for(view: &View, s: &ShipDraw) -> DrawnShip {
    let (x, y) = view.to_screen(s.x, s.y);
    DrawnShip {
        x0: x - 20,
        top: y - 30,
        x1: x + 20,
        waterline: y,
        spot: (x, y - 3),
        body: Rect {
            x0: x - 20,
            y0: y - 30,
            x1: x + 20,
            y1: y,
        },
    }
}

/// The dories of `s` with every one in `phase`, drawn at scene time `t`.
pub(super) fn dories(view: &View, s: &mut ShipDraw, phase: DoryPhase, t: Fx) -> Vec<(i32, i32)> {
    s.fx.crew = Crew {
        phases: [phase; MAX_DORIES],
    };
    paint_dories(&mut black(view), view, s, &drawn_for(view, s), t)
}

pub(super) fn at_ms(ms: i32) -> Fx {
    ms * 256 / 1000
}

#[test]
fn dory_pixels_match_the_art_at_every_size_and_facing() {
    for (size, sail_up, flame_up, sail_col, flame_col) in [(7, 1, 1, 1, 6), (13, 2, 4, 6, 12)] {
        for right in [true, false] {
            let mut c = Canvas::new(40, 40);
            paint_dory(&mut c, (10, 20), right, size);
            let col = |i: i32| if right { 10 + i } else { 10 + size - 1 - i };
            for i in 0..size {
                assert_eq!(c.get(col(i), 20), Some(GUNWALE), "{size} {right} plank {i}");
            }
            assert_eq!(
                c.get(col(sail_col), 20 - sail_up),
                Some(SAIL),
                "{size} {right}"
            );
            assert_eq!(
                c.get(col(flame_col), 20 - flame_up),
                Some(FLAME),
                "{size} {right}"
            );
        }
    }
}

#[test]
fn dory_sizes_differ_in_length_and_any_other_size_draws_the_small_boat() {
    let width = |size: i32| {
        let mut c = Canvas::new(60, 40);
        paint_dory(&mut c, (20, 20), true, size);
        (20..20 + size.clamp(7, 13))
            .filter(|&x| (0..40).any(|y| c.get(x, y) != Some(BLACK)))
            .count()
    };
    assert_eq!((width(7), width(13)), (7, 13));
    assert_eq!(width(5), 7);
    assert_eq!(width(3), 7);
}

#[test]
fn the_dory_pixels_are_pinned() {
    let mut sum = 0u64;
    for size in [7, 13] {
        for right in [true, false] {
            let mut c = Canvas::new(40, 40);
            paint_dory(&mut c, (10, 20), right, size);
            sum = sum.rotate_left(7) ^ c.checksum();
        }
    }
    assert_eq!(sum, 634_822_046_346_434_304, "pinned");
}

#[test]
fn the_stern_foam_trails_behind_a_dory_and_its_box_holds_every_pixel() {
    let mut c = Canvas::new(40, 40);
    paint_dory(&mut c, (10, 20), true, 13);
    assert_ne!(c.get(10, 21), Some(BLACK));
    assert_ne!(c.get(11, 21), Some(BLACK));
    let mut c = Canvas::new(40, 40);
    paint_dory(&mut c, (10, 20), false, 13);
    assert_ne!(c.get(22, 21), Some(BLACK));
    for (k, size, high, plank) in [(1, 7, 7, 4), (2, 13, 11, 7)] {
        let view = View::new(k);
        let (x0, y0, x1, y1) = dory_box(&view, (10, 20));
        assert_eq!(
            (x0, x1 - x0 + 1, y0, y1 - y0 + 1),
            (10, size, 20 - plank, high)
        );
        let room = dory_margin(&view);
        for right in [true, false] {
            let mut c = Canvas::new(60, 60);
            paint_dory(&mut c, (10, 20), right, size);
            let lit = (0..60).flat_map(|y| (0..60).map(move |x| (x, y)));
            let lit: Vec<(i32, i32)> = lit.filter(|&(x, y)| c.get(x, y) != Some(BLACK)).collect();
            assert!(lit.iter().all(|&(x, _)| x >= x0 - room && x <= x1 + room));
            assert!(lit.iter().all(|&(_, y)| y >= y0 - room && y <= y1 + room));
            assert!(lit.iter().any(|&(_, y)| y == y0) && lit.iter().any(|&(_, y)| y == y1));
        }
    }
}

#[test]
fn the_size_follows_the_zoom() {
    assert_eq!(dory_size(&View::new(1)), 7);
    assert_eq!(dory_size(&View::new(2)), 13);
}

#[test]
fn two_subagents_lower_two_dories_that_are_out_after_two_seconds() {
    let mut crews = Crews::new();
    let mut draws = [ship(0, 1)];
    crews.advance(&mut draws, 0);
    assert_eq!(count(&draws, DoryPhase::Aboard), MAX_DORIES);
    draws[0].fx.subagents = 2;
    crews.advance(&mut draws, 0);
    assert_eq!(phases(&draws)[..2], [LOW, LOW]);
    assert_eq!(count(&draws, LOW), 2);
    crews.advance(&mut draws, 1_800);
    assert_eq!(count(&draws, DoryPhase::Lowering { ms: 1_800 }), 2);
    crews.advance(&mut draws, 2_000);
    assert_eq!(phases(&draws)[..2], [DoryPhase::Out; 2]);
}

#[test]
fn a_finished_subagent_hauls_the_last_dory_aboard_two_seconds_later() {
    let mut crews = Crews::new();
    let mut draws = [ship(2, 1)];
    crews.advance(&mut draws, 0);
    crews.advance(&mut draws, 4_000);
    draws[0].fx.subagents = 1;
    crews.advance(&mut draws, 5_000);
    assert_eq!(phases(&draws)[0], DoryPhase::Out);
    assert_eq!(phases(&draws)[1], DoryPhase::Hauling { ms: 0 });
    crews.advance(&mut draws, 6_999);
    assert_eq!(phases(&draws)[1], DoryPhase::Hauling { ms: 1_999 });
    crews.advance(&mut draws, 7_000);
    assert_eq!(phases(&draws)[1], DoryPhase::Aboard);
    assert_eq!(phases(&draws)[0], DoryPhase::Out);
}

#[test]
fn no_more_than_the_fleet_cap_of_dories_are_ever_lowered() {
    let mut crews = Crews::new();
    let mut draws = [ship(30, 1)];
    crews.advance(&mut draws, 0);
    assert_eq!(count(&draws, DoryPhase::Aboard), MAX_DORIES - FLEET_DORIES);
    draws[0].fx.subagents = u32::MAX;
    crews.advance(&mut draws, 100);
    assert_eq!(count(&draws, DoryPhase::Aboard), MAX_DORIES - FLEET_DORIES);
}

#[test]
fn a_dory_still_rowing_out_turns_back_where_it_is() {
    let mut crews = Crews::new();
    let mut draws = [ship(1, 1)];
    crews.advance(&mut draws, 0);
    crews.advance(&mut draws, 500);
    draws[0].fx.subagents = 0;
    crews.advance(&mut draws, 500);
    assert_eq!(phases(&draws)[0], DoryPhase::Hauling { ms: 1_500 });
    crews.advance(&mut draws, 2_000);
    assert_eq!(phases(&draws)[0], DoryPhase::Aboard);
}

#[test]
fn hauling_prefers_a_dory_out_over_one_rowing_out() {
    let mut crew = Crew::default();
    crew.phases[0] = DoryPhase::Out;
    crew.phases[1] = DoryPhase::Lowering { ms: 700 };
    crew.phases[2] = DoryPhase::Out;
    crew.steer(2);
    assert_eq!(crew.phases[2], DoryPhase::Hauling { ms: 0 });
    assert_eq!(crew.phases[1], DoryPhase::Lowering { ms: 700 });
    crew.steer(1);
    assert_eq!(crew.phases[0], DoryPhase::Hauling { ms: 0 });
    assert_eq!(crew.phases[1], DoryPhase::Lowering { ms: 700 });
    crew.phases[0] = DoryPhase::Aboard;
    crew.steer(0);
    assert_eq!(crew.phases[1], DoryPhase::Hauling { ms: 1_300 });
}

#[test]
fn a_new_dory_takes_the_lowest_free_place() {
    let mut crew = Crew::default();
    crew.phases[0] = DoryPhase::Out;
    crew.phases[1] = DoryPhase::Hauling { ms: 5 };
    crew.steer(2);
    assert_eq!(crew.phases[2], LOW);
    assert_eq!(crew.phases[1], DoryPhase::Hauling { ms: 5 });
}

#[test]
fn a_ship_underway_stows_every_dory_at_once_and_lowers_them_on_arrival() {
    let mut crews = Crews::new();
    let mut draws = [ship(3, 1)];
    crews.advance(&mut draws, 0);
    crews.advance(&mut draws, 3_000);
    assert_eq!(count(&draws, DoryPhase::Out), 3);
    draws[0].fx.underway = true;
    crews.advance(&mut draws, 3_200);
    assert_eq!(count(&draws, DoryPhase::Aboard), MAX_DORIES);
    draws[0].fx.underway = false;
    crews.advance(&mut draws, 9_000);
    assert_eq!(count(&draws, LOW), 3);
}

#[test]
fn crews_are_forgotten_when_their_ship_leaves() {
    let mut crews = Crews::new();
    assert!(crews.is_empty());
    let mut draws = [ship(1, 1), ship(1, 2)];
    crews.advance(&mut draws, 0);
    assert_eq!(crews.len(), 2);
    crews.advance(&mut draws[1..], 100);
    assert_eq!(crews.len(), 1);
    crews.advance(&mut [], 200);
    assert_eq!(crews.len(), 0);
}

#[test]
fn a_clock_that_runs_backwards_does_not_move_the_dories() {
    let mut crews = Crews::new();
    let mut draws = [ship(1, 1)];
    crews.advance(&mut draws, 10_000);
    crews.advance(&mut draws, 4_000);
    assert_eq!(phases(&draws)[0], LOW);
}

#[test]
fn a_lowering_dory_starts_at_the_hull_and_is_half_way_after_a_second() {
    let view = View::new(2);
    let mut s = ship(0, 3);
    let drawn = drawn_for(&view, &s);
    let half = view.len(half_width(hull_len(Rig::Brig)), 5);
    let long = dory_size(&view);
    let out = dories(&view, &mut s, DoryPhase::Out, 0);
    for j in 0..MAX_DORIES {
        // It leaves from the end of the hull on its own side: even dories east, odd west.
        let edge = if j % 2 == 0 {
            drawn.spot.0 + half
        } else {
            drawn.spot.0 - half - long
        };
        let stern = (edge, drawn.waterline);
        let mut one = ship(0, 3);
        one.fx.crew.phases[j] = DoryPhase::Lowering { ms: 0 };
        let start = paint_dories(&mut black(&view), &view, &one, &drawn, 0);
        one.fx.crew.phases[j] = DoryPhase::Lowering { ms: 1_000 };
        let mid = paint_dories(&mut black(&view), &view, &one, &drawn, 0);
        let mut full = ship(0, 3);
        full.fx.crew.phases[j] = DoryPhase::Out;
        let end = paint_dories(&mut black(&view), &view, &full, &drawn, 0);
        if let (Some(a), Some(m), Some(b)) = (start.first(), mid.first(), end.first()) {
            assert!(
                (a.0 - stern.0).abs() <= 2 && (a.1 - stern.1).abs() <= 2,
                "{a:?}"
            );
            assert!((m.0 - i32::midpoint(a.0, b.0)).abs() <= 2, "{m:?}");
            assert!((m.1 - i32::midpoint(a.1, b.1)).abs() <= 2, "{m:?}");
        }
    }
    assert_eq!(out.len(), MAX_DORIES);
}

#[test]
fn a_hauled_dory_ends_at_the_hull_end_on_its_own_side() {
    let view = View::new(2);
    let mut s = ship(0, 3);
    let drawn = drawn_for(&view, &s);
    let half = view.len(half_width(hull_len(Rig::Brig)), 5);
    for (j, edge) in [(0, drawn.spot.0 + half), (1, drawn.spot.0 - half - 13)] {
        s.fx.crew.phases = [DoryPhase::Aboard; MAX_DORIES];
        s.fx.crew.phases[j] = DoryPhase::Hauling { ms: 1_999 };
        let p = paint_dories(&mut black(&view), &view, &s, &drawn, 0);
        let end = p.first().copied().unwrap_or_default();
        assert!((end.0 - edge).abs() <= 2, "{j} {end:?}");
        assert!((end.1 - drawn.waterline).abs() <= 2, "{j} {end:?}");
    }
}

#[test]
fn dories_sit_on_both_sides_close_round_the_ship() {
    let view = View::new(2);
    let mut s = ship(0, 9);
    let drawn = drawn_for(&view, &s);
    let pts = dories(&view, &mut s, DoryPhase::Out, 0);
    assert_eq!(pts.len(), MAX_DORIES);
    let reach = |w: i32| view.len(fx_of(w), 1);
    let half = half_width(hull_len(Rig::Brig)) >> 8;
    let long = dory_size(&view);
    for (j, p) in pts.iter().enumerate() {
        // Away from the hull end by the gap at least, and not past two more dories.
        let beyond = if j % 2 == 0 {
            p.0 - drawn.spot.0
        } else {
            drawn.spot.0 - (p.0 + long)
        };
        let (near, far) = (reach(half + 8) - 4, reach(half + 8 + 2 * 22) + 4);
        assert!(
            (near..=far).contains(&beyond),
            "{j} {p:?} {beyond} {near}..={far}"
        );
        assert!((p.1 - drawn.waterline).abs() <= reach(27) + 2, "{j} {p:?}");
    }
    assert!(pts.iter().any(|p| p.0 < drawn.spot.0));
    assert!(pts.iter().any(|p| p.0 > drawn.spot.0));
}

fn fx_of(world: i32) -> Fx {
    world << 8
}

#[test]
fn spots_are_fixed_per_slot_and_only_the_bow_is_the_ships_choice() {
    let hull = hull_len(Rig::Ship);
    assert_eq!(spot(5, 2, hull), spot(5, 2, hull));
    assert_ne!(spot(5, 2, hull), spot(5, 3, hull));
    let (a, b) = (spot(5, 2, hull), spot(6, 2, hull));
    assert_eq!((a.0, a.1), (b.0, b.1));
    let bows: Vec<bool> = (1..40).map(|key| spot(key, 2, hull).2).collect();
    assert!(bows.contains(&true) && bows.contains(&false));
}

#[test]
fn a_fishing_dory_drifts_by_three_pixels_at_most() {
    let view = View::new(1);
    let mut s = ship(0, 4);
    let mut lo = (i32::MAX, i32::MAX);
    let mut hi = (i32::MIN, i32::MIN);
    for step in 0..40 {
        let p = dories(&view, &mut s, DoryPhase::Out, at_ms(step * 400))[0];
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    assert!(hi.0 - lo.0 <= 3 && hi.1 - lo.1 <= 3, "{lo:?} {hi:?}");
    assert!(hi.0 > lo.0, "it drifts");
}

#[test]
fn the_picture_repeats_every_sixteen_seconds() {
    let view = View::new(2);
    let frame = |ms: i32| {
        let mut s = ship(0, 4);
        s.fx.crew.phases[..5].fill(DoryPhase::Out);
        let mut c = black(&view);
        paint_dories(&mut c, &view, &s, &drawn_for(&view, &s), at_ms(ms));
        c.checksum()
    };
    assert_eq!(frame(3_000), frame(19_000));
    assert_ne!(frame(0), frame(8_000));
    assert_eq!(frame(0), frame(16_000));
}

#[test]
fn the_periods_divide_the_scene_clock() {
    for period in [SWAY_MS, BOB_MS, DRIFT_STEP_MS] {
        assert_eq!(CLOCK_WRAP_MS % period, 0, "{period}");
    }
    assert_eq!(SWAY_MS % DRIFT_STEP_MS, 0);
    assert_eq!(BOB_MS % DRIFT_STEP_MS, 0);
    assert_eq!(u64::from(ROW), ROW_MS);
}

#[test]
fn dories_never_stand_on_land() {
    let view = View::new(2);
    let mask = LandMask::new(&view);
    let (mut seen, mut skipped) = (0, 0);
    for key in 1..4 {
        for wx in (30..260).step_by(10) {
            for wy in (70..150).step_by(8) {
                let mut s = ship(0, key);
                (s.x, s.y) = (wx << 8, wy << 8);
                let pts = dories(&view, &mut s, DoryPhase::Out, 0);
                seen += pts.len();
                skipped += MAX_DORIES - pts.len();
                for &at in &pts {
                    let (x0, y0, x1, y1) = dory_box(&view, at);
                    for py in y0..=y1 {
                        for px in x0..=x1 {
                            assert!(
                                !mask.is_land(px, py),
                                "ship {wx},{wy} dory {at:?} pixel {px},{py}"
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(seen > 0 && skipped > 0, "seen {seen} skipped {skipped}");
}

#[test]
fn a_dory_off_the_sea_rows_is_not_drawn() {
    let view = View::new(2);
    let mut s = ship(0, 4);
    s.y = 400 << 8;
    assert_eq!(dories(&view, &mut s, DoryPhase::Out, 0).len(), 0);
    s.y = -200 << 8;
    assert_eq!(dories(&view, &mut s, DoryPhase::Out, 0).len(), 0);
}

#[test]
fn aboard_dories_draw_nothing() {
    let view = View::new(2);
    let s = ship(0, 4);
    let mut c = black(&view);
    let pts = paint_dories(&mut c, &view, &s, &drawn_for(&view, &s), 0);
    assert_eq!(pts.len(), 0);
    assert!(c.pixels().iter().all(|p| *p == BLACK));
}

#[test]
fn one_spot_and_one_drift_are_pinned_exactly() {
    assert_eq!(spot(5, 2, hull_len(Rig::Ship)), (9728, 4608, false));
    assert_eq!(drift(2, 1_600), (-495, -56));
    assert_eq!(drift(2, 1_999), drift(2, 1_600));
}

#[test]
fn a_fishing_dory_is_painted_at_its_spot_plus_its_drift() {
    let view = View::new(1);
    let mut s = ship(0, 5);
    let p = dories(&view, &mut s, DoryPhase::Out, at_ms(1_600))[0];
    assert_eq!(p, (155, 120));
}

#[test]
fn a_mirrored_ship_lowers_its_dories_from_the_same_ends() {
    let view = View::new(2);
    let mut s = ship(0, 3);
    s.mirror = true;
    let drawn = drawn_for(&view, &s);
    let half = view.len(half_width(hull_len(Rig::Brig)), 5);
    for (j, edge) in [(0, drawn.spot.0 + half), (1, drawn.spot.0 - half - 13)] {
        s.fx.crew.phases = [DoryPhase::Aboard; MAX_DORIES];
        s.fx.crew.phases[j] = DoryPhase::Lowering { ms: 0 };
        let p = paint_dories(&mut black(&view), &view, &s, &drawn, 0);
        assert_eq!(p.first().map(|p| p.0), Some(edge), "{j}");
    }
}
