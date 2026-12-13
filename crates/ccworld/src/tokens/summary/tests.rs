//! Tests for the keeper's usage text: each state, each range's boundary, the numbers of a row
//! and of a total, the cut at [`MAX_ROWS`], the cleanup setting in each form, and that nothing
//! that looks like a path gets in.

use super::*;
use crate::tokens::{Counts, Label, Tally};

/// 2026-01-20T10:00:00Z, the start of an hour; `NOW` is half past it.
const H: u64 = 1_768_903_200;
const NOW: u64 = H + 1800;

fn utc(_: u64) -> i32 {
    0
}

fn tally(output: u64, cold: u64, counted: u64) -> Tally {
    Tally {
        counts: Counts {
            input: 3,
            cache_write: 5,
            cache_read: 7,
            output,
        },
        cold,
        counted,
        subagent_output: output / 2,
    }
}

fn add(h: &mut History, id: &str, label: Label, hour_s: u64, t: Tally) {
    let s = h.sessions.entry(id.to_owned()).or_default();
    s.label = label;
    s.hours.insert(hour_s, t);
}

fn label(name: &str, folder: &str) -> Label {
    Label {
        name: name.to_owned(),
        folder: folder.to_owned(),
        keeper: false,
    }
}

fn facts(state: State, cleanup: &Cleanup) -> Facts<'_> {
    Facts {
        state,
        sizes: Sizes {
            main_bytes: 1000,
            main_files: 2,
            sub_bytes: 500,
            sub_files: 3,
        },
        cleanup,
        now_s: NOW,
        hours: Hours::TwentyFour,
    }
}

fn section<'a>(text: &'a str, title: &str) -> &'a str {
    text.split("\n## ")
        .find(|part| part.starts_with(title) || part.starts_with(&format!("## {title}")))
        .expect(title)
}

#[test]
fn with_no_data_it_says_so_and_still_gives_sizes_and_the_setting() {
    let text = render(
        &History::default(),
        &facts(State::NoData, &Cleanup::Unset),
        &utc,
    );
    assert!(text.contains("No token usage has been recorded"), "{text}");
    assert!(!text.contains("## Last"), "{text}");
    assert!(text.contains(
        "Main transcripts: 1000 bytes in 2 files. Subagent transcripts: 500 bytes in 3 files."
    ));
    let one = Sizes {
        main_files: 1,
        ..Sizes::default()
    };
    let mut says = String::new();
    storage_section(&mut says, &one);
    assert!(says.contains("in 1 file. "), "{says}");
    assert!(text.contains("Together: 1500 bytes"));
    assert!(text.contains("cleanupPeriodDays is not set"));
}

#[test]
fn an_unfinished_reading_and_a_late_one_are_told_apart() {
    let h = History::default();
    let said = |state| render(&h, &facts(state, &Cleanup::Unset), &utc);
    assert!(said(State::Unfinished).contains("Incomplete: ccworld has not finished"));
    assert!(said(State::Behind).contains("up to a minute behind"));
    assert!(said(State::Current).contains("Complete as of the time above."));
    assert!(!said(State::Current).contains("Incomplete"));
    assert!(!said(State::Current).contains("behind"));
}

#[test]
fn the_time_written_is_local() {
    let h = History::default();
    let text = render(&h, &facts(State::Current, &Cleanup::Unset), &|_| 3600);
    // 10:30 UTC on a Tuesday is 11:30 an hour east.
    assert!(text.contains("Written Tue 11:30 local time."), "{text}");
}

