//! A working session that shows no sign of life for ten minutes says so on its ship and its
//! panel, until the next sign, and says the same after a restart.

use std::fs::{self, File};
use std::time::{Duration, UNIX_EPOCH};

use ccworld::app::run::TICK_MS;

use super::world::{PANEL_ROW, World, iso, start};

/// The quiet time, in milliseconds.
const TEN_MINUTES: u64 = 600_000;

/// A world whose `harbour` began a turn at `start()`.
fn at_work() -> World {
    let mut w = World::new("busy", start() - 5_000, true);
    w.tick_at(start());
    hook(&w, "UserPromptSubmit", r#""prompt":"mend the nets""#);
    w.advance(1_000);
    w
}

fn hook(w: &World, event: &str, rest: &str) {
    w.hook(&format!("{{{},{rest}}}", w.common(event)));
}

/// Whether a row of the picture, where the ships and their labels are, holds `words`. A label
/// goes on two lines, the name over the rest.
fn labelled(w: &World, words: &str) -> bool {
    (1..PANEL_ROW).any(|row| w.row(row).contains(words))
}

/// A finished `cargo test`, run by the session or by the subagent `agent`.
fn tool(w: &World, agent: Option<&str>) {
    let agent = agent.map_or_else(String::new, |a| format!(r#""agent_id":"{a}","#));
    let rest = format!(
        r#"{agent}"tool_name":"Bash","tool_input":{{"command":"cargo test"}},"tool_use_id":"toolu_01B""#
    );
    hook(w, "PostToolUse", &rest);
}

#[test]
fn ten_minutes_without_a_sign_turn_the_rate_into_quiet() {
    let mut w = at_work();
    tool(&w, None);
    let sign = w.now.get();
    w.advance(1_000);
    w.tick_at(sign + TEN_MINUTES - 1_000);
    assert!(labelled(&w, "0/min"));
    w.sees(PANEL_ROW, "harbour ── working: Bash cargo test");
    w.tick_at(sign + TEN_MINUTES);
    assert!(labelled(&w, "quiet 10m"));
    w.sees(PANEL_ROW, "harbour ── quiet 10m · working: Bash cargo test");
}

#[test]
fn a_subagents_event_ends_the_quiet_of_its_session_in_the_next_tick() {
    let mut w = at_work();
    hook(&w, "SubagentStart", r#""agent_id":"a1""#);
    w.advance(1_000);
    w.tick_at(w.now.get() + TEN_MINUTES);
    assert!(labelled(&w, "quiet 10m · 1 age"));
    tool(&w, Some("a1"));
    w.advance(TICK_MS);
    assert!(labelled(&w, "0/min · 1 agent"));
    w.sees(PANEL_ROW, "harbour ── working");
}

#[test]
fn a_new_transcript_line_ends_the_quiet() {
    let mut w = at_work();
    w.tick_at(w.now.get() + TEN_MINUTES);
    assert!(labelled(&w, "quiet 10m"));
    let line = format!(
        r#"{{"type":"system","subtype":"informational","timestamp":"{}"}}"#,
        iso((w.now.get() - start()) / 1000)
    );
    w.append_transcript(&line);
    w.advance(1_000);
    assert!(labelled(&w, "0/min"));
}

#[test]
fn a_restart_finds_the_same_words() {
    let mut w = at_work();
    w.append_transcript(&format!(
        r#"{{"type":"system","subtype":"informational","timestamp":"{}"}}"#,
        iso(30)
    ));
    // A subagent wrote last, at one minute: only its file's time says so.
    let folder = w.transcript().with_extension("").join("subagents");
    fs::create_dir_all(&folder).unwrap();
    let agent = folder.join("agent-a.jsonl");
    fs::write(&agent, "{\"type\":\"user\"}\n").unwrap();
    let written = UNIX_EPOCH + Duration::from_millis(start() + 60_000);
    let file = File::options().write(true).open(&agent).unwrap();
    file.set_modified(written).unwrap();
    w.advance(10_000);
    w.tick_at(start() + 60_000 + 18 * 60_000);
    let words = "harbour ── quiet 18m · working";
    assert!(labelled(&w, "quiet 18m"));
    w.sees(PANEL_ROW, words);

    w.restart();
    w.tick_at(w.now.get() + TICK_MS);
    w.sees(PANEL_ROW, words);
    // The ship sails in again first, and its label waits for it.
    w.advance(20_000);
    assert!(labelled(&w, "quiet 18m"));
    w.sees(PANEL_ROW, words);
}

/// Asks for a permission to run `cargo test`, for the session or its subagent `agent`, leaves it
/// waiting twelve minutes and approves it, as the session file alone tells. The time of the
/// approval.
fn approved_after_twelve_minutes(w: &mut World, agent: Option<&str>) -> u64 {
    let agent = agent.map_or_else(String::new, |a| format!(r#""agent_id":"{a}","#));
    let rest = format!(r#"{agent}"tool_name":"Bash","tool_input":{{"command":"cargo test"}}"#);
    hook(w, "PermissionRequest", &rest);
    w.session("waiting", w.now.get());
    w.advance(2_000);
    w.tick_at(w.now.get() + 12 * 60_000);
    let approved = w.now.get();
    w.session("busy", approved);
    w.advance(1_000);
    approved
}

/// Fails unless `harbour` shows its rate after the approval at `approved` and, with no sign
/// since, `quiet 10m` ten minutes on.
fn quiet_counts_from(w: &mut World, approved: u64) {
    assert!(labelled(w, "0/min"));
    assert!(!labelled(w, "quiet"));
    w.sees(PANEL_ROW, "harbour ── working");
    // The poll that read the approval came within a second of it.
    w.tick_at(approved + TEN_MINUTES + 1_000);
    assert!(labelled(w, "quiet 10m"));
    w.sees(PANEL_ROW, "harbour ── quiet 10m · working");
}

#[test]
fn an_approved_permission_is_not_quiet_until_ten_minutes_after() {
    let mut w = at_work();
    let approved = approved_after_twelve_minutes(&mut w, None);
    quiet_counts_from(&mut w, approved);
}

#[test]
fn a_subagents_approved_permission_is_not_quiet_either() {
    let mut w = at_work();
    let approved = approved_after_twelve_minutes(&mut w, Some("a1"));
    quiet_counts_from(&mut w, approved);
}

#[test]
fn a_wait_answered_without_hooks_is_not_quiet_either() {
    let mut w = World::new("busy", start() - 5_000, false);
    w.tick_at(start());
    w.append_transcript(&format!(
        r#"{{"type":"system","subtype":"informational","timestamp":"{}"}}"#,
        iso(0)
    ));
    w.advance(1_000);
    w.session("waiting", w.now.get());
    w.advance(2_000);
    w.tick_at(w.now.get() + 12 * 60_000);
    let approved = w.now.get();
    w.session("busy", approved);
    w.advance(1_000);
    quiet_counts_from(&mut w, approved);
}

#[test]
fn a_restart_keeps_the_time_of_a_session_answered_long_ago() {
    let mut w = at_work();
    let rest = r#""tool_name":"Bash","tool_input":{"command":"cargo test"}"#;
    hook(&w, "PermissionRequest", rest);
    w.advance(2_000);
    tool(&w, None);
    let answered = w.now.get();
    w.advance(1_000);
    w.tick_at(answered + 18 * 60_000);
    w.sees(PANEL_ROW, "harbour ── quiet 18m · working");
    w.restart();
    w.tick_at(w.now.get() + TICK_MS);
    w.sees(PANEL_ROW, "harbour ── quiet 18m · working");
}
