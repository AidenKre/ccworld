//! Tests for `sources`, each inside its own `TempDir`.

use super::*;
use crate::claude::settings::install;
use crate::claude::statusline_input::StatuslineSnapshot;
use crate::events::{EventLine, encode};
use crate::model::types::UsageWindow;
use crate::statusline::encode_snapshot;
use crate::testutil::TempDir;
use std::cell::{Cell, RefCell};
use std::fs;
use std::io::Write;
use std::rc::Rc;

const NOW: u64 = 1_700_000_100_000;
const STARTED_MS: u64 = 1_700_000_000_000;
const CWD: &str = "/w/a";

struct Rig {
    dir: TempDir,
    paths: Paths,
    alive: Rc<RefCell<BTreeSet<u32>>>,
    calls: Rc<Cell<u32>>,
    seen_s: Rc<RefCell<Vec<u64>>>,
    /// While set, the probe fails.
    failing: Rc<Cell<bool>>,
}

fn rig() -> Rig {
    let dir = TempDir::new("sources");
    let home = dir.path().to_path_buf();
    let paths = Paths {
        claude_dir: home.join(".claude"),
        state_dir: home.join("state"),
        config_dir: home.join("config"),
        home,
    };
    Rig {
        dir,
        paths,
        alive: Rc::new(RefCell::new(BTreeSet::new())),
        calls: Rc::new(Cell::new(0)),
        seen_s: Rc::new(RefCell::new(Vec::new())),
        failing: Rc::new(Cell::new(false)),
    }
}

impl Rig {
    fn sources(&self, cheap: bool) -> Sources {
        let alive = Rc::clone(&self.alive);
        let calls = Rc::clone(&self.calls);
        let seen_s = Rc::clone(&self.seen_s);
        let failing = Rc::clone(&self.failing);
        let probe: Probe = Box::new(move |pids, now_s| {
            calls.set(calls.get() + 1);
            seen_s.borrow_mut().push(now_s);
            if failing.get() {
                return None;
            }
            Some(
                pids.iter()
                    .filter(|p| alive.borrow().contains(p))
                    .map(|&p| (p, STARTED_MS / 1000))
                    .collect(),
            )
        });
        Sources::new(
            self.paths.clone(),
            probe,
            cheap,
            Slow::new(self.paths.clone()),
        )
    }

    /// A session file for `pid` and `id` in `CWD`; `live` says whether the probe finds it.
    fn session(&self, pid: u32, id: &str, live: bool) {
        let text =
            format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"{CWD}","startedAt":{STARTED_MS}}}"#);
        self.dir
            .write(&format!(".claude/sessions/{pid}.json"), &text);
        if live {
            self.alive.borrow_mut().insert(pid);
        }
    }

    fn drop_session(&self, pid: u32) {
        fs::remove_file(self.paths.sessions_dir().join(format!("{pid}.json"))).unwrap();
        self.alive.borrow_mut().remove(&pid);
    }

    fn derived_transcript(&self, id: &str) -> PathBuf {
        transcript_candidates(&self.paths.projects_dir(), Path::new(CWD), id)[0].clone()
    }

    fn append(path: &Path, line: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        writeln!(f, "{line}").unwrap();
    }

    fn event(&self, id: &str, name: &str, transcript: Option<&str>) {
        let line = encode(&EventLine {
            ts_ms: NOW,
            event: name.to_string(),
            session_id: id.to_string(),
            transcript_path: transcript.map(str::to_string),
            ..EventLine::default()
        });
        let path = self.paths.events_dir().join(format!("{id}.jsonl"));
        Self::append(&path, line.trim_end());
    }

    fn reply(path: &Path, model: &str) {
        let line = format!(
            r#"{{"type":"assistant","message":{{"id":"m-{model}","model":"{model}","usage":{{"input_tokens":5,"output_tokens":7}}}}}}"#
        );
        Self::append(path, &line);
    }
}

fn model_of(snap: &Snapshot, id: &str) -> Option<String> {
    snap.transcripts.get(id)?.model.clone()
}

