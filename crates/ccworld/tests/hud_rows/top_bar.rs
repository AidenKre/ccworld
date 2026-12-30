//! R36: the top bar's usage windows, reset times, plan limit and fleet counts.

use super::fleet::{START, file, fleet, quota, snap};
use super::*;
use ccworld::clock::Hours;
use ccworld::ui::countdown::Counting;
use ccworld::ui::text::{LocalTime, top_bar_counting};

/// R36: the reset is named by day when it falls on another local day, judged in the local
/// offset: 02:00 UTC Thursday is still Wednesday evening at UTC-5, and a 06:00 UTC reset then
/// is Thursday 01:00 local.
#[test]
fn a_reset_past_local_midnight_names_its_day_in_a_negative_offset() {
    let now_ms = (DAY0 + 86_400 + 2 * 3600) * 1000;
    let reset = DAY0 + 86_400 + 6 * 3600;
    let minus5 = |_: u64| -5 * 3600;
    let mut v = view_of(vec![]);
    v.usage = Some(Usage {
        five_hour: Some(win(61, reset)),
        seven_day: None,
    });
    let bar = text(&top_bar(
        &v,
        now_ms,
        LocalTime::new(&minus5, -5 * 3600, Hours::TwentyFour),
    ));
    assert!(bar.starts_with("5h 61% · resets Thu 01:00"), "{bar}");
    let same_evening = DAY0 + 86_400 + 4 * 3600;
    v.usage = Some(Usage {
        five_hour: Some(win(61, same_evening)),
        seven_day: None,
    });
    let bar = text(&top_bar(
        &v,
        now_ms,
        LocalTime::new(&minus5, -5 * 3600, Hours::TwentyFour),
    ));
    assert!(bar.starts_with("5h 61% · resets 23:00"), "{bar}");
}

/// R36: a reset at the epoch with a negative offset still reads a clock time and a day.
#[test]
fn a_reset_before_the_epoch_in_local_time_does_not_break() {
    let mut v = view_of(vec![]);
    v.usage = Some(Usage {
        five_hour: Some(win(0, 0)),
        seven_day: Some(win(100, u64::MAX)),
    });
    let bar = text(&top_bar(
        &v,
        NOW_MS,
        LocalTime::new(&|_| -3600, -3600, Hours::TwentyFour),
    ));
    assert!(
        bar.starts_with("5h 0% · resets Wed 23:00 · 7d 100% · resets "),
        "{bar}"
    );
}

/// R36: a plan limit leads in red and the windows, counts and hidden ships still follow in
/// order; `K need you` counts blocked, error and done only, never limited, anchored or working.
#[test]
fn the_top_bar_counts_only_the_attention_queue() {
    let ships = vec![
        session("w", Activity::Working),
        session("b", blocked(BlockReason::Question, 1)),
        session(
            "e",
            Activity::Error {
                message: String::new(),
                since_ms: 1,
            },
        ),
        session("d", Activity::Done { since_ms: 1 }),
        session("a", Activity::Anchored { since_ms: 1 }),
        session(
            "l",
            Activity::Limited {
                resets_at_s: AT_1305,
                since_ms: 1,
            },
        ),
    ];
    let mut v = view_of(ships);
    v.total = 9;
    v.hidden = (0..3).map(|i| format!("h{i}")).collect();
    v.plan_limit = Some(PlanLimit {
        window: "five_hour".into(),
        resets_at_s: AT_1305,
        hit_ms: NOW_MS,
    });
    v.usage = Some(Usage {
        five_hour: Some(win(100, AT_1305)),
        seven_day: Some(win(23, DAY0 + 2 * 86_400 + 9 * 3600)),
    });
    let bar = top_bar(&v, NOW_MS, LocalTime::utc());
    assert_eq!(
        bar[0],
        ("plan limit · resets 13:05".to_string(), Tone::Danger)
    );
    assert_eq!(
        text(&bar),
        "plan limit · resets 13:05 · 5h 100% · resets 13:05 · 7d 23% · resets Fri 09:00 \
         · 9 sessions · 0/min · 3 need you · +3 hidden"
    );
}

