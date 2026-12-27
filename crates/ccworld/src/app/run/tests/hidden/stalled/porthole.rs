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

/// A [`looking`] rig typing into the session, ticked through a terminal unread until `until`.
fn typed_through(name: &str, until: u64) -> (App, Stall) {
    let (_r, mut app, mut src, mut term) = looking(name);
    app.handle(&Input::Key(Key::Char('i')), &mut term, START);
    assert!(app.porthole_typing());
    term.unread = 100..until;
    for k in 1..=until / 200 + 1 {
        tick(&mut app, &mut src, &mut term, k * 200);
    }
    (app, term)
}

#[test]
fn a_terminal_unread_for_long_ends_typing() {
    let (app, term) = typed_through("run-stall-typing", 3_000);
    assert!(!app.porthole_typing() && !term.term.fake.typing);
}

#[test]
fn a_hitch_of_under_a_second_leaves_typing_on() {
    let (app, term) = typed_through("run-hitch-typing", 700);
    assert!(app.porthole_typing() && term.term.fake.typing);
}
