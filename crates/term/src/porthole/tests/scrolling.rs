//! Scrolling: exactly what is sent, to which window, how waiting steps add up, and when the
//! window is put back to its live end.

use super::super::bound::Bound;
use super::super::echo::Echo;
use super::super::scroll::{MOST_LINES, MOST_PAGES, Pending, page_keys, wheel};
use super::*;

/// Ten rows, so that the wheel is turned at row 3.
const TEN_ROWS: &str = "1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9\r\n10\r\n";

fn text(data: &str) -> String {
    let data = crate::graphics::base64(data.as_bytes());
    format!("text id:3 disable base64:{data}")
}

/// A porthole that has read session 100 in window 3, on the alternate screen.
fn looking() -> (Rig, u64) {
    let mut rig = rig(true);
    rig.kitty.0.lock().unwrap().alternate = Some(true);
    rig.kitty.shows(TEN_ROWS);
    let screen = rig.look(100);
    assert!(screen.scrolls);
    (rig, screen.window)
}

/// Scrolls by `step` and waits for the screen read that follows the send.
fn scrolled(rig: &mut Rig, window: u64, step: Scroll) {
    rig.porthole.scroll(100, window, step);
    rig.echo();
}

/// Waits until everything queued has been done, by asking for something that answers.
fn settled(rig: &mut Rig) {
    rig.porthole.read(100);
    rig.echo();
}

pub(super) fn state_of(rig: &Rig, window: u64) -> State {
    let (reply, _) = mpsc::channel();
    let path = rig.dir.path().join("kitty-1");
    let uid = fs::metadata(rig.dir.path()).unwrap().uid();
    State {
        parts: PortholeParts {
            remote: None,
            tmpdir: rig.dir.path().to_path_buf(),
            procs: Box::new(Procs(HashMap::new())),
            own_uid: uid,
            reply,
            deadline: Duration::from_millis(300),
            settle: Duration::from_millis(30),
        },
        bound: Some(Bound {
            pid: 100,
            id: 3,
            remote: Remote::new(path, uid),
            number: window,
            alternate: true,
            cells: None,
            rows: 30,
            scrolled: false,
        }),
        last: window,
        echo: Echo::default(),
        waiting: VecDeque::new(),
        settling: VecDeque::new(),
        seen: 0,
    }
}

#[test]
fn each_step_sends_exactly_its_wheel_report_or_key() {
    let (mut rig, window) = looking();
    for step in [
        Scroll::LineUp,
        Scroll::LineDown,
        Scroll::PageUp,
        Scroll::PageDown,
        Scroll::End,
    ] {
        scrolled(&mut rig, window, step);
    }
    assert_eq!(
        rig.kitty.sent(),
        [
            text("\x1b[<64;2;3M"),
            text("\x1b[<65;2;3M"),
            "key id:3 page_up".to_string(),
            "key id:3 page_down".to_string(),
            "key id:3 ctrl+end".to_string(),
        ]
    );
    // Every send was checked for the window and the pid first.
    let names = rig.kitty.names();
    for (at, name) in names.iter().enumerate() {
        if name.starts_with("send-") {
            assert_eq!(names[at - 1], "ls", "{names:?}");
        }
    }
}

#[test]
fn a_window_on_the_main_screen_or_of_unknown_screen_is_asked_nothing() {
    for said in [Some(false), None] {
        let mut rig = rig(true);
        rig.kitty.0.lock().unwrap().alternate = said;
        let screen = rig.look(100);
        assert!(!screen.scrolls);
        for step in [Scroll::LineUp, Scroll::PageUp, Scroll::End] {
            rig.porthole.scroll(100, screen.window, step);
        }
        settled(&mut rig);
        rig.porthole.close();
        settled(&mut rig);
        assert_eq!(rig.kitty.sent(), Vec::<String>::new(), "{said:?}");
    }
}

#[test]
fn nothing_goes_towards_the_live_end_of_a_window_never_scrolled() {
    let (mut rig, window) = looking();
    for step in [Scroll::LineDown, Scroll::PageDown, Scroll::End] {
        rig.porthole.scroll(100, window, step);
    }
    rig.porthole.close();
    settled(&mut rig);
    assert_eq!(rig.kitty.sent(), Vec::<String>::new());
}

