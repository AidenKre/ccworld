//! The reads after a send: early, repeated until the program has drawn it, and never put off
//! by what is typed next.

use super::super::echo::Echo;
use super::*;
use crate::pane::parse_screen;

const SETTLE: Duration = Duration::from_millis(60);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn screen(text: &str) -> ScreenText {
    parse_screen(text, 1)
}

/// An echo that has passed on `text`, then sent keys at the instant given.
fn typed_over(text: &str) -> (Echo, Instant) {
    let start = Instant::now();
    let mut echo = Echo::default();
    assert!(echo.read(&screen(text), start, SETTLE, true));
    echo.sent(start, SETTLE);
    (echo, start)
}

#[test]
fn an_unchanged_screen_is_read_at_short_steps_and_passed_on_only_at_the_end() {
    let (mut echo, sent) = typed_over("a");
    for (step, next) in [(5, 12), (12, 25), (25, 40), (40, 60)] {
        assert_eq!(echo.due, Some(sent + ms(step)));
        assert!(!echo.read(&screen("a"), sent + ms(step), SETTLE, false));
        assert_eq!(echo.due, Some(sent + ms(next)));
    }
    assert!(echo.read(&screen("a"), sent + SETTLE, SETTLE, false));
    assert_eq!(echo.due, None);
}

#[test]
fn a_change_is_passed_on_at_once_and_ends_the_reads_once_it_can_hold_the_last_send() {
    let (mut echo, sent) = typed_over("a");
    // Too soon to be sure it shows this send: passed on, and looked at again.
    assert!(echo.read(&screen("ab"), sent + ms(5), SETTLE, false));
    assert_eq!(echo.due, Some(sent + ms(12)));
    assert!(echo.read(&screen("abc"), sent + ms(25), SETTLE, false));
    assert_eq!(echo.due, None);
}

#[test]
fn a_screen_passed_on_early_is_not_passed_on_again_at_the_end() {
    let (mut echo, sent) = typed_over("a");
    assert!(echo.read(&screen("ab"), sent + ms(5), SETTLE, false));
    assert!(!echo.read(&screen("ab"), sent + SETTLE, SETTLE, false));
    assert_eq!(echo.due, None);
}

#[test]
fn what_is_typed_next_never_puts_off_a_read_that_is_due() {
    let (mut echo, sent) = typed_over("a");
    echo.sent(sent + ms(4), SETTLE);
    assert_eq!(echo.due, Some(sent + ms(5)));
    echo.sent(sent + ms(100), SETTLE);
    assert_eq!(echo.due, Some(sent + ms(5)));
}

#[test]
fn a_read_asked_for_is_always_passed_on_and_leaves_the_reads_still_owed() {
    let (mut echo, sent) = typed_over("a");
    assert!(echo.read(&screen("a"), sent + ms(2), SETTLE, true));
    assert_eq!(echo.due, Some(sent + ms(5)));
    assert!(echo.read(&screen("a"), sent + SETTLE, SETTLE, true));
    assert_eq!(echo.due, None);
}

#[test]
fn a_scrolls_one_read_passes_on_a_screen_whose_stamp_alone_moved() {
    let start = Instant::now();
    let mut echo = Echo::default();
    assert!(echo.read(&screen("a"), start, SETTLE, true));
    echo.sooner(start + SETTLE);
    let mut drawn = screen("a");
    drawn.after = 3;
    assert!(echo.read(&drawn, start + SETTLE, SETTLE, false));
    assert_eq!(echo.due, None);
}

/// `n` keys queued at once for a kitty that takes 2 ms an answer: each send takes longer than
/// keys arrive, so the queue is never empty until the last of them.
fn typed_faster_than_sent(n: usize) -> Vec<String> {
    let mut rig = rig_settling(Duration::from_secs(2));
    let window = rig.look(100).window;
    rig.kitty.0.lock().unwrap().slow = ms(2);
    let before = rig.kitty.names().len();
    // The kitty answers nothing until every key is queued.
    let held = rig.kitty.0.lock().unwrap();
    for _ in 0..n {
        rig.porthole.send(100, window, key(Key::Char('t')));
    }
    drop(held);
    rig.finish();
    rig.kitty.names().split_off(before)
}

/// The names of the calls between the first and the last send of `calls`.
fn between_sends(calls: &[String]) -> &[String] {
    let is_send = |c: &String| c == "send-text";
    let first = calls.iter().position(is_send).unwrap();
    let last = calls.iter().rposition(is_send).unwrap();
    &calls[first..last]
}

