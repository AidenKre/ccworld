//! Tests for ships under way in the composed frame: a sailing ship takes its label and
//! position along, and a ghost is drawn with no label, corners or position.

use super::*;

/// The ships of `v` placed at `t_ms` and moved along their voyages, then the ghosts, as the
/// composer draws them.
fn sailed(h: &mut Harbour, v: &FleetView, t_ms: u64) -> (Vec<Placed>, Vec<ShipDraw>) {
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
fn warm_harbour(v: &FleetView) -> Harbour {
    let mut h = Harbour::default();
    for t in WARM_UP.into_iter().chain([T0]) {
        sailed(&mut h, v, t);
    }
    h
}

#[test]
fn a_sailing_ship_carries_its_label_position_and_spotlight_along() {
    let calm = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "web", Activity::Working),
    ]);
    let v = two();
    let (mut c, mut h) = (warmed(&calm), warm_harbour(&calm));
    let at = |v, t_ms| ComposeInput {
        t_ms,
        ..input(v, None)
    };
    c.compose(&at(&calm, T0), 136, 40, NONE);
    let start = c.positions()[0].clone();
    c.compose(&at(&v, T0 + 200), 136, 40, NONE);
    sailed(&mut h, &v, T0 + 200);
    let f = c.compose(&at(&v, T0 + 1_400), 136, 40, NONE);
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
        })
        .1;
    assert_eq!((mid.1, mid.2), drawn[0].spot);
    assert_eq!(
        c.positions()[1],
        ("s2".into(), drawn[1].spot.0, drawn[1].spot.1)
    );
    assert_ne!((mid.1, mid.2), (start.1, start.2));
    let (col, row) = label_cells(&v, &placed, &drawn, 1)[0];
    let label = plain(&ship_label(&v.ships[0], NOW_MS, &utc));
    let got: String = text(&f, row).chars().skip(usize::from(col)).collect();
    assert!(got.starts_with(&label), "{got:?} at {col},{row}");
    assert!(shows_scene(&f, &sprites, T0 + 1_400, Some(0)));
    c.compose(&at(&v, T0 + 8_000), 136, 40, NONE);
    let (berthed, _) = sailed(&mut h, &v, T0 + 8_000);
    let berth: Vec<_> = berthed.iter().map(|p| p.draw.clone()).collect();
    assert!(!shows_scene(&f, &berth, T0 + 1_400, Some(0)));
    let end = c.positions()[0].clone();
    assert_ne!((end.1, end.2), (mid.1, mid.2));
    assert_eq!(c.harbour.motion.underway(), 0);
}

/// Whether frame `f` shows a selection corner anywhere.
fn has_corner(f: &Frame) -> bool {
    (0..f.rows()).any(|row| text(f, row).contains('\u{250c}'))
}

#[test]
fn a_gone_session_sails_off_drawn_but_without_a_label_corners_or_a_position() {
    let v = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "web", Activity::Working),
    ]);
    let (mut c, mut h) = (warmed(&v), warm_harbour(&v));
    let before = c.compose(&input(&v, Some("s1")), 136, 40, NONE);
    assert!(has_corner(&before) && text(&before, 37).contains("api"));
    let left = view(vec![session("s2", "web", Activity::Working)]);
    let at = |t_ms| ComposeInput {
        t_ms,
        ..input(&left, Some("s1"))
    };
    let f = c.compose(&at(T0 + 200), 136, 40, NONE);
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
    assert!(!has_corner(&f));
    let later = c.compose(&at(T0 + 6_000), 136, 40, NONE);
    let (_, sprites) = sailed(&mut h, &left, T0 + 6_000);
    assert_eq!((sprites.len(), c.harbour.motion.ghosts()), (1, 0));
    assert!(shows_scene(&later, &sprites, T0 + 6_000, None));
}

#[test]
fn a_ship_still_off_the_picture_has_no_label_or_corners_yet() {
    let v = view(vec![
        session("s1", "api", Activity::Working),
        session("s2", "web", Activity::Working),
    ]);
    let first = Composer::new().compose(&input(&v, Some("s1")), 136, 40, NONE);
    for row in 1..36 {
        let t = text(&first, row);
        assert!(!t.contains("api") && !t.contains("web"), "row {row}: {t}");
    }
    assert!(!has_corner(&first));
    let settled = draw(&v, Some("s1"), (136, 40), NONE);
    let labels: String = (1..36).map(|row| text(&settled, row)).collect();
    assert!(labels.contains("api") && labels.contains("web"), "{labels}");
    assert!(has_corner(&settled));
}
