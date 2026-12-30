//! The porthole in the running loop: when the screen is asked for, what the frame shows of
//! the answers, and how soon what was typed is on screen.

use ccworld_term::pane::parse_screen;

use super::*;

/// A screen of the window of "a" (pid 11) or "b" (pid 12).
fn screen(pid: u32, text: &str) -> Input {
    let result = Ok(parse_screen(text, 1));
    Input::Screen { pid, result }
}

/// [`played`] on a terminal that reaches screens, with `b`, which wants a permission,
/// selected.
fn looked(name: &str, keys: &[(u64, Input)], ticks: u64) -> Timed {
    let r = rig(name);
    r.session(11, "a");
    r.session(12, "b");
    r.ev("b", START - 5_000, "PermissionRequest");
    let (mut app, mut src) = (r.app(), r.sources());
    let mut term = Timed::new(&r, keys);
    term.term.fake.screens = true;
    let now = Rc::clone(&r.now);
    run(
        &mut app,
        &mut src,
        &mut term,
        &move || now.get(),
        Some(ticks),
    )
    .unwrap();
    term
}

fn text_of(frame: &Frame) -> String {
    (0..frame.rows())
        .flat_map(|row| (0..frame.cols()).map(move |col| (col, row)))
        .filter_map(|(col, row)| match frame.get(col, row) {
            Some(ccworld_term::Cell::Glyph { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect()
}

#[test]
fn the_hint_names_the_porthole_only_where_one_can_be_opened() {
    let with = looked("porthole-hint", &[], 1);
    let shown = text_of(&with.term.fake.frames[0]);
    assert!(shown.contains("Enter go · p porthole · r rename"));
    let without = played("porthole-nohint", &[], 1);
    assert!(!text_of(&without.term.fake.frames[0]).contains("porthole"));
}

#[test]
fn a_typed_keys_effect_is_on_screen_before_the_next_tick() {
    let keys = [
        (210, key(Key::Char('p'))),
        (300, screen(12, "Run it?\r\n")),
        (610, key(Key::Char('i'))),
        (810, key(Key::Char('y'))),
        (900, screen(12, "Run it? y\r\n")),
    ];
    let term = looked("porthole-echo", &keys, 6);
    assert_eq!(term.term.fake.screen_asks.first(), Some(&12));
    assert_eq!(term.term.fake.typed, [(12, 1, Typed::Key(Key::Char('y')))]);
    assert!(term.shown_at().contains(&900), "{:?}", term.shown_at());
    // Looking alone too, a changed screen does not wait for the tick.
    assert!(term.shown_at().contains(&300), "{:?}", term.shown_at());
    let echo = text_of(term.frame_at(900));
    assert!(
        echo.contains("Run it? y") && echo.contains("TYPING INTO"),
        "{echo}"
    );
}

#[test]
fn a_closed_porthole_asks_for_no_screen() {
    let term = looked("porthole-closed", &[], 8);
    assert_eq!(term.term.fake.screen_asks, Vec::<u32>::new());
}

#[test]
fn a_changing_screen_is_read_oftener_than_the_ticks() {
    let mut keys = vec![(10, key(Key::Char('p')))];
    // A different screen every 100 ms: each is asked for again 80 ms after the one before.
    keys.extend((0..39).map(|n| (50 + n * 100, screen(12, &format!("{n}\r\n")))));
    let term = looked("porthole-rate", &keys, 20);
    // 4 s of ticks: at one read a tick there would be 20.
    let asks = term.term.fake.screen_asks.len();
    assert!((36..=41).contains(&asks), "{asks}");
}

#[test]
fn a_key_for_the_session_holds_back_no_frame_of_what_it_did() {
    let keys = [
        (210, key(Key::Char('p'))),
        (300, screen(12, "Run it?\r\n")),
        (610, key(Key::Char('i'))),
        (810, key(Key::Char('y'))),
        (830, screen(12, "Run it? y\r\n")),
    ];
    let term = looked("porthole-typed", &keys, 6);
    let shown = term.shown_at();
    // Nothing of ccworld's own changed with the key, and the answer 20 ms on is drawn at once.
    assert!(!shown.contains(&810), "{shown:?}");
    assert!(shown.contains(&830), "{shown:?}");
}
