//! The porthole as the app holds it: what opens and closes it, when the screen is asked for,
//! and above all which keys reach a session and what ends that.

use ccworld_term::pane::parse_screen;
use ccworld_term::{Cell, Frame, Rgb, ScreenText, Style, Typed};

use super::*;
use crate::app::state::trace::Mode;
use crate::debug::Level;
use crate::debug::capture::capture_own;

mod keeper;
mod mouse;
mod scrolling;

/// "c", blocked on a permission.
const PID: u32 = 13;

fn reaching() -> FakeTerminal {
    FakeTerminal {
        screens: true,
        ..term()
    }
}

/// An app with the porthole open on "c" and nothing answered yet.
fn opened() -> (App, FakeTerminal, TempDir) {
    let dir = TempDir::new("porthole-app");
    let mut app = app(&dir.path().join("names.json"));
    select(&mut app, "c");
    let mut term = reaching();
    press(&mut app, &mut term, &[Key::Char('p')]);
    (app, term, dir)
}

fn screen_of(text: &str, window: u64) -> ScreenText {
    parse_screen(text, window)
}

fn answer(app: &mut App, term: &mut FakeTerminal, result: Result<ScreenText, &'static str>) {
    app.handle(&Input::Screen { pid: PID, result }, term, NOW);
}

/// An app typing into window 7 of "c".
fn typing() -> (App, FakeTerminal, TempDir) {
    let (mut app, mut term, dir) = opened();
    answer(&mut app, &mut term, Ok(screen_of("Run it? [y/n]\r\n", 7)));
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert!(app.porthole_typing() && term.typing);
    (app, term, dir)
}

fn drawn(app: &mut App) -> String {
    let style = Style {
        fg: Rgb::new(0, 0, 0),
        bg: Rgb::new(0, 0, 0),
        bold: false,
    };
    let mut frame = Frame::new(136, 40, Cell::Glyph { ch: ' ', style });
    let view = app.fleet.view(NOW);
    app.draw_porthole(&mut frame, &view, NOW).unwrap();
    (0..40)
        .flat_map(|row| (0..136).map(move |col| (col, row)))
        .filter_map(|(col, row)| match frame.get(col, row) {
            Some(Cell::Glyph { ch, .. }) => Some(ch),
            _ => None,
        })
        .collect()
}

fn sends(term: &FakeTerminal) -> usize {
    term.typed.len()
}

/// Typing has ended for `why`: nothing is the session's any more, and every key but Esc is
/// swallowed until Esc.
fn assert_stopped(app: &mut App, term: &mut FakeTerminal, why: &str) {
    assert!(!app.porthole_typing() && !term.typing);
    assert!(
        drawn(app).contains(&format!("typing stopped: {why}")),
        "{}",
        drawn(app)
    );
    let sent = term.typed.len();
    let rest = [
        Key::Char('i'),
        Key::Char('q'),
        Key::CtrlC,
        Key::Enter,
        Key::Char('p'),
    ];
    press(app, term, &rest);
    assert_eq!(term.typed.len(), sent);
    assert!(app.porthole_open() && !app.porthole_typing() && !app.quit_requested());
    assert_eq!(term.switches, [0_u32; 0]);
    press(app, term, &[Key::Esc]);
    assert!(app.porthole_open());
    assert!(!drawn(app).contains("typing stopped"));
}

#[test]
fn p_opens_on_the_selected_ship_and_p_esc_or_q_closes() {
    for close in [Key::Char('p'), Key::Esc, Key::Char('q')] {
        let (mut app, mut term, _dir) = opened();
        assert!(app.porthole_open());
        assert_eq!(term.screen_asks, [PID]);
        assert!(drawn(&mut app).contains("reading the window"));
        press(&mut app, &mut term, &[close]);
        assert!(!app.porthole_open() && !app.quit_requested(), "{close:?}");
        assert_eq!(term.screen_closes, 1);
    }
}

