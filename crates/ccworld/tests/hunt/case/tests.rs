//! Tests of the run: a quiet run keeps every rule, damage is survived, a broken rule or a
//! panic is reported.

use super::*;
use ccworld_term::Key;

use crate::steps::{Fault, FocusMode};

fn busy_with_a_question() -> Vec<Step> {
    vec![
        Step::Start { slot: 0, name: 0 },
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Hook {
            slot: 0,
            ev: Ev::Question,
        },
        Step::Wait(3_000),
    ]
}

#[test]
fn a_quiet_run_breaks_no_rule() {
    assert_eq!(run_case(&busy_with_a_question()), None);
}

#[test]
fn an_empty_run_breaks_no_rule() {
    assert_eq!(run_case(&[]), None);
}

#[test]
fn a_run_that_quits_gives_the_terminal_back() {
    let steps = [Step::Press(ccworld_term::Key::Char('q')), Step::Wait(1_000)];
    assert_eq!(run_case(&steps), None);
}

#[test]
fn damaged_files_and_a_dying_session_are_survived() {
    let steps = [
        Step::Start { slot: 1, name: 5 },
        Step::File {
            slot: 1,
            kind: FileKind::Torn(3),
        },
        Step::File {
            slot: 1,
            kind: FileKind::Garbage(4),
        },
        Step::Hook {
            slot: 1,
            ev: Ev::Junk(9),
        },
        Step::Gone {
            slot: 1,
            crash: true,
        },
        Step::Wait(12_000),
        Step::Gone {
            slot: 1,
            crash: false,
        },
        Step::Dir(DirMode::ReadOnly),
        Step::Dir(DirMode::IsFile),
        Step::Dir(DirMode::Normal),
        Step::Resize(20, 6),
        Step::Jump(-3_600),
        Step::Jump(86_400),
    ];
    assert_eq!(run_case(&steps), None);
}

#[test]
fn the_rules_are_kept_on_every_tick_of_a_run() {
    let mut case = Case::new();
    case.tick(start()).unwrap();
    case.apply(&Step::Start { slot: 0, name: 0 }).unwrap();
    let before = case.ticks;
    case.apply(&Step::Wait(1_000)).unwrap();
    assert_eq!(case.ticks - before, 5);
    assert!(case.term.screen.find("harbour").is_some());
}

#[test]
fn a_broken_rule_is_reported_and_a_panic_is_caught() {
    let mut case = Case::new();
    case.tick(start()).unwrap();
    // Something wrote over the strict screen's rules: bytes it rejects.
    case.term.writes.push(b"\x1b[999999;1H".to_vec());
    let err = case.tick(start() + 200).unwrap_err();
    assert!(err.starts_with("rule 1:"), "{err}");
    assert_eq!(rule_of(&err), "rule 1");
    assert_eq!(rule_of("panic: boom: twice"), "panic");
}

#[test]
fn a_world_is_removed_when_it_is_dropped_even_if_unwritable() {
    let path = {
        let case = Case::new();
        case.set_dir(DirMode::ReadOnly);
        case.tmp.0.clone()
    };
    assert!(!path.exists());
}

#[test]
fn a_jump_back_never_goes_below_one_second() {
    let mut case = Case::new();
    case.apply(&Step::Jump(i32::MIN)).unwrap();
    assert_eq!(case.now, 1_000);
}

#[test]
fn answering_a_wait_clears_it_whatever_the_tool() {
    for ev in [Ev::Permission, Ev::Question, Ev::Plan] {
        let steps = [
            Step::Start { slot: 0, name: 0 },
            Step::Hook {
                slot: 0,
                ev: Ev::Prompt,
            },
            Step::Hook { slot: 0, ev },
            Step::Hook {
                slot: 0,
                ev: Ev::Resolve,
            },
            Step::Wait(3_000),
        ];
        assert_eq!(run_case(&steps), None, "{ev:?}");
    }
}

#[test]
fn an_answer_carries_the_id_of_its_own_session_question() {
    // Two sessions ask; the one asked first is answered. The answer must name its own
    // question, not the latest one asked by anyone, or it clears nothing.
    let hook = |slot, ev| Step::Hook { slot, ev };
    let steps = [
        Step::Start { slot: 1, name: 1 },
        Step::Start { slot: 2, name: 2 },
        hook(2, Ev::Prompt),
        hook(1, Ev::Prompt),
        hook(2, Ev::Question),
        hook(1, Ev::Question),
        hook(2, Ev::Resolve),
        Step::Wait(1_120),
        Step::Focus(false),
    ];
    assert_eq!(run_case(&steps), None);
}

