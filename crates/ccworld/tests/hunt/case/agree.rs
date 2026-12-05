//! Agreement tests: a short run of the real app whose steps the oracle follows, so that the
//! screen is held to the oracle's state after each step. Each one proves a transition the
//! oracle models (spec lines R12 to R15) against the app, before a long run can turn a wrong
//! model into a false alarm.

use super::*;
use crate::steps::Line;

fn start(slot: u8) -> Step {
    Step::Start { slot, name: slot }
}

fn hook(slot: u8, ev: Ev) -> Step {
    Step::Hook { slot, ev }
}

fn file(slot: u8, kind: FileKind) -> Step {
    Step::File { slot, kind }
}

fn line(slot: u8, line: Line) -> Step {
    Step::Transcript { slot, line }
}

/// Runs `steps` after a first session starts and its sail-in settles; the run must break no
/// rule, the oracle must keep its say to the end, and the rules must have judged the ticks.
fn agree(steps: &[Step]) {
    let _ = take_judged();
    let mut all = vec![start(0), Step::Wait(6_000)];
    all.extend_from_slice(steps);
    all.push(Step::Wait(3_000));
    assert_eq!(run_case(&all), None);
    let judged = take_judged();
    assert!(judged.lost.is_empty(), "{:?}", judged.lost);
    assert!(judged.tally.judged > 30, "{:?}", judged.tally);
}

#[test]
fn parallel_prompts_are_answered_one_by_one() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::Permission),
        hook(0, Ev::PermissionB),
        Step::Wait(1_500),
        hook(0, Ev::Resolve),
        Step::Wait(1_500),
        hook(0, Ev::ResolveB),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_subagents_result_does_not_clear_the_main_prompt() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::Plan),
        hook(0, Ev::PermissionSub),
        hook(0, Ev::ResolveSub),
        Step::Wait(1_500),
        hook(0, Ev::Resolve),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_stopped_subagent_clears_its_own_prompt_only() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::PermissionSub),
        Step::Wait(1_500),
        hook(0, Ev::SubStop),
        Step::Wait(1_500),
    ]);
}

#[test]
fn two_questions_need_two_answers() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::Question),
        hook(0, Ev::Question),
        Step::Wait(1_500),
        hook(0, Ev::Resolve),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_notice_blocks_and_any_result_clears_it() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::PermNote),
        Step::Wait(1_500),
        hook(0, Ev::ResolveFail),
        Step::Wait(1_500),
        hook(0, Ev::Stop),
        Step::Wait(1_500),
        hook(0, Ev::PermNote),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_stop_with_background_tasks_leaves_the_session_working() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::StopBg),
        Step::Wait(1_500),
        hook(0, Ev::Stop),
        Step::Wait(1_500),
        hook(0, Ev::Fail),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_session_start_by_source_is_idle_or_working() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::Permission),
        hook(0, Ev::Resume),
        Step::Wait(1_500),
        hook(0, Ev::Stop),
        hook(0, Ev::CompactStart),
        Step::Wait(1_500),
        hook(0, Ev::Clear),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_rate_limit_becomes_an_error_after_a_silent_minute() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::FailRate),
        Step::Wait(30_000),
        Step::Wait(35_000),
        hook(0, Ev::Prompt),
        hook(0, Ev::FailRate),
        line(0, Line::Tool),
        Step::Wait(70_000),
    ]);
}

#[test]
fn a_working_session_whose_file_goes_idle_is_anchored() {
    agree(&[
        hook(0, Ev::Prompt),
        file(0, FileKind::Idle),
        Step::Wait(10_000),
        hook(0, Ev::Prompt),
        file(0, FileKind::Idle),
        hook(0, Ev::Resolve),
        Step::Wait(10_000),
    ]);
}

#[test]
fn the_clocks_run_by_the_runs_clock_in_both_directions() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::FailRate),
        Step::Jump(61),
        Step::Wait(1_500),
        hook(0, Ev::Prompt),
        hook(0, Ev::Permission),
        Step::Jump(-30),
        hook(0, Ev::Resolve),
        Step::Wait(1_500),
        hook(0, Ev::Stop),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_plan_limit_lifts_when_the_clock_passes_its_reset() {
    agree(&[
        hook(0, Ev::Prompt),
        line(0, Line::Limit),
        Step::Wait(2_000),
        Step::Jump(3_700),
        Step::Wait(1_500),
    ]);
}

#[test]
fn events_for_a_session_that_has_not_started_wait_for_its_start() {
    let _ = take_judged();
    let steps = [
        hook(1, Ev::Permission),
        hook(1, Ev::Stop),
        start(0),
        Step::Wait(3_000),
        start(1),
        Step::Wait(6_000),
        hook(1, Ev::Prompt),
        Step::Wait(3_000),
    ];
    assert_eq!(run_case(&steps), None);
    let judged = take_judged();
    assert!(judged.lost.is_empty(), "{:?}", judged.lost);
    assert!(judged.tally.judged > 30, "{:?}", judged.tally);
}

#[test]
fn a_damaged_session_file_takes_its_ship_away() {
    let _ = take_judged();
    let steps = [
        start(0),
        start(1),
        Step::Wait(6_000),
        file(1, FileKind::Garbage(5)),
        Step::Wait(15_000),
        start(1),
        Step::Wait(6_000),
        file(0, FileKind::Torn(7)),
        Step::Wait(15_000),
    ];
    assert_eq!(run_case(&steps), None);
    let judged = take_judged();
    assert!(judged.lost.is_empty(), "{:?}", judged.lost);
    assert!(judged.tally.judged > 100, "{:?}", judged.tally);
}

#[test]
fn a_compaction_line_in_the_transcript_changes_nothing() {
    agree(&[
        hook(0, Ev::Prompt),
        line(0, Line::Compact),
        Step::Wait(3_000),
        hook(0, Ev::Stop),
        line(0, Line::Compact),
        Step::Wait(3_000),
    ]);
}

#[test]
fn a_limit_followed_by_a_small_burst_of_lines_still_limits_the_session() {
    agree(&[
        line(0, Line::Limit),
        line(0, Line::Huge(900)),
        Step::Wait(3_000),
    ]);
}

#[test]
fn a_reply_ends_a_rate_limits_wait_and_an_idle_note_after_it_ends_the_turn() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::FailRate),
        line(0, Line::Tool),
        Step::Wait(3_000),
        hook(0, Ev::IdleNote),
        Step::Wait(3_000),
    ]);
}
