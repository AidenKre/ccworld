//! The porthole and a terminal that is not reading: nothing of a session's screen is asked
//! for while none of it could be drawn.

use super::*;

/// A [`sailing`] rig with the porthole open on its session and the first read answered.
fn looking(name: &str) -> (Rig, App, Sources, Stall) {
    let (r, mut app, src, mut term, _counters) = sailing(name);
    term.term.fake.screens = true;
    app.handle(&Input::Key(Key::Char('p')), &mut term, START);
    assert!(app.porthole_open());
    let result = Ok(ccworld_term::pane::parse_screen("Run it?\r\n", 1));
    app.handle(
        &Input::Screen {
            pid: 64 - 1,
            result,
        },
        &mut term,
        START,
    );
    (r, app, src, term)
}

#[test]
fn no_screen_is_read_while_the_terminal_does_not_read() {
    let (_r, mut app, mut src, mut term) = looking("run-stall-porthole");
    term.unread = 100..3_000;
    for k in 1..15 {
        tick(&mut app, &mut src, &mut term, k * 200);
    }
    assert_eq!(term.term.fake.screen_asks, [63]);
    tick(&mut app, &mut src, &mut term, 3_000);
    assert_eq!(term.term.fake.screen_asks, [63, 63]);
}
