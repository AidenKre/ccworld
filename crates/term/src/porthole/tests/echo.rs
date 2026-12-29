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

#[test]
fn steady_typing_never_puts_off_the_picture() {
    let mut rig = rig_settling(Duration::from_secs(2));
    let window = rig.look(100).window;
    let begun = Instant::now();
    for n in 0..20 {
        rig.kitty.shows(&format!("typed {n}\r\n"));
        rig.porthole.send(100, window, key(Key::Char('t')));
        thread::sleep(Duration::from_millis(20));
    }
    // 400 ms of typing with a settle time of 2 s: the screens came from the early reads.
    assert!(words(&rig.echo()).starts_with("typed"));
    assert!(begun.elapsed() < Duration::from_secs(1));
}
