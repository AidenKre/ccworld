//! Tests for the row that sets where the sea ice starts.

use super::*;

/// A screen showing a start of `start`, on the ice start row.
fn on_row(start: u8) -> SettingsScreen {
    let mut s = SettingsScreen::open(&Prefs {
        ice_start: start,
        ..Prefs::default()
    });
    s.key(Key::Char('j'));
    s
}

#[test]
fn the_ice_start_row_sits_under_the_sea_ice_row() {
    assert_eq!(ROWS[0].label, "sea ice follows");
    assert_eq!(ROWS[1].label, "ice starts at");
    let mut s = on_row(75);
    let p = changed(s.key(Key::Char('l')));
    assert_eq!(p.ice_start, 80);
    assert_eq!(p.sea_ice, SeaIce::Auto);
    assert!(p.notifications);
}

#[test]
fn l_steps_up_by_five_and_wraps_from_95_to_0() {
    let mut s = on_row(0);
    let mut seen = Vec::new();
    for _ in 0..21 {
        seen.push(changed(s.key(Key::Char('l'))).ice_start);
    }
    let want: Vec<u8> = (1..=19).map(|n| n * 5).chain([0, 5]).collect();
    assert_eq!(seen, want);
}

#[test]
fn h_steps_down_by_five_and_wraps_from_0_to_95() {
    let mut s = on_row(10);
    let seen: Vec<u8> = (0..4)
        .map(|_| changed(s.key(Key::Char('h'))).ice_start)
        .collect();
    assert_eq!(seen, [5, 0, 95, 90]);
}

#[test]
fn every_change_key_steps_the_start() {
    for (k, want) in [
        (Key::Right, 80),
        (Key::Enter, 80),
        (Key::Char(' '), 80),
        (Key::Left, 70),
        (Key::Char('h'), 70),
    ] {
        assert_eq!(changed(on_row(75).key(k)).ice_start, want, "{k:?}");
    }
}

#[test]
fn a_start_between_steps_moves_to_the_next_step_pressed() {
    for (from, up, down) in [
        (1, 5, 0),
        (4, 5, 0),
        (77, 80, 75),
        (93, 95, 90),
        (96, 0, 95),
        (99, 0, 95),
    ] {
        assert_eq!(
            changed(on_row(from).key(Key::Char('l'))).ice_start,
            up,
            "{from}"
        );
        assert_eq!(
            changed(on_row(from).key(Key::Char('h'))).ice_start,
            down,
            "{from}"
        );
    }
}

#[test]
fn the_start_is_shown_as_a_percentage() {
    let f = drawn(&on_row(75), &info("p", None, &[]));
    let row = line(&f, X + INSET, Y + 3, 52);
    assert!(
        row.starts_with("› ice starts at   75% of the limit"),
        "{row}"
    );
    let f = drawn(&on_row(0), &info("p", None, &[]));
    assert!(line(&f, X + INSET, Y + 3, 52).contains(" 0% of the limit"));
}
