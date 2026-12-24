//! Tests for the live bench: the synthetic state, the counting terminal and a short run.

use super::*;
use crate::claude::sessions::read_sessions;
use crate::claude::transcript::TranscriptReader;
use crate::events::reader::EventReader;
use crate::testutil::TempDir;
use ccworld_term::{Cell, Rgb, Style};

fn frame(ch: char) -> Frame {
    let style = Style {
        fg: Rgb { r: 9, g: 9, b: 9 },
        bg: Rgb { r: 0, g: 0, b: 0 },
        bold: false,
    };
    let mut f = Frame::new(6, 3, Cell::Glyph { ch: ' ', style });
    f.set(2, 1, Cell::Glyph { ch, style });
    f
}

fn sizes(dir: &Path) -> Vec<u64> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(sizes(&e.path()));
        } else {
            out.push(e.metadata().unwrap().len());
        }
    }
    out.sort_unstable();
    out
}

#[test]
fn build_state_writes_valid_sessions_events_and_transcripts() {
    let dir = TempDir::new("live-build");
    let spec = LiveSpec {
        secs: 1,
        sessions: 3,
        transcript_bytes: 4096,
        busy: false,
        ..LiveSpec::default()
    };
    build_state(dir.path(), &spec, 1_700_000_000_000).unwrap();
    let files = read_sessions(&paths_of(dir.path()).sessions_dir());
    let ids: Vec<&str> = files.iter().map(|f| f.session_id.as_str()).collect();
    assert_eq!(ids, ["live-000", "live-001", "live-002"]);
    assert_eq!(files[1].pid, FIRST_PID + 1);
    assert_eq!(files[0].started_at_ms, Some(1_700_000_000_000));
    let events = fs::read_to_string(dir.path().join("state/events/live-002.jsonl")).unwrap();
    assert_eq!(events.lines().count(), 2);
    let big: Vec<u64> = sizes(&dir.path().join(".claude/projects"));
    assert_eq!(big.len(), 3);
    assert!(
        big.iter().all(|&n| (4096..4096 + 512).contains(&n)),
        "{big:?}"
    );
}

/// The ids of the replies in every file under `dir`.
fn reply_ids(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(reply_ids(&e.path()));
        } else {
            let text = fs::read_to_string(e.path()).unwrap();
            out.extend(text.lines().map(|line| {
                let after = line.split("\"id\":\"").nth(1).unwrap();
                after.split('"').next().unwrap().to_string()
            }));
        }
    }
    out
}

#[test]
fn no_reply_id_is_in_two_transcripts_even_as_they_grow() {
    // Shared ids would be counted once and held once, which reads lighter than real use.
    let dir = TempDir::new("live-ids");
    let spec = LiveSpec {
        sessions: 3,
        transcript_bytes: 2048,
        ..LiveSpec::default()
    };
    build_state(dir.path(), &spec, 5_000).unwrap();
    let mut busy = Busy::new(dir.path(), &spec);
    busy.write(6_000).unwrap();
    let mut ids = reply_ids(&dir.path().join(".claude/projects"));
    assert_eq!(ids.len(), 15, "4 replies and a new one in each of 3");
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 15, "{ids:?}");
}

#[test]
fn a_transcript_is_whole_lines_of_numbered_replies() {
    let text = transcript_text("s-1", LINE_BYTES as u64 * 2 + 1);
    assert_eq!(text.len(), LINE_BYTES * 3);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3);
    for (n, line) in lines.iter().enumerate() {
        assert_eq!(line.len() + 1, LINE_BYTES);
        let id = format!("\"id\":\"msg_s-1_{n:016}\"");
        assert!(line.contains(&id), "{line}");
    }
}

#[test]
fn a_session_starts_with_two_events_stamped_and_named() {
    let dir = TempDir::new("live-events");
    write_session(dir.path(), "s-1", 77, 10, 123_456).unwrap();
    let text = fs::read_to_string(dir.path().join("state/events/s-1.jsonl")).unwrap();
    let got: Vec<(u64, String, String)> = text
        .lines()
        .map(|l| crate::events::decode(l).unwrap())
        .map(|e| (e.ts_ms, e.event.name().to_string(), e.session_id))
        .collect();
    let want = |event: &str| (123_456, event.to_string(), "s-1".to_string());
    assert_eq!(got, [want("SessionStart"), want("UserPromptSubmit")]);
}

#[test]
fn ticks_follow_the_seconds_and_late_ones_exceed_two_ticks() {
    assert_eq!(ticks_for(0), 0);
    assert_eq!(ticks_for(3), 15);
    let two = LATE_TICKS * TICK_MS;
    assert_eq!(late_ticks(&[0, two - 1, two, two + 1, 10 * two]), 2);
    assert_eq!(late_ticks(&[0, 0, 0, two + 1]), 1);
    assert_eq!(start_second(1_700_000_123_456), 1_700_000_123);
}

