//! End-to-end stories in one process: hook payloads go in through `run_hook`, session files and
//! transcripts are written by hand, the real `App` and `Sources` tick on a clock the test
//! advances, and every byte ccworld writes to the terminal is played onto the strict
//! `testutil::Screen`. Each story then reads the words a person would see.
//!
//! Payloads and transcript lines use Claude Code's field names in its real key order, with
//! decoy keys before the real ones in transcript lines; every value is invented.

use ccworld::app::run::TICK_MS;
use ccworld_term::Key;
use ccworld_term::tty::LEAVE;
use world::{PANEL_ROW, SID, State, World, iso, start};

/// The rules every tick of every story must keep (`tests/rules`).
#[cfg(test)]
mod rules;

/// Stories for the keys: Tab, rename and settings.
#[cfg(test)]
#[path = "scenarios/screens.rs"]
mod screens;

/// One story through every visible effect on the app's own clock.
#[cfg(test)]
#[path = "scenarios/effects.rs"]
mod effects;

/// Stories for the fleet keys and leaving.
#[cfg(test)]
#[path = "scenarios/keys.rs"]
mod keys;

/// Stories for ambient motion and what its frames write.
#[cfg(test)]
#[path = "scenarios/ambient.rs"]
mod ambient;

/// Edge cases for the selection, queue and rename pieces the map keys use.
#[cfg(test)]
#[path = "scenarios/key_edges.rs"]
mod key_edges;

/// Stories where the map keys meet odd orderings of keys and session events.
#[cfg(test)]
#[path = "scenarios/key_races.rs"]
mod key_races;

/// Stories that check each effect is drawn.
#[cfg(test)]
#[path = "scenarios/drawn.rs"]
mod drawn;

/// How long each drawn effect may take to settle.
#[cfg(test)]
#[path = "scenarios/settle.rs"]
mod settle;

/// Stories for the settings screen's saving, hand edits and keys.
#[cfg(test)]
#[path = "scenarios/settings.rs"]
mod settings;

/// Stories for the window and the terminal.
#[cfg(test)]
#[path = "scenarios/terminal.rs"]
mod terminal;

/// Stories for the states a fleet can be in.
#[cfg(test)]
#[path = "scenarios/states.rs"]
mod states;

/// Stories for what the logbook keeps.
#[cfg(test)]
#[path = "scenarios/logbook.rs"]
mod logbook;

/// Stories for the watch, what happened in the last hours.
#[cfg(test)]
#[path = "scenarios/watch.rs"]
mod watch;

/// Stories for two sessions that edit one file.
#[cfg(test)]
#[path = "scenarios/clash.rs"]
mod clash;

/// Stories for a working session that shows no sign of life.
#[cfg(test)]
#[path = "scenarios/quiet.rs"]
mod quiet;

/// The world each story runs in. `cfg(test)` marks it as test support, where the bar lets an
/// unwrap fail a story as it would fail a test.
#[cfg(test)]
mod world;

/// R12, R34, R36: a session at work is a ship with a plain label, a working panel and no
/// one needed in the top bar, and the rules hold through half a minute of ambient frames.
#[test]
fn a_working_session_shows_as_working_on_every_view() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = format!(
        r#"{{{},"prompt":"mend the nets"}}"#,
        w.common("UserPromptSubmit")
    );
    w.hook(&prompt);
    w.advance(2_000);
    w.sees(PANEL_ROW, "harbour ── working");
    w.shows("harbour");
    w.is(State::Working);
    w.advance(30_000);
    w.sees(PANEL_ROW, "harbour ── working");
    w.sees(0, "usage unknown · 1 session · 0/min · 0 need you");
    assert_eq!(w.term.screen.notices(), []);
    assert!(
        w.term.screen.find("working").is_some(),
        "{}",
        w.brief("the panel does not say working", &[])
    );
}

