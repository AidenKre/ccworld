//! The gallery entries for the token usage table: the table being read through, sorted and
//! stepped over ranges, the empty states, and the table filling while transcripts are read.
//!
//! Must not know: how the frames become a GIF, where the totals come from.

use std::collections::BTreeSet;

use ccworld_term::{Cell, Frame, Key, Style};

use super::{Entry, Rgb, RgbFrame, raster};
use crate::clock::{Hours, day_month};
use crate::tokens::ingest::Progress;
use crate::tokens::range::{Period, Range, Table, breakdown, query};
use crate::tokens::{Counts, History, Label, SessionHistory, Tally};
use crate::ui::tokens::{TokensScreen, TokensView};

/// Window size of every frame, in cells: the smallest the picture is drawn in.
const SIZE: (u16, u16) = (136, 40);
/// Pixels per cell, across and down.
const CELL: (u16, u16) = (6, 9);
/// The coarse picture's sea.
const SEA: Rgb = Rgb::new(10, 24, 44);
/// The text standing in for the picture.
const INK: Rgb = Rgb::new(120, 150, 190);
/// The time of every frame, in seconds since the epoch: 2026-01-02 03:04:05 UTC.
const NOW_S: u64 = 1_767_323_045;

/// The sessions of the story: id, name, folder, live, and tokens `[input, cache write,
/// cache read, output, subagent output, cold, counted]` three hours back.
const SESSIONS: [(&str, &str, &str, bool, [u64; 7]); 6] = [
    (
        "s1",
        "api-server",
        "web",
        true,
        [48_000, 2_400_000, 61_000_000, 412_000, 38_000, 3, 40],
    ),
    (
        "s2",
        "docs",
        "docs",
        true,
        [9_900, 310_000, 8_200_000, 96_000, 0, 1, 25],
    ),
    (
        "s3",
        "migrate-db",
        "infra",
        false,
        [120_000, 5_100_000, 1_200_000, 87_000, 21_000, 9, 18],
    ),
    (
        "s4",
        "keeper",
        "",
        true,
        [2_000, 90_000, 3_400_000, 41_000, 0, 0, 22],
    ),
    (
        "s5",
        "fix-ci",
        "tools",
        false,
        [800, 40_000, 500_000, 12_300, 0, 2, 9],
    ),
    ("s6", "", "scratch", false, [30, 900, 1_000, 640, 0, 0, 3]),
];

/// The entries of this module.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "tokens-table",
            title: "Token usage table",
            what_it_shows: "The usage table opening over a frame, the selection moving to an \
                ended session, the sort column moving to input, the range stepping from five \
                to six hours, Enter on the ended session giving its reason, and closing.",
            check: &[
                "every column is as wide as its header and numbers line up on the right",
                "the sorted column is bright; the others are plain",
                "the selected row has a marker and brighter text, and stays selected when the order changes",
                "counts read as 412k, 1.2M and 61M, shares and cold shares as whole percents",
                "the title says the range and where the data starts; the total row is the sum",
                "Enter on an ended session shows why in place of the keys, and the next key puts them back",
            ],
            fps: 1,
            scale: 1,
            frames: table_frames,
        },
        Entry {
            name: "tokens-empty",
            title: "Token usage with no data",
            what_it_shows: "The usage table opening with nothing recorded, the range stepping \
                twice, and closing.",
            check: &[
                "the one line is centred in the rows, and says no usage is recorded yet",
                "there is no total row and no selection marker",
                "the keys line and the title are still there",
                "closing leaves the picture behind the box as it was",
            ],
            fps: 1,
            scale: 1,
            frames: empty_frames,
        },
        Entry {
            name: "tokens-reading",
            title: "Token usage while reading",
            what_it_shows: "The usage table open while transcripts are read for the first time: \
                nothing yet, then more rows and a longer count in the title, marked incomplete, \
                and the last frame when reading is done.",
            check: &[
                "the title counts files and says incomplete for as long as reading goes on",
                "rows appear and the share column changes as more is read",
                "the first frame says reading, not that nothing is recorded",
                "the incomplete mark and the count are gone when reading is done",
            ],
            fps: 1,
            scale: 1,
            frames: reading_frames,
        },
        Entry {
            name: "tokens-hours",
            title: "Token usage of one session by hour",
            what_it_shows: "The usage table, d on the first row opening that session's hours, \
                the range stepping from five to six hours, then to two weeks, where the rows \
                become days, d going back to the table on the same row, and closing.",
            check: &[
                "the rows are hours, newest first, written as a weekday and the hour; an hour with nothing is not there",
                "the columns are the table's, in the same places, and the total row is the sum of the rows",
                "the title names the session and says by hour; at two weeks it says by day and the rows are dates",
                "the days at two weeks include the recent hours folded in: the newest day is the sum of its hours",
                "going back shows the table on the same row and the same range as the detail had",
                "the keys line changes with the screen and is the table's again after going back",
            ],
            fps: 1,
            scale: 1,
            frames: hours_frames,
        },
    ]
}

