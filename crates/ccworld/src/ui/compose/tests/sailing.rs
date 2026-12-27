//! Tests for ships under way in the composed frame: a sailing ship takes its label and
//! position along, a ghost is drawn with no label, marker or position, and a ship less than
//! half in the picture gets no label, marker, position or spotlight.

use super::label_follows::{done, sails};
use super::*;
use crate::ui::select::{Dir, Selection};
use crate::world::dory::DoryPhase;
use crate::world::fixed::Fx;
use crate::world::geo::View;
use crate::world::ship::ShipLook;

/// The ships of `v` placed at `t_ms` and moved along their voyages, then the ghosts, as the
/// composer draws them.
pub(super) fn sailed(h: &mut Harbour, v: &FleetView, t_ms: u64) -> (Vec<Placed>, Vec<ShipDraw>) {
    let Drawn { placed, ghosts } = ship_draws(v, h, t_ms);
    let sprites = placed
        .iter()
        .map(|p| p.draw.clone())
        .chain(ghosts)
        .collect();
    (placed, sprites)
}

/// A harbour that has seen `v` at each of `WARM_UP` and at `T0`, as `warmed` and one
/// compose at `T0` leave the composer's.
pub(super) fn warm_harbour(v: &FleetView) -> Harbour {
    let mut h = Harbour::default();
    for t in WARM_UP.into_iter().chain([T0]) {
        sailed(&mut h, v, t);
    }
    h
}

#[test]
fn a_sailing_ship_carries_its_label_position_and_spotlight_along() {
    // The third ship is the last numbered, so it is the one that fills the first's place at
    // sea and the second stays where it is.
    let fleet = |first| {
        view(vec![
            session("s1", "api", first),
            session("s2", "web", Activity::Working),
            session("s3", "docs", Activity::Working),
        ])
    };
    let (calm, v) = (fleet(Activity::Working), fleet(blocked(40)));
    let (mut c, mut h) = (warmed(&calm), warm_harbour(&calm));
    let at = |v, t_ms| ComposeInput {
        t_ms,
        ..input(v, None)
    };
    c.compose(&at(&calm, T0), 136, 40);
    let start = c.positions()[0].clone();
    c.compose(&at(&v, T0 + 200), 136, 40);
    let (_, first) = sailed(&mut h, &v, T0 + 200);
    // The composer saw the first ship without its flag, then with it: the flag runs up from
    // T0 + 200, and still has 200 ms to climb at T0 + 1_400.
    let unflagged: Vec<ShipDraw> = first
        .iter()
        .map(|s| ShipDraw {
            look: ShipLook {
                flag: None,
                ..s.look.clone()
            },
            ..s.clone()
        })
        .collect();
    let history: [(&[ShipDraw], u64); 2] = [(&unflagged, T0), (&first, T0 + 200)];
    let f = c.compose(&at(&v, T0 + 1_400), 136, 40);
    let (placed, sprites) = sailed(&mut h, &v, T0 + 1_400);
    assert!(sprites[0].fx.underway && !sprites[1].fx.underway);
    let mid = c.positions()[0].clone();
    let mut scene = Scene::new(1);
    let drawn = scene
        .paint(&SceneInput {
            t_ms: T0 + 1_400,
            ships: &sprites,
            spotlight: Some(0),
            alarm: false,
            ice: 0,
        })
        .1;
    assert_eq!((mid.1, mid.2), drawn[0].spot);
    assert_eq!(
        c.positions()[1],
        ("s2".into(), drawn[1].spot.0, drawn[1].spot.1)
    );
    assert_ne!((mid.1, mid.2), (start.1, start.2));
    let (col, row) = label_cells(&v, &placed, &drawn, 1, None)[0];
    let label = plain(&ship_label(&v.ships[0], NOW_MS));
    let got: String = text(&f, row).chars().skip(usize::from(col)).collect();
    assert!(got.starts_with(&label), "{got:?} at {col},{row}");
    assert!(shows_scene_after(
        &history,
        &f,
        &sprites,
        T0 + 1_400,
        Some(0)
    ));
    assert!(
        !shows_scene(&f, &sprites, T0 + 1_400, Some(0)),
        "a fresh scene has the flag at the top"
    );
    c.compose(&at(&v, T0 + 8_000), 136, 40);
    let (berthed, _) = sailed(&mut h, &v, T0 + 8_000);
    let berth: Vec<_> = berthed.iter().map(|p| p.draw.clone()).collect();
    assert!(!shows_scene(&f, &berth, T0 + 1_400, Some(0)));
    let end = c.positions()[0].clone();
    assert_ne!((end.1, end.2), (mid.1, mid.2));
    assert_eq!(c.harbour.motion.underway(), 0);
}