#[test]
fn build_state_twice_leaves_the_same_state() {
    let dir = TempDir::new("live-twice");
    let spec = LiveSpec {
        secs: 1,
        sessions: 2,
        transcript_bytes: 1024,
        busy: false,
        ..LiveSpec::default()
    };
    build_state(dir.path(), &spec, 5_000).unwrap();
    let first = sizes(dir.path());
    build_state(dir.path(), &spec, 5_000).unwrap();
    assert_eq!(sizes(dir.path()), first);
    assert_eq!(first.len(), 6);
}

#[test]
fn null_terminal_counts_what_diff_writes() {
    let (a, b) = (frame('a'), frame('b'));
    let mut want = Vec::new();
    diff(None, &a, Caps { text_scale: true }, &mut want);
    let first = want.len() as u64;
    diff(Some(&a), &b, Caps { text_scale: true }, &mut want);
    let mut t = NullTerminal::new(6, 3);
    t.present(&a).unwrap();
    assert_eq!((t.bytes(), t.frames()), (first, 1));
    t.present(&b).unwrap();
    assert_eq!((t.bytes(), t.frames()), (want.len() as u64, 2));
    assert_eq!(t.per_frame, [first, want.len() as u64 - first]);
    assert!(t.first_ms.is_some());
    assert_eq!(t.size(), (6, 3));
    assert!(t.caps().text_scale);
    assert_eq!(t.remote_status(), None);
}

#[test]
fn null_terminal_counts_notifications() {
    let mut t = NullTerminal::new(6, 3);
    let n = Notification {
        id: "a".to_string(),
        title: String::new(),
        body: String::new(),
    };
    t.notify(&n).unwrap();
    t.notify(&n).unwrap();
    assert_eq!(t.notices(), 2);
}

#[test]
fn null_terminal_answers_a_focus_check_with_nothing_focused() {
    let mut t = NullTerminal::new(6, 3);
    assert_eq!(t.poll_input(Duration::ZERO), Vec::<Input>::new());
    t.request_focused(&[7]);
    assert_eq!(
        t.poll_input(Duration::ZERO),
        [Input::Focused { pids: vec![] }]
    );
    assert_eq!(t.poll_input(Duration::ZERO), Vec::<Input>::new());
}

#[test]
fn run_live_refuses_a_run_longer_than_the_cap() {
    let dir = TempDir::new("live-cap");
    let spec = LiveSpec {
        secs: MAX_SECS + 1,
        sessions: 1,
        transcript_bytes: 1,
        busy: false,
        ..LiveSpec::default()
    };
    let err = run_live(dir.path(), &spec, Host::default(), None, &mut Vec::new()).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    assert!(!dir.path().join(".claude").exists());
}