/// A frame with a few lines of text standing in for the real picture.
fn behind() -> Frame {
    let sea = Style {
        fg: INK,
        bg: SEA,
        bold: false,
    };
    let mut f = Frame::new(
        SIZE.0,
        SIZE.1,
        Cell::Glyph {
            ch: ' ',
            style: sea,
        },
    );
    for row in 0..SIZE.1 {
        let text = format!("api-server  working  {row:>2}  {}", "~ ".repeat(70));
        for (col, ch) in (0..SIZE.0).zip(text.chars()) {
            f.set(col, row, Cell::Glyph { ch, style: sea });
        }
    }
    f
}

/// The totals of the first `n` sessions of the story.
fn history(n: usize) -> History {
    let mut h = History::default();
    for (id, name, folder, _, t) in SESSIONS.iter().take(n) {
        let tally = Tally {
            counts: Counts {
                input: t[0],
                cache_write: t[1],
                cache_read: t[2],
                output: t[3],
            },
            cold: t[5],
            counted: t[6],
            subagent_output: t[4],
        };
        h.sessions.insert(
            (*id).to_owned(),
            SessionHistory {
                label: Label {
                    name: (*name).to_owned(),
                    folder: (*folder).to_owned(),
                    keeper: *name == "keeper",
                },
                hours: [(NOW_S / 3600 * 3600 - 3 * 3600, tally)].into(),
                days: std::collections::BTreeMap::new(),
                ..SessionHistory::default()
            },
        );
    }
    h
}

/// The table of the first `n` sessions over `range`, with the date the data starts when the
/// range is longer than the data.
fn table(n: usize, range: Range) -> (Table, Option<String>) {
    let live: BTreeSet<String> = SESSIONS
        .iter()
        .filter(|s| s.3)
        .map(|s| s.0.to_owned())
        .collect();
    let t = query(&history(n), range, NOW_S, &live, &|_| 0);
    let since = t.covers_from_s.filter(|_| t.short).map(|s| day_month(s, 0));
    (t, since)
}

/// The screen over the background, as a picture.
fn shot(
    screen: Option<&mut TokensScreen>,
    t: &(Table, Option<String>),
    progress: Progress,
) -> RgbFrame {
    shot_with(screen, t, progress, &[], Hours::TwentyFour)
}

/// [`shot`] with the periods of an open detail.
fn shot_with(
    screen: Option<&mut TokensScreen>,
    t: &(Table, Option<String>),
    progress: Progress,
    periods: &[Period],
    hours: Hours,
) -> RgbFrame {
    let mut f = behind();
    if let Some(s) = screen {
        let view = TokensView {
            table: &t.0,
            progress,
            since: t.1.as_deref(),
            periods,
            hours,
        };
        s.draw(&mut f, &view);
    }
    raster(&f, CELL.0, CELL.1)
}

/// Before, open, down to the ended session, sorted by input, six hours, Enter, closed.
fn table_frames() -> Vec<RgbFrame> {
    let mut s = TokensScreen::open();
    let mut t = table(6, Range::DEFAULT);
    let mut out = vec![
        shot(None, &t, Progress::Ready),
        shot(Some(&mut s), &t, Progress::Ready),
    ];
    for key in [
        Key::Char('j'),
        Key::Char('j'),
        Key::Char('l'),
        Key::Char('l'),
        Key::Char(']'),
        Key::Enter,
    ] {
        s.key(key, &t.0);
        t = table(6, s.range());
        out.push(shot(Some(&mut s), &t, Progress::Ready));
    }
    s.key(Key::Esc, &t.0);
    out.push(shot(None, &t, Progress::Ready));
    out
}

/// Before, open with nothing recorded, two range steps, closed.
fn empty_frames() -> Vec<RgbFrame> {
    let mut s = TokensScreen::open();
    let mut t = table(0, Range::DEFAULT);
    let mut out = vec![
        shot(None, &t, Progress::NoData),
        shot(Some(&mut s), &t, Progress::NoData),
    ];
    for _ in 0..2 {
        s.key(Key::Char(']'), &t.0);
        t = table(0, s.range());
        out.push(shot(Some(&mut s), &t, Progress::NoData));
    }
    out.push(shot(None, &t, Progress::NoData));
    out
}

/// Before, nothing read yet, then more files and more rows, then done.
fn reading_frames() -> Vec<RgbFrame> {
    let mut s = TokensScreen::open();
    let none = table(0, Range::DEFAULT);
    let mut out = vec![
        shot(None, &none, Progress::NoData),
        shot(Some(&mut s), &none, Progress::Reading { done: 0, found: 0 }),
    ];
    for (rows, done) in [(1, 40), (3, 400), (5, 780)] {
        let t = table(rows, Range::DEFAULT);
        out.push(shot(
            Some(&mut s),
            &t,
            Progress::Reading { done, found: 800 },
        ));
    }
    let t = table(6, Range::DEFAULT);
    out.push(shot(Some(&mut s), &t, Progress::Ready));
    out.push(shot(None, &t, Progress::Ready));
    out
}