#[test]
fn a_question_asked_again_after_its_answer_is_a_new_event() {
    let ask = |ev| Step::Hook { slot: 0, ev };
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Wait(6_000),
        ask(Ev::Prompt),
        ask(Ev::Question),
        ask(Ev::Resolve),
        ask(Ev::Question),
        Step::Wait(3_000),
    ];
    assert_eq!(run_case(&steps), None);
}

#[test]
fn a_leap_forward_in_the_clock_is_not_held_to_the_frame_budget() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Wait(6_000),
        Step::Jump(86_400),
        Step::Wait(30_000),
        Step::Jump(-3_600),
        Step::Wait(30_000),
    ];
    assert_eq!(run_case(&steps), None);
}

#[test]
fn a_window_wider_than_the_picture_and_one_too_small_keep_every_rule() {
    let _ = take_judged();
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Hook {
            slot: 0,
            ev: Ev::Permission,
        },
        Step::Resize(190, 55),
        Step::Wait(6_000),
        Step::Resize(100, 30),
        Step::Wait(1_000),
        Step::Resize(136, 40),
        Step::Wait(6_000),
    ];
    assert_eq!(run_case(&steps), None);
    let judged = take_judged();
    // The blocked ship's label was read in the wide window and again at the picture's size.
    assert!(judged.tally.judged > 20, "{:?}", judged.tally);
    assert!(judged.lost.is_empty(), "{:?}", judged.lost);
}

#[test]
fn a_run_that_loses_its_oracle_says_why_and_still_counts_its_ticks() {
    let _ = take_judged();
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Dir(DirMode::ReadOnly),
        Step::Wait(1_000),
    ];
    assert_eq!(run_case(&steps), None);
    let judged = take_judged();
    assert_eq!(
        judged.lost.get("the state directory could not be written"),
        Some(&1)
    );
    assert!(judged.tally.ticks >= 5, "{:?}", judged.tally);
    assert_eq!(take_judged(), Judged::default());
}

fn hook_step(ev: Ev) -> Step {
    Step::Hook { slot: 0, ev }
}

/// Runs `steps` in a real case, then writes `count` identical notices to its terminal as if
/// the app had sent them, and says what the next tick's rules said. The first of them is
/// covered by the first entry, so a run of n entries allows n notices that are the same.
fn rule_5_after(steps: &[Step], count: usize) -> Result<(), String> {
    let mut case = Case::new();
    case.tick(start())?;
    for step in steps {
        case.apply(step)?;
    }
    for i in 0..count {
        let n = ccworld_term::Notification {
            id: format!("ccw-{i}"),
            title: "harbour finished".to_string(),
            body: "turn done".to_string(),
        };
        case.term
            .writes
            .push(ccworld_term::notify::notification_bytes(&n).unwrap());
    }
    case.tick(case.now + TICK_MS)
}

#[test]
fn a_second_stop_on_a_done_session_is_no_new_event_for_rule_5() {
    let once = [
        Step::Start { slot: 0, name: 0 },
        hook_step(Ev::Prompt),
        hook_step(Ev::Stop),
    ];
    let twice = [once.as_slice(), &[hook_step(Ev::Stop)]].concat();
    // One entry covers one notice; a second Stop on the done session adds no entry, so a
    // second identical notice for it is a repeat.
    assert_eq!(rule_5_after(&twice, 1), Ok(()));
    let err = rule_5_after(&twice, 3).expect_err("a second stop is not a new event");
    assert!(err.starts_with("rule 5"), "{err}");
    // A real second turn is one.
    let again = [
        once.as_slice(),
        &[hook_step(Ev::Prompt), hook_step(Ev::Stop)],
    ]
    .concat();
    assert_eq!(rule_5_after(&again, 2), Ok(()));
}

#[test]
fn a_lost_oracle_counts_each_step_that_can_notify() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Jump(5),
        hook_step(Ev::Stop),
        hook_step(Ev::Stop),
    ];
    assert_eq!(rule_5_after(&steps, 2), Ok(()));
}

#[test]
fn a_notice_repeated_across_a_resize_still_breaks_rule_5() {
    let notice = ccworld_term::notify::notification_bytes(&ccworld_term::Notification {
        id: "ccw-1".to_string(),
        title: "harbour needs you".to_string(),
        body: "question waiting".to_string(),
    })
    .unwrap();
    let mut case = Case::new();
    case.tick(start()).unwrap();
    case.term.writes.push(notice.clone());
    case.tick(start() + 200).unwrap();
    case.apply(&Step::Resize(60, 20)).unwrap();
    case.term.writes.push(notice);
    let err = case.tick(start() + 400).unwrap_err();
    assert!(err.starts_with("rule 5:"), "{err}");
}

