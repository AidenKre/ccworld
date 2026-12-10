//! Tests of what the oracle says about the settings screen, the rename prompt and quitting.

use ccworld::prefs::SeaIce;
use ccworld_term::Key;

use super::tests::{play, start};
use super::*;

fn press(c: Key) -> Step {
    Step::Press(c)
}

fn key(c: char) -> Step {
    press(Key::Char(c))
}

fn settled(steps: &[Step]) -> Oracle {
    let mut o = Oracle::new((136, 40));
    play(&mut o, steps);
    play(&mut o, &[Step::Wait(60_000)]);
    o
}

#[test]
fn q_and_ctrl_c_quit_from_the_picture_and_nothing_else_does() {
    let o = settled(&[start(0)]);
    for (k, want) in [
        (Key::Char('q'), true),
        (Key::CtrlC, true),
        (Key::Esc, false),
        (Key::Tab, false),
        (Key::Char('x'), false),
    ] {
        assert_eq!(o.expects_quit(&press(k)), Some(want), "{k:?}");
    }
    assert_eq!(o.expects_quit(&Step::Wait(100)), None);
}

#[test]
fn the_settings_screen_closes_on_q_and_quits_on_ctrl_c_and_covers_the_picture() {
    let mut o = settled(&[start(0), key('s')]);
    assert!(o.known().is_none());
    assert_eq!(o.lost_because(), None);
    assert_eq!(o.expects_quit(&key('q')), Some(false));
    assert_eq!(o.expects_quit(&press(Key::CtrlC)), Some(true));
    play(&mut o, &[key('q')]);
    assert!(o.known().is_some());
    assert_eq!(o.expects_quit(&key('q')), Some(true));
}

#[test]
fn settings_keys_change_the_rows_and_wrap() {
    let steps = [
        key('s'),
        key('l'),
        key('j'),
        key('j'),
        key(' '),
        key('j'),
        key('l'),
        key('j'),
        key('h'),
    ];
    let o = settled(&steps);
    assert_eq!(o.persisted(), Some((SeaIce::Auto, false)));
    assert!(!o.persisted_safety());
    assert_eq!(o.persisted_ice_start(), 75);
    let o = settled(&[
        key('s'),
        press(Key::Right),
        press(Key::Right),
        press(Key::Left),
    ]);
    assert_eq!(o.persisted(), Some((SeaIce::FiveHour, true)));
    let up_twice = [
        key('s'),
        key('k'),
        key('k'),
        press(Key::Enter),
        press(Key::Esc),
    ];
    let o = settled(&up_twice);
    assert_eq!(o.persisted(), Some((SeaIce::Auto, false)));
    assert!(o.persisted_safety());
}

#[test]
fn the_ice_start_row_steps_by_five_and_wraps_both_ways() {
    let on_row = |c: char, times: usize| {
        let mut steps = vec![key('s'), key('j')];
        steps.extend((0..times).map(|_| key(c)));
        settled(&steps).persisted_ice_start()
    };
    assert_eq!(on_row('l', 0), 75);
    assert_eq!(on_row('l', 1), 80);
    assert_eq!(on_row('h', 2), 65);
    assert_eq!(on_row('l', 4), 95);
    assert_eq!(on_row('l', 5), 0);
    assert_eq!(on_row('h', 15), 0);
    assert_eq!(on_row('h', 16), 95);
    let o = settled(&[key('s'), key('j'), key('l')]);
    assert_eq!(o.persisted(), Some((SeaIce::Auto, true)));
    assert!(o.persisted_safety());
}

#[test]
fn the_rename_prompt_takes_every_key_and_ends_on_esc_or_an_untouched_enter() {
    let mut o = settled(&[start(0), Step::Wait(10_000), key('r'), key('q'), key('s')]);
    assert!(o.known().is_none());
    assert_eq!(o.expects_quit(&press(Key::CtrlC)), Some(false));
    play(&mut o, &[press(Key::Esc)]);
    assert!(o.known().is_some());
    let o = settled(&[start(0), Step::Wait(10_000), key('r'), press(Key::Enter)]);
    assert!(o.known().is_some());
    assert_eq!(o.persisted(), Some((SeaIce::Auto, true)));
}

#[test]
fn a_saved_rename_may_leave_a_name_on_disk_and_ends_the_say() {
    let o = settled(&[
        start(0),
        Step::Wait(10_000),
        key('r'),
        key('x'),
        press(Key::Enter),
    ]);
    assert!(o.lost_because().is_some());
    assert_eq!(o.persisted(), None);
}

#[test]
fn a_rename_of_a_session_that_ends_closes_after_the_app_has_noticed() {
    let gone = || Step::Gone {
        slot: 0,
        crash: false,
    };
    let o = settled(&[start(0), Step::Wait(10_000), key('r'), gone()]);
    assert_eq!(o.expects_quit(&key('q')), Some(true));
    assert!(o.persisted().is_some());
    let mut o = Oracle::new((136, 40));
    play(&mut o, &[start(0), Step::Wait(10_000), key('r'), gone()]);
    assert_eq!(o.expects_quit(&key('q')), None);
    play(&mut o, &[key('q')]);
    assert_eq!(o.persisted(), None);
}

#[test]
fn a_rename_with_two_sessions_or_none_is_beyond_or_nothing() {
    let o = settled(&[start(0), start(1), key('r')]);
    assert_eq!(o.persisted(), None);
    let o = settled(&[key('r')]);
    assert_eq!(o.persisted(), Some((SeaIce::Auto, true)));
    assert_eq!(o.lost_because(), None);
}