#[test]
fn a_closed_porthole_asks_for_nothing() {
    let dir = TempDir::new("porthole-closed");
    let mut app = app(&dir.path().join("names.json"));
    let mut term = reaching();
    app.poll_porthole(&mut term, NOW);
    app.poll_porthole(&mut term, NOW + 10_000);
    assert_eq!(term.screen_asks, Vec::<u32>::new());
    assert!(!app.porthole_open());
}

#[test]
fn a_terminal_that_cannot_reach_another_window_says_so() {
    let dir = TempDir::new("porthole-cannot");
    let mut app = app(&dir.path().join("names.json"));
    select(&mut app, "c");
    let mut term = term();
    press(&mut app, &mut term, &[Key::Char('p'), Key::Char('i')]);
    assert!(drawn(&mut app).contains("this terminal cannot show a session's screen"));
    app.poll_porthole(&mut term, NOW + 5_000);
    assert_eq!(term.screen_asks, [0_u32; 0]);
    assert!(!app.porthole_typing());
}

#[test]
fn the_screen_is_asked_again_when_due_less_often_while_it_stays_the_same() {
    let (mut app, mut term, _dir) = opened();
    let mut now = NOW;
    let mut asked_at = Vec::new();
    for _ in 0..30 {
        now += 200;
        let asks = term.screen_asks.len();
        app.poll_porthole(&mut term, now);
        if term.screen_asks.len() > asks {
            asked_at.push(now - NOW);
            let result = Ok(screen_of("same\r\n", 1));
            app.handle(&Input::Screen { pid: PID, result }, &mut term, now);
        }
    }
    // The first answer is still awaited for 3 s; then 80, 160, 320, 640 and 1000 ms apart, each
    // at the first of these 200 ms ticks that is within 50 ms of due.
    assert_eq!(asked_at, [3000, 3200, 3400, 3800, 4400, 5400]);
}

#[test]
fn nothing_is_asked_while_nobody_can_see_the_box() {
    let (mut app, mut term, _dir) = opened();
    answer(&mut app, &mut term, Ok(screen_of("x\r\n", 1)));
    app.handle(&Input::FocusLost, &mut term, NOW);
    app.sight.check(NOW);
    app.handle(&Input::Visibility { hidden: true }, &mut term, NOW);
    app.poll_porthole(&mut term, NOW + 4_000);
    assert_eq!(term.screen_asks, [PID]);
    // Nor in a window too small for the picture.
    app.handle(&Input::FocusGained, &mut term, NOW);
    term.size = (100, 30);
    app.poll_porthole(&mut term, NOW + 4_000);
    assert_eq!(term.screen_asks, [PID]);
    term.size = (136, 40);
    app.poll_porthole(&mut term, NOW + 4_200);
    assert_eq!(term.screen_asks, [PID, PID]);
}

#[test]
fn typing_starts_only_over_a_screen_of_the_session() {
    let (mut app, mut term, _dir) = opened();
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert!(!app.porthole_typing() && !term.typing, "nothing read yet");
    answer(
        &mut app,
        &mut term,
        Err("cannot find this session's window"),
    );
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert!(!app.porthole_typing() && !term.typing);
    assert!(drawn(&mut app).contains("cannot find this session's window"));
    // An answer about another session is not this one's screen.
    let result = Ok(screen_of("theirs\r\n", 2));
    app.handle(&Input::Screen { pid: 11, result }, &mut term, NOW);
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert!(!app.porthole_typing());
    assert!(!drawn(&mut app).contains("theirs"));
}

