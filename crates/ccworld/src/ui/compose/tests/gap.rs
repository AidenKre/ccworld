//! A gap at the pier closing on screen: who sails when one ship leaves, where it ends up, and
//! the selection going with its ship.

use super::*;

/// Seven ships at the pier, `s1` to `s7`, numbered in that order.
fn seven_blocked() -> Vec<Session> {
    (1..=7)
        .map(|i| session(&format!("s{i}"), &format!("n{i}"), blocked(10 + i)))
        .collect()
}

/// The pier once `s1` has gone back to work and `s4` has errored.
fn after() -> FleetView {
    let mut ships = seven_blocked();
    ships[0].activity = Activity::Working;
    ships[3].activity = Activity::Error {
        message: "failed".into(),
        since_ms: NOW_MS - 1_000,
    };
    view(ships)
}

fn frame_at(c: &mut Composer, v: &FleetView, t_ms: u64) -> Frame {
    let input = ComposeInput {
        t_ms,
        ..input(v, Some("s7"))
    };
    c.compose(&input, 136, 40, NONE)
}

fn spot(c: &Composer, id: &str) -> (i32, i32) {
    let p = c.positions().iter().find(|p| p.0 == id).expect("placed");
    (p.1, p.2)
}

/// The cells holding a selection corner's top left.
fn corners_at(f: &Frame) -> Vec<(u16, u16)> {
    (0..40)
        .flat_map(|row| (0..136).map(move |col| (col, row)))
        .filter(|&(col, row)| matches!(f.get(col, row), Some(Cell::Glyph { ch: '┌', .. })))
        .collect()
}

#[test]
fn only_the_last_ship_sails_into_the_gap_and_the_selection_goes_with_it() {
    let before = view(seven_blocked());
    let mut c = warmed(&before);
    frame_at(&mut c, &before, T0);
    let ids = ["s1", "s2", "s3", "s4", "s5", "s6", "s7"];
    let old = ids.map(|id| spot(&c, id));
    let v = after();
    for t_ms in [6_200, 6_400, 6_600] {
        frame_at(&mut c, &v, t_ms);
    }
    // The one gone to sea and the one taking its berth.
    assert_eq!(c.harbour.motion.underway(), 2);
    let mid = frame_at(&mut c, &v, 7_600);
    let underway = spot(&c, "s7");
    assert_ne!(underway, old[6]);

    let end = frame_at(&mut c, &v, 20_000);
    assert_eq!(c.harbour.motion.underway(), 0);
    assert_ne!(underway, spot(&c, "s7"));
    assert_eq!(spot(&c, "s7"), old[0]);
    // Every other stopped ship, the errored one too, has not moved.
    for (id, was) in ids.iter().zip(old).take(6).skip(1) {
        assert_eq!(spot(&c, id), was, "{id}");
    }
    assert_ne!(spot(&c, "s1"), old[0]);
    // The corners are round s7 under way and again where it comes to rest.
    assert_eq!((corners_at(&mid).len(), corners_at(&end).len()), (1, 1));
    assert_ne!(corners_at(&mid), corners_at(&end));
}
