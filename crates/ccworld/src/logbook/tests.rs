//! The logbook as the app uses it: views go in on a clock the test sets, and the entries and
//! the file's bytes are read back. It must not know how the app makes a view.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::debug::capture::capture;
use crate::model::types::{BlockReason, PlanLimit};
use crate::testutil::TempDir;

mod written;

/// Some day in 2026, in milliseconds.
const T0: u64 = 1_780_000_000_000;
const DAY_MS: u64 = 86_400_000;
const A: &str = "5e55a0a1-0000-4000-8000-00000000000a";
const B: &str = "5e55a0a1-0000-4000-8000-00000000000b";
const C: &str = "5e55a0a1-0000-4000-8000-00000000000c";

fn world(name: &str) -> (TempDir, Paths) {
    let tmp = TempDir::new(name);
    let home = tmp.path().to_path_buf();
    let paths = Paths {
        claude_dir: home.join(".claude"),
        state_dir: home.join("state"),
        config_dir: home.join("config"),
        home,
    };
    fs::create_dir(&paths.state_dir).unwrap();
    (tmp, paths)
}

fn session(id: &str, activity: Activity) -> Session {
    Session {
        id: id.to_owned(),
        pid: 1,
        cwd: "/srv/quayside".into(),
        name: "mackerel".to_owned(),
        activity,
        model: Some("claude-x".to_owned()),
        branch: Some("trawl".to_owned()),
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        sign_ms: None,
        doing: Some("gutting".to_owned()),
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
    }
}

fn view(ships: &[(&str, Activity)]) -> FleetView {
    FleetView {
        ships: ships.iter().map(|(id, a)| session(id, a.clone())).collect(),
        ..FleetView::default()
    }
}

fn idle(since_ms: u64) -> Activity {
    Activity::Anchored { since_ms }
}

fn done(since_ms: u64) -> Activity {
    Activity::Done { since_ms }
}

fn blocked(since_ms: u64) -> Activity {
    Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "Chisel".to_owned(),
        },
        since_ms,
    }
}

/// The entries about sessions, as (kind, milliseconds after [`T0`], id).
fn told(paths: &Paths) -> Vec<(Kind, u64, String)> {
    let reading = read(paths, 0, u64::MAX).unwrap();
    let about = reading.entries.into_iter().filter(|e| e.id.is_some());
    about
        .map(|e| (e.kind, e.at_ms - T0, e.id.unwrap_or_default()))
        .collect()
}

fn kinds(paths: &Paths) -> Vec<Kind> {
    told(paths).into_iter().map(|t| t.0).collect()
}

fn text(paths: &Paths) -> String {
    fs::read_to_string(paths.logbook_file()).unwrap()
}

#[test]
fn each_state_is_logged_once_at_the_time_it_began() {
    let (_tmp, paths) = world("states");
    let mut log = Logbook::open(&paths, T0);
    let limited = Activity::Limited {
        resets_at_s: 1,
        since_ms: T0 + 6_000,
    };
    let failed = Activity::Error {
        message: "Kraken".to_owned(),
        since_ms: T0 + 7_000,
    };
    let steps = [
        (2_000, idle(T0 + 100)),
        (3_000, Activity::Working),
        (4_000, blocked(T0 + 3_900)),
        (5_000, done(T0 + 4_900)),
        (6_500, limited),
        (7_500, failed),
        (8_500, idle(T0 + 8_400)),
    ];
    for (at, activity) in steps {
        log.note(&view(&[(A, activity.clone())]), false, T0 + at);
        // The same view again adds nothing.
        log.note(&view(&[(A, activity)]), false, T0 + at + 200);
    }
    log.note(&view(&[]), false, T0 + 9_000);
    let a = |kind, at| (kind, at, A.to_owned());
    assert_eq!(
        told(&paths),
        [
            a(Kind::Arrived, 2_000),
            a(Kind::Working, 3_000),
            a(Kind::Blocked, 3_900),
            a(Kind::Finished, 4_900),
            a(Kind::Limited, 6_000),
            a(Kind::Failed, 7_000),
            a(Kind::Idle, 8_400),
            a(Kind::Left, 9_000),
        ]
    );
    let bytes = text(&paths);
    for secret in [
        "mackerel", "quayside", "Chisel", "Kraken", "gutting", "trawl",
    ] {
        assert!(!bytes.contains(secret), "{secret} is in {bytes}");
    }
    let mode = fs::metadata(paths.logbook_file()).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
}