fn started_and_idle() -> Case {
    let mut case = Case::new();
    case.tick(start()).unwrap();
    case.apply(&Step::Start { slot: 0, name: 0 }).unwrap();
    case.apply(&Step::Wait(8_000)).unwrap();
    case
}

#[test]
fn a_failed_switch_shows_its_reason_in_a_flash() {
    let mut case = started_and_idle();
    case.apply(&Step::Fault(Fault::SwitchFails(true))).unwrap();
    case.apply(&Step::Press(ccworld_term::Key::Enter)).unwrap();
    case.apply(&Step::Wait(400)).unwrap();
    assert!(
        case.term
            .screen
            .find("could not switch: no window answers")
            .is_some(),
        "{:?}",
        case.term.screen.find("could not switch")
    );
}

#[test]
fn a_switch_that_works_leaves_no_flash() {
    let mut case = started_and_idle();
    case.apply(&Step::Press(ccworld_term::Key::Enter)).unwrap();
    case.apply(&Step::Wait(400)).unwrap();
    assert!(case.term.screen.find("could not switch").is_none());
}

#[test]
fn a_click_on_a_notice_that_was_never_sent_changes_nothing_on_screen() {
    let mut case = started_and_idle();
    case.apply(&Step::FocusSession(2)).unwrap();
    case.apply(&Step::Wait(400)).unwrap();
    assert!(case.term.screen.find("harbour").is_some());
    assert!(case.term.screen.find("could not switch").is_none());
}

#[test]
fn the_remote_words_a_terminal_gives_are_shown() {
    let mut case = started_and_idle();
    let words = "no kitty socket";
    case.apply(&Step::Fault(Fault::Remote(words.into())))
        .unwrap();
    case.apply(&Step::Wait(400)).unwrap();
    assert!(case.term.screen.find(words).is_some());
}

#[test]
fn a_refused_frame_ends_the_run_and_the_terminal_is_given_back() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Fault(Fault::PresentFails),
        Step::Wait(1_000),
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
    ];
    let mut case = Case::new();
    assert_eq!(case.carry_out(&steps), Ok(()));
    assert!(case.over);
    assert!(!case.term.screen.alt_screen());
    assert_eq!(run_case(&steps), None);
}

#[test]
fn a_terminal_that_scales_text_keeps_every_rule_in_a_fine_window() {
    let steps = [
        Step::Fault(Fault::TextScale),
        Step::Start { slot: 0, name: 0 },
        Step::Resize(272, 80),
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Hook {
            slot: 0,
            ev: Ev::Permission,
        },
        Step::Wait(8_000),
        Step::Resize(273, 81),
        Step::Wait(1_000),
        Step::Resize(271, 79),
        Step::Wait(1_000),
    ];
    let _ = take_judged();
    assert_eq!(run_case(&steps), None);
    // The fine picture is found and held to rule 4 on every tick; the model is read again once the
    // window is back to the coarse picture.
    let tally = take_judged().tally;
    assert!(tally.fleet > 40 && tally.judged >= 1, "{tally:?}");
    assert!(tally.judged * 3 < tally.fleet, "{tally:?}");
}

#[test]
fn bytes_in_cuts_a_storm_and_every_fault_keep_every_rule() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Bytes {
            bytes: b"\x1b[A\x1bx\xe6\xb8\xafjk\xff\x9b2J".to_vec(),
            cut: 5,
        },
        Step::Storm(vec![(150, 45), (100, 30), (150, 45)]),
        Step::Wait(600),
        Step::Storm(vec![(136, 40), (140, 41), (136, 40)]),
        Step::Fault(Fault::Focus(FocusMode::Own)),
        Step::Hook {
            slot: 0,
            ev: Ev::Prompt,
        },
        Step::Hook {
            slot: 0,
            ev: Ev::Permission,
        },
        Step::Wait(2_000),
        Step::Fault(Fault::Focus(FocusMode::Never)),
        Step::Fault(Fault::NotifyFails(true)),
        Step::Hook {
            slot: 0,
            ev: Ev::Stop,
        },
        Step::FocusSession(0),
        Step::Wait(8_000),
        Step::Bytes {
            bytes: b"\x1b".to_vec(),
            cut: 1,
        },
        Step::Wait(1_000),
    ];
    assert_eq!(run_case(&steps), None);
}