/// R12, R34, R36, R50: a question shows on the ship and the top bar and sends one notice, and
/// its answer clears both without another.
#[test]
fn a_question_is_shown_counted_and_notified_once_until_answered() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    w.advance(1_000);
    let asked = w.now.get();
    let ask = format!(
        r#"{{{},"tool_name":"AskUserQuestion","tool_input":{{"questions":[{{"question":"Paint the hull red?","header":"Hull","options":[{{"label":"Red","description":"warm"}},{{"label":"Blue","description":"cool"}}],"multiSelect":false}}]}},"tool_use_id":"toolu_01Q"}}"#,
        w.common("PreToolUse")
    );
    w.hook(&ask);
    w.advance_to(asked + 40_000);
    w.is(State::Blocked);
    w.shows("harbour question 40s");
    w.sees(0, "usage unknown · 1 session · 0/min · 1 need you");
    let notices = w.term.screen.notices().to_vec();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].body, "question waiting");
    assert_eq!(notices[0].title, "harbour needs you");

    w.is_unknown();
    let answer = format!(
        r#"{{{},"tool_name":"AskUserQuestion","tool_input":{{"questions":[]}},"tool_response":{{"answers":{{"Paint the hull red?":"Red"}}}},"tool_use_id":"toolu_01Q"}}"#,
        w.common("PostToolUse")
    );
    w.hook(&answer);
    w.advance(1_000);
    w.shows("harbour");
    assert!(
        w.term.screen.find("question").is_none(),
        "{}",
        w.brief("question shown", &[])
    );
    w.sees(0, "usage unknown · 1 session · 0/min · 0 need you");
    assert_eq!(w.term.screen.notices(), notices);
}

/// R12, R50: a permission prompt is labelled at once, and its notice names the tool but never
/// the command, since it may show on a lock screen.
#[test]
fn a_permission_prompt_is_labelled_at_once_and_its_notice_hides_the_command() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = format!(
        r#"{{{},"prompt":"tidy the deck"}}"#,
        w.common("UserPromptSubmit")
    );
    w.hook(&prompt);
    w.advance(1_000);
    let command = "rm -rf /srv/harbour/old-nets";
    let ask = format!(
        r#"{{{},"tool_name":"Bash","tool_input":{{"command":"{command}","description":"Remove the old nets"}},"permission_suggestions":[{{"type":"addRules","rules":[{{"toolName":"Bash","ruleContent":"rm:*"}}],"behavior":"allow","destination":"localSettings"}}]}}"#,
        w.common("PermissionRequest")
    );
    w.hook(&ask);
    w.advance(TICK_MS);
    w.shows("harbour permission 0s");
    w.is(State::Blocked);
    w.advance(2 * TICK_MS);
    let notices = w.term.screen.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].body, "permission: Bash");
    for n in notices {
        let words = format!("{} {}", n.title, n.body);
        assert!(
            !words.contains("rm -rf") && !words.contains("old-nets"),
            "{n:?}"
        );
    }
}

/// R13, R16: without hooks the session file drives the ship: busy is working, a busy to idle
/// change is done, and looking at it (Enter, then the switch answered) anchors it.
#[test]
fn without_hooks_the_session_file_drives_the_ship_and_a_visit_anchors_it() {
    let mut w = World::new("idle", start() - 5_000, false);
    w.tick_at(start());
    w.sees(PANEL_ROW, "harbour ── idle 0s");
    w.is(State::Idle);
    w.advance(1_000);
    w.is_unknown();
    w.session("busy", w.now.get());
    w.advance(1_000);
    w.sees(PANEL_ROW, "harbour ── working");
    w.shows("harbour");
    w.advance(3_000);
    w.session("idle", w.now.get());
    w.advance(1_000);
    w.shows("harbour done 1s");
    w.is(State::Done);
    let want = vec![(0, "need you 1".to_string(), w.row(0))];
    assert!(
        w.row(0).contains(" · 1 need you"),
        "{}",
        w.brief("count", &want)
    );
    w.press(Key::Enter);
    w.advance(TICK_MS);
    w.shows("harbour done 1s");
    w.is_unknown();
    w.advance(TICK_MS);
    w.shows("harbour");
    assert!(
        w.term.screen.find("done").is_none(),
        "{}",
        w.brief("done shown", &[])
    );
    w.sees(PANEL_ROW, "harbour ── idle 0s");
    let want = vec![(0, "need you 0".to_string(), w.row(0))];
    assert!(
        w.row(0).contains(" · 0 need you"),
        "{}",
        w.brief("count", &want)
    );
}

