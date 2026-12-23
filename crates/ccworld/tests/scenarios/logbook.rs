//! Stories for the logbook: what a run of ccworld leaves on disk about its sessions. It must
//! not know how the file is laid out, beyond that no text of a session is in it.

use ccworld::logbook::{Entry, Kind};

use super::world::{PID, SID, World, start};

/// Hook payload for `event` with `extra` fields after the common ones.
fn payload(w: &World, event: &str, extra: &str) -> String {
    format!("{{{}{extra}}}", w.common(event))
}

/// Each entry as its kind, its time after `start()` in milliseconds and whether it is about
/// the story's session.
fn told(entries: &[Entry]) -> Vec<(Kind, u64, bool)> {
    entries
        .iter()
        .map(|e| (e.kind, e.at_ms - start(), e.id.as_deref() == Some(SID)))
        .collect()
}

/// A session that works, waits for a permission, works again, finishes and ends leaves those
/// entries, each at the time its state began, and nothing of what it said.
#[test]
fn a_session_from_work_to_its_end_is_logged_state_by_state() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    w.hook(&payload(
        &w,
        "UserPromptSubmit",
        r#","prompt":"mend the nets""#,
    ));
    w.advance(2_000);
    w.hook(&payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{"command":"trawl"}"#,
    ));
    w.advance(2_000);
    w.hook(&payload(
        &w,
        "PostToolUse",
        r#","tool_name":"Bash","tool_input":{"command":"trawl"},"tool_response":{},"tool_use_id":"toolu_01P""#,
    ));
    w.advance(2_000);
    w.hook(&payload(&w, "Stop", ""));
    w.advance(2_000);
    w.remove_session(PID);
    w.advance(3_000);

    let (entries, text) = w.logbook();
    let kinds: Vec<Kind> = entries.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Opened,
            Kind::Arrived,
            Kind::Working,
            Kind::Blocked,
            Kind::Working,
            Kind::Finished,
            Kind::Left,
        ]
    );
    let told = told(&entries);
    assert_eq!(
        told.get(..4),
        Some(
            &[
                (Kind::Opened, 0, false),
                (Kind::Arrived, 1_000, true),
                (Kind::Working, 2_000, true),
                (Kind::Blocked, 4_000, true),
            ][..]
        )
    );
    // Work after the prompt began no earlier than the answer, not at the turn's start.
    assert_eq!(told.get(4), Some(&(Kind::Working, 6_200, true)));
    assert_eq!(told.get(5), Some(&(Kind::Finished, 8_000, true)));
    let left = told.get(6).map(|t| t.1);
    assert!(
        left.is_some_and(|t| (10_200..=13_000).contains(&t)),
        "{left:?}"
    );
    for secret in ["harbour", "/srv", "Bash", "nets", "trawl"] {
        assert!(!text.contains(secret), "{secret} is in {text}");
    }
}

/// A restart with the session as it was adds no entry for it, and one that ended while
/// ccworld was closed is logged as left when ccworld opens.
#[test]
fn a_restart_logs_only_what_changed_while_ccworld_was_closed() {
    let mut w = World::new("idle", start() - 5_000, true);
    w.tick_at(start());
    w.advance(2_000);
    w.hook(&payload(
        &w,
        "PermissionRequest",
        r#","tool_name":"Bash","tool_input":{}"#,
    ));
    w.advance(2_000);
    w.restart();
    w.advance(3_000);
    let of_session = |w: &World| {
        let (entries, _) = w.logbook();
        let mine = entries.into_iter().filter(|e| e.id.is_some());
        mine.map(|e| e.kind).collect::<Vec<_>>()
    };
    assert_eq!(of_session(&w), [Kind::Arrived, Kind::Blocked]);

    w.remove_session(PID);
    w.restart();
    let opened = w.now.get();
    w.advance(3_000);
    assert_eq!(of_session(&w), [Kind::Arrived, Kind::Blocked, Kind::Left]);
    let (entries, _) = w.logbook();
    let left = entries.iter().find(|e| e.kind == Kind::Left);
    assert_eq!(left.map(|e| e.at_ms), Some(opened));
}
