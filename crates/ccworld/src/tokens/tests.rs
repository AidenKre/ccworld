//! Tests for the token history model: exactly-once counting, labels and folding hours into
//! days, on replies and lines written by hand.

use super::fold::local_day;
use super::*;
use crate::claude::transcript::usage::ReplyReader;
use std::path::PathBuf;

/// 2026-01-02T03:00:00Z, the start of an hour.
const H: u64 = 1_767_322_800;

fn counts(input: u64, cache_write: u64, cache_read: u64, output: u64) -> Counts {
    Counts {
        input,
        cache_write,
        cache_read,
        output,
    }
}

fn reply(id: &str, ts_s: u64, output: u64) -> Reply {
    Reply {
        id: id.to_string(),
        ts_ms: ts_s * 1000 + 999,
        counts: counts(1, 2, 30, output),
        cold: Some(false),
        subagent: false,
        top_up: false,
        cwd_folder: None,
        cwd: None,
        model: None,
    }
}

fn utc(_: u64) -> i32 {
    0
}

/// The sum of every bucket of every session.
fn total(h: &History) -> Tally {
    let mut sum = Tally::default();
    for s in h.sessions.values() {
        s.hours
            .values()
            .chain(s.days.values())
            .for_each(|t| sum.add(t));
    }
    sum
}

fn assistant(id: &str, output: u64) -> String {
    format!(
        r#"{{"type":"assistant","cwd":"/work/alpha","timestamp":"2026-01-02T03:04:05.000Z","message":{{"id":"{id}","usage":{{"input_tokens":1,"cache_creation_input_tokens":2,"cache_read_input_tokens":30,"output_tokens":{output}}}}}}}"#
    )
}

/// Reads `lines` of `file` into `h` and `l` with a reader picking up where `l` says, keeping
/// the stream state as a cursor does.
fn read(h: &mut History, l: &mut Ledger, file: &Path, lines: &[String]) {
    let mut reader = ReplyReader::new(false, l.position(file).stream);
    for line in lines {
        if let Some(r) = reader.line(line) {
            count(h, l, file, "s1", &r);
        }
        l.position(file).stream = reader.state();
    }
}

#[test]
fn a_reply_adds_to_its_hour_and_a_top_up_is_not_a_request() {
    let mut h = History::default();
    let mut r = reply("msg_01", H + 3599, 5);
    r.cold = Some(true);
    r.subagent = true;
    h.add("s1", &r);
    let mut top = reply("msg_01", H + 3599, 4);
    top.top_up = true;
    top.cold = None;
    top.subagent = true;
    h.add("s1", &top);
    let mut first = reply("msg_02", H + 3600, 7);
    first.cold = None;
    h.add("s1", &first);
    let hours = &h.sessions["s1"].hours;
    let want = Tally {
        counts: counts(2, 4, 60, 9),
        cold: 1,
        counted: 1,
        subagent_output: 9,
    };
    assert_eq!(hours[&H], want);
    let next = Tally {
        counts: counts(1, 2, 30, 7),
        ..Tally::default()
    };
    assert_eq!(hours[&(H + 3600)], next);
    assert_eq!(hours.len(), 2);
}

#[test]
fn a_warm_request_is_counted_but_not_cold() {
    let mut h = History::default();
    h.add("s1", &reply("msg_01", H, 5));
    let t = h.sessions["s1"].hours[&H];
    assert_eq!((t.cold, t.counted, t.subagent_output), (0, 1, 0));
}

#[test]
fn the_keeper_mark_survives_a_new_label() {
    let mut h = History::default();
    h.label(
        "k",
        &Label {
            keeper: true,
            ..Label::default()
        },
    );
    let label = Label {
        name: "harbour".into(),
        folder: "alpha".into(),
        keeper: false,
    };
    h.label("k", &label.clone());
    assert_eq!(
        h.sessions["k"].label,
        Label {
            keeper: true,
            ..label.clone()
        }
    );
    h.label("s2", &label.clone());
    assert!(!h.sessions["s2"].label.keeper);
    h.label(
        "s2",
        &Label {
            keeper: true,
            ..label
        },
    );
    assert!(h.sessions["s2"].label.keeper);
}

