//! Tests for a window resized under a fleet: the dories and the spotlight follow the snapped
//! ships, and the walk keys still see the working ships of a row as one line.

use super::sailing::{sailed, warm_harbour};
use super::*;
use crate::ui::select::Dir;
use crate::ui::select::nearest;
use crate::world::dory::DoryPhase;
use crate::world::geo::View;
use crate::world::layout::ROWS;

/// A fleet of seven working ships, the first with two subagents, and one blocked at the pier.
fn crowd() -> FleetView {
    let mut ships: Vec<Session> = (1..=7)
        .map(|i| session(&format!("w{i}"), &format!("work{i}"), Activity::Working))
        .collect();
    ships[0].subagents = 2;
    ships.push(session("b1", "block", blocked(40)));
    view(ships)
}

#[test]
fn dories_keep_their_crew_and_ride_with_the_snapped_ship_after_a_resize() {
    let v = crowd();
    let mut h = warm_harbour(&v);
    let out = |h: &mut Harbour, t| {
        let (placed, _) = sailed(h, &v, t);
        let crew = with_crews(&mut h.crews, &placed, Vec::new(), t)[0].fx.crew;
        (placed[0].draw.clone(), crew)
    };
    let mut t = T0;
    let mut before = out(&mut h, t);
    while before
        .1
        .phases
        .iter()
        .filter(|p| **p == DoryPhase::Out)
        .count()
        < 2
    {
        t += 200;
        before = out(&mut h, t);
        assert!(t < T0 + 10_000, "the dories never went out");
    }
    h.resize(&View::sized(204, 60));
    let after = out(&mut h, t + 200);
    assert_eq!(after.1, before.1, "the crew is not reset by the resize");
    assert_ne!(
        (after.0.x, after.0.y),
        (before.0.x, before.0.y),
        "the ship moved at once"
    );
    assert_eq!(
        h.motion.underway(),
        0,
        "and did not sail, so its dories stay out"
    );
}

#[test]
fn the_spotlight_rests_on_the_blocked_ship_in_the_frame_after_a_resize() {
    let v = crowd();
    let mut c = warmed(&v);
    c.compose(&input(&v, None), 136, 40);
    let mut at = |t_ms, size: (u16, u16)| {
        c.compose(
            &ComposeInput {
                t_ms,
                ..input(&v, None)
            },
            size.0,
            size.1,
        );
        let ship = c.positions().iter().find(|p| p.0 == "b1").cloned();
        let beam = c.scene.as_ref().and_then(|(_, s)| s.beam_end());
        (ship, beam)
    };
    let (ship, beam) = at(T0 + 200, (204, 60));
    let (ship, beam) = (ship.expect("b1 is drawn"), beam.expect("the beam is lit"));
    let off = ((beam.0 - ship.1).abs(), (beam.1 - ship.2).abs());
    assert!(
        off.0 <= 30 && off.1 <= 30,
        "beam {beam:?} against ship {ship:?}"
    );
}

#[test]
fn the_walk_sees_the_north_working_ships_as_one_row_in_a_spread_window() {
    let v = crowd();
    let mut c = warmed(&v);
    c.compose(&input(&v, None), 136, 40);
    c.compose(
        &ComposeInput {
            t_ms: T0 + 200,
            ..input(&v, None)
        },
        272,
        80,
    );
    let pic = View::sized(272, 80);
    let row = |i: usize| pic.to_screen(0, fx(ROWS[i])).1;
    let cells: Vec<(i32, i32)> = c.berths().iter().map(|b| (b.1, b.2)).collect();
    let name = |id: &str| c.berths().iter().position(|b| b.0 == id).expect(id);
    // w5 and w6 hold the north row of the fishing grounds, w1 and w3 the row below it.
    let (north, below) = (name("w5"), name("w3"));
    assert_eq!(cells[north].1, row(0));
    assert_eq!(cells[name("w6")].1, row(0));
    assert_eq!(cells[below].1, row(1));
    let next = nearest(north, Dir::Down, &cells).expect("a row below");
    assert_eq!(
        cells[next].1,
        row(1),
        "Down from the north row goes to the next row"
    );
    let side = nearest(north, Dir::Right, &cells).expect("the other north ship");
    assert_eq!(cells[side].1, row(0), "Right stays in the row");
    // w5 lies at the east edge, so Left goes across the sea to w6 at the west edge.
    assert_eq!(nearest(north, Dir::Left, &cells), Some(name("w6")));
    assert!(
        cells[name("w6")].0 < cells[north].0,
        "w6 is seen left of w5"
    );
}
