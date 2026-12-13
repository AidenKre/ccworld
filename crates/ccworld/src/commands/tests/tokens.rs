//! `tokens --json` end to end in a temporary home: each kind of window, a history that is
//! missing, empty or unfinished, a state directory others can read, no saved plan window, and
//! what the line must never hold.

use super::tokens_spend::{NO_SPEND, example_spend};
use super::*;
use crate::claude::tokens_file;
use crate::tokens::{
    Counts, Cursor, Detail, History, Label, Ledger, Position, SessionHistory, SmallMap, Start,
    Tally,
};
use std::time::{SystemTime, UNIX_EPOCH};

/// The start of the hour the tests' clock (1,700,000,000 s) is in.
const H: u64 = 1_699_999_200;

const ONE: &str = "11111111-2222-3333-4444-555555555555";
const KEEPER: &str = "66666666-7777-8888-9999-aaaaaaaaaaaa";
const OLD: &str = "bbbbbbbb-cccc-dddd-eeee-ffffffffffff";

fn tally(input: u64, cache_write: u64, cache_read: u64, output: u64, subagent: u64) -> Tally {
    Tally {
        counts: Counts {
            input,
            cache_write,
            cache_read,
            output,
        },
        subagent_output: subagent,
        ..Tally::default()
    }
}

fn session(label: Label, hours: &[(u64, Tally)]) -> SessionHistory {
    SessionHistory {
        label,
        hours: hours.iter().copied().collect(),
        ..SessionHistory::default()
    }
}

/// Three sessions: one named, with subagent output in its totals; the keeper, an hour back;
/// and one nine days back, older than the hourly history.
fn history(backfill_done: bool) -> History {
    let named = Label {
        name: "harbour".to_string(),
        folder: "shipyard".to_string(),
        keeper: false,
    };
    let keeper = Label {
        folder: "keeper".to_string(),
        keeper: true,
        ..Label::default()
    };
    History {
        sessions: BTreeMap::from([
            (
                ONE.to_string(),
                session(
                    named,
                    &[
                        (H, tally(10, 20, 300, 40, 15)),
                        (H - 2 * 3600, tally(1, 2, 3, 5, 0)),
                    ],
                ),
            ),
            (
                KEEPER.to_string(),
                session(keeper, &[(H - 3600, tally(0, 0, 0, 7, 0))]),
            ),
            (
                OLD.to_string(),
                session(
                    Label::default(),
                    &[(H - 9 * 86_400, tally(0, 0, 0, 1000, 0))],
                ),
            ),
        ]),
        backfill_done,
    }
}

/// Saves `history` as ccworld would, with a transcript path in its ledger, and dates the file
/// ten seconds before the tests' clock.
fn save(w: &World, history: &History) {
    let dir = tokens_file::dir(&w.state());
    let lock = tokens_file::lock(&dir, w.uid, 0).unwrap().unwrap();
    let file = w.dir.path().join(".claude/projects/-work-alpha/t.jsonl");
    let cursor = Cursor {
        at: Position {
            session: ONE.to_string(),
            ..Position::default()
        },
        ..Cursor::default()
    };
    let ledger = Ledger::from_cursors(BTreeMap::from([(file, cursor)]));
    tokens_file::save(&lock, &dir, history, &ledger).unwrap();
    let at = UNIX_EPOCH + Duration::from_secs(1_699_999_990);
    fs::File::options()
        .write(true)
        .open(dir.join("history.json"))
        .unwrap()
        .set_modified(at)
        .unwrap();
}

/// A session's object as printed for a session saved with no detail: no requests or
/// compactions counted, and its four totals under the `unknown` model.
fn row(id: &str, name: &str, folder: &str, keeper: bool, t: [u64; 5]) -> String {
    let models = if t[..4] == [0, 0, 0, 0] {
        "{}".to_string()
    } else {
        format!(
            r#"{{"unknown":{{"input":{},"cache_write":{},"cache_read":{},"output":{}}}}}"#,
            t[0], t[1], t[2], t[3]
        )
    };
    format!(
        r#"{{"id":"{id}","name":"{name}","folder":"{folder}","keeper":{keeper},"input":{},"cache_write":{},"cache_read":{},"output":{},"subagent_input":0,"subagent_cache_write":0,"subagent_cache_read":0,"subagent_output":{},"cold":0,"cold_write":0,"judged":0,"requests":0,"compactions":0,"models":{models},{NO_SPEND}}}"#,
        t[0], t[1], t[2], t[3], t[4]
    )
}