#[test]
fn every_key_and_paste_goes_to_the_window_shown_and_ctrl_bracket_ends_it() {
    let (mut app, mut term, _dir) = typing();
    let keys = [
        Key::Char('q'),
        Key::Char('o'),
        Key::CtrlC,
        Key::Esc,
        Key::Enter,
        Key::Tab,
        Key::BackTab,
        Key::Up,
        Key::Ctrl('j'),
    ];
    press(&mut app, &mut term, &keys);
    let paste = Typed::Paste("one\ntwo".to_owned());
    app.handle(&Input::WholePaste(Some(paste.clone())), &mut term, NOW);
    let mut want: Vec<(u32, u64, Typed)> = keys.iter().map(|k| (PID, 7, Typed::Key(*k))).collect();
    want.push((PID, 7, paste.clone()));
    assert_eq!(term.typed, want);
    assert!(app.porthole_typing() && !app.quit_requested() && term.switches.is_empty());
    assert!(drawn(&mut app).contains("TYPING INTO"));

    press(&mut app, &mut term, &[Key::Ctrl(']')]);
    assert!(app.porthole_open() && !app.porthole_typing() && !term.typing);
    // What follows, and a paste that was still arriving, reach nobody.
    press(&mut app, &mut term, &[Key::Char('y'), Key::Enter]);
    app.handle(&Input::WholePaste(Some(paste)), &mut term, NOW);
    app.handle(&Input::Paste("y".to_owned()), &mut term, NOW);
    assert_eq!(term.typed.len(), want.len());
}

#[test]
fn a_window_that_goes_ends_typing_and_shows_none_of_the_old_screen() {
    let (mut app, mut term, _dir) = typing();
    answer(&mut app, &mut term, Err("the window is gone"));
    assert!(!drawn(&mut app).contains("Run it?"));
    assert_stopped(&mut app, &mut term, "the window is gone");
}

#[test]
fn another_window_than_the_one_typed_into_ends_typing() {
    let (mut app, mut term, _dir) = typing();
    answer(&mut app, &mut term, Ok(screen_of("elsewhere\r\n", 8)));
    assert_stopped(&mut app, &mut term, "the session's window changed");
}

#[test]
fn a_send_that_failed_ends_typing_and_the_screen_must_be_read_again() {
    let (mut app, mut term, _dir) = typing();
    let why = "no answer came";
    app.handle(&Input::SendFailed { pid: 11, why }, &mut term, NOW);
    assert!(app.porthole_typing(), "another session's");
    app.handle(&Input::SendFailed { pid: PID, why }, &mut term, NOW);
    assert_stopped(&mut app, &mut term, why);
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert!(!app.porthole_typing(), "no screen to type at");
    answer(&mut app, &mut term, Ok(screen_of("back\r\n", 9)));
    press(&mut app, &mut term, &[Key::Char('i'), Key::Char('a')]);
    assert_eq!(
        term.typed.last(),
        Some(&(PID, 9, Typed::Key(Key::Char('a'))))
    );
}

#[test]
fn a_paste_that_cannot_be_sent_whole_ends_typing() {
    let (mut app, mut term, _dir) = typing();
    app.handle(&Input::WholePaste(None), &mut term, NOW);
    assert_eq!(sends(&term), 0);
    assert_stopped(&mut app, &mut term, "that paste is too long to send");
}

#[test]
fn a_window_too_small_ends_typing_before_another_key_is_sent() {
    let (mut app, mut term, _dir) = typing();
    term.size = (100, 30);
    app.handle(
        &Input::Resize {
            cols: 100,
            rows: 30,
        },
        &mut term,
        NOW,
    );
    assert!(!app.porthole_typing() && !term.typing);
    term.size = (136, 40);
    assert_stopped(&mut app, &mut term, "the window got too small");

    // The size may be known before the resize is read: the key is swallowed all the same.
    let (mut app, mut term, _dir) = typing();
    term.size = (100, 30);
    press(&mut app, &mut term, &[Key::Char('q')]);
    assert_eq!(sends(&term), 0);
    assert!(!term.typing && !app.quit_requested());

    let (mut app, mut term, _dir) = typing();
    term.size = (100, 30);
    app.handle(
        &Input::WholePaste(Some(Typed::Paste("x".into()))),
        &mut term,
        NOW,
    );
    assert_eq!(sends(&term), 0);
    assert!(!app.porthole_typing());

    let (mut app, mut term, _dir) = typing();
    term.size = (100, 30);
    app.poll_porthole(&mut term, NOW);
    assert!(!app.porthole_typing() && !term.typing);
}