#[test]
fn a_read_that_is_due_is_not_held_behind_the_keys_still_queued() {
    let calls = typed_faster_than_sent(20);
    assert_eq!(calls.iter().filter(|c| *c == "send-text").count(), 20);
    let reads = between_sends(&calls)
        .iter()
        .filter(|c| *c == "get-text")
        .count();
    assert!(reads > 0, "{calls:?}");
    // And no key waits for more than one read.
    let twice = between_sends(&calls)
        .windows(3)
        .any(|w| w[0] == "get-text" && w[2] == "get-text");
    assert!(!twice, "{calls:?}");
}

#[test]
fn steady_typing_never_puts_off_the_picture() {
    let mut rig = rig_settling(Duration::from_secs(600));
    let window = rig.look(100).window;
    rig.kitty.shows("typed\r\n");
    // Twenty sends at 2 ms an answer outlast the first read's 5 ms however the threads are run.
    rig.kitty.0.lock().unwrap().slow = ms(2);
    let before = rig.kitty.names().len();
    for _ in 0..20 {
        rig.porthole.send(100, window, key(Key::Char('t')));
        thread::sleep(ms(20));
    }
    // The settle time never comes, so what was read of the typing was read early, and the
    // screen was passed on.
    let screens = rig.finish();
    assert!(screens.iter().any(|s| words(s) == "typed"));
    let calls = rig.kitty.names().split_off(before);
    let reads = between_sends(&calls)
        .iter()
        .filter(|c| *c == "get-text")
        .count();
    assert!(reads > 0, "{calls:?}");
}

/// What the thread asks of kitty, and answers, when `queued` waits for it and a read is
/// already due.
fn run_overdue(rig: &Rig, queued: Vec<Request>) -> Vec<Input> {
    let mut state = scrolling::state_of(rig, 1);
    let (reply, replies) = mpsc::channel();
    state.parts.reply = reply;
    state.echo.sooner(Instant::now());
    let (tx, requests) = mpsc::channel();
    for request in queued {
        tx.send(request).unwrap();
    }
    drop(tx);
    state.run(&requests);
    replies
        .try_iter()
        .map(|incoming| match incoming {
            Incoming::Reply(input) => input,
            other @ Incoming::Bytes(..) => panic!("{other:?}"),
        })
        .collect()
}

fn send_of(c: char) -> Request {
    Request::Send {
        pid: 100,
        window: 1,
        what: key(Key::Char(c)),
    }
}

#[test]
fn an_overdue_read_goes_ahead_of_a_queued_send_and_keys_keep_their_order() {
    let rig = rig(true);
    run_overdue(&rig, vec![send_of('a'), send_of('b')]);
    assert_eq!(
        rig.kitty.names()[..4],
        ["ls", "get-text", "ls", "send-text"]
    );
    let data = |c: &[u8]| format!("text id:3 disable base64:{}", crate::graphics::base64(c));
    assert_eq!(rig.kitty.sent(), [data(b"a"), data(b"b")]);
}

#[test]
fn an_overdue_read_is_not_made_ahead_of_the_box_closing() {
    let rig = rig(true);
    let answers = run_overdue(&rig, vec![Request::Close]);
    assert_eq!(rig.kitty.names(), Vec::<String>::new());
    assert_eq!(answers, []);
}

#[test]
fn scroll_steps_behind_an_overdue_read_still_go_as_one_send() {
    let rig = rig(true);
    rig.kitty.0.lock().unwrap().alternate = Some(true);
    let step = |ticket| Request::Scroll {
        pid: 100,
        window: 1,
        step: Scroll::LineUp,
        ticket,
    };
    run_overdue(&rig, vec![step(1), step(2), step(3)]);
    assert_eq!(
        rig.kitty.names()[..4],
        ["ls", "get-text", "ls", "send-text"]
    );
    let wheel = "\x1b[<64;2;1M".repeat(3);
    let wheel = crate::graphics::base64(wheel.as_bytes());
    // One send for the three steps, and the live end once the thread is let go.
    assert_eq!(
        rig.kitty.sent(),
        [
            format!("text id:3 disable base64:{wheel}"),
            "key id:3 ctrl+end".to_string()
        ]
    );
}

#[test]
fn a_send_that_fails_behind_an_overdue_read_still_refuses_the_ones_after_it() {
    let rig = rig(true);
    rig.kitty.mute("send-text");
    let answers = run_overdue(&rig, vec![send_of('a'), send_of('b')]);
    let refused: Vec<&str> = answers
        .iter()
        .filter_map(|answer| match answer {
            Input::SendFailed { why, .. } => Some(*why),
            _ => None,
        })
        .collect();
    assert_eq!(refused, [NO_ANSWER, MOVED]);
    assert_eq!(rig.kitty.sent().len(), 1);
}
