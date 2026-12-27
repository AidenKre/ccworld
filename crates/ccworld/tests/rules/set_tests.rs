//! Rules 2, 3 and 7 for a session whose picture is catching up: the states it may show and
//! the counts the app may hold while it is on the way in or out.

use super::tests::{fails, known, paint, run};
use super::{Known, State, Way};

/// A session in a window: `state` once settled, or one of `also` on the way.
fn between(state: State, also: &[State], maybe: bool) -> Known {
    Known {
        also: also.to_vec(),
        settled: false,
        maybe,
        way: Way::Moored,
        ..known(state)
    }
}

#[test]
fn a_session_on_the_way_may_show_any_of_its_states_and_no_other() {
    let k = [between(State::Working, &[State::Done], false)];
    let top = "usage unknown · 1 session · 0/min · 0 need you";
    let need = "usage unknown · 1 session · 0/min · 1 need you";
    assert_eq!(run(&[paint(&[(0, top), (4, "harbour")])], Some(&k)), Ok(()));
    let done = [(0, need), (4, "harbour done 1s")];
    assert_eq!(run(&[paint(&done)], Some(&k)), Ok(()));
    let error = [(0, need), (4, "harbour error 1s")];
    fails(
        run(&[paint(&error)], Some(&k)),
        "rule 3: \"harbour\" is Working or",
    );
    let two = "usage unknown · 2 sessions · 0/min · 0 need you";
    fails(
        run(&[paint(&[(0, two), (4, "harbour")])], Some(&k)),
        "rule 3: top bar counts",
    );
    let three = "usage unknown · 1 session · 0/min · 2 need you";
    fails(
        run(&[paint(&[(0, three), (4, "harbour")])], Some(&k)),
        "rule 3: top bar does not say 0 to 1",
    );
}

#[test]
fn a_session_on_the_way_needs_no_label_but_a_settled_one_does() {
    let need = "usage unknown · 1 session · 0/min · 1 need you";
    let bare = [(0, need), (4, "harbour")];
    let k = [between(State::Blocked, &[State::Working], false)];
    assert_eq!(run(&[paint(&bare)], Some(&k)), Ok(()));
    let settled = [known(State::Blocked)];
    fails(run(&[paint(&bare)], Some(&settled)), "rule 2");
}

#[test]
fn a_session_that_may_not_be_there_may_be_missing_from_the_bar() {
    let k = [between(State::Idle, &[], true)];
    let none = "usage unknown";
    assert_eq!(run(&[paint(&[(0, none)])], Some(&k)), Ok(()));
    let one = "usage unknown · 1 session · 0/min · 0 need you";
    assert_eq!(run(&[paint(&[(0, one), (4, "harbour")])], Some(&k)), Ok(()));
    let sure = [known(State::Idle)];
    fails(
        run(&[paint(&[(0, none)])], Some(&sure)),
        "rule 3: top bar counts",
    );
}