#[test]
fn a_paste_that_quits_ends_the_run_with_the_terminal_given_back() {
    let steps = [
        Step::Start { slot: 0, name: 0 },
        Step::Bytes {
            bytes: b"jjjq".to_vec(),
            cut: 3,
        },
        Step::Wait(2_000),
        Step::Resize(150, 45),
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt-bug-1 (fixed in #63), B1 of the benchmark: a rename typed but not saved was written to the
/// names file when its session ended. Rule 9 reads the file, so with the bug the run fails.
#[test]
fn b1_a_rename_typed_and_not_saved_is_not_kept_when_its_session_ends() {
    let typed = "harbourz".chars().map(|c| Step::Press(Key::Char(c)));
    let mut steps = vec![
        Step::Start { slot: 0, name: 0 },
        Step::Wait(6_000),
        Step::Press(Key::Char('r')),
    ];
    steps.extend(typed);
    steps.extend([
        Step::Gone {
            slot: 0,
            crash: false,
        },
        Step::Wait(15_000),
    ]);
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 1038, shrunk: two sessions with one name, one of which changes state while the
/// other's label is up; the screen may show either state under the shared label.
#[test]
fn a_shared_name_may_show_the_state_a_mate_is_leaving() {
    let steps = [
        Step::Start { slot: 1, name: 2 },
        Step::Events {
            slot: 0,
            shape: crate::steps::EvShape::Bytes(vec![]),
        },
        Step::Start { slot: 0, name: 2 },
        Step::Wait(200),
        Step::Hook {
            slot: 0,
            ev: Ev::Stop,
        },
        Step::Wait(465),
        Step::Transcript {
            slot: 0,
            line: crate::steps::Line::Error,
        },
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 393, shrunk: a session that ended on an error and starts again before the app has
/// looked at the files is still on the screen as it was.
#[test]
fn a_session_that_comes_back_at_once_may_still_show_what_it_was() {
    use crate::steps::Line;
    let steps = [
        Step::Start { slot: 1, name: 1 },
        Step::Wait(4_852),
        Step::Transcript {
            slot: 1,
            line: Line::Error,
        },
        Step::File {
            slot: 1,
            kind: FileKind::Torn(0),
        },
        Step::Start { slot: 2, name: 0 },
        Step::Jump(-3),
        Step::Events {
            slot: 0,
            shape: crate::steps::EvShape::Line(0),
        },
        Step::File {
            slot: 2,
            kind: FileKind::Torn(0),
        },
        Step::Wait(212),
        Step::Start { slot: 1, name: 1 },
        Step::Transcript {
            slot: 0,
            line: Line::Model(0),
        },
    ];
    assert_eq!(run_case(&steps), None);
}

/// Hunt seed 863, shrunk by hand: after the oracle gives up, a ship changing zone five times in
/// seven seconds is still motion the budget does not hold.
#[test]
fn a_lost_oracle_still_takes_a_hook_for_a_ship_that_may_sail() {
    let hook = |slot, ev| Step::Hook { slot, ev };
    let steps = [
        Step::Start { slot: 1, name: 0 },
        Step::Start { slot: 1, name: 0 },
        Step::Wait(38_828),
        hook(0, Ev::Plan),
        Step::Wait(26_515),
        Step::Jump(-18_900),
        Step::Tear { slot: 0 },
        Step::Bytes {
            bytes: vec![],
            cut: 0,
        },
        Step::Start { slot: 0, name: 0 },
        Step::Events {
            slot: 0,
            shape: crate::steps::EvShape::Bytes(vec![]),
        },
        Step::Wait(5_001),
        Step::File {
            slot: 2,
            kind: FileKind::Torn(0),
        },
        Step::Bytes {
            bytes: vec![],
            cut: 0,
        },
        hook(0, Ev::Junk(0)),
        hook(0, Ev::Start),
        Step::Start { slot: 16, name: 13 },
        Step::Start { slot: 0, name: 1 },
        hook(0, Ev::Stop),
        Step::Wait(1_092),
        hook(0, Ev::Fail),
        Step::Wait(296),
        hook(1, Ev::Prompt),
        Step::Wait(283),
        hook(1, Ev::Stop),
        Step::Wait(1_329),
        hook(1, Ev::Permission),
        Step::Wait(276),
        Step::Transcript {
            slot: 1,
            line: crate::steps::Line::Limit,
        },
        Step::Wait(2_500),
        hook(1, Ev::Prompt),
        Step::Wait(557),
        Step::Wait(352),
    ];
    assert_eq!(run_case(&steps), None);
}