#[test]
fn the_first_poll_gathers_the_live_session_and_everything_about_it() {
    let r = rig();
    r.session(11, "s1", true);
    r.session(12, "s2", false);
    r.event("s1", "Stop", None);
    Rig::reply(&r.derived_transcript("s1"), "claude-x");
    r.dir.write(
        "state/statusline/s1.json",
        &encode_snapshot(&StatuslineSnapshot {
            session_id: "s1".to_string(),
            ts_ms: NOW,
            usage: Usage {
                five_hour: Some(UsageWindow {
                    used_pct: 40,
                    resets_at_s: NOW / 1000 + 3600,
                }),
                seven_day: None,
            },
        }),
    );
    let text = install(&ccworld_json::parse("{}").unwrap(), "/opt/ccworld", false)
        .value
        .to_pretty();
    r.dir.write(".claude/settings.json", &text);
    let snap = r.sources(false).poll(NOW);
    assert_eq!(snap.now_ms, NOW);
    let ids: Vec<&str> = snap
        .sessions
        .iter()
        .map(|s| s.session_id.as_str())
        .collect();
    assert_eq!(ids, ["s1"]);
    assert_eq!(snap.alive, BTreeSet::from([11]));
    assert_eq!(snap.events.len(), 1);
    assert_eq!(snap.events[0].event, "Stop");
    assert_eq!(model_of(&snap, "s1").as_deref(), Some("claude-x"));
    assert_eq!(snap.transcripts.len(), 1);
    assert_eq!(snap.usage.unwrap().five_hour.unwrap().used_pct, 40);
    assert!(snap.hooks_installed);
    assert_eq!(snap.points.keys().collect::<Vec<_>>(), ["s1"]);
    assert!(snap.focused.is_empty());
}

#[test]
fn events_are_read_on_every_poll() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "Start", None);
    let mut s = r.sources(false);
    assert_eq!(s.poll(NOW).events.len(), 1);
    r.event("s1", "Stop", None);
    assert_eq!(s.poll(NOW + 1).events.len(), 1);
    r.event("s1", "Stop", None);
    assert_eq!(s.poll(NOW + 2).events.len(), 1);
    assert_eq!(s.poll(NOW + 3).events.len(), 0);
}

#[test]
fn the_session_directory_is_read_once_a_second() {
    let r = rig();
    r.session(11, "s1", true);
    let mut s = r.sources(false);
    assert_eq!(s.poll(NOW).sessions.len(), 1);
    r.session(12, "s2", true);
    assert_eq!(s.poll(NOW + 999).sessions.len(), 1);
    assert_eq!(s.poll(NOW + 1000).sessions.len(), 2);
}

#[test]
fn a_probe_costing_a_ps_runs_every_ten_seconds() {
    let r = rig();
    r.session(11, "s1", true);
    let mut s = r.sources(false);
    s.poll(NOW);
    assert_eq!(r.calls.get(), 1);
    s.poll(NOW + 9_999);
    assert_eq!(r.calls.get(), 1);
    s.poll(NOW + 10_000);
    assert_eq!(r.calls.get(), 2);
}

#[test]
fn eleven_polls_a_second_apart_probe_twice() {
    let r = rig();
    r.session(11, "s1", true);
    let mut s = r.sources(false);
    for i in 0..=10 {
        s.poll(NOW + i * 1000);
    }
    assert_eq!(r.calls.get(), 2);
}

#[test]
fn a_cheap_probe_runs_every_second() {
    let r = rig();
    r.session(11, "s1", true);
    let mut s = r.sources(true);
    s.poll(NOW);
    s.poll(NOW + 999);
    assert_eq!(r.calls.get(), 1);
    s.poll(NOW + 1000);
    assert_eq!(r.calls.get(), 2);
}

#[test]
fn a_new_session_file_is_probed_at_once() {
    let r = rig();
    r.session(11, "s1", true);
    let mut s = r.sources(false);
    s.poll(NOW);
    r.session(12, "s2", true);
    let snap = s.poll(NOW + 1000);
    assert_eq!(r.calls.get(), 2);
    assert_eq!(snap.alive, BTreeSet::from([11, 12]));
}

#[test]
fn a_session_end_event_is_probed_at_once() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "Start", None);
    let mut s = r.sources(false);
    assert_eq!(s.poll(NOW).alive, BTreeSet::from([11]));
    r.alive.borrow_mut().clear();
    r.event("s1", "SessionEnd", None);
    let snap = s.poll(NOW + 1);
    assert_eq!(r.calls.get(), 2);
    assert!(snap.alive.is_empty());
    assert_eq!(snap.sessions.len(), 0);
}

#[test]
fn transcript_facts_come_only_when_they_changed() {
    let r = rig();
    r.session(11, "s1", true);
    let path = r.derived_transcript("s1");
    Rig::reply(&path, "m1");
    let mut s = r.sources(false);
    assert_eq!(model_of(&s.poll(NOW), "s1").as_deref(), Some("m1"));
    assert!(s.poll(NOW + 1000).transcripts.is_empty());
    Rig::reply(&path, "m2");
    assert_eq!(model_of(&s.poll(NOW + 2000), "s1").as_deref(), Some("m2"));
}

