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
