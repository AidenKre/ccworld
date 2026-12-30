//! Tests for the scrap of net: which ships trail one, and with which corks.

use super::*;
use crate::model::types::Clash;
use crate::world::scrap;

/// `v` with a clash told to each of `told`: the session, the other one and the tangle.
fn tangled(v: &FleetView, told: &[(&str, &str, u32)]) -> FleetView {
    let clash = |&(id, other, tangle): &(&str, &str, u32)| {
        let clash = Clash {
            other: other.to_owned(),
            file: "x".to_owned(),
            at_ms: 1,
            until_ms: 2,
            weak: tangle == 1,
            tangle,
        };
        (id.to_owned(), clash)
    };
    FleetView {
        clashes: told.iter().map(clash).collect(),
        ..v.clone()
    }
}

/// Two ships at sea, one at a wharf, two at the gray dock and one that works alone.
fn harboured() -> FleetView {
    view(vec![
        session("a", Activity::Working),
        session("b", Activity::Working),
        session("c", blocked(1)),
        session("d", Activity::Done { since_ms: 1 }),
        session("e", Activity::Anchored { since_ms: 1 }),
        session("alone", Activity::Working),
    ])
}

#[test]
fn every_ship_of_a_tangle_has_its_corks_wherever_it_lies_and_no_other_ship_has_any() {
    let calm = harboured();
    // The strong clash and the weak one, and a third session told of the first pair.
    let v = tangled(
        &calm,
        &[
            ("a", "d", 0),
            ("d", "a", 0),
            ("e", "a", 0),
            ("b", "c", 1),
            ("c", "b", 1),
        ],
    );
    let mut harbour = Harbour::default();
    ship_draws(&calm, &mut harbour, 0);
    let before = ship_draws(&calm, &mut harbour, SETTLED).placed;
    assert!(before.iter().all(|p| p.draw.fx.corks.is_none()));
    let mut placed = ship_draws(&v, &mut harbour, SETTLED).placed;
    let corks: Vec<Option<Rgb>> = placed.iter().map(|p| p.draw.fx.corks).collect();
    let (first, second) = (Some(scrap::corks(0)), Some(scrap::corks(1)));
    assert_eq!(corks, [first, second, second, first, first, None]);
    // Nothing else about a ship changes.
    for p in &mut placed {
        p.draw.fx.corks = None;
    }
    assert_eq!(placed, before);
    assert_eq!(ship_draws(&calm, &mut harbour, SETTLED).placed, before);
}

#[test]
fn a_ship_under_way_trails_its_net_and_one_whose_session_ended_does_not() {
    let moored = view(vec![session("a", Activity::Done { since_ms: 1 })]);
    let v = tangled(
        &view(vec![session("a", Activity::Working)]),
        &[("a", "b", 2)],
    );
    let mut harbour = Harbour::default();
    ship_draws(&moored, &mut harbour, 0);
    ship_draws(&moored, &mut harbour, SETTLED);
    ship_draws(&v, &mut harbour, SETTLED + 200);
    let sailing = &ship_draws(&v, &mut harbour, SETTLED + 1_000).placed[0]
        .draw
        .fx;
    assert!(sailing.underway);
    assert_eq!(sailing.corks, Some(scrap::corks(2)));
    let ghosts = ship_draws(&view(Vec::new()), &mut harbour, SETTLED + 1_200).ghosts;
    assert_eq!((ghosts.len(), ghosts[0].fx.corks), (1, None));
}
