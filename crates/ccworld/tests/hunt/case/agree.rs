//! Agreement tests: a short run of the real app whose steps the oracle follows, so that the
//! screen is held to the oracle's state after each step. Each one proves a transition the
//! oracle models (spec lines R12 to R15) against the app, before a long run can turn a wrong
//! model into a false alarm.

use super::*;
use crate::steps::{Line, Motif};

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
fn a_stop_with_agents_out_ends_the_turn_until_the_next() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::StopBg),
        Step::Wait(1_500),
        hook(0, Ev::ResolveSub),
        Step::Wait(1_500),
        line(0, Line::Tool),
        Step::Wait(1_500),
        hook(0, Ev::StopBg),
        Step::Wait(1_500),
        file(0, FileKind::Busy),
        Step::Wait(1_500),
        hook(0, Ev::StopBg),
        Step::Wait(1_500),
        file(0, FileKind::Idle),
        Step::Wait(6_500),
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
        // Each minute is mostly jumped: one check falls before it ends and one after.
        Step::Wait(5_000),
        Step::Jump(45),
        Step::Wait(15_000),
        hook(0, Ev::Prompt),
        hook(0, Ev::FailRate),
        line(0, Line::Tool),
        Step::Jump(50),
        Step::Wait(15_000),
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

/// Plays the walk motif drawn from `seed` alone: the oracle must keep its say to the end and the
/// rules must judge the screen against it.
fn agree_walk(seed: u64) {
    let _ = take_judged();
    let mut steps = Motif::Walk.expand(&mut ccworld::world::rng::Rng::new(seed));
    steps.push(Step::Wait(3_000));
    assert_eq!(run_case(&steps), None, "seed {seed}");
    let judged = take_judged();
    assert!(judged.lost.is_empty(), "seed {seed}: {:?}", judged.lost);
    assert!(judged.tally.judged > 20, "seed {seed}: {:?}", judged.tally);
}

#[test]
fn a_session_walked_between_states_is_followed_to_the_end() {
    for seed in 0..6 {
        agree_walk(seed);
    }
}

/// A limited session, then `after` once the limit line has been read.
fn limited_then(after: &[Step]) {
    let mut steps = vec![hook(0, Ev::Prompt), line(0, Line::Limit), Step::Wait(3_000)];
    steps.extend_from_slice(after);
    steps.push(Step::Wait(3_000));
    agree(&steps);
}

#[test]
fn a_prompt_begins_a_turn_that_ends_a_plan_limits_hold() {
    limited_then(&[hook(0, Ev::Prompt)]);
    limited_then(&[hook(0, Ev::Prompt), hook(0, Ev::Stop)]);
}

#[test]
fn a_stop_a_failure_a_resume_and_a_restart_leave_a_session_limited() {
    limited_then(&[hook(0, Ev::Stop)]);
    limited_then(&[hook(0, Ev::Fail)]);
    limited_then(&[hook(0, Ev::Resume), start(0)]);
}

#[test]
fn a_limited_session_that_asks_is_blocked_and_limited_again_when_answered() {
    limited_then(&[
        hook(0, Ev::Permission),
        Step::Wait(1_500),
        hook(0, Ev::Resolve),
        Step::Wait(1_500),
    ]);
    limited_then(&[
        hook(0, Ev::Question),
        Step::Wait(1_500),
        hook(0, Ev::Stop),
        Step::Wait(1_500),
    ]);
}

#[test]
fn a_newer_error_line_takes_a_session_out_of_its_limit() {
    limited_then(&[line(0, Line::Error), Step::Wait(2_500), hook(0, Ev::Stop)]);
}

#[test]
fn a_limit_ends_at_its_reset_and_a_limit_line_waits_behind_a_prompt() {
    limited_then(&[Step::Jump(3_700), Step::Wait(1_000)]);
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::Permission),
        Step::Wait(1_500),
        line(0, Line::Limit),
        Step::Wait(3_000),
        hook(0, Ev::Resolve),
        Step::Wait(2_000),
    ]);
}

#[test]
fn a_done_or_an_errored_session_can_be_limited() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::Stop),
        Step::Wait(1_000),
        line(0, Line::Limit),
        Step::Wait(3_000),
        line(0, Line::Error),
        Step::Wait(3_000),
        line(0, Line::Limit),
        Step::Wait(3_000),
    ]);
}