#[test]
fn a_picture_that_goes_out_of_sight_ends_typing() {
    let (mut app, mut term, _dir) = typing();
    app.handle(&Input::FocusLost, &mut term, NOW);
    assert!(app.porthole_typing(), "focus alone hides nothing");
    app.sight.check(NOW);
    app.handle(&Input::Visibility { hidden: true }, &mut term, NOW);
    assert!(!term.typing);
    assert_stopped(&mut app, &mut term, "ccworld went out of sight");
    press(&mut app, &mut term, &[Key::Char('i')]);
    assert!(!app.porthole_typing(), "nor can it start unseen");
}

#[test]
fn a_session_that_ended_is_said_so_and_typing_ends() {
    let (mut app, mut term, _dir) = typing();
    let snap = Snapshot {
        now_ms: NOW,
        sessions: vec![file("a", 11, 1)],
        ..Snapshot::default()
    };
    app.fleet.update(&snap);
    app.poll_porthole(&mut term, NOW + 1_000);
    assert_eq!(term.screen_closes, 1);
    let shown = drawn(&mut app);
    assert!(shown.contains("this session has ended"), "{shown}");
    assert!(!shown.contains("Run it?"));
    // A read asked before it ended changes nothing.
    answer(&mut app, &mut term, Ok(screen_of("late\r\n", 7)));
    assert!(!drawn(&mut app).contains("late"));
    app.poll_porthole(&mut term, NOW + 9_000);
    assert_eq!(term.screen_asks, [PID]);
    assert_stopped(&mut app, &mut term, "this session has ended");
}

#[test]
fn a_cleared_session_keeps_its_porthole() {
    let (mut app, mut term, _dir) = typing();
    app.porthole_follow("x", "y");
    app.porthole_follow("c", "d");
    assert_eq!(app.porthole.as_ref().map(|p| p.id.as_str()), Some("d"));
    press(&mut app, &mut term, &[Key::Char('a')]);
    assert_eq!(term.typed.len(), 1);
}

#[test]
fn a_changed_screen_is_owed_a_frame_and_an_unchanged_one_is_not() {
    let (mut app, mut term, _dir) = opened();
    answer(&mut app, &mut term, Ok(screen_of("a\r\n", 7)));
    assert!(app.take_echo(), "shown without waiting for a tick");
    answer(&mut app, &mut term, Ok(screen_of("a\r\n", 7)));
    assert!(!app.take_echo(), "nothing changed");
    press(&mut app, &mut term, &[Key::Char('i'), Key::Char('a')]);
    answer(&mut app, &mut term, Ok(screen_of("ab\r\n", 7)));
    assert!(app.take_echo());
    assert!(!app.take_echo());
    answer(&mut app, &mut term, Ok(screen_of("ab\r\n", 7)));
    assert!(!app.take_echo(), "nothing changed");
}

#[test]
fn the_log_names_no_typed_key() {
    let (app, term, _dir) = typing();
    assert_eq!(app.mode(&term), Mode::Typing);
    assert_eq!(Mode::Typing.name(), "typing");
    let keys = [Key::Char('q'), Key::Char('x'), Key::Ctrl('r'), Key::Enter];
    for key in keys {
        assert_eq!(
            crate::app::state::trace::key_name(key, Mode::Typing),
            "typed"
        );
    }
    let (app, mut term, _dir) = opened();
    assert_eq!(app.mode(&term), Mode::Porthole);
    assert_eq!(Mode::Porthole.name(), "porthole");
    assert_eq!(
        crate::app::state::trace::key_name(Key::Char('i'), Mode::Porthole),
        "i"
    );
    assert_eq!(
        crate::app::state::trace::key_name(Key::Ctrl(']'), Mode::Porthole),
        "Ctrl"
    );
    term.size = (100, 30);
    assert_eq!(app.mode(&term), Mode::Small);
}