#[test]
fn bytes_while_a_dialog_is_open_end_the_say_about_it() {
    let o = settled(&[
        key('s'),
        Step::Bytes {
            bytes: vec![b'x'],
            cut: 0,
        },
    ]);
    assert_eq!(o.persisted(), None);
    let o = settled(&[Step::Bytes {
        bytes: b"\x1b[A".to_vec(),
        cut: 0,
    }]);
    assert!(o.persisted().is_some());
}

#[test]
fn an_unfinished_escape_sequence_takes_the_next_key_for_its_own() {
    // `ESC [` then `s` is the control sequence "save cursor": the settings do not open.
    for bytes in [&b"\x1b["[..], b"\x1b[1;", b"\x1bO", b"\x1b]0;title"] {
        let o = settled(&[
            Step::Bytes {
                bytes: bytes.to_vec(),
                cut: 0,
            },
            key('s'),
            key(' '),
        ]);
        assert_eq!(o.persisted(), None, "{bytes:?}");
    }
    // A finished sequence leaves the keys after it alone.
    let o = settled(&[
        Step::Bytes {
            bytes: b"\x1b[A".to_vec(),
            cut: 0,
        },
        Step::Bytes {
            bytes: b"\x1b]0;t\x07".to_vec(),
            cut: 0,
        },
    ]);
    assert!(o.persisted().is_some());
}

#[test]
fn a_key_after_a_split_byte_string_may_come_first() {
    // The reads of `ESC [ A` may be handed over after the keys that follow it.
    let o = settled(&[
        Step::Bytes {
            bytes: b"\x1b[A".to_vec(),
            cut: 0,
        },
        key('s'),
        key(' '),
    ]);
    assert_eq!(o.persisted(), None);
    // Once the reads are in, keys are followed again.
    let o = settled(&[
        Step::Bytes {
            bytes: b"\x1b[A".to_vec(),
            cut: 0,
        },
        Step::Wait(10_000),
        key('s'),
        key(' '),
    ]);
    assert_eq!(o.persisted().map(|p| p.0), Some(SeaIce::FiveHour));
}

#[test]
fn a_settings_screen_in_a_window_too_small_gets_no_keys_but_q_and_ctrl_c_quit() {
    let mut o = settled(&[start(0), key('s')]);
    play(&mut o, &[Step::Resize(100, 30)]);
    assert_eq!(o.expects_quit(&key('q')), Some(true));
    assert_eq!(o.expects_quit(&press(Key::CtrlC)), Some(true));
    assert_eq!(o.expects_quit(&key('l')), Some(false));
    // Keys that would change a setting or close the screen do nothing while it is hidden.
    play(&mut o, &[key('l'), key('j'), key(' '), press(Key::Esc)]);
    assert_eq!(o.persisted(), Some((SeaIce::Auto, true)));
    play(&mut o, &[Step::Resize(136, 40)]);
    assert_eq!(o.expects_quit(&key('q')), Some(false));
    play(&mut o, &[key('l')]);
    assert_eq!(o.persisted(), Some((SeaIce::FiveHour, true)));
}

#[test]
fn a_window_too_small_is_deaf_to_every_key_but_q_and_ctrl_c() {
    let mut o = settled(&[start(0), Step::Wait(10_000), Step::Resize(100, 30)]);
    assert_eq!(o.expects_quit(&key('q')), Some(true));
    assert_eq!(o.expects_quit(&press(Key::CtrlC)), Some(true));
    for k in [
        Key::Char('s'),
        Key::Char('r'),
        Key::Tab,
        Key::Enter,
        Key::Esc,
    ] {
        assert_eq!(o.expects_quit(&press(k)), Some(false), "{k:?}");
    }
    // `s` and `r` open nothing, and Tab and Enter move and switch nothing.
    play(
        &mut o,
        &[key('s'), key('r'), press(Key::Tab), press(Key::Enter)],
    );
    assert!(!o.moved);
    assert_eq!(o.lost_because(), None);
    play(&mut o, &[Step::Resize(136, 40), Step::Wait(10_000)]);
    assert_eq!(o.expects_quit(&key('x')), Some(false));
    assert_eq!(o.screen, Some(Screen::Map));
    play(&mut o, &[key('s')]);
    assert_eq!(o.screen, Some(Screen::Settings(0)));
}

#[test]
fn a_rename_prompt_in_a_window_too_small_gets_no_keys_and_is_still_open_when_it_grows() {
    let mut o = settled(&[start(0), Step::Wait(10_000), key('r'), key('x')]);
    play(&mut o, &[Step::Resize(100, 30)]);
    assert_eq!(o.expects_quit(&key('q')), Some(true));
    assert_eq!(o.expects_quit(&press(Key::CtrlC)), Some(true));
    assert_eq!(o.expects_quit(&press(Key::Enter)), Some(false));
    // Neither Esc nor an edited Enter does anything: the prompt is still open and saves nothing.
    play(&mut o, &[press(Key::Esc), press(Key::Enter), key('y')]);
    assert_eq!(o.lost_because(), None);
    assert_eq!(o.persisted(), Some((SeaIce::Auto, true)));
    play(&mut o, &[Step::Resize(136, 40)]);
    assert!(matches!(
        o.screen,
        Some(Screen::Rename { edited: true, .. })
    ));
    assert_eq!(o.expects_quit(&press(Key::CtrlC)), Some(false));
}
