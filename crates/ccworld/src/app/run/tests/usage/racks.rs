//! Tests that the fish racks follow the token history: nothing until it is read, then the
//! output of the hours up to the one the app's clock is in, moved on when that hour changes,
//! also while the picture is out of sight.

use super::super::*;
use super::{fixture, history, snapshot};
use crate::tokens::ingest::Progress;

/// An hour, in milliseconds.
const HOUR_MS: u64 = 3_600_000;

/// The racks' amounts with `n` tokens `ago` hours before the current one and nothing else.
fn only(ago: usize, n: u64) -> [u64; 16] {
    let mut catch = [0; 16];
    catch[15 - ago] = n;
    catch
}

#[test]
fn the_racks_show_the_history_once_it_is_read_and_move_on_with_the_hour() {
    let (r, mut app, send) = fixture("racks-hours");
    let (mut src, mut term) = (r.sources(), r.term());
    // The sessions' output lies in the hour before the one START is in; one of them has ended.
    let made = || history(&[("a", "api", 5_000), ("gone", "old", 700)]);
    let reading = Progress::Reading { done: 1, found: 2 };
    send.send(snapshot(made(), reading)).unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    assert_eq!(app.composer.catch(), [0; 16]);
    send.send(snapshot(made(), Progress::Ready)).unwrap();
    app.tick(&mut src, &mut term, START).unwrap();
    assert_eq!(app.composer.catch(), only(1, 5_700));

    // Out of sight while two hours pass.
    app.handle(&Input::FocusLost, &mut term, START);
    app.handle(&Input::Visibility { hidden: true }, &mut term, START);
    let shown = term.fake.frames.len();
    // A "hidden" answer holds for seconds only, so it is given again at the later time.
    app.handle(
        &Input::Visibility { hidden: true },
        &mut term,
        START + 2 * HOUR_MS,
    );
    app.tick(&mut src, &mut term, START + 2 * HOUR_MS).unwrap();
    assert_eq!(term.fake.frames.len(), shown, "paused");
    assert_eq!(app.composer.catch(), only(3, 5_700));

    app.handle(&Input::FocusGained, &mut term, START + 2 * HOUR_MS);
    app.tick(&mut src, &mut term, START + 2 * HOUR_MS).unwrap();
    assert_eq!(app.composer.catch(), only(3, 5_700));
}
