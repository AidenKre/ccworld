//! The porthole as the app holds it: what opens and closes it, when the screen is asked for,
//! and what it shows of the answers.

use ccworld_term::pane::parse_screen;
use ccworld_term::{Cell, Frame, Rgb, ScreenText, Style};

use super::*;
use crate::app::state::trace::Mode;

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
    press(&mut app, &mut term, &[Key::Char('p')]);
    assert!(drawn(&mut app).contains("this terminal cannot show a session's screen"));
    app.poll_porthole(&mut term, NOW + 5_000);
    assert_eq!(term.screen_asks, [0_u32; 0]);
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
    // The first answer is still awaited for 3 s; then 200, 400, 800 and 1000 ms apart.
    assert_eq!(asked_at, [3000, 3200, 3600, 4400, 5400]);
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
fn a_refusal_is_shown_in_place_of_the_screen_and_another_sessions_answer_is_not() {
    let (mut app, mut term, _dir) = opened();
    answer(&mut app, &mut term, Ok(screen_of("Run it?\r\n", 7)));
    assert!(drawn(&mut app).contains("Run it?"));
    answer(&mut app, &mut term, Err("the window is gone"));
    let shown = drawn(&mut app);
    assert!(shown.contains("the window is gone"), "{shown}");
    assert!(!shown.contains("Run it?"));
    let result = Ok(screen_of("theirs\r\n", 2));
    app.handle(&Input::Screen { pid: 11, result }, &mut term, NOW);
    assert!(!drawn(&mut app).contains("theirs"));
}

#[test]
fn a_session_that_ended_is_said_so_and_read_no_more() {
    let (mut app, mut term, _dir) = opened();
    answer(&mut app, &mut term, Ok(screen_of("Run it?\r\n", 7)));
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
}

#[test]
fn a_cleared_session_keeps_its_porthole() {
    let (mut app, _term, _dir) = opened();
    app.porthole_follow("x", "y");
    app.porthole_follow("c", "d");
    assert_eq!(app.porthole.as_ref().map(|p| p.id.as_str()), Some("d"));
}

#[test]
fn the_log_knows_the_porthole_from_the_harbour() {
    let (app, mut term, _dir) = opened();
    assert_eq!(app.mode(&term), Mode::Porthole);
    assert_eq!(Mode::Porthole.name(), "porthole");
    assert_eq!(
        crate::app::state::trace::key_name(Key::Char('p'), Mode::Porthole),
        "p"
    );
    term.size = (100, 30);
    assert_eq!(app.mode(&term), Mode::Small);
}