#[test]
fn a_session_first_seen_busy_arrives_and_works_from_its_turns_start() {
    let (_tmp, paths) = world("busy");
    let mut log = Logbook::open(&paths, T0);
    let mut seen = view(&[(A, Activity::Working)]);
    seen.ships[0].turn_started_ms = Some(T0 - 500);
    seen.keeper = Some(session(B, idle(T0)));
    log.note(&seen, false, T0 + SETTLE_MS);
    // By time: the turn began before the session was first seen.
    let entries = read(&paths, 0, u64::MAX).unwrap().entries;
    let got: Vec<_> = entries
        .iter()
        .filter_map(|e| Some((e.kind, e.at_ms, e.id.as_deref()?)))
        .collect();
    assert_eq!(
        got,
        [
            (Kind::Working, T0 - 500, A),
            (Kind::Arrived, T0 + SETTLE_MS, A),
            (Kind::Arrived, T0 + SETTLE_MS, B),
        ]
    );
}

#[test]
fn nothing_is_compared_until_the_first_polls_have_settled() {
    let (_tmp, paths) = world("settle");
    let mut log = Logbook::open(&paths, T0);
    log.note(&view(&[(A, Activity::Working)]), false, T0 + SETTLE_MS - 1);
    assert_eq!(told(&paths), []);
    // A clock stepped back past the opening does not put it off.
    log.note(&view(&[(A, idle(T0))]), false, T0 - 1);
    assert_eq!(read(&paths, 0, u64::MAX).unwrap().entries.len(), 2);
}

#[test]
fn an_id_that_could_be_any_text_is_left_out() {
    let (_tmp, paths) = world("id");
    let mut log = Logbook::open(&paths, T0);
    let odd = view(&[("secret words \"here\"", idle(T0))]);
    log.note(&odd, false, T0 + SETTLE_MS);
    log.note(&odd, false, T0 + SETTLE_MS + 200);
    assert!(!text(&paths).contains("secret"));
}

#[test]
fn a_missing_session_is_not_gone_while_the_probe_fails() {
    let (_tmp, paths) = world("probe");
    let mut log = Logbook::open(&paths, T0);
    log.note(&view(&[(A, idle(T0))]), false, T0 + 1_000);
    log.note(&view(&[]), true, T0 + 2_000);
    assert_eq!(kinds(&paths), [Kind::Arrived]);
    log.note(&view(&[]), false, T0 + 3_000);
    assert_eq!(kinds(&paths), [Kind::Arrived, Kind::Left]);
}

#[test]
fn a_finished_turn_already_looked_at_is_not_finished_again() {
    let (_tmp, paths) = world("seen");
    let mut log = Logbook::open(&paths, T0);
    log.note(&view(&[(A, done(T0 + 1_000))]), false, T0 + 1_000);
    log.note(&view(&[(A, idle(T0 + 2_000))]), false, T0 + 2_000);
    log.close(T0 + 3_000);
    let mut log = Logbook::open(&paths, T0 + 4_000);
    log.note(&view(&[(A, done(T0 + 1_000))]), false, T0 + 5_000);
    log.note(&view(&[(A, idle(T0 + 4_000))]), false, T0 + 6_000);
    assert_eq!(kinds(&paths), [Kind::Arrived, Kind::Finished, Kind::Idle]);
    // A later turn is.
    log.note(&view(&[(A, done(T0 + 7_000))]), false, T0 + 7_000);
    assert_eq!(kinds(&paths).last(), Some(&Kind::Finished));
}

#[test]
fn a_plan_limit_is_logged_once_across_a_restart() {
    let (_tmp, paths) = world("limit");
    let hit = |resets_at_s| FleetView {
        plan_limit: Some(PlanLimit {
            window: "seven_day".to_owned(),
            resets_at_s,
            hit_ms: T0,
        }),
        ..FleetView::default()
    };
    let limits = || {
        let entries = read(&paths, 0, u64::MAX).unwrap().entries;
        let limits = entries.iter().filter(|e| e.kind == Kind::PlanLimit);
        limits.map(|e| e.at_ms - T0).collect::<Vec<_>>()
    };
    let mut log = Logbook::open(&paths, T0);
    log.note(&hit(50), false, T0 + 1_000);
    log.note(&hit(50), false, T0 + 1_200);
    log.close(T0 + 2_000);
    let mut log = Logbook::open(&paths, T0 + 3_000);
    log.note(&hit(50), false, T0 + 4_000);
    assert_eq!(limits(), [1_000]);
    log.note(&FleetView::default(), false, T0 + 5_000);
    log.note(&hit(90), false, T0 + 6_000);
    assert_eq!(limits(), [1_000, 6_000]);
    assert!(!text(&paths).contains("seven_day"));
}