#[test]
fn a_vanished_session_drops_its_reader() {
    let r = rig();
    r.session(11, "s1", true);
    Rig::reply(&r.derived_transcript("s1"), "m1");
    let mut s = r.sources(false);
    s.poll(NOW);
    assert_eq!(s.sizes().1, 1);
    r.drop_session(11);
    s.poll(NOW + 1000);
    assert_eq!(s.sizes().1, 0);
}

#[test]
fn the_hook_transcript_path_is_used_when_derived_ones_do_not_exist() {
    let r = rig();
    r.session(11, "s1", true);
    let odd = r.paths.projects_dir().join("custom/s1.jsonl");
    Rig::reply(&odd, "from-hook");
    let named = format!("{}/x/../custom/s1.jsonl", r.paths.projects_dir().display());
    r.event("s1", "Start", Some(&named));
    let snap = r.sources(false).poll(NOW);
    assert_eq!(model_of(&snap, "s1").as_deref(), Some("from-hook"));
}

#[test]
fn the_hook_transcript_path_wins_over_a_derived_one() {
    let r = rig();
    r.session(11, "s1", true);
    Rig::reply(&r.derived_transcript("s1"), "derived");
    let odd = r.paths.projects_dir().join("custom/s1.jsonl");
    Rig::reply(&odd, "from-hook");
    r.event("s1", "Start", Some(odd.to_str().unwrap()));
    let snap = r.sources(false).poll(NOW);
    assert_eq!(model_of(&snap, "s1").as_deref(), Some("from-hook"));
}

#[test]
fn a_hook_path_outside_the_projects_directory_is_ignored() {
    let r = rig();
    r.session(11, "s1", true);
    let outside = r.dir.path().join("other/s1.jsonl");
    Rig::reply(&outside, "stolen");
    let escaping = format!("{}/../other/s1.jsonl", r.paths.projects_dir().display());
    r.event("s1", "Start", Some(outside.to_str().unwrap()));
    r.event("s1", "Stop", Some(&escaping));
    let snap = r.sources(false).poll(NOW);
    assert!(snap.transcripts.is_empty());
    assert_eq!(snap.events.len(), 2);
}

#[test]
fn a_session_without_a_transcript_has_no_reader_until_it_appears() {
    let r = rig();
    r.session(11, "s1", true);
    let mut s = r.sources(false);
    assert!(s.poll(NOW).transcripts.is_empty());
    assert_eq!(s.sizes().1, 0);
    Rig::reply(&r.derived_transcript("s1"), "late");
    assert_eq!(model_of(&s.poll(NOW + 1000), "s1").as_deref(), Some("late"));
}

#[test]
fn a_session_id_unfit_for_a_path_gets_no_reader() {
    let r = rig();
    r.session(11, "../evil", true);
    let mut s = r.sources(false);
    s.poll(NOW);
    assert_eq!(s.sizes().1, 0);
}

#[test]
fn a_thousand_sessions_coming_and_going_leave_readers_sized_by_the_live_ones() {
    let r = rig();
    let mut s = r.sources(false);
    for i in 0..1000u32 {
        let pid = 10_000 + i;
        let id = format!("s{i}");
        r.session(pid, &id, true);
        Rig::reply(&r.derived_transcript(&id), "m");
        let snap = s.poll(NOW + u64::from(i) * 1000);
        assert_eq!(snap.sessions.len(), 1);
        assert!(s.sizes().1 <= 1);
        r.drop_session(pid);
    }
    s.poll(NOW + 1_000_000);
    assert_eq!(s.sizes().1, 0);
}

#[test]
fn clean_resolves_dots_by_text() {
    assert_eq!(clean(Path::new("/a/./b/../c")), PathBuf::from("/a/c"));
}

#[test]
fn due_fires_at_the_interval_and_when_the_clock_goes_back() {
    assert!(due(None, 5, 10));
    assert!(!due(Some(5), 14, 10));
    assert!(due(Some(5), 15, 10));
    assert!(due(Some(5), 4, 10));
}

#[test]
fn the_probe_is_given_the_time_in_whole_seconds() {
    let r = rig();
    r.session(11, "s1", true);
    r.sources(false).poll(NOW + 789);
    assert_eq!(*r.seen_s.borrow(), [NOW / 1000]);
}

