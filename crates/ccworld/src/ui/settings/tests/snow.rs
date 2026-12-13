//! Tests for the row that sets how much snow falls.

use super::*;
use crate::world::snowfall::Snow;

/// A screen on the snow row.
fn on_row(snow: Snow) -> SettingsScreen {
    let mut s = SettingsScreen::open(&Prefs {
        snow,
        ..Prefs::default()
    });
    for _ in 0..4 {
        s.key(Key::Char('j'));
    }
    s
}

fn word(snow: Snow) -> String {
    (ROWS[4].value)(&Prefs {
        snow,
        ..Prefs::default()
    })
}

#[test]
fn the_snow_row_sits_under_the_clock_and_above_the_keeper() {
    assert_eq!(ROWS[3].label, "clock");
    assert_eq!(ROWS[4].label, "snow");
    assert_eq!(ROWS[5].label, "keeper safety");
    assert_eq!(usize::from(ROW_COUNT), ROWS.len());
}

#[test]
fn the_row_shows_each_level_in_words() {
    let words = Snow::ALL.map(word);
    assert_eq!(words, ["off", "light", "normal", "heavy", "extra heavy"]);
}

#[test]
fn l_steps_toward_more_snow_and_wraps_to_off() {
    for key in [Key::Char('l'), Key::Enter, Key::Char(' '), Key::Right] {
        let mut s = on_row(Snow::Off);
        let got: Vec<Snow> = (0..6).map(|_| changed(s.key(key)).snow).collect();
        assert_eq!(
            got,
            [
                Snow::Light,
                Snow::Normal,
                Snow::Heavy,
                Snow::ExtraHeavy,
                Snow::Off,
                Snow::Light
            ],
            "{key:?}"
        );
    }
}

#[test]
fn h_steps_toward_less_snow_and_wraps_to_extra_heavy() {
    for key in [Key::Char('h'), Key::Left] {
        let mut s = on_row(Snow::Normal);
        let got: Vec<Snow> = (0..6).map(|_| changed(s.key(key)).snow).collect();
        assert_eq!(
            got,
            [
                Snow::Light,
                Snow::Off,
                Snow::ExtraHeavy,
                Snow::Heavy,
                Snow::Normal,
                Snow::Light
            ],
            "{key:?}"
        );
    }
}

#[test]
fn a_change_leaves_every_other_setting_alone() {
    let mut s = on_row(Snow::Normal);
    let p = changed(s.key(Key::Char('l')));
    assert_eq!(
        p,
        Prefs {
            snow: Snow::Heavy,
            ..Prefs::default()
        }
    );
}

#[test]
fn the_box_with_the_snow_row_is_twenty_rows_and_fits_136_by_40_and_80_by_20() {
    assert_eq!(ROW_COUNT + BOX_EXTRA, 20);
    let s = on_row(Snow::ExtraHeavy);
    let f = drawn(&s, &info("/srv/h/a.json", None, &[]));
    assert_eq!(line(&f, X, Y, 56), format!("┌{}┐", "─".repeat(54)));
    assert_eq!(line(&f, X, Y + 19, 56), format!("└{}┘", "─".repeat(54)));
    assert_eq!(
        line(&f, X + 2, Y + 6, 52).trim_end(),
        "› snow            extra heavy"
    );
    let mut small = blank(80, 20);
    s.draw(&mut small, &info("/srv/h/a.json", None, &[]));
    let top = line(&small, 12, 0, 56);
    assert_eq!(top, format!("┌{}┐", "─".repeat(54)));
    assert_eq!(line(&small, 12, 19, 56), format!("└{}┘", "─".repeat(54)));
    let mut too_small = blank(80, 19);
    s.draw(&mut too_small, &info("p", None, &[]));
    assert_eq!(line(&too_small, 12, 0, 1), ".", "no box when it cannot fit");
}
