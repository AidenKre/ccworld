//! Tests for a window resized under a fleet: the dories and the spotlight follow the snapped
//! ships, and the walk keys see the working ships where the bigger window draws them.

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
fn the_walk_sees_the_working_ships_where_a_spread_window_draws_them() {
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
    let spots: Vec<(i32, i32)> = c.positions().iter().map(|p| (p.1, p.2)).collect();
    let name = |id: &str| c.positions().iter().position(|p| p.0 == id).expect(id);
    // w5 and w6 hold the north row of the fishing grounds, w1 and w3 the row below it; a big
    // window draws both rows higher than the rows of the island they share a number with.
    let (north, below) = (name("w5"), name("w1"));
    assert!(spots[north].1 < row(0) - 20, "{:?}", spots[north]);
    assert!(spots[below].1 < row(1) - 20, "{:?}", spots[below]);
    assert_eq!(spots[name("w6")].1, spots[north].1);
    assert_eq!(
        nearest(north, Dir::Up, &spots),
        Some(name("w4")),
        "nothing is drawn above: round to the south ship of its column"
    );
    assert_eq!(nearest(north, Dir::Down, &spots), Some(below));
    // w5 and w6 lie at the east and west edges, and b1 lies between them, lower down but
    // nearer either way than across the whole sea.
    let pier = name("b1");
    assert_eq!(nearest(north, Dir::Left, &spots), Some(pier));
    assert_eq!(nearest(name("w6"), Dir::Right, &spots), Some(pier));
}
