//! Rule 3's count of the ships past twelve, as `+N hidden` in the top bar (R35), whatever state
//! they are in, and the labels rules 2 and 3 expect of ships the cap may hide.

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
    fails(said(&bar(" · +3 hidden")), "rule 3: top bar says 3 hidden");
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
    // A finished or limited thirteenth ranks below twelve working ships, so it is the one
    // hidden: the bar counts it and no label may name it.
    for (state, word) in [(State::Limit, "limit"), (State::Done, "done")] {
        let k = twelve_and(state);
        let need = u8::from(state == State::Done);
        let counted = format!("13 sessions · {need} need you · +1 hidden");
        let bar = [(0, counted.as_str())];
        assert_eq!(run(&[paint(&bar)], Some(&k)), Ok(()), "{state:?}");
        let silent = format!("13 sessions · {need} need you");
        fails(
            run(&[paint(&[(0, silent.as_str())])], Some(&k)),
            "rule 3: top bar says 0 hidden",
        );
        let ship = format!("ship12 {word}");
        fails(
            run(&[paint(&[bar[0], (4, ship.as_str())])], Some(&k)),
            "rule 3: \"ship12\" is hidden past twelve but its label says",
        );
    }
}

#[test]
fn rule_3_a_ship_the_cap_surely_draws_keeps_its_label_past_twelve() {
    // One finished ship and twelve at anchor: the cut falls among the anchored ones.
    let mut k: Vec<Known> = (0..13)
        .map(|i| Known::sure(&format!("ship{i}"), State::Idle, false))
        .collect();
    k[0].state = State::Done;
    let bar = "13 sessions · 1 need you · +1 hidden";
    assert_eq!(
        run(&[paint(&[(0, bar), (4, "ship0 done")])], Some(&k)),
        Ok(())
    );
    fails(
        run(&[paint(&[(0, bar)])], Some(&k)),
        "rule 3: \"ship0\" is Done but no label says so",
    );
    // Eleven working and two finished: either finished ship may be the hidden one, so neither
    // label is demanded.
    let mut k = twelve_and(State::Done);
    k[11].state = State::Done;
    let bar = "13 sessions · 2 need you · +1 hidden";
    assert_eq!(
        run(&[paint(&[(0, bar), (4, "ship11 done")])], Some(&k)),
        Ok(())
    );
}

#[test]
fn rule_2_a_blocked_ship_the_cap_may_hide_needs_no_label() {
    // Eight blocked and five in error rank alike, so any of them may be the one hidden.
    let mut k: Vec<Known> = (0..13)
        .map(|i| Known::sure(&format!("ship{i}"), State::Blocked, false))
        .collect();
    for s in &mut k[8..] {
        s.state = State::Error;
    }
    let bar = "13 sessions · 13 need you · +1 hidden";
    assert_eq!(run(&[paint(&[(0, bar)])], Some(&k)), Ok(()));
    // With an idle thirteenth instead, every blocked ship is drawn and keeps its label.
    k[12].state = State::Idle;
    let bar = "13 sessions · 12 need you · +1 hidden";
    fails(
        run(&[paint(&[(0, bar)])], Some(&k)),
        "rule 2: blocked \"ship0\" has no blocked label",
    );
}
