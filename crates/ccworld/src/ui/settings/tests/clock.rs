//! Tests for the row that sets how times are written.

use super::*;

/// A screen on the clock row.
fn on_row(hours: Hours) -> SettingsScreen {
    let mut s = SettingsScreen::open(&Prefs {
        hours,
        ..Prefs::default()
    });
    for _ in 0..3 {
        s.key(Key::Char('j'));
    }
    s
}

#[test]
fn the_clock_row_sits_under_notifications_and_above_the_keeper() {
    assert_eq!(ROWS[2].label, "notifications");
    assert_eq!(ROWS[3].label, "clock");
    assert_eq!(ROWS[4].label, "keeper safety");
}

#[test]
fn every_change_key_flips_between_24_and_12_hour() {
    for key in [Key::Char('l'), Key::Char('h'), Key::Enter, Key::Char(' ')] {
        let mut s = on_row(Hours::TwentyFour);
        let p = changed(s.key(key));
        assert_eq!(p.hours, Hours::Twelve);
        let p = changed(s.key(key));
        assert_eq!(p.hours, Hours::TwentyFour);
    }
}

#[test]
fn a_change_leaves_every_other_setting_alone() {
    let mut s = on_row(Hours::TwentyFour);
    let p = changed(s.key(Key::Char('l')));
    assert_eq!(
        p,
        Prefs {
            hours: Hours::Twelve,
            ..Prefs::default()
        }
    );
}

#[test]
fn the_row_shows_both_forms_with_an_example() {
    let words = |hours| {
        (ROWS[3].value)(&Prefs {
            hours,
            ..Prefs::default()
        })
    };
    assert_eq!(words(Hours::TwentyFour), "24-hour (13:05)");
    assert_eq!(words(Hours::Twelve), "12-hour (1:05 PM)");
}