#[test]
fn a_finished_or_errored_session_that_asks_is_blocked_and_one_that_fails_in_error() {
    agree(&[
        hook(0, Ev::Prompt),
        hook(0, Ev::Stop),
        Step::Wait(1_000),
        hook(0, Ev::Permission),
        Step::Wait(1_000),
        hook(0, Ev::Fail),
        Step::Wait(1_000),
        hook(0, Ev::Permission),
        Step::Wait(1_000),
        hook(0, Ev::Stop),
        Step::Wait(1_000),
        hook(0, Ev::Fail),
        Step::Wait(1_000),
        hook(0, Ev::Stop),
        Step::Wait(1_000),
    ]);
}

#[test]
fn a_crowd_of_thirteen_is_followed_whatever_state_it_is_given() {
    for seed in 0..6 {
        let _ = take_judged();
        let mut steps = Motif::Crowd.expand(&mut ccworld::world::rng::Rng::new(seed));
        steps.push(Step::Wait(20_000));
        assert_eq!(run_case(&steps), None, "seed {seed}");
        let judged = take_judged();
        assert!(judged.lost.is_empty(), "seed {seed}: {:?}", judged.lost);
        assert!(judged.tally.judged > 100, "seed {seed}: {:?}", judged.tally);
        // The crowd is judged at rest, where no ship's label is let off: most of the 100 ticks
        // of the last wait.
        assert!(judged.at_rest > 90, "seed {seed}: {}", judged.at_rest);
    }
}

/// Runs `steps` as they are, then waits; the run must break no rule and the oracle must keep its say.
fn agree_run(steps: &[Step]) {
    let _ = take_judged();
    let mut all = steps.to_vec();
    all.push(Step::Wait(3_000));
    assert_eq!(run_case(&all), None);
    let judged = take_judged();
    assert!(judged.lost.is_empty(), "{:?}", judged.lost);
    assert!(judged.tally.judged > 30, "{:?}", judged.tally);
}

#[test]
fn a_restart_finds_every_session_in_the_state_it_was_left_in() {
    agree_run(&[
        start(0),
        start(1),
        start(2),
        Step::Wait(6_000),
        hook(0, Ev::Prompt),
        hook(1, Ev::Permission),
        hook(2, Ev::Prompt),
        hook(2, Ev::Stop),
        Step::Wait(3_000),
        Step::Restart,
        Step::Wait(8_000),
        hook(1, Ev::Resolve),
        hook(2, Ev::Fail),
        Step::Wait(3_000),
    ]);
}

#[test]
fn a_restart_finds_a_limited_or_an_errored_session_and_a_session_at_rest() {
    agree_run(&[
        start(0),
        start(1),
        start(2),
        Step::Wait(6_000),
        hook(0, Ev::Prompt),
        hook(1, Ev::Prompt),
        line(0, Line::Limit),
        line(1, Line::Error),
        Step::Wait(3_000),
        Step::Restart,
        Step::Wait(8_000),
        hook(0, Ev::Prompt),
        Step::Wait(2_000),
    ]);
}

#[test]
fn a_turn_finished_half_an_hour_before_a_restart_is_at_anchor() {
    agree_run(&[
        start(0),
        hook(0, Ev::Prompt),
        hook(0, Ev::Stop),
        Step::Wait(6_000),
        Step::Jump(1_900),
        Step::Restart,
        Step::Wait(8_000),
    ]);
}

#[test]
fn a_cleared_session_is_a_new_session_that_rests() {
    agree_run(&[
        start(0),
        start(1),
        Step::Wait(6_000),
        hook(0, Ev::Prompt),
        hook(1, Ev::Permission),
        Step::Wait(2_000),
        Step::Clear { slot: 0 },
        Step::Clear { slot: 1 },
        Step::Wait(8_000),
        hook(0, Ev::Prompt),
        hook(1, Ev::Permission),
        Step::Wait(3_000),
        Step::Clear { slot: 1 },
        hook(1, Ev::Stop),
        Step::Wait(3_000),
    ]);
}

#[test]
fn clearing_a_limited_session_lifts_its_limit() {
    agree_run(&[
        start(0),
        Step::Wait(6_000),
        hook(0, Ev::Prompt),
        line(0, Line::Limit),
        Step::Wait(3_000),
        Step::Clear { slot: 0 },
        Step::Wait(8_000),
        Step::Restart,
        Step::Wait(8_000),
        Step::Clear { slot: 2 },
    ]);
}
