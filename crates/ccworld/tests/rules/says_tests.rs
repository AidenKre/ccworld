//! What counts as a label that says a session's name: the whole name, or a name cut with `…`
//! once enough of its start shows, and never the plain name inside a numbered clash.

use super::tests::{fails, paint, run};
use super::{Known, State, Way};

#[test]
fn rule_3_a_plain_name_does_not_own_the_label_of_its_numbered_clash() {
    // `srv` is at anchor and `srv 2` has finished: the two-line label of `srv 2` starts with
    // `srv`, and its second line is no word of `srv`.
    let k = [
        Known::sure("srv", State::Idle, false),
        Known::sure("srv 2", State::Done, false),
    ];
    let bar = "2 sessions · 1 need you";
    assert_eq!(
        run(&[paint(&[(0, bar), (4, "srv 2"), (5, "done")])], Some(&k)),
        Ok(())
    );
    // The label of `srv 2` is still found under its whole name.
    fails(
        run(&[paint(&[(0, bar), (4, "srv 2")])], Some(&k)),
        "rule 3: \"srv 2\" is Done but no label says so",
    );
    // And `srv` is still told apart from a longer name that starts with it.
    let k = [Known::sure("srv", State::Idle, false)];
    fails(
        run(
            &[paint(&[
                (0, "1 session · 0 need you"),
                (4, "srv"),
                (5, "done"),
            ])],
            Some(&k),
        ),
        "rule 3: \"srv\" is Idle but its label says done",
    );
}

#[test]
fn rule_2_a_long_name_cut_with_an_ellipsis_shows_when_its_start_is_whole() {
    let name = "港口の船と灯台守りの記録";
    let k = [Known::sure(name, State::Blocked, false)];
    let bar = "1 session · 1 need you";
    let said = |label: &str| {
        run(
            &[paint(&[(0, bar), (4, label), (5, "permission")])],
            Some(&k),
        )
    };
    // Eight cells of the name, then the cut.
    assert_eq!(said("港口の船…"), Ok(()));
    assert_eq!(said("港口の船と…"), Ok(()));
    assert_eq!(said("港口の船と灯台守…"), Ok(()));
    assert_eq!(said(name), Ok(()));
    // Fewer than eight cells, or something that is not the start of the name, is not it.
    let none = "rule 2: blocked \"港口の船と灯台守りの記録\" has no blocked label";
    fails(said("港口の…"), none);
    fails(said("港口の舟と灯台守…"), none);
    fails(said("港口の船と灯台守"), none);
}

#[test]
fn rule_3_the_word_under_a_name_is_found_in_the_name_s_column_past_wide_letters() {
    // Four wide letters take eight cells and a blank one more: `srv` starts in cell 9.
    let k = [Known::sure("srv", State::Done, false)];
    let bar = "1 session · 1 need you";
    let under = format!("{}done", " ".repeat(9));
    assert_eq!(
        run(
            &[paint(&[(0, bar), (4, "港口の船 srv"), (5, &under)])],
            Some(&k)
        ),
        Ok(())
    );
    let under = format!("{}done", " ".repeat(5));
    fails(
        run(
            &[paint(&[(0, bar), (4, "港口の船 srv"), (5, &under)])],
            Some(&k),
        ),
        "rule 3: \"srv\" is Done but no label says so",
    );
}

/// Two finished sessions, the ship of `srv` as `way` says, and what rule 3 says of a screen that
/// shows `api` whole and `srv` with `word` after it.
fn passing(way: Way, word: &str) -> Result<(), String> {
    let mut srv = Known::sure("srv", State::Done, false);
    srv.way = way;
    let k = [srv, Known::sure("api", State::Done, false)];
    let bar = "2 sessions · 2 need you";
    let label = format!("srv {word}");
    run(
        &[paint(&[(0, bar), (4, label.trim_end()), (8, "api done")])],
        Some(&k),
    )
}

#[test]
fn rule_3_a_ship_under_way_may_hide_its_state_word_and_a_moored_one_may_not() {
    assert_eq!(passing(Way::Sailing, ""), Ok(()));
    fails(
        passing(Way::Moored, ""),
        "rule 3: \"srv\" is Done but no label says so",
    );
    assert_eq!(passing(Way::Moored, "done"), Ok(()));
}

#[test]
fn rule_3_a_moored_ship_needs_its_word_while_another_sails() {
    let mut srv = Known::sure("srv", State::Done, false);
    srv.way = Way::Sailing;
    let k = [srv, Known::sure("api", State::Done, false)];
    let bar = "2 sessions · 2 need you";
    fails(
        run(&[paint(&[(0, bar), (4, "srv done"), (8, "api")])], Some(&k)),
        "rule 3: \"api\" is Done but no label says so",
    );
}

#[test]
fn rule_3_a_wrong_word_is_refused_under_way() {
    fails(
        passing(Way::Sailing, "error"),
        "rule 3: \"srv\" is Done but its label says error",
    );
    let mut idle = Known::sure("srv", State::Idle, false);
    idle.way = Way::Sailing;
    let bar = "1 session · 0 need you";
    fails(
        run(&[paint(&[(0, bar), (4, "srv done")])], Some(&[idle])),
        "rule 3: \"srv\" is Idle but its label says done",
    );
}