/// Row and column of the first cell where `needle` is drawn as glyph cells, rows top down.
pub(super) fn find_text(f: &Frame, needle: &str) -> Option<(u16, u16)> {
    let want: Vec<char> = needle.chars().collect();
    let glyph = |c: u16, r: u16| match f.get(c, r) {
        Some(Cell::Glyph { ch, .. }) => Some(ch),
        _ => None,
    };
    (0..f.rows()).find_map(|row| {
        (0..f.cols()).find_map(|col| {
            let hit = want
                .iter()
                .zip(col..)
                .all(|(&ch, c)| glyph(c, row) == Some(ch));
            hit.then_some((row, col))
        })
    })
}

/// A ship `api` that sails from a working berth to the one `then` gives it takes its label
/// along: part way the label has left where it was and is not yet where it will be.
fn label_rides_to_the_berth(then: Activity) {
    let fleet = |first| {
        view(vec![
            session("s1", "api", first),
            session("s2", "web", Activity::Working),
            session("s3", "docs", Activity::Working),
        ])
    };
    let (calm, v) = (fleet(Activity::Working), fleet(then));
    let mut c = warmed(&calm);
    let at = |t_ms| ComposeInput {
        t_ms,
        ..input(&v, None)
    };
    let before = find_text(&c.compose(&at(T0), 136, 40), "api").expect("the label at sea");
    let under = c.compose(&at(T0 + 1_400), 136, 40);
    assert!(c.harbour.motion.underway() > 0, "the ship is still sailing");
    let berthed = c.compose(&at(T0 + 8_000), 136, 40);
    assert_eq!(c.harbour.motion.underway(), 0);
    let moored = find_text(&berthed, "api").expect("the label of the ship in its berth");
    let part_way = find_text(&under, "api").expect("the label of the sailing ship");
    assert!(
        part_way != before && part_way != moored,
        "{before:?} {part_way:?} {moored:?}"
    );
}

#[test]
fn a_label_rides_with_its_ship_from_the_sea_to_a_wooden_dock_berth() {
    label_rides_to_the_berth(blocked(40));
    sails(Activity::Working, blocked(40));
}

#[test]
fn a_label_rides_with_its_ship_from_the_sea_to_a_gray_dock_berth() {
    let done = done();
    label_rides_to_the_berth(done.clone());
    sails(Activity::Working, done);
}

#[test]
fn a_gone_session_sails_off_drawn_but_without_a_label_marker_or_a_position() {
    let v = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "web", Activity::Working),
    ]);
    let (mut c, mut h) = (warmed(&v), warm_harbour(&v));
    let before = c.compose(&input(&v, Some("s1")), 136, 40);
    assert!(c.marker().is_some() && text(&before, 37).contains("api"));
    let left = view(vec![session("s2", "web", Activity::Working)]);
    let at = |t_ms| ComposeInput {
        t_ms,
        ..input(&left, Some("s1"))
    };
    let f = c.compose(&at(T0 + 200), 136, 40);
    let (placed, sprites) = sailed(&mut h, &left, T0 + 200);
    assert_eq!((placed.len(), sprites.len()), (1, 2));
    assert_eq!(c.harbour.motion.ghosts(), 1);
    let ids: Vec<&str> = c.positions().iter().map(|p| p.0.as_str()).collect();
    assert_eq!(ids, ["s2"]);
    assert!(shows_scene(&f, &sprites, T0 + 200, None));
    assert!(!shows_scene(&f, &sprites[..1], T0 + 200, None));
    for row in 0..40 {
        assert!(!text(&f, row).contains("api"), "row {row}");
    }
    assert_eq!(
        c.marker(),
        None,
        "the selected ship has no box, and no other ship takes its marker"
    );
    let later = c.compose(&at(T0 + 6_000), 136, 40);
    let (_, sprites) = sailed(&mut h, &left, T0 + 6_000);
    assert_eq!((sprites.len(), c.harbour.motion.ghosts()), (1, 0));
    assert!(shows_scene(&later, &sprites, T0 + 6_000, None));
}

