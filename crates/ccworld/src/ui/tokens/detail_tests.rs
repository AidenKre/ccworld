//! Tests for one session's periods in the token table: the keys that open, leave and scroll
//! them, and what is drawn for hours, days, a long list and none.

use ccworld_term::{Frame, Key};

use super::tests::{blank, cells, line, three};
use super::*;
use crate::tokens::range::{Period, When};
use crate::tokens::{Counts, Tally};

/// 2026-01-20T10:00:00Z, a Tuesday.
const TUESDAY_TEN: u64 = 1_768_903_200;

fn period(when: When, output: u64) -> Period {
    Period {
        when,
        tally: Tally {
            counts: Counts {
                output,
                ..Counts::default()
            },
            ..Tally::default()
        },
        share_permille: Some(500),
        cold_permille: None,
    }
}

fn shown(screen: &mut TokensScreen, table: &Table, periods: &[Period]) -> Frame {
    let mut f = blank(136, 40);
    let view = TokensView {
        periods,
        ..super::tests::view(table, Progress::Ready)
    };
    screen.draw(&mut f, &view);
    f
}

#[test]
fn d_opens_the_chosen_session_and_back_leaves_the_row_and_range_it_had() {
    let t = three();
    let mut s = TokensScreen::open();
    assert_eq!(s.key(Key::Char('j'), &t), TokensAction::None);
    assert_eq!(s.key(Key::Char('d'), &t), TokensAction::None);
    assert_eq!(s.detail_session(), Some("b"));
    // The table's own keys do nothing here, and the range keys do.
    let range = s.range();
    s.key(Key::Char('l'), &t);
    s.key(Key::Char('j'), &t);
    s.key(Key::Enter, &t);
    assert_eq!((s.sort(), s.detail_session()), (Sort::Output, Some("b")));
    s.key(Key::Char(']'), &t);
    assert_eq!(s.range(), range.next());
    s.key(Key::Char('['), &t);
    assert_eq!(s.range(), range);
    s.key(Key::Esc, &t);
    assert_eq!(s.detail_session(), None);
    assert_eq!(s.chosen(&t).map(|r| r.session.as_str()), Some("b"));
    // `d` goes back too, and `u` closes everything from inside.
    s.key(Key::Char('d'), &t);
    s.key(Key::Char('d'), &t);
    assert_eq!(s.detail_session(), None);
    s.key(Key::Char('d'), &t);
    assert_eq!(s.key(Key::Char('u'), &t), TokensAction::Close);
    s.key(Key::Char('d'), &t);
    assert_eq!(s.key(Key::Char('q'), &t), TokensAction::Close);
}

#[test]
fn d_with_no_rows_opens_nothing() {
    let t = Table {
        rows: Vec::new(),
        ..three()
    };
    let mut s = TokensScreen::open();
    s.key(Key::Char('d'), &t);
    assert_eq!(s.detail_session(), None);
}

#[test]
fn hours_are_written_as_a_weekday_and_the_hour_under_the_tables_columns() {
    let t = three();
    let mut s = TokensScreen::open();
    s.key(Key::Char('d'), &t);
    let hour = |start_s| When::Hour {
        start_s,
        offset_s: 0,
    };
    let periods = [
        period(hour(TUESDAY_TEN), 123_000),
        period(hour(TUESDAY_TEN - 3600), 4_000),
    ];
    let f = shown(&mut s, &t, &periods);
    let title = cells(&f, 4, 3, 128);
    assert!(
        title.starts_with("Token usage · api · web · last 5h · by hour"),
        "{title}"
    );
    let header = line(&f, 4);
    for word in [
        "Period",
        "Output",
        "Share",
        "Input",
        "Cache write",
        "Cache read",
        "Cold",
    ] {
        assert!(header.contains(word), "{word}: {header}");
    }
    assert!(!header.contains("Session"), "{header}");
    let (first, second) = (line(&f, 6), line(&f, 7));
    assert!(
        first.contains("Tue 10:00") && first.contains("123k"),
        "{first}"
    );
    assert!(
        second.contains("Tue 09:00") && second.contains("4.0k"),
        "{second}"
    );
    assert!(first.contains("50%"), "{first}");
    let total = line(&f, 35);
    assert!(total.contains("Total") && total.contains("127k"), "{total}");
    assert!(line(&f, 36).contains("[ ] range · j k scroll · d/Esc back · u close"));
    // Over the table's columns: the same cells the table puts "Output" in.
    let mut t_screen = TokensScreen::open();
    let table_header = line(&shown(&mut t_screen, &t, &[]), 4);
    assert_eq!(header.find("Output"), table_header.find("Output"));
}

#[test]
fn days_are_written_as_a_weekday_and_the_date_and_the_title_says_by_day() {
    let t = three();
    let mut s = TokensScreen::open();
    s.key(Key::Char('d'), &t);
    for _ in 0..18 {
        s.key(Key::Char(']'), &t);
    }
    let day = 1_768_867_200 / 86_400;
    let f = shown(&mut s, &t, &[period(When::Day(day), 9_000)]);
    assert!(cells(&f, 4, 3, 128).contains("last 2w · by day"));
    assert!(line(&f, 6).contains("Tue 20 Jan"), "{}", line(&f, 6));
}