/// R15: with hooks, a session the file shows idle with no event since is anchored after
/// 5 s, and not a millisecond before: an interrupt fires no `Stop`.
#[test]
fn with_hooks_an_idle_file_and_no_event_for_5_s_anchors_the_ship() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = format!(
        r#"{{{},"prompt":"coil the ropes"}}"#,
        w.common("UserPromptSubmit")
    );
    w.hook(&prompt);
    w.advance(2_000);
    w.sees(PANEL_ROW, "harbour ── working");
    let idle = w.now.get();
    w.session("idle", idle);
    w.advance(1_000);
    w.is(State::Working);
    w.advance_to(idle + 4_999);
    w.sees(PANEL_ROW, "harbour ── working");
    w.is_unknown();
    w.advance_to(idle + 5_000);
    w.sees(PANEL_ROW, "harbour ── idle 0s");
    w.sees(0, "usage unknown · 1 session · 0/min · 0 need you");
}

/// Decision 0197: a `Stop` while the file still says busy is not yet the turn's end, since the
/// person's own `Stop` hooks may send the agent back to work.
#[test]
fn a_stop_is_done_only_once_the_file_stops_saying_busy() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = format!(
        r#"{{{},"prompt":"coil the ropes"}}"#,
        w.common("UserPromptSubmit")
    );
    w.hook(&prompt);
    w.advance(2_000);
    let stop = format!("{{{}}}", w.common("Stop"));
    w.hook(&stop);
    w.advance(30_000);
    w.is(State::Working);
    w.sees(PANEL_ROW, "harbour ── working");
    w.is_unknown();
    w.session("idle", w.now.get());
    w.advance(1_200);
    w.is(State::Done);
    w.sees(PANEL_ROW, "harbour ── finished 31s ago");
    w.sees(0, "usage unknown · 1 session · 0/min · 1 need you");
}

/// Decision 0198: a turn that ends with agents out neither asks for the person nor reads as
/// working, and one that leaves only a shell behind has finished.
#[test]
fn a_turn_ending_with_work_running_says_what_still_runs() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = format!(
        r#"{{{},"prompt":"coil the ropes"}}"#,
        w.common("UserPromptSubmit")
    );
    w.hook(&prompt);
    w.advance(2_000);
    let stop = |w: &World, kind: &str| {
        format!(
            r#"{{{},"background_tasks":[{{"id":"b1","type":"{kind}"}}]}}"#,
            w.common("Stop")
        )
    };
    w.is_unknown();
    w.hook(&stop(&w, "subagent"));
    w.advance(30_000);
    w.is(State::Ended);
    w.sees(
        PANEL_ROW,
        "harbour ── turn ended 30s ago · 1 agent still working",
    );
    w.sees(0, "0 need you");
    w.is_unknown();
    w.hook(&stop(&w, "shell"));
    w.advance(2_000);
    w.sees(
        PANEL_ROW,
        "harbour ── turn ended 2s ago · 1 task still running",
    );
    w.sees(0, "1 need you");
}