#[test]
fn a_paste_into_a_session_is_logged_by_its_length_alone() {
    let (mut app, mut term, _dir) = typing();
    let got = capture_own(Level::Trace, || {
        let paste = Typed::Paste("Quokka\nAudit".to_owned());
        app.handle(&Input::WholePaste(Some(paste)), &mut term, NOW);
        app.handle(&Input::WholePaste(None), &mut term, NOW);
        answer(&mut app, &mut term, Ok(screen_of("Wombat\r\n", 7)));
        press(
            &mut app,
            &mut term,
            &[Key::Esc, Key::Char('i'), Key::Char('Q')],
        );
    });
    let sent = got.find("keys", "paste", r#""text":"<12 chars>""#);
    assert!(sent[0].contains(r#""mode":"typing""#), "{sent:?}");
    assert_eq!(got.find("keys", "paste", r#""text":"<too long>""#).len(), 1);
    assert_eq!(got.find("keys", "key", r#""key":"typed""#).len(), 1);
    for private in ["Quokka", "Audit", "Wombat", "Run it"] {
        assert!(!got.text().contains(private), "{private}");
    }
}

#[test]
fn only_a_changing_screen_somebody_sees_is_read_between_the_ticks() {
    let (mut app, mut term, _dir) = opened();
    assert_eq!(
        app.porthole_wait(&mut term, NOW),
        None,
        "a read is under way"
    );
    answer(&mut app, &mut term, Ok(screen_of("a\r\n", 1)));
    assert_eq!(app.porthole_wait(&mut term, NOW), Some(80));
    assert_eq!(app.porthole_wait(&mut term, NOW + 50), Some(30));
    app.porthole_read_soon(&mut term, NOW + 79);
    assert_eq!(term.screen_asks, [PID]);
    app.porthole_read_soon(&mut term, NOW + 80);
    assert_eq!(term.screen_asks, [PID, PID]);
    // The same screen twice over waits long enough for the ticks.
    answer(&mut app, &mut term, Ok(screen_of("a\r\n", 1)));
    assert_eq!(app.porthole_wait(&mut term, NOW), Some(160));
    answer(&mut app, &mut term, Ok(screen_of("a\r\n", 1)));
    assert_eq!(app.porthole_wait(&mut term, NOW), None);
    answer(&mut app, &mut term, Ok(screen_of("b\r\n", 1)));
    term.size = (100, 30);
    assert_eq!(app.porthole_wait(&mut term, NOW), None, "too small");
}

#[test]
fn enter_while_looking_closes_the_box_and_switches_as_on_the_map() {
    let (mut app, mut term, _dir) = opened();
    answer(&mut app, &mut term, Ok(screen_of("Run it?\r\n", 7)));
    press(&mut app, &mut term, &[Key::Enter]);
    assert!(!app.porthole_open());
    assert_eq!(term.screen_closes, 1);
    assert_eq!(term.switches, [PID]);
    assert_eq!(term.typed, []);
    let result = Err("no window".to_owned());
    app.handle(&Input::Switched { pid: PID, result }, &mut term, NOW);
    assert_eq!(app.flash(NOW), Some("could not switch: no window"));
}

#[test]
fn enter_before_the_first_screen_switches_too() {
    let (mut app, mut term, _dir) = opened();
    press(&mut app, &mut term, &[Key::Enter]);
    assert!(!app.porthole_open());
    assert_eq!(term.switches, [PID]);
}

#[test]
fn enter_while_typing_is_the_sessions() {
    let (mut app, mut term, _dir) = typing();
    press(&mut app, &mut term, &[Key::Enter]);
    assert!(app.porthole_typing());
    assert_eq!(term.typed, [(PID, 7, Typed::Key(Key::Enter))]);
    assert_eq!(term.switches, [0_u32; 0]);
}

#[test]
fn enter_on_a_session_that_has_gone_leaves_the_box_and_switches_nothing() {
    let (mut app, mut term, _dir) = opened();
    app.fleet.update(&Snapshot {
        now_ms: START + 4,
        sessions: vec![file("a", 11, 1)],
        ..Snapshot::default()
    });
    // Gone before the next tick has told the box, and after.
    press(&mut app, &mut term, &[Key::Enter]);
    app.poll_porthole(&mut term, NOW);
    press(&mut app, &mut term, &[Key::Enter]);
    assert!(app.porthole_open());
    assert!(drawn(&mut app).contains("this session has ended"));
    assert_eq!(term.switches, [0_u32; 0]);
}