#[test]
fn the_same_reply_in_two_files_counts_once_and_stays_known_while_either_is_listed() {
    let (fa, fb) = (Path::new("/t/a.jsonl"), Path::new("/t/b.jsonl"));
    let mut h = History::default();
    let mut l = Ledger::default();
    let r = reply("msg_01", H, 5);
    assert!(count(&mut h, &mut l, fa, "s1", &r));
    assert!(!count(&mut h, &mut l, fb, "s2", &r));
    assert!(!count(&mut h, &mut l, fa, "s1", &r));
    assert_eq!(total(&h).counts.output, 5);
    assert!(!h.sessions.contains_key("s2"));
    assert!(l.cursors()[fa].ids.contains(&id_hash("msg_01")));
    assert!(l.cursors()[fb].ids.contains(&id_hash("msg_01")));

    l.forget_missing(&BTreeSet::from([fb.to_path_buf()]));
    assert!(l.seen(id_hash("msg_01")));
    assert_eq!(l.cursors().len(), 1);
    *l.position(fb) = Position::default();
    assert!(!count(&mut h, &mut l, fb, "s2", &r));

    l.forget_missing(&BTreeSet::new());
    assert!(!l.seen(id_hash("msg_01")));
    assert!(l.cursors().is_empty());
    assert_eq!(total(&h).counts.output, 5);
}

#[test]
fn a_top_up_counts_only_after_its_reply_was_counted_in_the_same_file() {
    let (fa, fb) = (Path::new("/t/a.jsonl"), Path::new("/t/b.jsonl"));
    let mut h = History::default();
    let mut l = Ledger::default();
    let mut top = reply("msg_01", H, 3);
    top.top_up = true;
    assert!(!count(&mut h, &mut l, fa, "s1", &top));
    assert!(count(&mut h, &mut l, fa, "s1", &reply("msg_01", H, 5)));
    assert!(count(&mut h, &mut l, fa, "s1", &top));
    assert!(!count(&mut h, &mut l, fb, "s1", &reply("msg_01", H, 5)));
    assert!(!count(&mut h, &mut l, fb, "s1", &top));
    assert!(!count(&mut h, &mut l, fa, "s1", &reply("msg_01", H, 5)));
    assert!(!count(&mut h, &mut l, fa, "s1", &top));
    assert_eq!(total(&h).counts.output, 8);
    assert_eq!(l.cursors()[fa].last_counted, None);
}

#[test]
fn ids_held_by_two_files_are_dropped_only_with_the_last() {
    let files: Vec<PathBuf> = ["/t/a", "/t/b", "/t/c"].map(PathBuf::from).into();
    let mut l = Ledger::default();
    for f in &files {
        l.admit(f, &reply("msg_01", H, 1));
    }
    l.admit(&files[2], &reply("msg_02", H, 1));
    let reloaded = Ledger::from_cursors(l.cursors().clone());
    assert_eq!(reloaded, l);
    for mut ledger in [l, reloaded] {
        ledger.forget_missing(&BTreeSet::from([files[1].clone()]));
        assert!(ledger.seen(id_hash("msg_01")));
        assert!(!ledger.seen(id_hash("msg_02")));
        ledger.forget_missing(&BTreeSet::new());
        assert!(!ledger.seen(id_hash("msg_01")));
    }
}

#[test]
fn a_restart_mid_file_counts_every_reply_once() {
    let lines = [
        assistant("msg_01", 5),
        assistant("msg_02", 6),
        assistant("msg_02", 9),
        assistant("msg_03", 7),
        assistant("msg_04", 8),
    ];
    let f = Path::new("/t/a.jsonl");
    let mut whole = (History::default(), Ledger::default());
    read(&mut whole.0, &mut whole.1, f, &lines);
    assert_eq!(total(&whole.0).counts.output, 5 + 9 + 7 + 8);
    assert_eq!(total(&whole.0).counted, 3);
    for cut in 1..lines.len() {
        let (mut h, mut l) = (History::default(), Ledger::default());
        read(&mut h, &mut l, f, &lines[..cut]);
        // After a restart the reader has forgotten every id: a line of a reply cut in two
        // comes back as a new reply.
        let mut l = Ledger::from_cursors(l.cursors().clone());
        read(&mut h, &mut l, f, &lines[cut..]);
        let lost_top_up = if cut == 2 { 3 } else { 0 };
        let mut sum = total(&h);
        sum.counts.output += lost_top_up;
        assert_eq!(sum, total(&whole.0), "cut after line {cut}");
    }
}

#[test]
fn a_file_read_again_from_the_start_adds_nothing() {
    let lines = [assistant("msg_01", 5), assistant("msg_02", 6)];
    let f = Path::new("/t/a.jsonl");
    let (mut h, mut l) = (History::default(), Ledger::default());
    read(&mut h, &mut l, f, &lines);
    let once = h.clone();
    *l.position(f) = Position::default();
    read(&mut h, &mut l, f, &lines);
    assert_eq!(h, once);
}