/// R36: at the widest the first build can produce on one plan (plan limit, both windows with a
/// weekday on the 7-day, a crowd with large counts) the whole bar fits on the 136-column row,
/// so `+N hidden` is never cut.
#[test]
fn the_widest_realistic_top_bar_fits_whole() {
    let mut ships: Vec<Session> = (0..12)
        .map(|i| session(&format!("s{i}"), blocked(BlockReason::Question, 1)))
        .collect();
    for s in &mut ships {
        s.tokens_per_min = 49_980;
    }
    let mut v = view_of(ships);
    v.total = 40;
    v.hidden = (0..28).map(|i| format!("h{i}")).collect();
    v.plan_limit = Some(PlanLimit {
        window: "five_hour".into(),
        resets_at_s: AT_1305,
        hit_ms: NOW_MS,
    });
    v.usage = Some(Usage {
        five_hour: Some(win(100, AT_1305)),
        seven_day: Some(win(100, DAY0 + 2 * 86_400 + 9 * 3600)),
    });
    let grid = draw(&v, None, &[]);
    let row = row_text(&grid, 0);
    assert!(
        row.contains("40 sessions · 599k/min · 12 need you · +28 hidden"),
        "{row}"
    );
    assert!(!row.contains('…'), "{row}");
}

/// The 12-hour form is wider than the 24-hour one, so it gets its own width check: two windows
/// (the 7-day reset on a weekday) and a realistic 20-session fleet still fit on the 136-column row.
#[test]
fn the_top_bar_with_two_windows_and_twenty_sessions_fits_in_twelve_hours() {
    let mut ships: Vec<Session> = (0..20)
        .map(|i| session(&format!("s{i}"), blocked(BlockReason::Question, 1)))
        .collect();
    for s in &mut ships {
        s.tokens_per_min = 49_980;
    }
    let mut v = view_of(ships);
    v.usage = Some(Usage {
        five_hour: Some(win(100, AT_1305)),
        seven_day: Some(win(100, DAY0 + 2 * 86_400 + 9 * 3600)),
    });
    let local = LocalTime::utc().with_hours(Hours::Twelve);
    let bar = text(&top_bar(&v, NOW_MS, local));
    assert!(
        bar.contains("1:05 PM") && bar.contains("Fri 9:00 AM"),
        "{bar}"
    );
    // Both countdowns fit as well, and the row shows them.
    let bar = text(&top_bar_counting(&v, NOW_MS, local, Counting::LADDER[0]));
    assert!(
        bar.contains("(3h 05m 00s)") && bar.contains("(1d 23h 00m 00s)"),
        "{bar}"
    );
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    let hud = Hud {
        view: &v,
        selected: None,
        rename: None,
        notices: &[],
        now_ms: NOW_MS,
        local,
    };
    draw_hud(&mut grid, &hud);
    let row = row_text(&grid, 0);
    assert!(row.contains(&bar), "{row}");
    assert!(!row.contains('…'), "{row}");
}

/// R36: the plan limit shows until the reset instant and is gone at it, to the millisecond.
#[test]
fn the_plan_limit_ends_exactly_at_its_reset() {
    let reset_s = START / 1000 + 600;
    let mut f = fleet();
    let files = [file("a", 1, true, 1)];
    let mut s = snap(START, &files, vec![]);
    s.transcripts.insert("a".to_owned(), quota(START, reset_s));
    f.update(&s);
    let before = reset_s * 1000 - 1;
    f.update(&snap(before, &files, vec![]));
    let v = f.view(before);
    assert!(text(&top_bar(&v, before, LocalTime::utc())).starts_with("plan limit · resets "));
    let at = reset_s * 1000;
    f.update(&snap(at, &files, vec![]));
    let v = f.view(at);
    assert_eq!(v.plan_limit, None);
    assert!(!text(&top_bar(&v, at, LocalTime::utc())).contains("plan limit"));
}
