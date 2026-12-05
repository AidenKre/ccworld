//! Stories for the states a fleet can be in: none, many, a plan waiting, an error, ended, and
//! sessions that start and end while ccworld runs. It must not know how the world is built.

use ccworld_term::Key;

use super::world::{PANEL_ROW, PID, State, World, start};

/// Session ids of the extra sessions, distinct from the world's own.
fn sid(n: u32) -> String {
    format!("5e55a0a1-0000-4000-8000-0000000{n:05}")
}

/// Hook payload for `event` with `extra` fields after the common ones.
fn payload(w: &World, event: &str, extra: &str) -> String {
    format!("{{{}{extra}}}", w.common(event))
}

/// R36: with no session files the top bar counts none and the panel says nothing is running.
#[test]
fn an_empty_fleet_says_so_in_the_bar_and_the_panel() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.remove_session(PID);
    w.tick_at(start());
    w.advance(10_000);
    w.sees(0, "usage unknown · 0 sessions · 0 t/s · 0 need you");
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    w.press(Key::Tab);
    w.press(Key::Char('j'));
    w.press(Key::Enter);
    w.advance(2_000);
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    assert_eq!(w.term.screen.notices(), []);
}

/// R12: a plan waiting for approval is a blocked ship that names the plan, counts as needing
/// the person, and sends one notice; approving it clears all three.
#[test]
fn a_plan_waiting_for_approval_is_shown_counted_and_cleared_by_approval() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    w.advance(1_000);
    let ask = payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"ExitPlanMode","tool_input":{"plan":"1. Mend the nets","planFilePath":"/srv/harbour/plan.md"}"#,
    );
    w.hook(&ask);
    w.advance(3_000);
    w.is(State::Blocked);
    w.shows("harbour plan");
    w.sees(PANEL_ROW, "plan ready for approval");
    w.sees(0, "usage unknown · 1 session · 0 t/s · 1 need you");
    let notices = w.term.screen.notices().to_vec();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].title, "harbour needs you");

    w.is_unknown();
    let approved = payload(
        &w,
        "PostToolUse",
        r#","tool_name":"ExitPlanMode","tool_input":{},"tool_response":{"plan":"1. Mend the nets"},"tool_use_id":"toolu_01P""#,
    );
    w.hook(&approved);
    w.advance(2_000);
    w.sees(0, "0 need you");
    assert!(w.term.screen.find("plan ready").is_none());
    assert_eq!(w.term.screen.notices(), notices);
}

/// R50: a failed turn turns the ship to error with the cause on the panel, counts it, and
/// sends one notice.
#[test]
fn a_failed_turn_shows_the_error_and_sends_one_notice() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    let prompt = payload(&w, "UserPromptSubmit", r#","prompt":"haul the sails""#);
    w.hook(&prompt);
    w.advance(2_000);
    w.is(State::Working);
    let fail = payload(
        &w,
        "StopFailure",
        r#","error":"server_error","error_details":"500 Internal Server Error","last_assistant_message":"API Error: 500""#,
    );
    w.hook(&fail);
    w.is_unknown();
    w.advance(3_000);
    w.is(State::Error);
    w.shows("harbour error");
    w.sees(PANEL_ROW, "error");
    w.sees(0, "usage unknown · 1 session · 0 t/s · 1 need you");
    w.advance(10_000);
    let notices = w.term.screen.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(notices[0].title, "harbour stopped with an error");
    assert!(notices[0].body.contains("error"), "{notices:?}");
}

/// R10: a session that ends with `SessionEnd` and whose file is gone leaves the sea; the bar
/// counts none and the panel says nothing is running.
#[test]
fn an_ended_session_leaves_the_bar_the_labels_and_the_panel() {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    w.advance(3_000);
    w.shows("harbour");
    w.sees(0, "1 session");
    let end = payload(&w, "SessionEnd", r#","reason":"prompt_input_exit""#);
    w.hook(&end);
    w.remove_session(PID);
    w.advance(3_000);
    w.sees(0, "usage unknown · 0 sessions · 0 t/s · 0 need you");
    w.sees(PANEL_ROW + 1, "no Claude Code sessions running");
    w.advance(30_000);
    assert!(
        (1..PANEL_ROW).all(|r| !w.row(r).contains("harbour")),
        "{}",
        w.brief("a label of the ended session is still shown", &[])
    );
}

/// R10: sessions starting and ending while ccworld runs change the count and the labels at
/// each step.
#[test]
fn sessions_starting_and_ending_while_running_change_the_count_and_labels() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(3_000);
    w.sees(0, "1 session ·");
    w.other_session(42, &sid(1), "lantern", "busy", w.now.get());
    w.advance(3_000);
    w.sees(0, "2 sessions");
    w.shows("lantern");
    w.shows("harbour");
    w.other_session(43, &sid(2), "anchorage", "idle", w.now.get());
    w.advance(3_000);
    w.sees(0, "3 sessions");
    w.shows("anchorage");
    w.remove_session(42);
    w.advance(3_000);
    w.sees(0, "2 sessions");
    w.remove_session(PID);
    w.advance(30_000);
    w.sees(0, "1 session ·");
    w.shows("anchorage");
    assert!(
        (1..PANEL_ROW).all(|r| !w.row(r).contains("lantern") && !w.row(r).contains("harbour")),
        "{}",
        w.brief("an ended session is still labelled", &[])
    );
}

/// R35: more sessions than fit show a capped crowd and say in the top bar how many anchored
/// ones are out of sight.
#[test]
fn more_sessions_than_fit_show_a_cap_and_count_the_hidden_anchored() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    for n in 0..14_u32 {
        w.other_session(
            100 + n,
            &sid(n),
            &format!("pier{n:02}"),
            "idle",
            w.now.get(),
        );
    }
    w.advance(10_000);
    w.sees(0, "15 sessions");
    w.sees(0, "+3 anchored");
}