#[test]
fn a_session_with_nothing_in_the_range_says_so_and_has_no_total() {
    let t = three();
    let mut s = TokensScreen::open();
    s.key(Key::Char('d'), &t);
    let f = shown(&mut s, &t, &[]);
    let words = "No usage for this session in this range.";
    assert_eq!(cells(&f, 4, 20, 128).trim(), words);
    assert_eq!(cells(&f, 4, 35, 128).trim(), "");
}

#[test]
fn a_long_list_scrolls_and_stops_at_the_last_period() {
    let t = three();
    let mut s = TokensScreen::open();
    s.key(Key::Char('d'), &t);
    let day = 20_473;
    let periods: Vec<Period> = (0..40).map(|i| period(When::Day(day - i), 1_000)).collect();
    let before = line(&shown(&mut s, &t, &periods), 6);
    assert!(before.contains("Tue 20 Jan"), "{before}");
    for _ in 0..100 {
        s.key(Key::Char('j'), &t);
    }
    // 28 rows fit, so the last 28 of 40 show: the first row is the 13th period.
    let end = line(&shown(&mut s, &t, &periods), 6);
    assert!(
        end.contains("Thu  8 Jan") || end.contains("Thu 8 Jan"),
        "{end}"
    );
    for _ in 0..100 {
        s.key(Key::Char('k'), &t);
    }
    assert_eq!(line(&shown(&mut s, &t, &periods), 6), before);
}

#[test]
fn hours_carry_their_date_once_the_range_is_long_enough_to_repeat_an_hour() {
    let t = three();
    let hour = When::Hour {
        start_s: TUESDAY_TEN,
        offset_s: 0,
    };
    // 18 hours and under show one hour of day once; 24 hours and over show it twice.
    for (presses, dated) in [(9, false), (11, true), (12, true)] {
        let mut s = TokensScreen::open();
        s.key(Key::Char('d'), &t);
        for _ in 0..presses {
            s.key(Key::Char(']'), &t);
        }
        let first = line(&shown(&mut s, &t, &[period(hour, 5)]), 6);
        assert_eq!(
            first.contains("Tue 20 Jan 10:00"),
            dated,
            "{presses}: {first}"
        );
        assert!(first.contains("Tue "), "{first}");
    }
}

#[test]
fn only_the_periods_header_leaves_the_state_column_untitled() {
    let t = three();
    let mut s = TokensScreen::open();
    let table = line(&shown(&mut s, &t, &[]), 4);
    assert!(table.contains("State"), "{table}");
    s.key(Key::Char('d'), &t);
    let detail = line(&shown(&mut s, &t, &[]), 4);
    assert!(
        !detail.contains("State") && detail.contains("Period"),
        "{detail}"
    );
}

#[test]
fn a_total_of_periods_with_no_output_has_no_share_instead_of_all_of_it() {
    let t = three();
    let mut s = TokensScreen::open();
    s.key(Key::Char('d'), &t);
    let mut cached = period(
        When::Hour {
            start_s: TUESDAY_TEN,
            offset_s: 0,
        },
        0,
    );
    cached.tally.counts.cache_read = 7_000;
    cached.share_permille = None;
    let f = shown(&mut s, &t, &[cached]);
    // Output 0, then the share column left blank, then input, cache write, cache read and cold.
    let want = "..│   Total                                                               0              0            0        7.0k                0 │..";
    assert_eq!(line(&f, 35), want);
}

/// [`shown`] with the hours written as `hours` says.
fn shown_in(hours: Hours, screen: &mut TokensScreen, table: &Table, periods: &[Period]) -> Frame {
    let mut f = blank(136, 40);
    let view = TokensView {
        periods,
        hours,
        ..super::tests::view(table, Progress::Ready)
    };
    screen.draw(&mut f, &view);
    f
}

#[test]
fn hours_follow_the_clock_setting_with_and_without_the_date() {
    let t = three();
    let hour = |start_s| When::Hour {
        start_s,
        offset_s: 0,
    };
    let periods = [
        period(hour(TUESDAY_TEN + 3600 * 3 + 300), 5),
        period(hour(TUESDAY_TEN + 3600 * 14), 5),
        period(hour(TUESDAY_TEN + 3600 * 14 - 36_000), 5),
    ];
    let mut s = TokensScreen::open();
    s.key(Key::Char('d'), &t);
    let f = shown_in(Hours::Twelve, &mut s, &t, &periods);
    assert!(line(&f, 6).contains("Tue 1:05 PM"), "{}", line(&f, 6));
    assert!(line(&f, 7).contains("Wed 12:00 AM"), "{}", line(&f, 7));
    assert!(line(&f, 8).contains("Tue 2:00 PM"), "{}", line(&f, 8));
    let f = shown_in(Hours::TwentyFour, &mut s, &t, &periods);
    assert!(line(&f, 6).contains("Tue 13:05"), "{}", line(&f, 6));
    assert!(line(&f, 7).contains("Wed 00:00"), "{}", line(&f, 7));
    for press in 0..11 {
        s.key(Key::Char(']'), &t);
        let _ = press;
    }
    let f = shown_in(Hours::Twelve, &mut s, &t, &periods[..1]);
    assert!(
        line(&f, 6).contains("Tue 20 Jan 1:05 PM"),
        "{}",
        line(&f, 6)
    );
}