#[test]
fn an_unchanged_tick_writes_nothing_until_a_sign_is_due() {
    let (_tmp, paths) = world("quiet");
    let mut log = Logbook::open(&paths, T0);
    let same = view(&[(A, idle(T0))]);
    log.note(&same, false, T0 + 1_000);
    // Gone from disk: only a write would bring it back.
    fs::remove_file(paths.logbook_file()).unwrap();
    log.note(&same, false, T0 + 1_200);
    log.note(&same, false, T0 + SIGN_MS - 1);
    assert!(!paths.logbook_file().exists());
    log.note(&same, false, T0 + SIGN_MS);
    let sign = |at: u64| format!("{{\"t\":{at},\"k\":\"open\"}}\n");
    assert_eq!(text(&paths), sign(T0 + SIGN_MS));
    log.note(&same, false, T0 + 2 * SIGN_MS - 1);
    log.note(&same, false, T0 + 2 * SIGN_MS);
    let two = sign(T0 + SIGN_MS) + &sign(T0 + 2 * SIGN_MS);
    assert_eq!(text(&paths), two);
    // Stepped back: signed at once, and then every so often from there.
    log.note(&same, false, T0 + 10_000);
    assert_eq!(text(&paths), two + &sign(T0 + 10_000));
}

#[test]
fn the_spans_not_open_follow_a_close_a_kill_and_a_clock_stepped_back() {
    let (_tmp, paths) = world("spans");
    let empty = read(&paths, 5, 9).unwrap();
    assert_eq!((empty.entries, empty.closed), (vec![], vec![(5, 9)]));

    Logbook::open(&paths, T0).close(T0 + 10_000);
    let after_close = read(&paths, T0 - 5, T0 + 20_000).unwrap();
    assert_eq!(
        after_close.closed,
        [(T0 - 5, T0), (T0 + 10_000, T0 + 20_000)]
    );

    // Killed: never closed, last signed at `SIGN_MS` after opening.
    let mut log = Logbook::open(&paths, T0 + 20_000);
    log.note(&view(&[]), false, T0 + 20_000 + SIGN_MS);
    drop(log);
    let again = T0 + 1_000_000;
    let mut log = Logbook::open(&paths, again);
    let closed = read(&paths, T0, again + 5).unwrap().closed;
    assert_eq!(
        closed,
        [(T0 + 10_000, T0 + 20_000), (T0 + 20_000 + SIGN_MS, again)]
    );

    // The clock steps back an hour while open: the next sign is the last proof of life.
    let back = again - 3_600_000;
    log.note(&view(&[]), false, back);
    drop(log);
    drop(Logbook::open(&paths, back + 60_000));
    let closed = read(&paths, again, again + 1).unwrap().closed;
    assert_eq!(closed, []);
    let closed = read(&paths, back, back + 90_000).unwrap().closed;
    assert!(closed.contains(&(back, back + 60_000)), "{closed:?}");
}

#[test]
fn reading_gives_the_entries_between_two_times_in_order() {
    let (_tmp, paths) = world("between");
    let mut log = Logbook::open(&paths, T0);
    log.note(&view(&[(A, blocked(T0 + 900))]), false, T0 + 1_000);
    log.note(&view(&[(A, done(T0 + 500))]), false, T0 + 2_000);
    let reading = read(&paths, T0 + 500, T0 + 900).unwrap();
    let got: Vec<_> = reading.entries.iter().map(|e| (e.kind, e.at_ms)).collect();
    assert_eq!(got, [(Kind::Finished, T0 + 500), (Kind::Blocked, T0 + 900)]);
}