/// A transcript `assistant` error line in Claude Code's key order, decoys first.
fn rate_limit_line(sec: u64, resets_at_s: u64) -> String {
    let decoy = r#""parentUuid":"p \"type\":\"user\",\"timestamp\":\"2001-01-01T00:00:00Z\",\"error\":\"server_error\"""#;
    let nested =
        r#""decoy":{"type":"user","timestamp":"2001-01-01T00:00:00Z","isApiErrorMessage":false}"#;
    let quota = format!(
        r#""quotaLimits":{{"status":"rejected","rateLimitType":"five_hour","resetsAt":{resets_at_s},"overageStatus":"rejected","overageDisabledReason":"org_level_disabled","isUsingOverage":false}}"#
    );
    format!(
        r#"{{{decoy},"isSidechain":false,"message":{{"id":"msg_e1","type":"message","role":"assistant","model":"<synthetic>",{nested},"content":[{{"type":"text","text":"limit reached"}}],"stop_reason":"stop_sequence","usage":{{"input_tokens":0,"output_tokens":0}}}},"requestId":"req_1","type":"assistant","uuid":"e-1","timestamp":"{}","sessionId":"{SID}","error":"rate_limit","apiErrorStatus":429,{quota},"isApiErrorMessage":true,"gitBranch":"main"}}"#,
        iso(sec)
    )
}

/// R14, R36: a rejected quota is a plan limit, not an error: the ship and the top bar say when
/// it resets, it is not counted as needing the person, and it sends one notice in all.
#[test]
fn a_plan_limit_shows_its_reset_without_asking_for_attention_and_notifies_once() {
    let mut w = World::new("busy", start() - 5_000, true);
    let resets = start() / 1000 + 2 * 3600;
    w.tick_at(start());
    w.advance(2_000);
    let line = rate_limit_line(2, resets);
    w.append_transcript(&line);
    w.advance(2_000);
    w.shows("harbour limit");
    w.is(State::Limit);
    w.sees(
        0,
        "plan limit · resets 05:00 · 1 session · 0/min · 0 need you",
    );
    w.append_transcript(&line);
    w.advance(3_000);
    let notices = w.term.screen.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].title, "Plan limit reached");
    assert_eq!(notices[0].body, "resets 05:00");
}

/// Quitting gives the terminal back: the last bytes written are `LEAVE`, and the alternate
/// screen is gone.
#[test]
fn q_quits_and_the_last_bytes_leave_the_alternate_screen() {
    // Idle, so the panel reads `idle Ns` and any frame drawn after `q` would differ.
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.is(State::Idle);
    assert!(w.term.screen.alt_screen());
    assert!(!w.term.screen.cursor_visible());
    let before = w.term.writes.len();
    w.press(Key::Char('q'));
    w.advance(2_000);
    assert!(w.app.quit_requested());
    assert_eq!(
        w.term.writes.len(),
        before,
        "nothing is drawn once q is read"
    );
    w.close();
    assert_eq!(w.term.writes[before..], [LEAVE.to_vec()]);
    assert!(!w.term.screen.alt_screen());
    assert!(w.term.screen.cursor_visible());
}

/// A termination signal ends the real loop at its first poll without drawing, and the terminal
/// is then given back with `LEAVE` last.
#[test]
fn a_termination_signal_ends_the_loop_and_the_screen_is_given_back() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    let before = w.term.writes.len();
    w.term.signalled = Some(15);
    w.run_loop();
    assert_eq!(
        w.term.writes.len(),
        before,
        "nothing is drawn after the signal"
    );
    w.close();
    assert_eq!(w.term.writes[before..], [LEAVE.to_vec()]);
    assert!(!w.term.screen.alt_screen());
}

/// A miss names its row and tick on a few lines, and the screen stays out of it.
#[test]
#[should_panic(
    expected = "row 0 lacks \"nonsense\" (tick 0, 1 differing rows)\nrow 0 want: contains"
)]
fn a_missed_row_check_panics_with_the_short_report() {
    let w = World::new("busy", start() - 5_000, true);
    w.sees(0, "nonsense");
}
