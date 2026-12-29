//! The keeper's session in the fleet: not a ship, but still counted where its work and its
//! questions matter (docs/decisions/0043).

use std::path::PathBuf;

use super::tests::{START, ev, file, fleet, output, permission, snap};
use super::*;
use crate::model::notify::Notifier;
use crate::model::types::{Activity, BlockReason};

const KEEPER: u32 = 40;

/// A snapshot of `files` in which the session of pid [`KEEPER`] is the keeper's.
fn with_keeper(now_ms: u64, files: &[SessionFile], events: Vec<EventLine>) -> Snapshot {
    Snapshot {
        keeper: Some(KEEPER),
        ..snap(now_ms, files, events)
    }
}

/// A session called `keeper` working in `/srv/keeper`, whatever its pid.
fn named_keeper(id: &str, pid: u32) -> SessionFile {
    SessionFile {
        name: Some("keeper".to_owned()),
        cwd: PathBuf::from("/srv/keeper"),
        ..file(id, pid, true, u64::from(pid))
    }
}

#[test]
fn the_keeper_is_no_ship_but_a_session_called_keeper_in_its_folder_is() {
    let mut f = fleet();
    let files = [named_keeper("k", KEEPER), named_keeper("other", 7)];
    f.update(&with_keeper(START, &files, vec![]));
    let v = f.view(START);
    let ships: Vec<(&str, &str)> = v.ships.iter().map(|s| (&*s.id, &*s.name)).collect();
    assert_eq!(
        ships,
        [("other", "keeper")],
        "its own name, told apart from nothing"
    );
    let keeper = v.keeper.as_ref().unwrap();
    assert_eq!(
        (&*keeper.id, &*keeper.name, keeper.pid),
        ("k", KEEPER_NAME, KEEPER)
    );
    assert_eq!(v.total, 1, "the keeper is not counted with the sessions");
    assert!(v.hidden.is_empty());
    assert_eq!(v.session("k").map(|s| s.pid), Some(KEEPER));
    assert_eq!(v.session("other").map(|s| s.pid), Some(7));
    assert_eq!(v.sessions().count(), 2);
    f.update(&snap(START + 1, &files, vec![]));
    let v = f.view(START + 1);
    assert_eq!(
        (v.ships.len(), v.total, v.keeper),
        (2, 2, None),
        "no keeper on record"
    );
}

#[test]
fn the_keeper_stays_the_keeper_after_a_clear_gives_its_process_a_new_id() {
    let mut f = fleet();
    f.update(&with_keeper(START, &[file("k", KEEPER, true, 1)], vec![]));
    let cleared = [file("k2", KEEPER, true, 1), file("s", 7, true, 2)];
    let start = ev("k2", START + 1, "SessionStart");
    f.update(&with_keeper(START + 1, &cleared, vec![start]));
    let v = f.view(START + 1);
    assert_eq!(v.keeper.map(|k| k.id), Some("k2".to_owned()));
    assert_eq!(v.ships.iter().map(|s| &*s.id).collect::<Vec<_>>(), ["s"]);
}

#[test]
fn the_keepers_output_counts_in_every_share_and_it_has_its_own() {
    let now = START + 1_000;
    let mut f = fleet();
    let mut s = with_keeper(
        now,
        &[file("k", KEEPER, true, 1), file("a", 1, true, 2)],
        vec![],
    );
    s.transcripts.insert("k".to_owned(), output(&[(now, 300)]));
    s.transcripts.insert("a".to_owned(), output(&[(now, 100)]));
    f.update(&s);
    let v = f.view(now);
    assert_eq!(v.ships[0].usage_share_pct, Some(25));
    let keeper = v.keeper.unwrap();
    assert_eq!(keeper.usage_share_pct, Some(75));
    assert!(
        keeper.tokens_per_min > 0,
        "its rate is there for the top bar"
    );
}

#[test]
fn a_blocked_keeper_is_a_transition_and_a_notice_like_a_ship() {
    let mut f = fleet();
    let mut notifier = Notifier::new(START);
    f.update(&with_keeper(START, &[file("k", KEEPER, true, 1)], vec![]));
    let ask = permission("k", START + 10);
    let moved = f.update(&with_keeper(
        START + 20,
        &[file("k", KEEPER, true, 1)],
        vec![ask],
    ));
    let v = f.view(START + 20);
    let blocked = matches!(
        v.keeper.as_ref().unwrap().activity,
        Activity::Blocked {
            reason: BlockReason::Permission { .. },
            ..
        }
    );
    assert!(blocked, "{:?}", v.keeper);
    assert!(v.keeper.as_ref().unwrap().activity.needs_attention());
    let notices = notifier.decide(&moved, &v);
    assert_eq!(notices.len(), 1, "{moved:?}");
    assert_eq!(notices[0].session_id.as_deref(), Some("k"));
    assert_eq!(notices[0].pid, Some(KEEPER), "a click focuses the keeper");
}

#[test]
fn the_view_says_whether_the_user_started_the_keeper() {
    let mut f = fleet();
    let files = [file("k", KEEPER, true, 1)];
    f.update(&Snapshot {
        adopted: true,
        ..with_keeper(START, &files, vec![])
    });
    assert!(f.view(START).keeper_adopted);
    f.update(&with_keeper(START + 1, &files, vec![]));
    assert!(!f.view(START + 1).keeper_adopted);
}

/// The event `name` of the subagent `agent` of session `id` at `ts_ms`.
fn agent_ev(id: &str, ts_ms: u64, name: &str, agent: &str) -> EventLine {
    EventLine {
        agent_id: Some(agent.to_owned()),
        ..ev(id, ts_ms, name)
    }
}

#[test]
fn the_keepers_count_is_its_own_running_subagents_from_their_hooks() {
    let files = [file("k", KEEPER, true, 1), file("s", 7, true, 2)];
    let mut f = fleet();
    let count = |f: &mut Fleet, at: u64, events: Vec<EventLine>| {
        f.update(&with_keeper(at, &files, events));
        f.view(at).keeper.map(|k| k.subagents)
    };
    // Agents that started before ccworld did are told by the lines it replays.
    let running = ["a", "b", "c"].map(|a| agent_ev("k", START - 60_000, "SubagentStart", a));
    let theirs = agent_ev("s", START - 60_000, "SubagentStart", "z");
    let mut first = running.to_vec();
    first.push(theirs);
    assert_eq!(count(&mut f, START, first), Some(3));
    let stopped = agent_ev("k", START + 1, "SubagentStop", "a");
    assert_eq!(count(&mut f, START + 1, vec![stopped]), Some(2));
    // A turn that ends with agents still running keeps naming them.
    let ended = EventLine {
        background_tasks: 2,
        ..ev("k", START + 2, "Stop")
    };
    assert_eq!(count(&mut f, START + 2, vec![ended]), Some(2));
    let done = ev("k", START + 3, "Stop");
    let prompt = ev("k", START + 3, "UserPromptSubmit");
    assert_eq!(count(&mut f, START + 3, vec![prompt, done]), Some(0));
    f.update(&with_keeper(START + 4, &[file("s", 7, true, 2)], vec![]));
    assert_eq!(f.view(START + 4).keeper, None, "it ended");
}