#[test]
fn run_live_writes_one_labelled_line_and_presents_frames() {
    let dir = TempDir::new("live-run");
    // Snow off: the fast levels draw frames between ticks, as many as the machine has time for.
    let prefs = paths_of(dir.path()).prefs_file();
    fs::create_dir_all(prefs.parent().unwrap()).unwrap();
    fs::write(&prefs, r#"{"snow":"off"}"#).unwrap();
    let spec = LiveSpec {
        secs: 1,
        sessions: 3,
        transcript_bytes: 64 << 10,
        busy: false,
        ..LiveSpec::default()
    };
    let mut out = Vec::new();
    let report = run_live(dir.path(), &spec, Host::default(), None, &mut out).unwrap();
    let line = String::from_utf8(out).unwrap();
    assert_eq!(line.lines().count(), 1);
    for label in ["first frame ms", "frames", "bytes", "late ticks"] {
        assert!(line.contains(label), "{label} missing from {line}");
    }
    assert_eq!(report.frames, 5);
    let second = report.second_bytes;
    assert!(line.contains(&format!(
        "bytes per second {}/{}",
        second.mean, second.worst
    )));
    assert!(second.mean > 0 && second.worst >= report.bytes.max);
    assert!(report.bytes.max > 0);
    assert!(line.contains(&format!("frames {}", report.frames)));
    let figures: Vec<_> = report
        .figures
        .iter()
        .map(|f| (f.key, f.value, f.budget))
        .collect();
    assert_eq!(
        figures,
        [
            ("first_frame", report.first_frame_ms, Some("first_frame")),
            ("frames", report.frames, None),
            (
                "bytes_per_frame",
                report.bytes.mean,
                Some("bytes_per_frame")
            ),
            ("bytes_p95", report.bytes.p95, None),
            ("bytes_p99", report.bytes.p99, None),
            ("bytes_max", report.bytes.max, None),
            ("late_ticks", report.ticks_late, None),
            ("bytes_per_second", report.second_bytes.mean, None),
            ("bytes_worst_second", report.second_bytes.worst, None),
        ]
    );
    assert!(
        report
            .figures
            .iter()
            .all(|f| f.scenario == "live 3 sessions")
    );
}

#[test]
fn the_bench_terminal_never_reports_a_signal_so_the_run_lasts_its_frames() {
    let t = NullTerminal::new(6, 3);
    assert_eq!(t.signalled(), None);
}

#[test]
fn bytes_per_second_are_the_mean_over_the_time_covered_and_the_worst_second() {
    // 1.4 s covered: the last frame at 1.2 s stands for one tick.
    let got = per_second(&[0, 200, 999, 1_000, 1_200], &[100, 200, 300, 900, 500]);
    assert_eq!(
        got,
        PerSecond {
            mean: 2_000 * 1000 / 1_400,
            worst: 1_400
        }
    );
    let early = per_second(&[0, 999, 1_000], &[500, 600, 700]);
    assert_eq!(early.worst, 1_100);
    assert_eq!(per_second(&[], &[]), PerSecond::default());
}

#[test]
fn a_busy_second_appends_lines_the_event_and_transcript_readers_accept() {
    let dir = TempDir::new("live-busy");
    let spec = LiveSpec {
        secs: 1,
        sessions: 2,
        transcript_bytes: 1024,
        busy: true,
        ..LiveSpec::default()
    };
    build_state(dir.path(), &spec, 1_700_000_000_000).unwrap();
    let paths = paths_of(dir.path());
    let ids = ["live-000".to_string(), "live-001".to_string()];
    let live = ids.iter().cloned().collect();
    let mut events = EventReader::new(paths.events_dir(), 1 << 20);
    assert_eq!(events.poll(1_700_000_000_000, &live).len(), 4);
    let transcript = dir.path().join(".claude/projects");
    assert_eq!(sizes(&transcript), [1024, 1024]);
    let path = crate::claude::sessions::transcript_candidates(
        &paths.projects_dir(),
        Path::new("/work/live-001"),
        &ids[1],
    )[0]
    .clone();
    let mut reader = TranscriptReader::open(path.clone(), 1 << 20);
    assert!(reader.poll(1_700_000_000_000));
    let before = reader.facts().clone();

    let mut busy = Busy::new(dir.path(), &spec);
    busy.write(1_700_000_001_000).unwrap();
    assert_eq!(sizes(&transcript), [1536, 1536]);
    let new = events.poll(1_700_000_001_000, &live);
    assert_eq!(new.len(), 2);
    assert_eq!(new[0].event, "PreToolUse".into());
    assert!(reader.poll(1_700_000_002_000));
    assert_ne!(reader.facts(), &before);
    // The next reply has its own number.
    busy.write(1_700_000_002_000).unwrap();
    let text = fs::read_to_string(path).unwrap();
    for n in 0..4 {
        let id = format!("\"id\":\"msg_live-001_{n:016}\"");
        assert_eq!(text.matches(&id).count(), 1);
    }
}

#[test]
fn the_figures_of_a_run_judge_memory_and_cpu_only_when_they_were_read() {
    let spec = LiveSpec {
        busy: true,
        ..LiveSpec::default()
    };
    let mut report = LiveReport::default();
    let mut out = Vec::new();
    let none = write_details(&report, &spec, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(!text.contains("cpu:") && !text.contains("memory"), "{text}");
    assert!(
        !none
            .iter()
            .any(|f| f.key.starts_with("footprint") || f.key == "cpu_mean")
    );

    report.used = Used {
        cpu_x100: Some(105),
        rss_end: Some(7),
        rss_max: Some(9),
        footprint: Some(Held {
            mean: 15_000_000,
            median: 14_999_999,
            p99: 21_000_000,
            samples: 61,
        }),
    };
    let figures = write_details(&report, &spec, &mut Vec::new()).unwrap();
    let of = |key: &str| {
        let f = figures.iter().find(|f| f.key == key).unwrap();
        assert_eq!(f.scenario, "live 20 sessions busy");
        (f.value, f.budget)
    };
    assert_eq!(of("cpu_mean"), (105, Some("cpu_mean")));
    assert_eq!(of("rss_end"), (7, None));
    assert_eq!(of("rss_max"), (9, None));
    assert_eq!(of("footprint_mean"), (15_000_000, Some("footprint_mean")));
    assert_eq!(
        of("footprint_median"),
        (14_999_999, Some("footprint_median"))
    );
    assert_eq!(of("footprint_p99"), (21_000_000, Some("footprint_p99")));
    let mut verdicts = Vec::new();
    assert!(crate::bench::figure::write_verdicts(&figures, &mut verdicts).unwrap());
    let verdicts = String::from_utf8(verdicts).unwrap();
    for line in [
        "over · footprint_mean · live 20 sessions busy · 15000000 B · under 15000000 B",
        "ok · footprint_median · ",
        "over · footprint_p99 · ",
    ] {
        assert!(verdicts.contains(line), "{line}: {verdicts}");
    }
    let mut out = Vec::new();
    write_details(&report, &spec, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("cpu: 1.05% of a core\n"), "{text}");
    assert!(text.contains("resident memory: end 7 B · largest 9 B\n"));
    assert!(text.ends_with("p99 21000000 B · 61 samples\n"), "{text}");
}

/// Writes the `/proc` files of a process that used `ticks` of CPU and holds `kb`.
fn write_proc(root: &Path, ticks: u64, kb: u64) {
    fs::create_dir_all(root.join("self")).unwrap();
    let stat = format!("1 (x) R 0 0 0 0 0 0 0 0 0 0 {ticks} 0 0 0\n");
    fs::write(root.join("self/stat"), stat).unwrap();
    let status = format!("VmRSS: {kb} kB\nRssAnon: {kb} kB\nVmSwap: 0 kB\n");
    fs::write(root.join("self/status"), status).unwrap();
}

#[test]
fn the_time_of_the_busy_writes_is_never_taken_off_the_cpu_used() {
    let dir = TempDir::new("live-writes");
    let root = dir.path();
    let spec = LiveSpec {
        sessions: 20,
        transcript_bytes: 1024,
        busy: true,
        ..LiveSpec::default()
    };
    build_state(root, &spec, 5_000).unwrap();
    write_proc(root, 10, 1_000);
    let gauge = Gauge::start(Some(Reader::proc(root)), None);
    let mut chores = Chores::new(gauge, Some(Busy::new(root, &spec)));
    chores.work(Instant::now() + Duration::from_secs(2));
    write_proc(root, 11, 1_000);
    // One tick of 10 ms in 10 ms is a whole core, however long the writes took.
    let used = chores.finish(10_000, 0).unwrap();
    assert_eq!(used.cpu_x100, Some(10_000));
}

#[test]
fn the_largest_footprint_of_the_first_second_is_one_of_the_samples() {
    let dir = TempDir::new("live-startup");
    let root = dir.path();
    write_proc(root, 0, 1_000);
    let footprint = Footprint::Status(root.join("self/status"));
    let mut chores = Chores::new(Gauge::start(None, Some(footprint)), None);
    for kb in [2_000, 9_000, 3_000] {
        write_proc(root, 0, kb);
        chores.work(Instant::now());
    }
    write_proc(root, 0, 1_000);
    let held = chores.finish(1_000, 0).unwrap().footprint.unwrap();
    assert_eq!((held.samples, held.p99), (2, 9_000 * 1024));
}

#[test]
fn the_cpu_of_the_liveness_probes_children_is_counted() {
    let spec = LiveSpec {
        secs: 1,
        sessions: 1,
        transcript_bytes: 1024,
        busy: false,
        ..LiveSpec::default()
    };
    // The process's own CPU time never moves, so any share is the children's.
    let share = |proc_exists| {
        let dir = TempDir::new("live-children");
        let proc_root = dir.path().join("proc");
        write_proc(&proc_root, 0, 1_000);
        let host = Host {
            reader: Some(Reader::proc(&proc_root)),
            proc_exists,
            ps: Some(PathBuf::from("/usr/bin/true")),
            ..Host::default()
        };
        let report = run_live(dir.path(), &spec, host, None, &mut Vec::new()).unwrap();
        report.used.cpu_x100.unwrap()
    };
    assert!(share(false) > 0);
    // With `/proc` the probe starts no process.
    assert_eq!(share(true), 0);
}

#[test]
fn a_run_paints_the_window_it_is_given_and_its_figures_name_it() {
    let run = |size| {
        let dir = TempDir::new("live-size");
        let spec = LiveSpec {
            secs: 1,
            sessions: 1,
            transcript_bytes: 1024,
            busy: true,
            size,
        };
        run_live(dir.path(), &spec, Host::default(), None, &mut Vec::new()).unwrap()
    };
    let (small, usual) = (run((136, 40)), run(LiveSpec::default().size));
    // The first frame writes the whole window, a quarter as large.
    assert!(small.bytes.max * 2 < usual.bytes.max);
    assert_eq!(small.figures[0].scenario, "live 1 sessions busy 136x40");
    assert_eq!(usual.figures[0].scenario, "live 1 sessions busy");
}
