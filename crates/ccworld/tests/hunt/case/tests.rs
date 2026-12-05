//! Tests of the run: a quiet run keeps every rule, damage is survived, a broken rule or a
//! panic is reported.

use super::*;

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