#[test]
fn a_scroll_for_another_window_or_a_window_without_the_pid_is_refused() {
    let (mut rig, window) = looking();
    rig.porthole.scroll(100, window + 1, Scroll::LineUp);
    assert_eq!(rig.not_sent(), MOVED);
    let window = rig.look(100).window;
    rig.kitty.window(3, &[SHELL]);
    rig.porthole.scroll(100, window, Scroll::LineUp);
    assert_eq!(rig.not_sent(), WINDOW_GONE);
    assert_eq!(rig.kitty.sent(), Vec::<String>::new());
}

#[test]
fn a_scroll_that_fails_drops_the_window_and_is_not_tried_again() {
    let (mut rig, window) = looking();
    rig.kitty.mute("send-text");
    rig.porthole.scroll(100, window, Scroll::LineUp);
    assert_eq!(rig.not_sent(), NO_ANSWER);
    rig.porthole.scroll(100, window, Scroll::PageUp);
    assert_eq!(rig.not_sent(), MOVED);
    rig.porthole.close();
    settled(&mut rig);
    assert_eq!(rig.kitty.sent().len(), 1);
}

#[test]
fn closing_puts_a_scrolled_window_back_to_its_live_end_once() {
    let (mut rig, window) = looking();
    scrolled(&mut rig, window, Scroll::PageUp);
    rig.porthole.close();
    rig.porthole.close();
    settled(&mut rig);
    assert_eq!(rig.kitty.sent(), ["key id:3 page_up", "key id:3 ctrl+end"]);
}

#[test]
fn a_window_already_put_back_is_left_alone() {
    let (mut rig, window) = looking();
    scrolled(&mut rig, window, Scroll::LineUp);
    scrolled(&mut rig, window, Scroll::End);
    rig.porthole.close();
    settled(&mut rig);
    assert_eq!(rig.kitty.sent().len(), 2);
}

#[test]
fn a_scrolled_window_let_go_for_another_session_or_a_failed_read_is_put_back() {
    let (mut rig, window) = looking();
    scrolled(&mut rig, window, Scroll::PageUp);
    rig.look(200);
    assert_eq!(rig.kitty.sent()[1], "key id:3 ctrl+end");

    let (mut rig, window) = looking();
    scrolled(&mut rig, window, Scroll::PageUp);
    rig.kitty.mute("get-text");
    assert_eq!(rig.refusal(100), NO_ANSWER);
    assert_eq!(rig.kitty.sent()[1], "key id:3 ctrl+end");
}

#[test]
fn a_window_that_no_longer_holds_the_pid_is_not_put_back() {
    let (mut rig, window) = looking();
    scrolled(&mut rig, window, Scroll::PageUp);
    rig.kitty.window(3, &[SHELL]);
    rig.porthole.close();
    settled_without_screen(&mut rig);
    assert_eq!(rig.kitty.sent(), ["key id:3 page_up"]);
}

/// [`settled`] where the session's window can no longer be read.
fn settled_without_screen(rig: &mut Rig) {
    rig.refusal(100);
}

#[test]
fn dropping_the_porthole_puts_the_window_back_first() {
    let (mut rig, window) = looking();
    scrolled(&mut rig, window, Scroll::PageUp);
    let Rig {
        porthole,
        kitty,
        dir,
        replies,
    } = rig;
    drop(porthole);
    assert_eq!(kitty.sent(), ["key id:3 page_up", "key id:3 ctrl+end"]);
    drop((replies, dir));
}

#[test]
fn a_page_typed_into_the_session_is_put_back_too() {
    let (mut rig, window) = looking();
    rig.porthole.send(100, window, key(Key::PageUp));
    rig.echo();
    rig.porthole.close();
    settled(&mut rig);
    assert_eq!(rig.kitty.sent(), ["key id:3 page_up", "key id:3 ctrl+end"]);
}

