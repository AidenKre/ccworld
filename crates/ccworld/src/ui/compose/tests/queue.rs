//! A pier queue closing up on screen: who sails when one ship leaves, where they end up, and
//! the selection going with its ship.

use super::*;

/// Seven ships at the pier, `s1` to `s7`.
fn full_queue() -> Vec<Session> {
    (1..=7)
        .map(|i| session(&format!("s{i}"), &format!("n{i}"), blocked(10 + i)))
        .collect()
}

/// The queue once `s1` has gone back to work and `s4` has errored.
fn after() -> FleetView {
    let mut ships = full_queue();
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
fn a_closing_queue_sails_together_and_the_selection_goes_with_its_ship() {
    let before = view(full_queue());
    let mut c = warmed(&before);
    frame_at(&mut c, &before, T0);
    let (old, old_third) = (spot(&c, "s7"), spot(&c, "s3"));
    let v = after();
    // Seven ships to move at three routes a frame: all are under way by the third.
    for t_ms in [6_200, 6_400, 6_600] {
        frame_at(&mut c, &v, t_ms);
    }
    assert_eq!(c.harbour.motion.underway(), 7);
    let mid = frame_at(&mut c, &v, 7_600);
    let underway = spot(&c, "s7");
    assert_ne!(underway, old);

    let end = frame_at(&mut c, &v, 20_000);
    assert_eq!(c.harbour.motion.underway(), 0);
    assert_ne!(underway, spot(&c, "s7"));
    // Each ship behind the leaver, the errored one too, ends where the one ahead of it was.
    assert_eq!(spot(&c, "s4"), old_third);
    // Everyone lies where a harbour that met this fleet fresh would put them.
    let mut queue = full_queue();
    queue.remove(0);
    let shorter = view(queue);
    let mut settled = warmed(&shorter);
    frame_at(&mut settled, &shorter, 20_000);
    for id in ["s2", "s3", "s4", "s5", "s6", "s7"] {
        assert_eq!(spot(&c, id), spot(&settled, id), "{id}");
    }
    // The corners are round s7 under way and again where it comes to rest.
    assert_eq!((corners_at(&mid).len(), corners_at(&end).len()), (1, 1));
    assert_ne!(corners_at(&mid), corners_at(&end));
}
