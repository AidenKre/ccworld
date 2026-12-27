//! Tests that a sailing ship's label rides with the ship: from where it hung before the voyage
//! to where it hangs once moored, a tick at a time.

use super::sailing::{find_text, sailed, warm_harbour};
use super::*;
use crate::app::run::TICK_MS;

/// The most a label may move over the ship's own step, in cells across and down: what its
/// left edge is blended by in one tick, and the rounding of both to cells.
const SLIP: (i32, i32) = (2, 1);

/// One composed frame of a voyage, as the followed ship and its label show in it.
#[derive(Clone, Copy, Debug)]
struct Step {
    /// The cell the middle of the ship is in.
    ship: (i32, i32),
    /// The first cell of its label.
    label: (i32, i32),
    /// The way the ship faces.
    mirror: bool,
}

/// A fleet of `api`, `s2`, which is followed, and a ship that keeps the first place at sea, so
/// that `api` goes back to the second when it works again.
fn api(activity: Activity) -> FleetView {
    view(vec![
        session("s1", "web", Activity::Working),
        session("s2", "api", activity),
    ])
}

pub(super) fn done() -> Activity {
    Activity::Done {
        since_ms: NOW_MS - 1_000,
    }
}

fn step(f: &Frame, c: &Composer, id: &str, name: &str, mirror: bool) -> Option<Step> {
    let (_, x, y) = c.positions().iter().find(|p| p.0 == id)?;
    let (row, col) = find_text(f, name).unwrap_or_else(|| panic!("no label {name}"));
    let step = Step {
        ship: (x / 2, y / 4),
        label: (i32::from(col), i32::from(row)),
        mirror,
    };
    assert!(row >= 1 && row < f.rows() - 3, "{step:?} is in a bar");
    Some(step)
}

/// The frames of a composer that has seen `first`, then each of `then` for that many ticks:
/// the first frame is the one before anything changed.
fn voyage(first: &FleetView, then: &[(&FleetView, u64)]) -> Vec<Step> {
    let (mut c, mut h) = (warmed(first), warm_harbour(first));
    let mut t = T0;
    let mut steps = Vec::new();
    let ticks = std::iter::once((first, 1)).chain(then.iter().copied());
    for (v, n) in ticks {
        for _ in 0..n {
            let f = c.compose(
                &ComposeInput {
                    t_ms: t,
                    ..input(v, None)
                },
                136,
                40,
            );
            let (placed, _) = sailed(&mut h, v, t);
            let mirror = placed[1].draw.mirror;
            steps.extend(step(&f, &c, "s2", "api", mirror));
            t += TICK_MS;
        }
    }
    assert_eq!(c.harbour.motion.underway(), 0, "the voyage is over");
    steps
}

/// The label stays by the ship in every step, and never moves much further than it did.
fn assert_follows(steps: &[Step]) {
    for s in steps {
        let (across, down) = (s.label.0 - s.ship.0, s.label.1 - s.ship.1);
        assert!(across.abs() <= 12 && (0..=4).contains(&down), "{s:?}");
    }
    for pair in steps.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let slip_x = (b.label.0 - a.label.0) - (b.ship.0 - a.ship.0);
        let slip_y = (b.label.1 - a.label.1) - (b.ship.1 - a.ship.1);
        // While a ship comes in over the left edge, its label waits at the first column.
        let held = a.label.0 == 0 || b.label.0 == 0;
        assert!(
            (held || slip_x.abs() <= SLIP.0) && slip_y.abs() <= SLIP.1,
            "{a:?} then {b:?}"
        );
    }
}

/// Where the label of `api` hangs in a fleet `v` that was never seen to sail.
fn moored(v: &FleetView) -> (i32, i32) {
    let mut c = warmed(v);
    let f = c.compose(&input(v, None), 136, 40);
    step(&f, &c, "s2", "api", false).expect("api is in").label
}

