//! Stories for ambient motion (R39) on the app's own clock: what a frame writes when little or
//! nothing moved, and the snow held between its steps. It must not know how the world is built.

use ccworld::app::run::TICK_MS;
use ccworld::world::canvas::Canvas;
use ccworld::world::geo::View;
use ccworld::world::weather::paint_snowfall;

use super::world::{World, start};

/// The bytes that clear the whole screen before a full repaint.
const CLEAR: &[u8] = b"\x1b[2J";

fn has(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w == needle)
}

/// R39: a tick at the very instant of the last one writes nothing: no motion, no bytes.
#[test]
fn a_second_tick_at_the_same_instant_writes_nothing() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(3_000);
    let before = w.term.writes.len();
    w.tick_at(w.now.get());
    w.tick_at(w.now.get());
    assert_eq!(
        w.term.writes.len(),
        before,
        "a frame with nothing new was written"
    );
}

/// R39: over a minute of ambient frames only changed cells are written: after the first frame
/// no tick clears the screen to paint it whole, yet something (the ships bobbing, the snow, the
/// sea) is written at least once a second. The sea and aurora alone step every 4 s today, not
/// the 1 Hz the spec says; this test does not pin that.
#[test]
fn ambient_frames_write_only_what_changed() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    // The first write is the terminal's own `ENTER`; the second is the first frame, whole.
    assert!(has(&w.term.writes[1], CLEAR));
    w.advance(2_000);
    let from = w.term.writes.len();
    w.advance(60_000);
    let frames = &w.term.writes[from..];
    assert!(
        frames.len() >= 60_000 / 1_000,
        "the picture moves at least once a second: {} writes",
        frames.len()
    );
    assert!(
        frames.len() <= (60_000 / TICK_MS) as usize,
        "{}",
        frames.len()
    );
    for (i, bytes) in frames.iter().enumerate() {
        assert!(!has(bytes, CLEAR), "frame {i} cleared the screen");
    }
}

/// Pixels that differ between the snow at times `a` and `b` (seconds in 1/256) at `k`.
fn snow_moved(k: i32, a: i32, b: i32) -> usize {
    let view = View::new(k);
    let paint = |t| {
        let mut c = Canvas::new(view.w, view.h);
        paint_snowfall(&mut c, &view, t);
        c.pixels().to_vec()
    };
    paint(a)
        .iter()
        .zip(&paint(b))
        .filter(|(x, y)| x != y)
        .count()
}

/// R39: the snow holds still between its steps, at both picture sizes, so frames inside a step
/// write no snow; and it does move from one second to the next.
#[test]
fn the_snow_holds_inside_a_step_and_moves_across_seconds() {
    for k in [1, 2] {
        // Time is seconds in 1/256: 102 is 398 ms, under even the 2.5 Hz step.
        assert_eq!(snow_moved(k, 0, 102), 0, "k {k}");
        assert_eq!(snow_moved(k, 256 * 10, 256 * 10 + 102), 0, "k {k}");
        assert!(
            snow_moved(k, 0, 256) > 0,
            "k {k}: no snow moved in a second"
        );
    }
}