#[test]
fn a_cut_line_and_lines_that_are_not_entries_are_skipped() {
    let (_tmp, paths) = world("cut");
    let line = |t, rest: &str| format!("{{\"t\":{t},{rest}}}\n");
    let good = line(T0, &format!("\"k\":\"arrived\",\"id\":\"{A}\""));
    let mut bytes = good.clone().into_bytes();
    bytes.extend_from_slice(b"\xff\xfe\n");
    bytes.extend_from_slice(b"words\n");
    bytes.extend_from_slice(line(T0, "\"k\":\"danced\"").as_bytes());
    bytes.extend_from_slice(line(T0, "\"k\":\"left\"").as_bytes());
    bytes.extend_from_slice(line(T0, "\"k\":\"opened\",\"id\":\"x\"").as_bytes());
    bytes.extend_from_slice(line(T0, "\"k\":\"left\",\"id\":\"a b\"").as_bytes());
    bytes.extend_from_slice(line(T0, "\"k\":\"opened\",\"more\":1").as_bytes());
    bytes.extend_from_slice(line(T0, "\"k\":\"plan-limit\",\"until\":x").as_bytes());
    // Cut off before its end, as by a full disk.
    let cut = format!(
        "{{\"t\":{T0},\"k\":\"left\",\"id\":\"{}",
        A.get(..30).unwrap()
    );
    bytes.extend_from_slice(cut.as_bytes());
    fs::write(paths.logbook_file(), &bytes).unwrap();
    let before = read(&paths, 0, u64::MAX).unwrap().entries;
    assert_eq!(before.len(), 1, "{before:?}");

    let mut log = Logbook::open(&paths, T0 + 1_000);
    log.note(&view(&[(A, idle(T0))]), false, T0 + 2_000);
    let after = fs::read(paths.logbook_file()).unwrap();
    let opened = format!("\n{{\"t\":{},\"k\":\"opened\"}}\n", T0 + 1_000);
    assert_eq!(after, [bytes.as_slice(), opened.as_bytes()].concat());
}

#[test]
fn two_writers_log_each_change_once_and_the_second_takes_over() {
    let (_tmp, paths) = world("two");
    let mut first = Logbook::open(&paths, T0);
    let mut second = Logbook::open(&paths, T0 + 100);
    let working = view(&[(A, Activity::Working)]);
    for at in [1_000, 1_200] {
        first.note(&working, false, T0 + at);
        second.note(&working, false, T0 + at + 50);
    }
    assert_eq!(kinds(&paths), [Kind::Arrived, Kind::Working]);
    first.close(T0 + 2_000);
    // Not before the next try.
    second.note(&view(&[(A, blocked(T0 + 3_000))]), false, T0 + 3_000);
    assert_eq!(kinds(&paths), [Kind::Arrived, Kind::Working]);
    let at = 100 + RETRY_MS;
    second.note(&view(&[(A, blocked(T0 + 3_000))]), false, T0 + at);
    assert_eq!(kinds(&paths), [Kind::Arrived, Kind::Working, Kind::Blocked]);
    // It was open all along: no second opening, and no span closed.
    let reading = read(&paths, T0, T0 + at).unwrap();
    let opened = reading.entries.iter().filter(|e| e.kind == Kind::Opened);
    assert_eq!((opened.count(), reading.closed), (1, vec![]));
    // A session that ends now ends now, not when the second one started.
    second.note(&view(&[]), false, T0 + at + 200);
    assert_eq!(told(&paths).last().map(|t| t.1), Some(at + 200));
}

#[test]
fn opening_drops_what_is_older_than_thirty_days_and_keeps_the_states() {
    let (_tmp, paths) = world("old");
    let mut log = Logbook::open(&paths, T0);
    log.note(&view(&[(A, idle(T0))]), false, T0 + 1_000);
    log.close(T0 + 2_000);
    let later = T0 + KEEP_MS + 1_500;
    let mut log = Logbook::open(&paths, later);
    log.note(&view(&[(A, idle(later))]), false, later + 1_000);
    let entries = read(&paths, 0, u64::MAX).unwrap().entries;
    let got: Vec<_> = entries.iter().map(|e| (e.kind, e.at_ms)).collect();
    // The line at two seconds is not yet thirty days old; the earlier ones are.
    assert_eq!(got, [(Kind::Closed, T0 + 2_000), (Kind::Opened, later)]);
    assert!(later - (T0 + 2_000) < KEEP_MS && KEEP_MS == 30 * DAY_MS);
}