#[test]
fn waiting_steps_go_as_one_send_and_stop_at_what_cannot_join_them() {
    let (rig, window) = looking();
    let mut state = state_of(&rig, window);
    let (tx, rx) = mpsc::channel();
    let step = |step, ticket| Request::Scroll {
        pid: 100,
        window,
        step,
        ticket,
    };
    for (next, ticket) in [
        (Scroll::LineUp, 2),
        (Scroll::LineUp, 3),
        (Scroll::LineDown, 4),
        (Scroll::PageUp, 5),
        (Scroll::LineUp, 6),
    ] {
        tx.send(step(next, ticket)).unwrap();
    }
    let (steps, last) = state.merged(&rx, (100, window), (Scroll::LineUp, 1));
    assert_eq!((steps, last), (Pending::Lines(2), 4));
    assert_eq!(state.waiting.len(), 2);
    state.scroll(100, window, steps).unwrap();
    assert_eq!(rig.kitty.sent(), [text(&"\x1b[<64;2;10M".repeat(2))]);

    // A step for another window number stays for its own turn.
    state.waiting.clear();
    tx.send(Request::Scroll {
        pid: 100,
        window: window + 1,
        step: Scroll::LineUp,
        ticket: 8,
    })
    .unwrap();
    assert_eq!(
        state.merged(&rx, (100, window), (Scroll::LineUp, 7)),
        (Pending::Lines(1), 7)
    );
    assert_eq!(state.waiting.len(), 1);
}

#[test]
fn a_flick_is_capped_and_up_and_down_cancel() {
    let mut lines = Pending::of(Scroll::LineUp);
    let mut pages = Pending::of(Scroll::PageDown);
    for _ in 0..500 {
        assert!(lines.take(Scroll::LineUp));
        assert!(pages.take(Scroll::PageDown));
    }
    assert_eq!(lines, Pending::Lines(MOST_LINES));
    assert_eq!(pages, Pending::Pages(-MOST_PAGES));
    assert_eq!((MOST_LINES, MOST_PAGES), (30, 8));

    let mut both = Pending::of(Scroll::LineUp);
    assert!(both.take(Scroll::LineDown));
    assert!(both.is_nothing() && !both.is_up());
    assert!(!both.take(Scroll::PageUp));
    // The live end undoes what waited, and nothing joins it.
    assert!(both.take(Scroll::End));
    assert_eq!(both, Pending::End);
    assert!(!both.take(Scroll::LineUp) && !both.is_nothing() && !both.is_up());

    let (mut rig, window) = looking();
    let mut state = state_of(&rig, window);
    state.scroll(100, window, Pending::Lines(0)).unwrap();
    settled(&mut rig);
    assert_eq!(rig.kitty.sent(), Vec::<String>::new());
}

#[test]
fn a_count_is_sent_as_that_many_reports_or_keys() {
    assert_eq!(wheel(2, 7), "\x1b[<64;2;7M\x1b[<64;2;7M");
    assert_eq!(wheel(-1, 1), "\x1b[<65;2;1M");
    assert_eq!(page_keys(3), ["page_up"; 3]);
    assert_eq!(page_keys(-2), ["page_down"; 2]);
    let (rig, window) = looking();
    let mut state = state_of(&rig, window);
    state.scroll(100, window, Pending::Pages(3)).unwrap();
    assert_eq!(rig.kitty.sent(), ["key id:3 page_up page_up page_up"]);
}

#[test]
fn a_step_counts_as_drawn_only_after_the_settle_time() {
    let (rig, window) = looking();
    let mut state = state_of(&rig, window);
    state.settling.push_back((Instant::now(), 4));
    state.parts.settle = Duration::from_secs(600);
    assert_eq!(state.drawn(), 0);
    state.parts.settle = Duration::ZERO;
    assert_eq!(state.drawn(), 4);
    assert_eq!(state.drawn(), 4);
}

#[test]
fn a_screen_says_which_step_it_was_read_after() {
    let (mut rig, window) = looking();
    let first = rig.porthole.scroll(100, window, Scroll::LineUp);
    assert_eq!(rig.echo().after, first);
    let second = rig.porthole.scroll(100, window, Scroll::LineDown);
    assert!(second > first);
    assert_eq!(rig.echo().after, second);
}