/// The story's totals with more for the first session: five hours of the last hours (one
/// of them empty) and three older days, so that both the hours and the days have rows.
fn detail_history() -> History {
    let mut h = history(6);
    let tally = |output: u64| Tally {
        counts: Counts {
            input: output / 8,
            cache_write: output * 5,
            cache_read: output * 150,
            output,
        },
        cold: output / 30_000,
        counted: 20,
        subagent_output: output / 10,
    };
    let hour = NOW_S / 3600 * 3600;
    let day = i64::try_from(NOW_S / 86_400).unwrap_or(0);
    if let Some(s) = h.sessions.get_mut("s1") {
        s.hours = [
            (hour - 4 * 3600, tally(30_000)),
            (hour - 3 * 3600, tally(90_000)),
            (hour - 2 * 3600, Tally::default()),
            (hour - 3600, tally(160_000)),
            (hour, tally(72_000)),
        ]
        .into();
        s.days = [
            (day - 9, tally(300_000)),
            (day - 6, tally(120_000)),
            (day - 5, tally(250_000)),
        ]
        .into();
    }
    h
}

/// The table and, for `session`, its periods, over `range`.
fn detail_view(range: Range, session: Option<&str>) -> ((Table, Option<String>), Vec<Period>) {
    let h = detail_history();
    let live: BTreeSet<String> = SESSIONS
        .iter()
        .filter(|s| s.3)
        .map(|s| s.0.to_owned())
        .collect();
    let t = query(&h, range, NOW_S, &live, &|_| 0);
    let since = t.covers_from_s.filter(|_| t.short).map(|s| day_month(s, 0));
    let periods = session.map_or_else(Vec::new, |id| breakdown(&h, id, range, NOW_S, &|_| 0));
    ((t, since), periods)
}

/// `key` pressed `n` times on `screen`, over the table of its range.
fn press(screen: &mut TokensScreen, key: Key, n: usize) {
    for _ in 0..n {
        let t = detail_view(screen.range(), None).0;
        screen.key(key, &t.0);
    }
}

/// The picture of `screen` as it is, or of the background alone, with times written in `hours`.
fn look(screen: &mut TokensScreen, shown: bool, hours: Hours) -> RgbFrame {
    let open = screen.detail_session().map(str::to_owned);
    let (t, periods) = detail_view(screen.range(), open.as_deref());
    shot_with(
        shown.then_some(screen),
        &t,
        Progress::Ready,
        &periods,
        hours,
    )
}

/// Before, open, the hours of the first session, six hours, two weeks (days), back, closed.
fn hours_frames() -> Vec<RgbFrame> {
    hours_story(Hours::TwentyFour)
}

/// [`hours_frames`] with the times written in `hours`.
pub(super) fn hours_story(hours: Hours) -> Vec<RgbFrame> {
    let mut s = TokensScreen::open();
    let mut out = vec![look(&mut s, false, hours), look(&mut s, true, hours)];
    for (key, n) in [
        (Key::Char('d'), 1),
        (Key::Char(']'), 1),
        (Key::Char(']'), 17),
        (Key::Char('d'), 1),
    ] {
        press(&mut s, key, n);
        out.push(look(&mut s, true, hours));
    }
    press(&mut s, Key::Esc, 1);
    out.push(look(&mut s, false, hours));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_opens_changes_at_every_step_and_closes_cleanly() {
        let f = table_frames();
        assert_eq!(f.len(), 9);
        assert_eq!(f[0], f[8], "closing leaves the picture as it was");
        for pair in f[1..8].windows(2) {
            assert_ne!(pair[0], pair[1], "every step changes the picture");
        }
        assert_ne!(f[0], f[1]);
        assert!(
            f.iter()
                .all(|x| (x.width, x.height) == (SIZE.0 * CELL.0, SIZE.1 * CELL.1))
        );
    }

    #[test]
    fn the_hours_story_opens_a_session_changes_the_unit_and_goes_back() {
        let f = hours_frames();
        assert_eq!(f.len(), 7);
        assert_eq!(f[0], f[6]);
        for pair in f[1..6].windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
        let hours = detail_view(Range::DEFAULT, Some("s1")).1;
        assert_eq!(hours.len(), 4, "the empty hour is left out");
        let days = detail_view(Range::ALL[22], Some("s1")).1;
        assert_eq!(days.len(), 5, "two days of hours and three older days");
    }

    #[test]
    fn the_empty_story_steps_the_range_and_closes_cleanly() {
        let f = empty_frames();
        assert_eq!(f.len(), 5);
        assert_eq!(f[0], f[4]);
        for pair in f[1..4].windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }

    #[test]
    fn the_reading_story_adds_rows_until_done() {
        let f = reading_frames();
        assert_eq!(f.len(), 7);
        assert_eq!(f[0], f[6]);
        assert_ne!(f[0], f[1]);
        for pair in f[1..6].windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }

    #[test]
    fn the_story_sessions_are_in_the_table_over_the_default_range() {
        let (t, since) = table(6, Range::DEFAULT);
        assert_eq!(t.rows.len(), 6);
        assert_eq!(t.rows.iter().filter(|r| r.live).count(), 3);
        assert_eq!(since.as_deref(), Some("2 Jan"));
    }
}