#[test]
fn a_ship_still_off_the_picture_has_no_label_or_marker_yet() {
    let v = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "web", Activity::Working),
    ]);
    let mut fresh = Composer::new();
    let first = fresh.compose(&input(&v, Some("s1")), 136, 40);
    for row in 1..36 {
        let t = text(&first, row);
        assert!(!t.contains("api") && !t.contains("web"), "row {row}: {t}");
    }
    assert_eq!(fresh.marker(), None);
    let mut ready = warmed(&v);
    let settled = ready.compose(&input(&v, Some("s1")), 136, 40);
    let labels: String = (1..36).map(|row| text(&settled, row)).collect();
    assert!(labels.contains("api"), "{labels}");
    assert!(ready.marker().is_some());
}

/// The first world x along row `y` that `pic` draws at screen column `col` or right of it.
fn first_x_at(pic: &View, col: i32, y: Fx) -> Fx {
    let mut x = pic.to_world(col - 2, 0).0;
    while pic.to_screen(x, y).0 < col {
        x += 1;
    }
    x
}

#[test]
fn a_ship_is_in_the_picture_while_the_middle_of_its_hull_is() {
    let pic = View::new(1);
    let v = view(vec![session("s1", "api", Activity::Working)]);
    let mut d = ship_draws(&v, &mut Harbour::default(), 0).placed[0]
        .draw
        .clone();
    let y = d.y;
    let mut at = |x: Fx| {
        d.x = x;
        in_picture(&pic, &d)
    };
    let (left, right) = (first_x_at(&pic, 0, y), first_x_at(&pic, pic.w, y));
    assert_eq!(pic.to_screen(right - 1, y).0, pic.w - 1);
    assert!(at(left) && at(right - 1));
    assert!(!at(left - 1) && !at(right));
}

/// Whether a row of `f` between the top bar and the panel shows `name`.
fn labelled(f: &Frame, name: &str) -> bool {
    (1..37).any(|row| text(f, row).contains(name))
}

/// The ship boxes of `sprites` painted at `t_ms` on a scene of their own at k = 1.
fn boxes(sprites: &[ShipDraw], t_ms: u64) -> Vec<DrawnShip> {
    Scene::new(1)
        .paint(&SceneInput {
            t_ms,
            ships: sprites,
            spotlight: None,
            alarm: false,
            ice: 0,
        })
        .1
}

#[test]
fn only_a_ship_at_least_half_in_gets_a_label_marker_a_position_and_the_spotlight() {
    let web = session("s2", "web", Activity::Working);
    let early = view(vec![web.clone()]);
    let late = view(vec![session("s1", "api", blocked(40)), web]);
    let pic = View::new(1);
    let (mut c, mut h) = (Composer::new(), Harbour::default());
    let (mut sliver, mut none_in, mut fell) = (false, false, false);
    let phases = [
        (&early, "s2", (0..=T0).step_by(200)),
        (&late, "s1", (T0 + 200..=2 * T0).step_by(200)),
    ];
    for (v, chosen, times) in phases {
        for t_ms in times {
            let frame_in = ComposeInput {
                t_ms,
                ..input(v, Some(chosen))
            };
            let f = c.compose(&frame_in, 136, 40);
            let (placed, sprites) = sailed(&mut h, v, t_ms);
            let mut seen = Vec::new();
            for (p, b) in placed.iter().zip(boxes(&sprites, t_ms)) {
                let s = &v.ships[p.ship_idx];
                let half_in = in_picture(&pic, &p.draw);
                assert_eq!(labelled(&f, &s.name), half_in, "{} at {t_ms}", s.name);
                sliver |= !half_in && b.x1 >= 0 && b.x0 < pic.w;
                if half_in {
                    seen.push(s);
                }
            }
            let ids: Vec<&str> = c.positions().iter().map(|p| p.0.as_str()).collect();
            let want: Vec<&str> = seen.iter().map(|s| s.id.as_str()).collect();
            assert_eq!(ids, want, "at {t_ms}");
            let held = v.ships.iter().find(|s| s.id == chosen);
            let shown = held.map_or("", |s| s.name.as_str());
            none_in |= seen.is_empty();
            fell |= !want.contains(&chosen) && !seen.is_empty();
            let other = if shown == "api" { "web" } else { "api" };
            let panel = text(&f, 37);
            assert!(panel.contains(shown), "{panel:?} at {t_ms}");
            assert!(!panel.contains(other), "{panel:?} at {t_ms}");
            assert_eq!(c.marker().is_some(), want.contains(&chosen), "at {t_ms}");
            if !want.contains(&"s1") {
                assert_eq!(
                    c.scene.as_ref().and_then(|(_, s)| s.beam_end()),
                    None,
                    "at {t_ms}"
                );
            }
        }
    }
    assert!(sliver && none_in && fell, "{sliver} {none_in} {fell}");
    let (_, sprites) = sailed(&mut h, &late, 2 * T0);
    let spot = boxes(&sprites, 2 * T0)[0].spot;
    assert_eq!(c.scene.as_ref().and_then(|(_, s)| s.beam_end()), Some(spot));
}