/// The steps of `api` sailing from the berth of `from` to that of `to`, held to the rule, and
/// whether its hull turned on the way.
pub(super) fn sails(from: Activity, to: Activity) -> bool {
    let (from, to) = (api(from), api(to));
    let steps = voyage(&from, &[(&to, 40)]);
    assert_follows(&steps);
    let (first, last) = (steps[0], steps[steps.len() - 1]);
    assert_eq!(first.label, moored(&from), "before it sets off");
    assert_eq!(last.label, moored(&to), "once it is moored");
    assert!(
        (last.ship.0 - first.ship.0).abs() + (last.ship.1 - first.ship.1).abs() > 8,
        "it went somewhere: {first:?} {last:?}"
    );
    steps.iter().any(|s| s.mirror != first.mirror)
}

#[test]
fn a_label_rides_with_a_ship_sailing_from_a_dock_to_the_sea() {
    sails(blocked(40), Activity::Working);
    sails(done(), Activity::Working);
}

#[test]
fn a_label_rides_with_a_ship_sailing_from_dock_to_dock() {
    sails(blocked(40), done());
    sails(done(), blocked(40));
}

#[test]
fn a_label_rides_with_a_ship_sailing_from_one_place_at_sea_to_another() {
    // Blocked and at once working again: it turns back in open water for its place at sea.
    let (sea, pier) = (api(Activity::Working), api(blocked(40)));
    let steps = voyage(&sea, &[(&pier, 10), (&sea, 40)]);
    assert_follows(&steps);
    let (first, last) = (steps[0], steps[steps.len() - 1]);
    assert_eq!((first.label, last.label), (moored(&sea), moored(&sea)));
    let off = steps[10];
    let gone = (off.ship.0 - first.ship.0).abs() + (off.ship.1 - first.ship.1).abs();
    assert!(gone > 8, "{first:?} {off:?}");
}

#[test]
fn some_of_those_voyages_turn_the_hull_and_some_do_not() {
    let turned = [
        sails(Activity::Working, blocked(40)),
        sails(Activity::Working, done()),
        sails(blocked(40), done()),
        sails(done(), blocked(40)),
    ];
    assert!(
        turned.contains(&true) && turned.contains(&false),
        "{turned:?}"
    );
}

#[test]
fn a_label_does_not_jump_when_the_berth_changes_part_way() {
    let (sea, pier, calm) = (api(Activity::Working), api(blocked(40)), api(done()));
    for ticks in [4, 8, 14] {
        let steps = voyage(&sea, &[(&pier, ticks), (&calm, 40)]);
        assert_follows(&steps);
        assert_eq!(steps[steps.len() - 1].label, moored(&calm));
    }
}

#[test]
fn the_labels_of_the_first_sail_in_ride_with_their_ships() {
    let v = api(blocked(40));
    let mut c = Composer::new();
    let mut steps = Vec::new();
    for i in 0..40 {
        let t_ms = i * TICK_MS;
        let f = c.compose(
            &ComposeInput {
                t_ms,
                ..input(&v, None)
            },
            136,
            40,
        );
        steps.extend(step(&f, &c, "s2", "api", false));
    }
    assert_eq!(c.harbour.motion.underway(), 0);
    assert!(steps.len() > 8, "seen on the way in: {}", steps.len());
    assert_follows(&steps);
    assert_eq!(steps[steps.len() - 1].label, moored(&v));
}

#[test]
fn a_resize_part_way_hangs_the_label_at_the_berth() {
    let (sea, pier) = (api(Activity::Working), api(blocked(40)));
    let mut c = warmed(&sea);
    let at = |t_ms| ComposeInput {
        t_ms,
        ..input(&pier, None)
    };
    c.compose(&at(T0), 136, 40);
    c.compose(&at(T0 + 1_400), 136, 40);
    assert!(c.harbour.motion.underway() > 0);
    let f = c.compose(&at(T0 + 1_600), 160, 48);
    assert_eq!(c.harbour.motion.underway(), 0);
    let mut fresh = warmed(&pier);
    let want = fresh.compose(&at(T0 + 1_600), 160, 48);
    assert_eq!(find_text(&f, "api"), find_text(&want, "api"));
}
