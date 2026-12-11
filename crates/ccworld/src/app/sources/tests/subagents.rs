//! The output of a session's subagents counts towards its rate, from the files on disk to the
//! figure the UI draws.

use super::*;
use crate::model::fleet::Fleet;
use crate::model::types::Session;

/// Ten seconds before `NOW`, so inside the rate's span.
const RECENT: &str = "2023-11-14T22:14:50.000Z";
/// Fifteen minutes before `NOW`, so outside the rate's span.
const LONG_AGO: &str = "2023-11-14T22:00:00.000Z";

/// A reply line as Claude Code writes it, in the main transcript or a subagent's.
pub(super) fn line(side: bool, id: &str, ts: &str, model: &str, input: u64, output: u64) -> String {
    format!(
        r#"{{"type":"assistant","isSidechain":{side},"timestamp":"{ts}","gitBranch":"{model}-branch","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":{input},"output_tokens":{output}}}}}}}"#
    )
}

/// A file of the subagent folder of session `id`.
fn agent_file(r: &Rig, id: &str, name: &str) -> PathBuf {
    r.derived_transcript(id)
        .with_extension("")
        .join("subagents")
        .join(name)
}

/// A live session whose own last reply, of `output` tokens, is long past.
fn quiet_session(r: &Rig, pid: u32, id: &str, output: u64) {
    r.session(pid, id, true);
    let reply = line(
        false,
        &format!("main-{id}"),
        LONG_AGO,
        "main-model",
        5,
        output,
    );
    Rig::append(&r.derived_transcript(id), &reply);
}

fn ship(fleet: &Fleet, id: &str, now: u64) -> Session {
    let view = fleet.view(now);
    view.ships.into_iter().find(|s| s.id == id).unwrap()
}

#[test]
fn a_writing_subagent_gives_a_quiet_session_a_rate() {
    let r = rig();
    quiet_session(&r, 11, "s1", 900);
    let mut s = r.sources(false);
    let mut fleet = Fleet::new(BTreeMap::new(), STARTED_MS);
    fleet.update(&s.poll(NOW));
    assert_eq!(ship(&fleet, "s1", NOW).tokens_per_min, 0);

    // One reply on two lines, in a file that appears while the session is quiet.
    let reply = line(true, "a1", RECENT, "side-model", 7000, 600);
    let file = agent_file(&r, "s1", "agent-a1.jsonl");
    Rig::append(&file, &reply);
    Rig::append(&file, &reply);
    fleet.update(&s.poll(NOW + 5_000));
    assert_eq!(ship(&fleet, "s1", NOW + 5_000).tokens_per_min, 600);
}

#[test]
fn a_subagent_changes_nothing_but_the_rate() {
    let r = rig();
    quiet_session(&r, 11, "s1", 100);
    quiet_session(&r, 12, "s2", 300);
    let mut s = r.sources(false);
    let mut fleet = Fleet::new(BTreeMap::new(), STARTED_MS);
    fleet.update(&s.poll(NOW - 5_000));
    let before = ship(&fleet, "s1", NOW - 5_000).activity;
    let file = agent_file(&r, "s1", "agent-a1.jsonl");
    Rig::append(&file, &line(true, "a1", RECENT, "side-model", 7000, 600));
    let error = format!(
        r#"{{"type":"assistant","isSidechain":true,"timestamp":"{RECENT}","isApiErrorMessage":true,"error":"overloaded"}}"#
    );
    Rig::append(&file, &error);
    let snap = s.poll(NOW);
    assert_eq!(snap.transcripts["s1"].api_error, None);
    fleet.update(&snap);
    let one = ship(&fleet, "s1", NOW);
    assert_eq!(one.tokens_per_min, 600);
    assert_eq!(one.activity, before);
    assert_eq!(one.model.as_deref(), Some("main-model"));
    assert_eq!(one.branch.as_deref(), Some("main-model-branch"));
    assert_eq!(one.context.map(|c| c.used_tokens), Some(5));
    assert_eq!(one.usage_share_pct, Some(25));
}

#[test]
fn a_damaged_subagent_file_leaves_the_sessions_own_rate() {
    let r = rig();
    r.session(11, "s1", true);
    let own = line(false, "main", RECENT, "main-model", 5, 300);
    Rig::append(&r.derived_transcript("s1"), &own);
    Rig::append(
        &agent_file(&r, "s1", "agent-a1.jsonl"),
        "{\"type\":\"assistant\",",
    );
    let mut s = r.sources(false);
    let mut fleet = Fleet::new(BTreeMap::new(), STARTED_MS);
    fleet.update(&s.poll(NOW));
    assert_eq!(ship(&fleet, "s1", NOW).tokens_per_min, 300);

    let reply = line(true, "a2", RECENT, "side-model", 1, 600);
    Rig::append(&agent_file(&r, "s1", "agent-a2.jsonl"), &reply);
    fleet.update(&s.poll(NOW + 5_000));
    assert_eq!(ship(&fleet, "s1", NOW + 5_000).tokens_per_min, 900);
}