#[test]
fn each_range_holds_what_falls_in_it() {
    let mut h = History::default();
    add(
        &mut h,
        "s-recent",
        label("recent", "alpha"),
        H,
        tally(40, 0, 2),
    );
    add(
        &mut h,
        "s-day",
        label("day", "beta"),
        H - 10 * 3600,
        tally(20, 1, 2),
    );
    add(
        &mut h,
        "s-week",
        label("week", "gamma"),
        H - 3 * 86_400,
        tally(10, 0, 1),
    );
    let text = render(&h, &facts(State::Current, &Cleanup::Unset), &utc);
    let ids = |title: &str| {
        let part = section(&text, title);
        ["s-recent", "s-day", "s-week"]
            .into_iter()
            .filter(|id| part.contains(id))
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("Last 5 hours"), ["s-recent"]);
    assert_eq!(ids("Last 24 hours"), ["s-recent", "s-day"]);
    assert_eq!(ids("Last 7 days"), ["s-recent", "s-day", "s-week"]);
    assert_eq!(ids("Last 4 weeks"), ["s-recent", "s-day", "s-week"]);
    assert_eq!(ids("All recorded time"), ["s-recent", "s-day", "s-week"]);
    assert!(section(&text, "Last 5 hours").contains("Total: 1 sessions"));
}

#[test]
fn a_row_and_a_total_carry_every_number() {
    let mut h = History::default();
    add(&mut h, "s-a", label("big", "alpha"), H, tally(60, 1, 4));
    add(&mut h, "s-b", label("small", "beta"), H, tally(20, 0, 0));
    let text = render(&h, &facts(State::Current, &Cleanup::Unset), &utc);
    let part = section(&text, "Last 5 hours");
    assert!(
        part.contains("| s-a | big | alpha | 60 | 75.0% | 3 | 5 | 7 | 25.0% | 30 |"),
        "{part}"
    );
    assert!(
        part.contains("| s-b | small | beta | 20 | 25.0% | 3 | 5 | 7 | - | 10 |"),
        "{part}"
    );
    assert!(
        part.contains(
            "Total: 2 sessions, output 80, input 6, cache write 10, cache read 14, subagent \
             output 40, cold requests 1 of 4 judged (25.0%)."
        ),
        "{part}"
    );
    assert!(part.find("s-a").unwrap() < part.find("s-b").unwrap());
}

#[test]
fn an_empty_range_and_a_short_history_are_said() {
    let mut h = History::default();
    add(
        &mut h,
        "s-old",
        label("old", "alpha"),
        H - 3 * 86_400,
        tally(10, 0, 1),
    );
    let text = render(&h, &facts(State::Current, &Cleanup::Unset), &utc);
    let five = section(&text, "Last 5 hours");
    assert!(five.contains("No usage recorded in this range."), "{five}");
    assert!(
        !five.contains("covers less time"),
        "history reaches back past it: {five}"
    );
    add(&mut h, "s-new", label("new", "beta"), H, tally(10, 0, 1));
    let mut young = h.clone();
    young.sessions.remove("s-old");
    let text = render(&young, &facts(State::Current, &Cleanup::Unset), &utc);
    assert!(section(&text, "Last 5 hours").contains("covers less time than named"));
    assert!(!section(&text, "All recorded time").contains("covers less time"));
}

#[test]
fn only_the_busiest_sessions_are_tabled_and_the_rest_are_summed() {
    let mut h = History::default();
    for n in 0..MAX_ROWS + 2 {
        let id = format!("s-{n:02}");
        add(
            &mut h,
            &id,
            label("n", "f"),
            H,
            tally(1000 - n as u64, 0, 0),
        );
    }
    let text = render(&h, &facts(State::Current, &Cleanup::Unset), &utc);
    let part = section(&text, "Last 5 hours");
    assert_eq!(part.matches("\n| s-").count(), MAX_ROWS, "{part}");
    assert!(part.contains(&format!("| s-{:02} |", MAX_ROWS - 1)));
    assert!(!part.contains(&format!("| s-{MAX_ROWS:02} |")));
    // The two left out wrote 975 and 974.
    assert!(
        part.contains("2 more sessions, with 1949 output between them"),
        "{part}"
    );
    assert!(part.contains("Total: 27 sessions"));
}

