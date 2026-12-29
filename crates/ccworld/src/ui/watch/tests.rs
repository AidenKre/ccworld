//! The watch's keys, words and box, over stories made by hand. It must not know how a story
//! is worked out.

use ccworld_term::{Cell, Frame, Rgb, Style};

use super::words::{duration, gaps, known, limit, now_word, summary, title, when};
use super::*;
use crate::clock::Hours;
use crate::model::types::BlockReason;

const H: u64 = 3_600_000;
const M: u64 = 60_000;
/// Fri 2026-01-02 06:00 UTC.
const NOW: u64 = 1_767_333_600_000;

fn row(id: &str, waited_ms: u64, latest: What, at_ms: u64) -> Happened {
    Happened {
        id: id.to_owned(),
        waited_ms,
        latest,
        at_ms,
    }
}

fn story(rows: Vec<Happened>) -> Story {
    Story {
        span_h: 12,
        now_ms: NOW,
        rows,
        ..Story::default()
    }
}

fn many(n: usize) -> Story {
    story(
        (0..n)
            .map(|i| row(&format!("id-{i:02}-session"), 0, What::Finished, NOW - M))
            .collect(),
    )
}

/// The box drawn in a window of `size`, as the text of its rows, trailing blanks cut.
fn drawn(screen: &mut WatchScreen, story: Option<&Story>, size: (u16, u16)) -> Vec<String> {
    let style = Style {
        fg: Rgb::new(0, 0, 0),
        bg: Rgb::new(0, 0, 0),
        bold: false,
    };
    let blank = Cell::Glyph { ch: ' ', style };
    let mut frame = Frame::new(size.0, size.1, blank);
    let session = |id: &str| {
        let label = Label {
            name: if id.starts_with("id-") {
                String::new()
            } else {
                id.to_owned()
            },
            ..Label::default()
        };
        let activity = (!id.ends_with("gone")).then_some(Activity::Working);
        (label, activity)
    };
    let view = WatchView {
        story,
        session: &session,
        local: LocalTime::utc(),
    };
    let Some((x, y, w, h)) = screen.draw(&mut frame, &view) else {
        return Vec::new();
    };
    (y..y + h)
        .map(|r| {
            (x..x + w)
                .filter_map(|c| match frame.get(c, r) {
                    Some(Cell::Glyph { ch, .. }) => Some(ch),
                    _ => None,
                })
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect()
}

#[test]
fn w_q_and_esc_close_and_every_other_key_that_means_nothing_does_nothing() {
    let rows = [row("a", 0, What::Failed, NOW)];
    let mut screen = WatchScreen::open();
    for key in [Key::Char('w'), Key::Char('q'), Key::Esc] {
        assert_eq!(screen.key(key, &rows), WatchAction::Close, "{key:?}");
    }
    for key in [
        Key::Char('s'),
        Key::Char('u'),
        Key::Char('h'),
        Key::Tab,
        Key::Left,
        Key::Backspace,
    ] {
        assert_eq!(screen.key(key, &rows), WatchAction::None, "{key:?}");
    }
    assert_eq!(screen.span_h(), 12);
}

#[test]
fn the_brackets_step_the_span_and_the_ends_stay() {
    let mut screen = WatchScreen::open();
    let mut step = |key| (screen.key(key, &[]), screen.span_h());
    let (changed, same) = (WatchAction::Span, WatchAction::None);
    assert_eq!(step(Key::Char(']')), (changed.clone(), 24));
    assert_eq!(step(Key::Char(']')), (same.clone(), 24));
    assert_eq!(step(Key::Char('[')), (changed.clone(), 12));
    assert_eq!(step(Key::Char('[')), (changed.clone(), 4));
    assert_eq!(step(Key::Char('[')), (changed, 1));
    assert_eq!(step(Key::Char('[')), (same, 1));
}

#[test]
fn j_k_and_the_arrows_move_the_row_kept_by_id_and_enter_goes_to_it() {
    let rows = [
        row("a", 0, What::Failed, NOW),
        row("b", 0, What::Failed, NOW),
        row("c", 0, What::Failed, NOW),
    ];
    let go = |screen: &mut WatchScreen, rows: &[Happened]| screen.key(Key::Enter, rows);
    let at = |id: &str| WatchAction::Go(id.to_owned());
    let mut screen = WatchScreen::open();
    assert_eq!(go(&mut screen, &rows), at("a"));
    for (key, want) in [
        (Key::Char('k'), "a"),
        (Key::Char('j'), "b"),
        (Key::Down, "c"),
        (Key::Char('j'), "c"),
        (Key::Up, "b"),
    ] {
        screen.key(key, &rows);
        assert_eq!(go(&mut screen, &rows), at(want), "{key:?}");
    }
    // The same session stays chosen when the order changes; a gone one gives way.
    let turned = [rows[2].clone(), rows[0].clone(), rows[1].clone()];
    assert_eq!(go(&mut screen, &turned), at("b"));
    assert_eq!(go(&mut screen, &rows[2..]), at("c"));
    assert_eq!(go(&mut screen, &[]), WatchAction::None);
    screen.key(Key::Char('j'), &[]);
}

#[test]
fn a_length_of_time_is_written_in_hours_and_minutes() {
    for (ms, want) in [
        (0, "<1m"),
        (M - 1, "<1m"),
        (M, "1m"),
        (59 * M, "59m"),
        (H, "1h"),
        (7 * H + 10 * M, "7h 10m"),
        (2 * H + 5 * M, "2h 5m"),
        (30 * H, "30h"),
    ] {
        assert_eq!(duration(ms), want, "{ms}");
    }
}

#[test]
fn a_time_follows_the_clock_and_names_the_day_when_it_is_not_today() {
    let utc = LocalTime::utc();
    assert_eq!(when(NOW - 2 * H, NOW, utc), "04:00");
    assert_eq!(when(NOW - 8 * H, NOW, utc), "Thu 22:00");
    let twelve = utc.with_hours(Hours::Twelve);
    assert_eq!(when(NOW - 8 * H, NOW, twelve), "Thu 10:00 PM");
    // The clock went back an hour at 04:00 UTC: before it the offset was two hours, after it one.
    let turned = |s: u64| {
        if s < (NOW - 2 * H) / 1000 { 7200 } else { 3600 }
    };
    let local = LocalTime::new(&turned, 3600, Hours::TwentyFour);
    assert_eq!(when(NOW - 2 * H - M, NOW, local), "05:59");
    assert_eq!(when(NOW - 2 * H, NOW, local), "05:00");
}

#[test]
fn the_first_line_names_each_part_that_is_not_zero() {
    let mut told = story(Vec::new());
    assert_eq!(summary(&told).unwrap(), "nothing happened");
    told.totals = Totals {
        finished: 3,
        waited: 2,
        waited_ms: 7 * H + 10 * M,
        failed: 1,
        limited: 0,
    };
    assert_eq!(
        summary(&told).unwrap(),
        "3 finished · 2 waited for you, 7h 10m in all · 1 failed"
    );
    told.totals = Totals {
        limited: 2,
        ..Totals::default()
    };
    assert_eq!(summary(&told).unwrap(), "2 hit the limit");
    told.totals = Totals::default();
    told.limits = vec![LimitHit {
        at_ms: NOW,
        resets_at_s: None,
    }];
    assert_eq!(summary(&told), None);
}

#[test]
fn the_gaps_are_listed_up_to_three_and_summed_beyond_and_short_ones_left_out() {
    let utc = LocalTime::utc();
    let mut told = story(Vec::new());
    assert_eq!(gaps(&told, utc), None);
    told.gaps = vec![(NOW - 9 * H, NOW - 9 * H + 30 * M), (NOW - M + 1, NOW)];
    assert_eq!(
        gaps(&told, utc).unwrap(),
        "not watching Thu 21:00-Thu 21:30"
    );
    told.gaps = vec![
        (NOW - 5 * H, NOW - 4 * H),
        (NOW - 3 * H, NOW - 3 * H + M),
        (NOW - 2 * H, NOW - H),
    ];
    assert_eq!(
        gaps(&told, utc).unwrap(),
        "not watching 01:00-02:00, 03:00-03:01, 04:00-05:00"
    );
    told.gaps.push((NOW - 30 * M, NOW - 26 * M));
    assert_eq!(
        gaps(&told, utc).unwrap(),
        "not watching 4 times, 2h 5m in all"
    );
}

#[test]
fn a_plan_limit_has_its_time_and_reset_and_several_are_counted() {
    let utc = LocalTime::utc();
    let mut told = story(Vec::new());
    assert_eq!(limit(&told, utc), None);
    told.limits = vec![LimitHit {
        at_ms: NOW - 4 * H,
        resets_at_s: None,
    }];
    assert_eq!(limit(&told, utc).unwrap(), "plan limit hit 02:00");
    told.limits.push(LimitHit {
        at_ms: NOW - H,
        resets_at_s: Some(NOW / 1000 + 3 * 86_400),
    });
    assert_eq!(
        limit(&told, utc).unwrap(),
        "plan limit hit 2 times, last 05:00, resets Mon 06:00"
    );
}

#[test]
fn a_logbook_younger_than_the_span_is_said() {
    let mut told = story(Vec::new());
    assert_eq!(known(&told, LocalTime::utc()), None);
    told.known_from_ms = Some(NOW - 2 * H);
    assert_eq!(
        known(&told, LocalTime::utc()).unwrap(),
        "the logbook knows from 04:00"
    );
}

#[test]
fn the_title_and_what_a_session_does_now_are_worded() {
    assert_eq!(title(1), "watch · last 1 hour");
    assert_eq!(title(24), "watch · last 24 hours");
    let since_ms = 0;
    let blocked = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms,
    };
    for (activity, word) in [
        (None, "ended"),
        (Some(Activity::Working), "working"),
        (Some(blocked), "question"),
        (Some(Activity::Done { since_ms }), "done"),
        (Some(Activity::Anchored { since_ms }), "idle"),
    ] {
        assert_eq!(now_word(activity.as_ref()).0, word);
    }
}

#[test]
fn a_session_row_says_its_name_state_wait_and_latest_event() {
    let told = story(vec![
        row("harbour", 2 * H + 5 * M, What::Waiting, NOW - 2 * H - 5 * M),
        row("lantern-gone", 0, What::Finished, NOW - H),
        row("fresh", 0, What::Waiting, NOW),
    ]);
    let lines = drawn(&mut WatchScreen::open(), Some(&told), (136, 40));
    let has = |want: &[&str]| {
        assert!(
            lines.iter().any(|l| want.iter().all(|w| l.contains(w))),
            "{want:?} in {lines:#?}"
        );
    };
    has(&["› harbour", "working", "2h 5m", "waiting since 03:55"]);
    has(&["lantern-gone", "ended", "finished 05:00"]);
    has(&["fresh", "<1m", "waiting since 06:00"]);
    assert!(
        !lines
            .iter()
            .any(|l| l.contains("lantern-gone") && l.contains("<1m"))
    );
}

#[test]
fn the_box_fits_the_smallest_window_of_the_usage_table_and_nothing_smaller() {
    let mut told = many(1);
    told.known_from_ms = Some(NOW - H);
    told.gaps = vec![(NOW - H, NOW - H / 2)];
    told.limits = vec![LimitHit {
        at_ms: NOW - M,
        resets_at_s: None,
    }];
    let mut screen = WatchScreen::open();
    let lines = drawn(&mut screen, Some(&told), (92, 15));
    assert_eq!(lines.len(), 11);
    assert!(lines.iter().all(|l| l.chars().count() == 88), "{lines:#?}");
    // With all three lines about the span the one session still shows, above the keys.
    assert!(lines[6].contains("› id-00-se"), "{lines:#?}");
    assert!(lines[9].contains("w/q/Esc close"), "{lines:#?}");
    for size in [(91, 15), (92, 14), (20, 5)] {
        assert!(drawn(&mut screen, Some(&told), size).is_empty(), "{size:?}");
    }
}

#[test]
fn a_long_name_is_cut_and_the_columns_stay_where_they_are() {
    let long = "a-very-long-name-of-a-ship-".repeat(4);
    let told = story(vec![
        row(&long, H, What::Waited, NOW - H),
        row(
            "港の café の長い名前".repeat(3).as_str(),
            0,
            What::Left,
            NOW,
        ),
    ]);
    let lines = drawn(&mut WatchScreen::open(), Some(&told), (92, 15));
    let cut = lines.iter().find(|l| l.contains("a-very")).unwrap();
    assert!(cut.contains('…'), "{cut}");
    assert!(
        cut.contains("working          1h  waited until 05:00"),
        "{cut}"
    );
}

#[test]
fn more_rows_than_fit_scroll_with_the_chosen_one_and_say_where_they_are() {
    let told = many(40);
    let mut screen = WatchScreen::open();
    let lines = drawn(&mut screen, Some(&told), (136, 40));
    let shown = |lines: &[String]| {
        lines
            .iter()
            .filter(|l| l.contains("finished 05:59"))
            .count()
    };
    let visible = shown(&lines);
    assert_eq!(visible, 36 - 7 - 1);
    assert!(
        lines.iter().any(|l| l.contains(" 1-28 of 40 ")),
        "{lines:#?}"
    );
    for _ in 0..39 {
        screen.key(Key::Char('j'), &told.rows);
    }
    let lines = drawn(&mut screen, Some(&told), (136, 40));
    assert_eq!(shown(&lines), visible);
    assert!(
        lines.iter().any(|l| l.contains(" 13-40 of 40 ")),
        "{lines:#?}"
    );
    assert!(lines.iter().any(|l| l.contains("› id-39-se")), "{lines:#?}");
    // Up again: the window moves only when the chosen row would leave it.
    for _ in 0..39 {
        screen.key(Key::Char('k'), &told.rows);
    }
    let lines = drawn(&mut screen, Some(&told), (136, 40));
    assert!(lines.iter().any(|l| l.contains("› id-00-se")), "{lines:#?}");
}

#[test]
fn no_logbook_and_an_ended_session_are_said_in_their_places() {
    let mut screen = WatchScreen::open();
    let lines = drawn(&mut screen, None, (136, 40));
    assert_eq!(lines[1].trim_matches(['│', ' ']), "no logbook yet");
    screen.say_ended("0123456789abcdef", &Label::default());
    let lines = drawn(&mut screen, None, (136, 40));
    assert!(
        lines[34].contains("01234567 has ended: there is no window to go to"),
        "{lines:#?}"
    );
    screen.key(Key::Char('x'), &[]);
    let lines = drawn(&mut screen, None, (136, 40));
    assert!(
        lines[34].contains("[ ] span · j k row · Enter go"),
        "{lines:#?}"
    );
}

#[test]
fn the_first_row_shown_stays_marked_when_another_comes_before_it() {
    let mut screen = WatchScreen::open();
    let mut told = many(2);
    drawn(&mut screen, Some(&told), (136, 40));
    told.rows.swap(0, 1);
    assert_eq!(
        screen.key(Key::Enter, &told.rows),
        WatchAction::Go("id-00-session".into())
    );
}

#[test]
fn a_new_span_marks_its_top_row_unless_one_was_chosen() {
    let mut told = many(2);
    let mut shown = WatchScreen::open();
    let mut chosen = WatchScreen::open();
    chosen.key(Key::Char('j'), &told.rows);
    chosen.key(Key::Char('k'), &told.rows);
    for screen in [&mut shown, &mut chosen] {
        drawn(screen, Some(&told), (136, 40));
        screen.key(Key::Char('['), &told.rows);
    }
    told.rows.swap(0, 1);
    for (screen, id) in [(&mut shown, "id-01"), (&mut chosen, "id-00")] {
        drawn(screen, Some(&told), (136, 40));
        let go = WatchAction::Go(format!("{id}-session"));
        assert_eq!(screen.key(Key::Enter, &told.rows), go);
    }
}

#[test]
fn an_ended_turn_is_working_done_or_idle() {
    for (agents, seen, word) in [(1, false, "working"), (0, false, "done"), (0, true, "idle")] {
        let activity = Activity::Background {
            since_ms: 0,
            agents,
            tasks: 1,
            seen,
        };
        assert_eq!(now_word(Some(&activity)).0, word);
    }
}