#[test]
fn a_ghost_sailing_off_carries_no_dories_but_the_ship_in_port_keeps_its_own() {
    let v = view(vec![session("s1", "api", Activity::Working)]);
    let mut port = ship_draws(&v, &mut Harbour::default(), 0).placed;
    port[0].draw.fx.subagents = 2;
    port[0].draw.fx.underway = false;
    let mut ghost = port[0].draw.clone();
    ghost.key += 1;
    let mut crews = Crews::default();
    let mut sprites = Vec::new();
    for t in [0, 1_000, 2_000, 3_000] {
        sprites = with_crews(&mut crews, &port, vec![ghost.clone()], t);
    }
    let out = |d: &ShipDraw| {
        let out = d.fx.crew.phases.iter().filter(|p| **p == DoryPhase::Out);
        out.count()
    };
    assert_eq!((out(&sprites[0]), out(&sprites[1])), (2, 0));
    assert!(sprites[1].fx.underway && !sprites[0].fx.underway);
}

#[test]
fn the_walk_sees_a_sailing_ship_where_it_is_drawn() {
    let fleet = |first| {
        view(vec![
            session("s1", "api", first),
            session("s2", "web", Activity::Working),
        ])
    };
    let (calm, v) = (fleet(Activity::Working), fleet(blocked(40)));
    let mut c = warmed(&calm);
    let at = |v, t_ms| ComposeInput {
        t_ms,
        ..input(v, None)
    };
    c.compose(&at(&v, T0 + 200), 136, 40);
    c.compose(&at(&v, T0 + 1_400), 136, 40);
    let berth = crate::world::layout::PIER[0];
    let (x, y) = Scene::new(1).view().to_screen(berth.x, berth.y);
    let s1 = c.positions()[0].clone();
    assert_eq!(s1.0, "s1");
    assert!(
        (s1.1 - x).abs() + (s1.2 - y).abs() > 20,
        "still at sea: {s1:?}"
    );
    assert_eq!(c.unberthed(), None);

    // A selected ship still off the picture starts the walk from the slot it holds.
    let mut fresh = Composer::new();
    fresh.compose(&input(&v, Some("s2")), 136, 40);
    let sea = crate::world::layout::FISHING[0];
    let (x, y) = Scene::new(1).view().to_screen(sea.x, sea.y);
    assert_eq!(fresh.positions(), []);
    assert_eq!(fresh.unberthed(), Some(&("s2".to_string(), x, y)));
}

#[test]
fn a_walk_key_pressed_while_a_ship_is_under_way_goes_to_where_it_is_seen() {
    // s1 sails in to the pier as s3 sails out from it, to the place at sea s1 left.
    let fleet = |first, third| {
        view(vec![
            session("s1", "api", first),
            session("s2", "web", Activity::Working),
            session("s3", "docs", third),
        ])
    };
    let calm = fleet(Activity::Working, blocked(40));
    let v = fleet(blocked(40), Activity::Working);
    let mut c = warmed(&calm);
    let up_from_s2 = |c: &mut Composer, t_ms| {
        c.compose(
            &ComposeInput {
                t_ms,
                ..input(&v, Some("s2"))
            },
            136,
            40,
        );
        let mut s = Selection::default();
        s.ensure(&view(vec![session("s2", "web", Activity::Working)]));
        s.step_dir(Dir::Up, c.positions(), c.unberthed(), c.lighthouse());
        let s3 = c.positions().iter().find(|p| p.0 == "s3").cloned();
        (s.get().map(str::to_owned), s3.expect("s3 is drawn"))
    };
    c.compose(
        &ComposeInput {
            t_ms: T0 + 200,
            ..input(&v, Some("s2"))
        },
        136,
        40,
    );
    let (mid, seen) = up_from_s2(&mut c, T0 + 1_400);
    let (settled, berth) = up_from_s2(&mut c, T0 + 8_000);
    assert!(seen.1 + 100 < berth.1, "{seen:?} on the way to {berth:?}");
    assert_eq!(
        mid.as_deref(),
        Some("s3"),
        "drawn up and to the right of s2"
    );
    assert_eq!(settled.as_deref(), Some("s1"), "s3 now lies far across");
}