#[test]
fn a_sibling_directory_sharing_the_projects_prefix_is_ignored() {
    let r = rig();
    r.session(11, "s1", true);
    let evil = r.paths.claude_dir.join("projects-evil/s1.jsonl");
    Rig::reply(&evil, "evil");
    Rig::reply(&r.paths.projects_dir().join("keep/other.jsonl"), "m");
    r.event("s1", "Start", Some(evil.to_str().unwrap()));
    assert_eq!(r.sources(false).poll(NOW).transcripts.len(), 0);
}

#[test]
fn a_relative_hook_path_is_ignored() {
    let r = rig();
    r.session(11, "s1", true);
    Rig::reply(&r.paths.projects_dir().join("keep/other.jsonl"), "m");
    r.event("s1", "Start", Some("projects/keep/other.jsonl"));
    assert_eq!(r.sources(false).poll(NOW).transcripts.len(), 0);
}

#[cfg(unix)]
#[test]
fn a_symlinked_component_cannot_lead_out_of_the_projects_directory() {
    let r = rig();
    r.session(11, "s1", true);
    let outside = r.dir.path().join("outside");
    Rig::reply(&outside.join("s1.jsonl"), "stolen");
    fs::create_dir_all(r.paths.projects_dir()).unwrap();
    let link = r.paths.projects_dir().join("link");
    std::os::unix::fs::symlink(&outside, &link).unwrap();
    r.event("s1", "Start", Some(link.join("s1.jsonl").to_str().unwrap()));
    assert_eq!(r.sources(false).poll(NOW).transcripts.len(), 0);
}

#[test]
fn a_failed_probe_keeps_the_live_sessions_and_spares_their_event_files() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "PermissionRequest", None);
    let events = r.paths.events_dir().join("s1.jsonl");
    fs::File::options()
        .write(true)
        .open(&events)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000))
        .unwrap();
    let mut s = r.sources(false);
    s.poll(NOW);
    let tracked = s.sizes().0;
    assert_eq!(tracked, 1);
    r.failing.set(true);
    let snap = s.poll(NOW + 60_000);
    assert_eq!(r.calls.get(), 2, "the probe ran and failed");
    assert_eq!(snap.alive, BTreeSet::from([11]));
    assert_eq!(snap.sessions.len(), 1);
    assert_eq!(s.sizes().0, tracked);
    assert!(events.exists(), "a live session's events were pruned");
}

/// Backdates `path` so that pruning finds it stale.
fn backdate(path: &Path) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000))
        .unwrap();
}

#[test]
fn a_probe_that_fails_from_the_first_poll_spares_events_until_one_succeeds() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "PermissionRequest", None);
    let events = r.paths.events_dir().join("s1.jsonl");
    backdate(&events);
    r.failing.set(true);
    let mut s = r.sources(false);
    s.poll(NOW);
    s.poll(NOW + 60_000);
    assert!(events.exists(), "pruned by an answer that was never given");
    // The probe works again and finds the session gone: now its stale events go.
    r.failing.set(false);
    r.alive.borrow_mut().clear();
    s.poll(NOW + 120_000);
    assert!(!events.exists(), "a dead session's stale events stayed");
}

#[test]
fn a_probe_that_keeps_failing_stops_showing_sessions_but_spares_their_events() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "PermissionRequest", None);
    let events = r.paths.events_dir().join("s1.jsonl");
    backdate(&events);
    let mut s = r.sources(false);
    assert_eq!(s.poll(NOW).alive, BTreeSet::from([11]));
    r.failing.set(true);
    let mut shown = Vec::new();
    for i in 1..=PROBE_FAILURE_LIMIT {
        shown.push(s.poll(NOW + u64::from(i) * 60_000).alive.len());
    }
    // Two failures keep the last answer; the third gives it up.
    assert_eq!(shown, [1, 1, 0]);
    assert!(events.exists(), "a session's file is on disk, so its events stay");
    // One good answer ends the failing streak.
    r.failing.set(false);
    assert_eq!(s.poll(NOW + 600_000).alive, BTreeSet::from([11]));
}

#[test]
fn a_failing_probe_still_prunes_events_of_a_session_with_no_file() {
    let r = rig();
    r.session(11, "s1", true);
    r.event("s1", "Stop", None);
    r.event("gone", "Stop", None);
    let (kept, gone) = (
        r.paths.events_dir().join("s1.jsonl"),
        r.paths.events_dir().join("gone.jsonl"),
    );
    backdate(&kept);
    backdate(&gone);
    r.failing.set(true);
    let mut s = r.sources(false);
    for i in 0..=PROBE_FAILURE_LIMIT {
        s.poll(NOW + u64::from(i) * 60_000);
    }
    assert!(kept.exists());
    assert!(!gone.exists(), "pruning never resumed");
}