#[test]
fn cells_hold_one_line_and_no_path() {
    let mut h = History::default();
    let mut who = label("bad | name\nsecond line", "/work/alpha");
    who.keeper = true;
    add(&mut h, "s-1", who, H, tally(5, 0, 0));
    add(
        &mut h,
        "s-2",
        label(&"x".repeat(200), "dir"),
        H,
        tally(4, 0, 0),
    );
    // A name the user typed may hold a path: the summary holds none.
    add(
        &mut h,
        "s-3",
        label("see /work/me/notes.txt", "dir"),
        H,
        tally(3, 0, 0),
    );
    let text = render(&h, &facts(State::Current, &Cleanup::Unset), &utc);
    let part = section(&text, "Last 5 hours");
    assert!(
        part.contains("| s-1 | bad   name second line [keeper] | alpha |"),
        "{part}"
    );
    assert!(
        part.contains("| s-3 | see  work me notes.txt | dir |"),
        "{part}"
    );
    assert!(!part.contains(&"x".repeat(65)), "{part}");
    assert!(part.contains(&format!("{}…", "x".repeat(63))), "{part}");
    assert!(!text.contains('/'), "{text}");
}

#[test]
fn the_cleanup_setting_is_worded_for_each_form() {
    let h = History::default();
    let said = |c: Cleanup| {
        let text = render(&h, &facts(State::Current, &c), &utc);
        section(&text, "Transcript cleanup").to_owned()
    };
    assert!(said(Cleanup::Unset).contains("is not set in the user's Claude Code settings file"));
    assert!(said(Cleanup::Unset).contains("default applies"));
    let thirty = said(Cleanup::Days(30));
    assert!(
        thirty.contains("cleanupPeriodDays is 30 in the user's"),
        "{thirty}"
    );
    assert!(thirty.contains("deletes transcripts older than that many days"));
    assert!(said(Cleanup::Days(0)).contains("is 0 in the user's"));
    assert!(said(Cleanup::Days(0)).contains("not known here"));
    assert!(said(Cleanup::Days(-5)).contains("is -5 in the user's"));
    let bad = said(Cleanup::Unreadable("it is not valid JSON".to_owned()));
    assert!(
        bad.contains("could not be used for cleanupPeriodDays: it is not valid JSON."),
        "{bad}"
    );
    assert!(bad.contains("never deletes a transcript or changes the setting"));
}

#[test]
fn sizes_split_main_from_subagent_files() {
    let tmp = crate::testutil::TempDir::new("sizes-split");
    tmp.write("p/a/s.jsonl", "x\n");
    let base = crate::tokens::ingest::scan(&tmp.path().join("p")).remove(0);
    let file = |subagent, len| {
        let mut file = base.clone();
        (file.subagent, file.len) = (subagent, len);
        file
    };
    let files = [
        file(false, 10),
        file(true, 4),
        file(false, 1),
        file(true, u64::MAX),
    ];
    assert_eq!(
        Sizes::of(&files),
        Sizes {
            main_bytes: 11,
            main_files: 2,
            sub_bytes: u64::MAX,
            sub_files: 2,
        }
    );
    assert_eq!(Sizes::of(&[]), Sizes::default());
}

#[test]
fn percentages_have_one_decimal() {
    assert_eq!(percent(Some(1000)), "100.0%");
    assert_eq!(percent(Some(123)), "12.3%");
    assert_eq!(percent(Some(5)), "0.5%");
    assert_eq!(percent(Some(0)), "0.0%");
    assert_eq!(percent(None), "-");
}

#[test]
fn a_folder_is_cut_to_its_last_part() {
    assert_eq!(last_part("a/b/c"), "c");
    assert_eq!(last_part("plain"), "plain");
    assert_eq!(last_part(""), "");
}

#[test]
fn the_time_written_follows_the_clock_setting() {
    let h = History::default();
    let said = |hours, offset: i32| {
        let facts = Facts {
            hours,
            ..facts(State::Current, &Cleanup::Unset)
        };
        render(&h, &facts, &|_| offset)
    };
    // 10:30 UTC on a Tuesday.
    assert!(said(Hours::Twelve, 0).contains("Written Tue 10:30 AM local time."));
    assert!(said(Hours::Twelve, 3600 * 3).contains("Written Tue 1:30 PM local time."));
    assert!(said(Hours::Twelve, 3600 * 14).contains("Written Wed 12:30 AM local time."));
    assert!(said(Hours::TwentyFour, 3600 * 14).contains("Written Wed 00:30 local time."));
}