/// A file of `count` sign lines ending at `T0`, a second apart.
fn signs(count: u64) -> String {
    let mut out = String::new();
    for n in 0..count {
        file::push(&mut out, T0 - (count - n) * 1_000, Kind::Sign, None, None);
    }
    out
}

#[test]
fn a_file_past_its_cap_keeps_the_newest_entries() {
    let (_tmp, paths) = world("cap");
    let full = signs(MAX_BYTES / 30);
    assert!(full.len() as u64 > MAX_BYTES);
    fs::write(paths.logbook_file(), &full).unwrap();
    let mut log = Logbook::open(&paths, T0);
    let trimmed = text(&paths);
    assert!(trimmed.len() < 750_100, "{}", trimmed.len());
    assert!(trimmed.len() > 749_000, "{}", trimmed.len());
    let newest = full.lines().last().unwrap();
    assert!(trimmed.contains(&format!("{newest}\n")));
    assert!(trimmed.ends_with("\"k\":\"opened\"}\n"));

    // While running: ids come and go until the file has been trimmed again.
    let mut before = trimmed.len() as u64;
    let mut trims = 0;
    for n in 0..4_000_u64 {
        let id = format!("5e55a0a1-0000-4000-8000-{n:012}");
        log.note(&view(&[(&id, idle(T0))]), false, T0 + 1_000 + n);
        let len = fs::metadata(paths.logbook_file()).unwrap().len();
        assert!(len <= MAX_BYTES, "{len}");
        trims += u64::from(len < before);
        before = len;
    }
    assert!(trims > 0);
    let last = told(&paths).pop().unwrap();
    assert_eq!(
        (last.0, last.2.as_str()),
        (Kind::Left, "5e55a0a1-0000-4000-8000-000000003998")
    );
    assert!(text(&paths).contains("000000003999"));
}

#[test]
fn a_file_of_another_mode_is_closed_to_others() {
    let (_tmp, paths) = world("mode");
    fs::write(paths.logbook_file(), "").unwrap();
    fs::set_permissions(paths.logbook_file(), fs::Permissions::from_mode(0o644)).unwrap();
    drop(Logbook::open(&paths, T0));
    let mode = fs::metadata(paths.logbook_file()).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    assert!(text(&paths).contains("opened"));
}

#[test]
fn a_file_that_is_a_directory_is_said_once_and_without_its_path() {
    let (_tmp, paths) = world("isdir");
    fs::create_dir(paths.logbook_file()).unwrap();
    let said = capture(Level::Info, || {
        let mut log = Logbook::open(&paths, T0);
        log.note(&view(&[(A, idle(T0))]), false, T0 + 1_000);
        log.note(&view(&[]), false, T0 + 2_000);
        log.close(T0 + 3_000);
    });
    let lines = said.find("logbook", "unusable", "InvalidInput");
    assert_eq!(lines.len(), 1, "{}", said.text());
    assert!(!said.text().contains(paths.state_dir.to_str().unwrap()));
    assert!(paths.logbook_file().is_dir());
}

#[test]
fn a_directory_that_cannot_be_written_is_tried_again_later() {
    let (_tmp, paths) = world("locked");
    let set = |mode| {
        fs::set_permissions(&paths.state_dir, fs::Permissions::from_mode(mode)).unwrap();
    };
    set(0o500);
    let said = capture(Level::Info, || {
        let mut log = Logbook::open(&paths, T0);
        log.note(&view(&[(A, idle(T0))]), false, T0 + 1_000);
        log.note(&view(&[(A, idle(T0))]), false, T0 + RETRY_MS);
        assert!(!paths.logbook_file().exists());
        set(0o700);
        log.note(&view(&[(A, idle(T0))]), false, T0 + 2 * RETRY_MS);
    });
    let lines = said.find("logbook", "unusable", "PermissionDenied");
    assert_eq!(lines.len(), 1, "{}", said.text());
    assert_eq!(kinds(&paths), [Kind::Arrived]);
}

#[test]
fn an_ended_turn_is_logged_as_working_finished_or_idle() {
    let kind = |agents, seen| {
        kind_of(&Activity::Background {
            since_ms: 1,
            agents,
            tasks: 1,
            seen,
        })
    };
    assert_eq!(kind(1, false), Kind::Working);
    assert_eq!(kind(0, false), Kind::Finished);
    assert_eq!(kind(0, true), Kind::Idle);
}
