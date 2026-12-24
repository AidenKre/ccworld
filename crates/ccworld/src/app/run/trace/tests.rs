//! Tests for the lines a poll and a frame write: exact fields, the reasons, and that no
//! session text reaches the log.

use super::*;
use crate::claude::sessions::SessionFile;
use crate::debug::capture::capture;
use crate::events::EventLine;
use std::path::PathBuf;

fn states_of(pairs: &[(&str, &'static str)]) -> States {
    pairs
        .iter()
        .map(|(id, s)| ((*id).to_string(), *s))
        .collect()
}

fn ended(id: &str) -> EventLine {
    EventLine {
        session_id: id.to_string(),
        event: "SessionEnd".into(),
        ..EventLine::default()
    }
}

fn file_of(id: &str) -> SessionFile {
    SessionFile {
        pid: 7,
        session_id: id.to_string(),
        cwd: PathBuf::from("/work/ada/project"),
        name: None,
        name_source: None,
        status: None,
        started_at_ms: None,
        status_updated_at_ms: None,
    }
}

#[test]
fn every_activity_has_its_own_name() {
    let names = [
        activity_name(&Activity::Working),
        activity_name(&Activity::Blocked {
            reason: crate::model::types::BlockReason::Question,
            since_ms: 1,
        }),
        activity_name(&Activity::Done { since_ms: 1 }),
        activity_name(&Activity::Anchored { since_ms: 1 }),
        activity_name(&Activity::Limited {
            resets_at_s: 1,
            since_ms: 1,
        }),
        activity_name(&Activity::Error {
            message: "x".to_string(),
            since_ms: 1,
        }),
    ];
    assert_eq!(
        names,
        ["working", "blocked", "done", "anchored", "limited", "error"]
    );
}

#[test]
fn a_session_that_appears_is_added_with_its_state_and_a_short_id() {
    let got = capture(Level::Info, || {
        let after = states_of(&[("addxk1mm-long-tail", "working")]);
        report(&States::new(), &after, &Snapshot::default(), &[]);
    });
    let lines = got.find("sessions", "added", "addxk1mm");
    assert_eq!(lines.len(), 1, "{:?}", got.lines);
    assert!(lines[0].contains(r#""level":"info""#), "{}", lines[0]);
    assert!(
        lines[0].ends_with(r#""fields":{"id":"addxk1mm","state":"working","reason":"found"}}"#),
        "{}",
        lines[0]
    );
    assert!(!got.text().contains("long-tail"));
}

#[test]
fn a_session_taking_over_from_another_is_added_and_the_old_one_removed_as_restarted() {
    let got = capture(Level::Info, || {
        let before = states_of(&[("oldxk2mm-1", "done")]);
        let after = states_of(&[("newxk2mm-2", "working")]);
        let moved = [("oldxk2mm-1".to_string(), "newxk2mm-2".to_string())];
        report(&before, &after, &Snapshot::default(), &moved);
    });
    let added = got.find("sessions", "added", "newxk2mm");
    assert!(added[0].ends_with(r#""reason":"restarted"}}"#), "{added:?}");
    let removed = got.find("sessions", "removed", "oldxk2mm");
    assert!(
        removed[0].ends_with(r#""fields":{"id":"oldxk2mm","from":"done","reason":"restarted"}}"#),
        "{removed:?}"
    );
}

#[test]
fn a_session_that_goes_says_whether_it_ended_lost_its_process_or_its_file() {
    let got = capture(Level::Info, || {
        let before = states_of(&[
            ("endxk3m1", "working"),
            ("prcxk3m2", "done"),
            ("filxk3m3", "anchored"),
        ]);
        let snap = Snapshot {
            events: vec![ended("endxk3m1")],
            dead: ["prcxk3m2".to_owned()].into(),
            ..Snapshot::default()
        };
        report(&before, &States::new(), &snap, &[]);
    });
    for (id, reason) in [
        ("endxk3m1", "session_end"),
        ("prcxk3m2", "process_gone"),
        ("filxk3m3", "file_gone"),
    ] {
        let lines = got.find("sessions", "removed", id);
        assert_eq!(lines.len(), 1, "{id}");
        assert!(
            lines[0].ends_with(&format!(r#""reason":"{reason}"}}}}"#)),
            "{}",
            lines[0]
        );
    }
}

#[test]
fn a_state_change_names_both_states_and_the_hook_event_that_came_last() {
    let got = capture(Level::Info, || {
        let before = states_of(&[("stexk4m1", "working"), ("stexk4m2", "working")]);
        let after = states_of(&[("stexk4m1", "done"), ("stexk4m2", "working")]);
        let stop = |id: &str, event: &str| EventLine {
            session_id: id.to_string(),
            event: event.into(),
            ..EventLine::default()
        };
        let snap = Snapshot {
            events: vec![stop("stexk4m1", "PostToolUse"), stop("stexk4m1", "Stop")],
            ..Snapshot::default()
        };
        report(&before, &after, &snap, &[]);
    });
    let lines = got.find("sessions", "state", "stexk4m");
    assert_eq!(
        lines.len(),
        1,
        "an unchanged session writes nothing: {lines:?}"
    );
    assert!(
        lines[0].ends_with(
            r#""fields":{"id":"stexk4m1","from":"working","to":"done","reason":"Stop"}}"#
        ),
        "{}",
        lines[0]
    );
    let quiet = capture(Level::Info, || {
        let after = states_of(&[("stexk4m3", "blocked")]);
        let before = states_of(&[("stexk4m3", "working")]);
        report(&before, &after, &Snapshot::default(), &[]);
    });
    let lines = quiet.find("sessions", "state", "stexk4m3");
    assert!(
        lines[0].ends_with(r#""reason":"session file"}}"#),
        "{lines:?}"
    );
}

#[test]
fn nothing_a_session_carries_but_its_short_id_and_state_is_written() {
    let got = capture(Level::Trace, || {
        let secret = EventLine {
            session_id: "prvxk5m1-full".to_string(),
            event: "UserPromptSubmit".into(),
            detail: Some("delete the production database".to_string()),
            error: Some("boom at /work/ada/private".to_string()),
            transcript_path: Some("/work/ada/.claude/projects/p/prvxk5m1.jsonl".to_string()),
            ..EventLine::default()
        };
        let mut file = file_of("prvxk5m1-full");
        file.name = Some("my secret refactor".to_string());
        let snap = Snapshot {
            events: vec![secret],
            sessions: vec![file],
            ..Snapshot::default()
        };
        let before = states_of(&[("prvxk5m1-full", "working")]);
        let after = states_of(&[("prvxk5m1-full", "blocked")]);
        report(&before, &after, &snap, &[]);
        report(&after, &States::new(), &snap, &[]);
        log_poll(&snap);
    });
    assert_eq!(got.find("sessions", "state", "prvxk5m1").len(), 1);
    assert_eq!(got.find("sessions", "removed", "prvxk5m1").len(), 1);
    let text = got.text();
    for private in [
        "production",
        "/work/ada",
        "private",
        "secret refactor",
        "full",
        ".jsonl",
    ] {
        assert!(!text.contains(private), "{private}: {text}");
    }
}

#[test]
fn a_poll_writes_its_counts_at_trace_and_nothing_at_info() {
    let snap = Snapshot {
        sessions: vec![file_of("plkxk6m1"), file_of("plkxk6m2")],
        dead: ["plkxk6m3".to_owned()].into(),
        events: vec![ended("plkxk6m1")],
        ..Snapshot::default()
    };
    let loud = capture(Level::Trace, || log_poll(&snap));
    let lines = loud.find("sessions", "poll", "");
    let want = r#""fields":{"sessions":3,"alive":2,"events":1,"transcripts":0}}"#;
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with(want) && l.contains(r#""level":"trace""#)),
        "{lines:?}"
    );
    let quiet = capture(Level::Info, || log_poll(&snap));
    assert_eq!(quiet.find("sessions", "poll", "").len(), 0);
}

#[test]
fn a_tick_is_an_overrun_only_when_strictly_over_ten_milliseconds() {
    assert!(!over(0));
    assert!(!over(OVERRUN_US));
    assert!(over(OVERRUN_US + 1));
    assert_eq!(OVERRUN_US, 10_000);
}

fn timer(micros: [u64; 4]) -> FrameTimer {
    FrameTimer {
        since: Some(Instant::now()),
        micros,
    }
}

#[test]
fn an_overrun_line_has_the_total_and_the_time_of_each_phase() {
    let got = capture(Level::Debug, || {
        timer([1_001, 2_002, 7_003, 4_004]).finish();
    });
    let lines = got.find("app", "frame_overrun", "");
    let want = r#""fields":{"total_us":14010,"poll_us":1001,"notify_us":2002,"compose_us":7003,"present_us":4004}}"#;
    assert!(
        lines
            .iter()
            .any(|l| l.ends_with(want) && l.contains(r#""level":"debug""#)),
        "{lines:?}"
    );
}

#[test]
fn a_tick_at_the_limit_or_under_it_writes_nothing_and_info_hides_the_rest() {
    let got = capture(Level::Debug, || {
        timer([3_000, 3_000, 2_000, 2_000]).finish();
        timer([20_000, 0, 0, 0]).finish();
    });
    let lines = got.find("app", "frame_overrun", "");
    assert!(
        lines.iter().all(|l| !l.contains(r#""total_us":10000"#)),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|l| l.contains(r#""total_us":20000"#)),
        "{lines:?}"
    );
    let info = capture(Level::Info, || timer([20_001, 0, 0, 0]).finish());
    assert_eq!(
        info.find("app", "frame_overrun", r#""total_us":20001"#)
            .len(),
        0
    );
}

#[test]
fn a_timer_started_with_the_log_off_reads_no_clock_and_writes_nothing() {
    let _off = crate::debug::capture::exclusive();
    let mut t = FrameTimer::start();
    assert!(t.since.is_none());
    t.end(Phase::Poll);
    t.end(Phase::Present);
    assert_eq!(t.micros, [0; 4]);
    t.finish();
}

#[test]
fn a_running_timer_gives_each_phase_the_time_since_the_one_before() {
    let got = capture(Level::Debug, || {
        let mut t = FrameTimer::start();
        assert!(t.since.is_some());
        t.end(Phase::Poll);
        std::thread::sleep(std::time::Duration::from_millis(12));
        t.end(Phase::Notify);
        t.end(Phase::Compose);
        t.end(Phase::Present);
        assert!(t.micros[Phase::Poll as usize] < t.micros[Phase::Notify as usize]);
        assert!(t.micros[Phase::Notify as usize] >= 12_000);
        assert_eq!(t.total(), t.micros.iter().sum::<u64>());
        t.finish();
    });
    let lines = got.find("app", "frame_overrun", "");
    assert!(!lines.is_empty(), "{:?}", got.lines);
}

#[test]
fn a_timer_for_the_profiler_times_the_phases_even_with_the_log_off_and_writes_no_line() {
    let _off = crate::debug::capture::exclusive();
    let mut t = FrameTimer::start_for(true);
    assert!(t.since.is_some());
    t.end(Phase::Poll);
    std::thread::sleep(std::time::Duration::from_millis(3));
    t.end(Phase::Compose);
    assert!(t.phases()[Phase::Compose as usize] >= 3_000);
    assert_eq!(t.phases(), t.micros);
    t.micros = [20_000, 0, 0, 0];
    t.finish();
}

#[test]
fn a_timer_for_nobody_with_the_log_off_reads_no_clock() {
    let _off = crate::debug::capture::exclusive();
    let mut t = FrameTimer::start_for(false);
    assert!(t.since.is_none());
    t.end(Phase::Poll);
    assert_eq!(t.phases(), [0; 4]);
}

#[test]
fn an_ended_turn_is_named_for_its_background_work() {
    let ended = Activity::Background {
        since_ms: 1,
        agents: 1,
        tasks: 0,
        seen: false,
    };
    assert_eq!(activity_name(&ended), "background");
}