fn tokens(w: &World, window: &[&str]) -> Done {
    let mut args = vec!["tokens", "--json"];
    args.extend_from_slice(window);
    run(w, "", &args)
}

#[test]
fn a_range_sums_each_session_with_its_label_and_subagent_output_inside() {
    let w = World::new();
    save(&w, &history(true));
    let done = tokens(&w, &["--range", "5h"]);
    assert_eq!((done.code, done.err.as_str()), (0, ""));
    let expected = format!(
        r#"{{"window":{{"kind":"range","range":"5h","from":{},"until":{}}},"age_ms":10000,"complete":true,"short":false,"sessions":[{},{}]}}"#,
        H - 5 * 3600,
        H + 3600,
        row(ONE, "harbour", "shipyard", false, [11, 22, 303, 45, 15]),
        row(KEEPER, "", "keeper", true, [0, 0, 0, 7, 0]),
    );
    assert_eq!(done.out, format!("{expected}\n"));
}

#[test]
fn a_long_range_reaches_before_the_hourly_history() {
    let w = World::new();
    save(&w, &history(true));
    let done = tokens(&w, &["--range", "2w"]);
    assert_eq!(done.code, 0, "{}", done.err);
    assert!(done.out.contains(r#""kind":"range","range":"2w","from":"#));
    assert!(
        done.out
            .contains(&row(OLD, "", "", false, [0, 0, 0, 1000, 0]))
    );
    let all = tokens(&w, &["--range", "all"]);
    assert!(
        all.out.starts_with(&format!(
            r#"{{"window":{{"kind":"range","range":"all","until":{}}},"#,
            H + 3600
        )),
        "{}",
        all.out
    );
}

#[test]
fn since_starts_on_the_hour_it_falls_in_and_until_ends_its_hour() {
    let w = World::new();
    save(&w, &history(true));
    let since = (H - 2 * 3600 + 100).to_string();
    let open = tokens(&w, &["--since", &since]);
    assert_eq!(open.code, 0, "{}", open.err);
    assert!(
        open.out.starts_with(&format!(
            r#"{{"window":{{"kind":"since","from":{},"until":{}}},"#,
            H - 2 * 3600,
            H + 3600
        )),
        "{}",
        open.out
    );
    assert!(open.out.contains(r#""output":45,"#));
    let until = (H - 3600 + 1).to_string();
    let closed = tokens(&w, &["--since", &since, "--until", &until]);
    let sessions = format!(
        r#""sessions":[{},{}]}}"#,
        row(KEEPER, "", "keeper", true, [0, 0, 0, 7, 0]),
        row(ONE, "harbour", "shipyard", false, [1, 2, 3, 5, 0]),
    );
    assert!(
        closed.out.ends_with(&format!("{sessions}\n")),
        "{}",
        closed.out
    );
    assert!(closed.out.contains(&format!(r#""until":{H}}}"#)));
}

#[test]
fn a_window_before_the_hourly_history_or_ending_first_is_refused_in_one_line() {
    let w = World::new();
    save(&w, &history(true));
    for window in [&["--since", "0"][..], &["--since", "1699311599"]] {
        let done = tokens(&w, window);
        assert_eq!((done.code, done.out.as_str()), (1, ""));
        assert_eq!(
            done.err,
            "ccworld: the window starts before the hourly token history, which begins at \
             1699311600; use --range for longer\n"
        );
    }
    assert_eq!(tokens(&w, &["--since", "1699311600"]).code, 0);
    let done = tokens(&w, &["--since", &H.to_string(), "--until", &H.to_string()]);
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (1, "", "ccworld: the window ends before it starts\n")
    );
    // Both in one hour, the later first: refused as given, not rounded into that hour.
    let (late, early) = ((H + 1800).to_string(), (H + 60).to_string());
    let done = tokens(&w, &["--since", &late, "--until", &early]);
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (1, "", "ccworld: the window ends before it starts\n")
    );
}

#[test]
fn the_plan_window_is_the_seven_days_up_to_the_saved_reset() {
    let w = World::new();
    save(&w, &history(true));
    w.dir.write(
        ".local/state/ccworld/statusline/a.json",
        r#"{"v":1,"ts":1699999999000,"session":"a","seven_day":{"pct":5,"resets_at":1700300000}}"#,
    );
    let done = tokens(&w, &["--plan-window"]);
    assert_eq!(done.code, 0, "{}", done.err);
    assert!(
        done.out.starts_with(
            r#"{"window":{"kind":"plan_window","from":1699693200,"until":1700301600},"#
        ),
        "{}",
        done.out
    );
    assert!(!done.out.contains(OLD), "{}", done.out);
}

#[test]
fn the_plan_window_comes_from_the_newest_snapshot_that_has_one() {
    let w = World::new();
    save(&w, &history(true));
    w.dir.write(
        ".local/state/ccworld/statusline/a.json",
        r#"{"v":1,"ts":1699999000000,"session":"a","seven_day":{"pct":5,"resets_at":1700300000}}"#,
    );
    w.dir.write(
        ".local/state/ccworld/statusline/b.json",
        r#"{"v":1,"ts":1699999999000,"session":"b","five_hour":{"pct":5,"resets_at":1700001000}}"#,
    );
    let done = tokens(&w, &["--plan-window"]);
    assert_eq!(done.code, 0, "{}", done.err);
    assert!(
        done.out.starts_with(
            r#"{"window":{"kind":"plan_window","from":1699693200,"until":1700301600},"#
        ),
        "{}",
        done.out
    );
}

#[test]
fn a_plan_window_that_has_already_reset_is_refused_in_one_line() {
    let w = World::new();
    save(&w, &history(true));
    w.dir.write(
        ".local/state/ccworld/statusline/a.json",
        r#"{"v":1,"ts":1699999999000,"session":"a","seven_day":{"pct":5,"resets_at":1700000000}}"#,
    );
    let done = tokens(&w, &["--plan-window"]);
    let refused = "ccworld: the saved seven-day plan window reset at 1700000000; it is renewed \
                   when Claude Code next reports it\n";
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (1, "", refused)
    );
}

#[test]
fn no_saved_plan_window_is_refused_in_one_line() {
    let w = World::new();
    save(&w, &history(true));
    w.dir.write(
        ".local/state/ccworld/statusline/a.json",
        r#"{"v":1,"ts":1699999999000,"session":"a","five_hour":{"pct":5,"resets_at":1700001000}}"#,
    );
    let done = tokens(&w, &["--plan-window"]);
    assert_eq!(
        (done.code, done.out.as_str(), done.err.as_str()),
        (1, "", "ccworld: no seven-day plan window is saved\n")
    );
}

#[test]
fn an_unfinished_first_reading_is_named() {
    let w = World::new();
    save(&w, &history(false));
    let done = tokens(&w, &["--range", "1h"]);
    assert!(
        done.out.contains(r#""age_ms":10000,"complete":false,"#),
        "{}",
        done.out
    );
}

#[test]
fn a_history_whose_time_cannot_be_read_has_no_age() {
    let w = World::new();
    save(&w, &history(true));
    let file = tokens_file::dir(&w.state()).join("history.json");
    let before_epoch = UNIX_EPOCH - Duration::from_secs(5);
    let opened = fs::File::options().write(true).open(file).unwrap();
    opened.set_modified(before_epoch).unwrap();
    let done = tokens(&w, &["--range", "1h"]);
    assert_eq!(done.code, 0, "{}", done.err);
    assert!(!done.out.contains("age_ms"), "{}", done.out);
    assert!(done.out.contains(r#"},"complete":true,"#), "{}", done.out);
}

#[test]
fn an_empty_history_has_no_sessions_and_says_it_is_short_of_nothing() {
    let w = World::new();
    save(&w, &History::default());
    let done = tokens(&w, &["--range", "24h"]);
    assert!(
        done.out
            .ends_with("\"complete\":false,\"short\":false,\"sessions\":[]}\n"),
        "{}",
        done.out
    );
}

#[test]
fn no_history_prints_an_empty_object_and_one_line_and_makes_nothing() {
    let w = World::new();
    let done = tokens(&w, &["--range", "5h"]);
    let none = (0, "{}\n", "ccworld: no token history is saved\n");
    assert_eq!((done.code, done.out.as_str(), done.err.as_str()), none);
    assert!(!w.state().exists());
    ensure_private_dir(&tokens_file::dir(&w.state()), w.uid).unwrap();
    let done = tokens(&w, &["--plan-window"]);
    assert_eq!((done.code, done.out.as_str(), done.err.as_str()), none);
    let home = run_with(
        BTreeMap::new(),
        w.uid,
        &mut io::empty(),
        false,
        &no_terminal,
        &["tokens", "--json", "--range", "5h"],
    );
    assert_eq!((home.code, home.out.as_str(), home.err.as_str()), none);
}

#[test]
fn a_state_or_tokens_directory_others_can_read_is_not_read() {
    let refused = "ccworld: state directory is not private to you; token history not read\n";
    for open in [".local/state/ccworld", ".local/state/ccworld/tokens"] {
        let w = World::new();
        save(&w, &history(true));
        fs::set_permissions(w.dir.path().join(open), fs::Permissions::from_mode(0o755)).unwrap();
        let done = tokens(&w, &["--range", "5h"]);
        assert_eq!(
            (done.code, done.out.as_str(), done.err.as_str()),
            (0, "{}\n", refused),
            "{open}"
        );
    }
}

/// Every file under `dir` with its length and modification time.
fn listing(dir: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut all = Vec::new();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let meta = fs::symlink_metadata(entry.path()).unwrap();
        all.push((entry.path(), meta.len(), meta.modified().unwrap()));
        if meta.is_dir() {
            all.extend(listing(&entry.path()));
        }
    }
    all.sort();
    all
}

#[test]
fn it_writes_nothing_reads_no_transcript_and_prints_no_path() {
    let w = World::new();
    save(&w, &history(true));
    let reply = concat!(
        r#"{"type":"assistant","cwd":"/work/alpha","timestamp":"2023-11-14T22:00:05.000Z","#,
        r#""message":{"id":"m1","usage":{"input_tokens":1,"cache_creation_input_tokens":2,"#,
        r#""cache_read_input_tokens":30,"output_tokens":900}}}"#,
        "\n"
    );
    let unread = "cccccccc-0000-0000-0000-000000000000";
    w.dir.write(
        &format!(".claude/projects/-work-alpha/{unread}.jsonl"),
        reply,
    );
    let before = listing(w.dir.path());
    for window in [&["--range", "all"][..], &["--since", &H.to_string()]] {
        let done = tokens(&w, window);
        assert_eq!(done.code, 0, "{}", done.err);
        assert!(!done.out.contains(unread), "{}", done.out);
        assert!(!done.out.contains('/'), "{}", done.out);
        assert!(!done.out.contains("alpha"), "{}", done.out);
    }
    assert_eq!(listing(w.dir.path()), before);
}

/// The line record 0081 shows as its example: a session that has every field.
fn example_history() -> History {
    let mut tally = tally(10, 20, 300, 40, 15);
    tally.cold = 1;
    tally.counted = 4;
    let detail = Detail {
        requests: 5,
        compactions: 1,
        models: SmallMap::from([(
            "claude-alpha".to_owned(),
            Counts {
                input: 10,
                cache_write: 20,
                cache_read: 300,
                output: 40,
            },
        )]),
        cold_write: 7,
        subagent_input: 3,
        subagent_cache_write: 4,
        subagent_cache_read: 5,
        spend: example_spend(),
    };
    let session = SessionHistory {
        label: Label {
            name: "harbour".to_string(),
            folder: "shipyard".to_string(),
            keeper: false,
        },
        hours: SmallMap::from([(H, tally), (H - 2 * 3600, self::tally(1, 2, 3, 5, 0))]),
        // An empty day long before the window, so that the history reaches back past it.
        days: SmallMap::from([(i64::try_from(H / 86_400).unwrap() - 9, Tally::default())]),
        hour_detail: SmallMap::from([(H, detail)]),
        repo: "fleet".to_owned(),
        start: Start::Known(4096),
        ..SessionHistory::default()
    };
    History {
        sessions: BTreeMap::from([(ONE.to_string(), session)]),
        backfill_done: true,
    }
}

#[test]
fn the_example_line_of_record_0081_is_the_line_printed() {
    let w = World::new();
    save(&w, &example_history());
    let done = tokens(&w, &["--range", "5h"]);
    assert_eq!((done.code, done.err.as_str()), (0, ""));
    let record = include_str!(
        "../../../../../docs/decisions/0081-tokens-json-prints-saved-totals-per-session-over-one-window.md"
    );
    let (_, after) = record.split_once("```json\n").unwrap();
    let (example, _) = after.split_once("\n```").unwrap();
    assert_eq!(done.out, format!("{example}\n"));
}
