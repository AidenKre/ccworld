//! Rule 3's count of the ships past twelve, as `+N hidden` in the top bar (R35). The file keeps
//! its first name, from when only anchored ships dropped.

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
fn rule_3_the_ships_past_twelve_are_counted_as_hidden() {
    let bar = |extra: &str| format!("13 sessions · 0 need you{extra}");
    let k = thirteen();
    let said = |text: &str| run(&[paint(&[(0, text)])], Some(&k));
    assert_eq!(said(&bar(" · +1 hidden")), Ok(()));
    fails(said(&bar("")), "rule 3: top bar says 0 hidden");
    fails(
        said(&bar(" · +3 hidden")),
        "rule 3: top bar says 3 hidden",
    );
    // Twelve ships or fewer hide none, and an unsettled one makes the count unsure.
    let few = [known(State::Working)];
    let text = "1 session · 0 need you · +1 hidden";
    fails(
        run(&[paint(&[(0, text), (4, "harbour")])], Some(&few)),
        "rule 3: top bar says 1 hidden",
    );
    let mut loose = thirteen();
    loose[7].settled = false;
    let text = bar("");
    assert_eq!(run(&[paint(&[(0, &text)])], Some(&loose)), Ok(()));
}

#[test]
fn rule_3_an_error_or_a_full_zone_does_not_change_the_hidden_count() {
    let mut k = thirteen();
    k[0].state = State::Error;
    let said = |bar: &str| run(&[paint(&[(0, bar), (4, "ship0 error")])], Some(&k));
    assert_eq!(said("13 sessions · 1 need you · +1 hidden"), Ok(()));
    fails(
        said("13 sessions · 1 need you"),
        "rule 3: top bar says 0 hidden",
    );
    let all: Vec<Known> = (0..13)
        .map(|i| Known::sure(&format!("ship{i}"), State::Idle, false))
        .collect();
    let text = "13 sessions · 0 need you";
    fails(
        run(&[paint(&[(0, text)])], Some(&all)),
        "rule 3: top bar says 0 hidden",
    );
    let text = "13 sessions · 0 need you · +1 hidden";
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
fn rule_3_a_ship_past_twelve_is_counted_in_any_state() {
    // The ship that goes is a working one if the thirteenth is finished, or the thirteenth if it
    // is limited; either way the bar counts one.
    for (state, word) in [(State::Limit, "limit"), (State::Done, "done")] {
        let k = twelve_and(state);
        let ship = format!("ship12 {word}");
        let need = if state == State::Done { 1 } else { 0 };
        let counted = format!("13 sessions · {need} need you · +1 hidden");
        let rows = [(0, counted.as_str()), (4, ship.as_str())];
        assert_eq!(run(&[paint(&rows)], Some(&k)), Ok(()), "{state:?}");
        let silent = format!("13 sessions · {need} need you");
        let rows = [(0, silent.as_str()), (4, ship.as_str())];
        fails(
            run(&[paint(&rows)], Some(&k)),
            "rule 3: top bar says 0 hidden",
        );
    }
    // A label may be missing for a ship that is not drawn, so none is demanded past twelve.
    let k = twelve_and(State::Done);
    let bar = "13 sessions · 1 need you · +1 hidden";
    assert_eq!(run(&[paint(&[(0, bar)])], Some(&k)), Ok(()));
}
