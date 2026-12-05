//! One story that runs the app's own clock through the trigger of each visible effect and
//! checks the words each one puts up and takes down, and that the frames stay inside the rule 6
//! budget once settled. It does not check that the effects are drawn. It must not know how the
//! world is built.

use super::rate_limit_line;
use super::world::{PANEL_ROW, PID, State, World, start};

/// Hook payload for `event` with `extra` fields after the common ones.
fn payload(w: &World, event: &str, extra: &str) -> String {
    format!("{{{}{extra}}}", w.common(event))
}

/// Every cell of the picture between the bars.
fn picture(w: &World) -> Vec<String> {
    (1..PANEL_ROW).map(|r| w.row(r)).collect()
}

/// R39, the words and rule 6 only: on a running clock each effect's trigger puts up its words
/// and they go again: a blocked ship's permission, an error, a plan limit and an ended session.
/// Rule 6 is kept on every settled frame throughout. That the effects are drawn (sail-in,
/// voyage, alarm and lamp, dories, flare, freeze, sail-off) is not checked here.
#[test]
fn effect_words_come_and_go_on_the_apps_clock_within_rule_6() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.know(&[("harbour", State::Idle, true)]);
    w.tick_at(start());
    w.advance(1_000);
    w.advance(8_000);
    w.shows("harbour");

    let prompt = payload(&w, "UserPromptSubmit", r#","prompt":"haul the sails""#);
    w.hook(&prompt);
    w.know_when(PANEL_ROW, "working", &[("harbour", State::Working, true)]);
    w.advance(10_000);
    w.sees(PANEL_ROW, "working");

    let ask = payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    );
    w.hook(&ask);
    w.know_when(0, "1 need you", &[("harbour", State::Blocked, true)]);
    w.advance(4_000);
    w.shows("harbour permission");
    let answered = payload(
        &w,
        "PostToolUse",
        r#","tool_name":"Bash","tool_input":{},"tool_response":{},"tool_use_id":"t1""#,
    );
    w.hook(&answered);
    w.know(&[("harbour", State::Working, true)]);
    w.advance(6_000);
    w.sees(0, "0 need you");
    assert!(w.term.screen.find("permission").is_none());

    let sub = payload(
        &w,
        "SubagentStart",
        r#","agent_id":"a1","agent_type":"Explore""#,
    );
    w.hook(&sub);
    w.advance(4_000);
    let done = payload(
        &w,
        "SubagentStop",
        r#","agent_id":"a1","agent_type":"Explore""#,
    );
    w.hook(&done);
    w.advance(6_000);
    w.sees(PANEL_ROW, "working");

    let fail = payload(
        &w,
        "StopFailure",
        r#","error":"server_error","error_details":"500","last_assistant_message":"API Error""#,
    );
    w.hook(&fail);
    w.know_when(0, "1 need you", &[("harbour", State::Error, true)]);
    w.advance(5_000);
    w.shows("harbour error");
    let again = payload(&w, "UserPromptSubmit", r#","prompt":"try again""#);
    w.hook(&again);
    w.know_when(0, "0 need you", &[("harbour", State::Working, true)]);
    w.advance(10_000);
    assert!(w.term.screen.find("harbour error").is_none());

    let resets = start() / 1000 + 2 * 3600;
    w.append_transcript(&rate_limit_line((w.now.get() - start()) / 1000, resets));
    w.know_when(0, "plan limit", &[("harbour", State::Limit, true)]);
    w.advance(4_000);
    w.shows("harbour limit");
    w.advance(6_000);

    let end = payload(&w, "SessionEnd", r#","reason":"prompt_input_exit""#);
    w.hook(&end);
    w.remove_session(PID);
    w.know_when(0, "0 sessions", &[]);
    w.event();
    w.advance(6_000);
    w.sees(0, "0 sessions");
    w.advance(20_000);
    assert!(picture(&w).iter().all(|r| !r.contains("harbour")));
}