#[test]
fn id_hash_is_fnv_1a_64() {
    assert_eq!(id_hash(""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(id_hash("a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(id_hash("foobar"), 0x8594_4171_f739_67e8);
}

/// Hours on each side of local midnight and of the fold's cutoff, with UTC offset `off`. In a
/// half-hour zone the hour across midnight belongs to the day it starts in.
#[test]
fn hours_fold_into_whole_local_days_once_older_than_eight_days() {
    for off in [0_i32, 3600, -5 * 3600] {
        let at = move |_: u64| off;
        let midnight = 20_000 * 86_400 - i64::from(off);
        let m = u64::try_from(midnight).unwrap_or(0);
        let mut h = History::default();
        for t in [m - 3600, m, m + 23 * 3600, m + 24 * 3600] {
            h.add("s1", &reply("x", t, 1));
        }
        let before = total(&h);
        let now = m + 24 * 3600 + HOURLY_KEEP_S;
        h.fold(now - 1, &at);
        assert_eq!(h.sessions["s1"].days.keys().collect::<Vec<_>>(), [&19_999]);
        assert_eq!(h.sessions["s1"].hours.len(), 3);
        h.fold(now, &at);
        let s = &h.sessions["s1"];
        assert_eq!(s.days.keys().collect::<Vec<_>>(), [&19_999, &20_000]);
        assert_eq!(s.days[&20_000].counts.output, 2);
        assert_eq!(s.hours.keys().collect::<Vec<_>>(), [&(m + 24 * 3600)]);
        assert_eq!(total(&h), before);
        let again = h.clone();
        h.fold(now, &at);
        assert_eq!(h, again);
        assert_eq!(h.earliest_s(&at), Some(m - 86_400));
    }
}

#[test]
fn a_late_reply_to_a_folded_day_is_added_to_it() {
    let mut h = History::default();
    h.add("s1", &reply("x", H, 2));
    let now = H + HOURLY_KEEP_S + 2 * 86_400;
    h.fold(now, &utc);
    h.add("s1", &reply("y", H + 60, 3));
    h.fold(now, &utc);
    let s = &h.sessions["s1"];
    assert!(s.hours.is_empty());
    assert_eq!(s.days[&local_day(H, &utc)].counts.output, 5);
    assert_eq!(s.days[&local_day(H, &utc)].counted, 2);
}

#[test]
fn a_day_of_a_clock_change_holds_the_hours_that_start_in_it() {
    // The offset moves from +1 h to +2 h at 01:00 UTC of local day 20 000.
    let change = 20_000 * 86_400 + 3600;
    let at = move |s: u64| if s < change { 3600 } else { 7200 };
    let mut h = History::default();
    let first = 20_000 * 86_400 - 3600;
    for hour in 0..24 {
        h.add("s1", &reply("x", first + hour * 3600, 1));
    }
    h.fold(first + 40 * 86_400, &at);
    let days = &h.sessions["s1"].days;
    assert_eq!(days[&20_000].counts.output, 23);
    assert_eq!(days[&20_001].counts.output, 1);
}

#[test]
fn the_earliest_instant_is_the_first_hour_or_day_of_any_session() {
    let mut h = History::default();
    assert_eq!(h.earliest_s(&utc), None);
    h.add("s1", &reply("x", H + 7200, 1));
    h.add("s2", &reply("y", H + 3600, 1));
    assert_eq!(h.earliest_s(&utc), Some(H + 3600));
    h.sessions
        .entry("s3".into())
        .or_default()
        .days
        .insert(1, Tally::default());
    assert_eq!(h.earliest_s(&|_| 3600), Some(86_400 - 3600));
    assert_eq!(h.earliest_s(&|_| 7 * 86_400), Some(0));
}

#[test]
fn a_local_day_follows_the_offset_either_way() {
    assert_eq!(local_day(86_399, &utc), 0);
    assert_eq!(local_day(86_400, &utc), 1);
    assert_eq!(local_day(86_400 - 3600, &|_| 3600), 1);
    assert_eq!(local_day(3599, &|_| -3600), -1);
    assert_eq!(
        local_day(u64::MAX, &|_| -1),
        (i64::MAX - 1).div_euclid(86_400)
    );
}

#[test]
fn adding_tallies_stops_at_the_largest_number_instead_of_overflowing() {
    let mut a = Tally {
        counts: counts(u64::MAX, u64::MAX, u64::MAX, u64::MAX),
        cold: u64::MAX,
        counted: u64::MAX,
        subagent_output: u64::MAX,
    };
    let b = Tally {
        counts: counts(1, 2, 3, 4),
        cold: 1,
        counted: 2,
        subagent_output: 3,
    };
    a.add(&b);
    assert_eq!(a.counts, counts(u64::MAX, u64::MAX, u64::MAX, u64::MAX));
    assert_eq!(
        (a.cold, a.counted, a.subagent_output),
        (u64::MAX, u64::MAX, u64::MAX)
    );
    let mut c = Tally::default();
    c.add(&b);
    assert_eq!(c, b);
}

#[test]
fn a_folder_learnt_later_does_not_wipe_the_name_and_a_new_name_does_not_wipe_the_folder() {
    let mut h = History::default();
    let named = Label {
        name: "docs".to_owned(),
        ..Label::default()
    };
    h.label("s1", &named);
    let foldered = Label {
        folder: "alpha".to_owned(),
        ..Label::default()
    };
    h.label("s1", &foldered);
    let held = &h.sessions["s1"].label;
    assert_eq!(
        (held.name.as_str(), held.folder.as_str()),
        ("docs", "alpha")
    );
    h.label(
        "s1",
        &Label {
            name: "notes".to_owned(),
            ..Label::default()
        },
    );
    let held = &h.sessions["s1"].label;
    assert_eq!(
        (held.name.as_str(), held.folder.as_str()),
        ("notes", "alpha")
    );
    h.label("s1", &Label::default());
    assert_eq!(h.sessions["s1"].label.name, "notes");
}

#[test]
fn a_fold_asks_the_offset_only_about_hours_near_the_cutoff_or_older() {
    let asked = std::cell::RefCell::new(Vec::new());
    let at = |s: u64| {
        asked.borrow_mut().push(s);
        0
    };
    let mut h = History::default();
    let now = H + HOURLY_KEEP_S + 40 * 86_400;
    // 40 days of hourly buckets before now, one a day after that, and the recent week.
    for day in 0..40 {
        h.add(
            "s1",
            &reply("x", now - HOURLY_KEEP_S - (40 - day) * 86_400, 1),
        );
    }
    for hour in 0..(7 * 24) {
        h.add("s1", &reply("y", now - hour * 3600, 1));
    }
    assert!(h.fold(now, &at));
    // One call for the cutoff, one for each of the 40 old hours that are alone in their day,
    // and the first and last hour of each of the days the 23 hours of the week within two days
    // of the cutoff fall in (two): none for the last six days.
    assert_eq!(asked.borrow().len(), 1 + 40 + 4);
    asked.borrow_mut().clear();
    assert!(!h.fold(now, &at));
    assert_eq!(asked.borrow().len(), 1 + 4);
}

#[test]
fn a_merge_says_whether_it_changed_the_label_and_never_wipes_or_unmarks() {
    let mut held = Label::default();
    let named = Label {
        name: "api".to_owned(),
        folder: "alpha".to_owned(),
        keeper: true,
    };
    assert!(held.merge(&named));
    assert_eq!(held, named);
    assert!(!held.merge(&named), "the same label again changes nothing");
    assert!(
        !held.merge(&Label::default()),
        "an empty one changes nothing"
    );
    assert_eq!(held, named);
    let renamed = Label {
        name: "docs".to_owned(),
        ..Label::default()
    };
    assert!(held.merge(&renamed));
    assert_eq!(held.name, "docs");
    assert_eq!(held.folder, "alpha");
    assert!(held.keeper);
    let moved = Label {
        folder: "beta".to_owned(),
        ..Label::default()
    };
    assert!(held.merge(&moved));
    assert_eq!((held.name.as_str(), held.folder.as_str()), ("docs", "beta"));
}

#[test]
fn a_relabel_names_only_the_sessions_held_and_says_whether_any_changed() {
    let mut h = History::default();
    h.add("s1", &reply("m1", H, 1));
    let api = Label {
        name: "api".to_owned(),
        ..Label::default()
    };
    let labels: Labels = [("s1".to_owned(), api.clone()), ("quiet".to_owned(), api)].into();
    assert!(h.relabel(&labels));
    assert_eq!(h.sessions.keys().collect::<Vec<_>>(), ["s1"]);
    assert_eq!(h.sessions["s1"].label.name, "api");
    assert!(!h.relabel(&labels));
    assert!(!h.relabel(&Labels::new()));
}
