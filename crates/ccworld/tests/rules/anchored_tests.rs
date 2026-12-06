//! Rule 3's count of the ships past twelve, as `+N anchored` in the top bar (R35).

use super::tests::{fails, known, paint, run};
use super::{Known, State};

/// Thirteen settled sessions: five working and eight at anchor.
fn thirteen() -> Vec<Known> {
    (0..13)
        .map(|i| {
            let state = if i < 5 { State::Working } else { State::Idle };
            Known::sure(&format!("ship{i}"), state, false)
        })
        .collect()
}

#[test]
fn rule_3_the_ships_past_twelve_are_counted_as_anchored() {
    let bar = |extra: &str| format!("13 sessions · 0 need you{extra}");
    let k = thirteen();
    let said = |text: &str| run(&[paint(&[(0, text)])], Some(&k));
    assert_eq!(said(&bar(" · +1 anchored")), Ok(()));
    fails(said(&bar("")), "rule 3: top bar says 0 anchored");
    fails(
        said(&bar(" · +3 anchored")),
        "rule 3: top bar says 3 anchored",
    );
    // Twelve ships or fewer drop none, and an unsettled one makes the count unsure.
    let few = [known(State::Working)];
    let text = "1 session · 0 need you · +1 anchored";
    fails(
        run(&[paint(&[(0, text), (4, "harbour")])], Some(&few)),
        "rule 3: top bar says 1 anchored",
    );
    let mut loose = thirteen();
    loose[7].settled = false;
    let text = bar("");
    assert_eq!(run(&[paint(&[(0, &text)])], Some(&loose)), Ok(()));
}

#[test]
fn rule_3_an_error_or_a_full_zone_does_not_change_the_anchored_count() {
    let mut k = thirteen();
    k[0].state = State::Error;
    let said = |bar: &str| run(&[paint(&[(0, bar), (4, "ship0 error")])], Some(&k));
    assert_eq!(said("13 sessions · 1 need you · +1 anchored"), Ok(()));
    fails(
        said("13 sessions · 1 need you"),
        "rule 3: top bar says 0 anchored",
    );
    let all: Vec<Known> = (0..13)
        .map(|i| Known::sure(&format!("ship{i}"), State::Idle, false))
        .collect();
    let text = "13 sessions · 0 need you";
    fails(
        run(&[paint(&[(0, text)])], Some(&all)),
        "rule 3: top bar says 0 anchored",
    );
    let text = "13 sessions · 0 need you · +1 anchored";
    assert_eq!(run(&[paint(&[(0, text)])], Some(&all)), Ok(()));
}

/// Twelve working ships and one more in `state`.
fn twelve_and(state: State) -> Vec<Known> {
    (0..13)
        .map(|i| {
            Known::sure(
                &format!("ship{i}"),
                if i < 12 { State::Working } else { state },
                false,
            )
        })
        .collect()
}

#[test]
fn rule_3_a_limited_ship_drops_and_a_finished_one_does_not() {
    let limited = twelve_and(State::Limit);
    let rows = |bar| [(0, bar), (4, "ship12 limit")];
    let dropped = "13 sessions · 0 need you · +1 anchored";
    assert_eq!(run(&[paint(&rows(dropped))], Some(&limited)), Ok(()));
    fails(
        run(&[paint(&rows("13 sessions · 0 need you"))], Some(&limited)),
        "rule 3: top bar says 0 anchored",
    );
    // Only anchored and limited ships drop (R35): a finished ship stays, so nothing is counted.
    let done = twelve_and(State::Done);
    let rows = |bar| [(0, bar), (4, "ship12 done")];
    let none = "13 sessions · 1 need you";
    assert_eq!(run(&[paint(&rows(none))], Some(&done)), Ok(()));
    let wrong = "13 sessions · 1 need you · +1 anchored";
    fails(
        run(&[paint(&rows(wrong))], Some(&done)),
        "rule 3: top bar says 1 anchored",
    );
}
