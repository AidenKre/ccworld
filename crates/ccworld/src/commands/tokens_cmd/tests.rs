//! Tests for choosing a window: rounding to whole hours, the edge of the hourly history, the
//! plan window asked for only when wanted, and bounds at the ends of the clock.

use super::*;

/// The start of an hour; every `now` below is twenty minutes past it.
const H: u64 = 1_699_999_200;
const NOW: u64 = H + 1200;

fn utc(_: u64) -> i32 {
    0
}

fn never() -> Option<u64> {
    panic!("the plan window was asked for")
}

fn between(since: u64, until: Option<u64>) -> Result<Chosen, String> {
    choose(TokensWindow::Between { since, until }, NOW, &never, &utc)
}

fn since(from_s: u64, until_s: u64) -> Chosen {
    Chosen {
        kind: "since",
        range: None,
        from_s: Some(from_s),
        until_s,
    }
}

#[test]
fn a_range_is_taken_as_the_table_takes_it_and_ends_with_the_current_hour() {
    let five = Range::named("5h").unwrap();
    let chosen = choose(TokensWindow::Range(five), NOW, &never, &utc);
    let expected = Chosen {
        kind: "range",
        range: Some(five),
        from_s: Some(H - 5 * 3600),
        until_s: H + 3600,
    };
    assert_eq!(chosen, Ok(expected));
    let all = Range::named("all").unwrap();
    let chosen = choose(TokensWindow::Range(all), H, &never, &utc).unwrap();
    assert_eq!((chosen.from_s, chosen.until_s), (None, H + 3600));
}

#[test]
fn since_rounds_down_and_until_rounds_up_to_whole_hours() {
    assert_eq!(between(H - 3600, None), Ok(since(H - 3600, H + 3600)));
    assert_eq!(between(H - 1, None), Ok(since(H - 3600, H + 3600)));
    assert_eq!(between(H, Some(H + 1)), Ok(since(H, H + 3600)));
    assert_eq!(between(H, Some(H + 3600)), Ok(since(H, H + 3600)));
    assert_eq!(between(H, Some(H + 3599)), Ok(since(H, H + 3600)));
}

#[test]
fn a_window_must_end_after_it_starts() {
    let refused = Err("the window ends before it starts".to_string());
    assert_eq!(between(H, Some(H)), refused);
    assert_eq!(between(H + 1800, Some(H + 1)), refused);
    assert_eq!(between(H, Some(H - 1)), refused);
    assert_eq!(between(H + 7200, None), refused);
    assert_eq!(
        between(H + 3600, Some(H + 7200)),
        Ok(since(H + 3600, H + 7200))
    );
}

#[test]
fn an_until_not_after_its_since_is_refused_before_either_is_rounded() {
    let refused = Err("the window ends before it starts".to_string());
    assert_eq!(between(H + 1800, Some(H + 1800)), refused);
    assert_eq!(between(H + 1800, Some(H + 1799)), refused);
    assert_eq!(between(H + 3599, Some(H)), refused);
    assert_eq!(between(H + 1800, Some(H + 1801)), Ok(since(H, H + 3600)));
    assert_eq!(between(H, Some(H + 1)), Ok(since(H, H + 3600)));
}

#[test]
fn the_hourly_history_begins_at_the_first_whole_hour_eight_days_back() {
    let edge = ceil_hour(NOW - HOURLY_KEEP_S);
    assert_eq!(edge % 3600, 0);
    assert!((NOW - HOURLY_KEEP_S..NOW - HOURLY_KEEP_S + 3600).contains(&edge));
    assert_eq!(between(edge, None), Ok(since(edge, H + 3600)));
    let refused = Err(format!(
        "the window starts before the hourly token history, which begins at {edge}; use \
         --range for longer"
    ));
    assert_eq!(between(edge - 1, None), refused);
    assert_eq!(between(0, None), refused);
}

#[test]
fn the_plan_window_is_the_week_before_its_reset_in_whole_hours() {
    let reset = H + 3 * 86_400 + 600;
    let chosen = choose(TokensWindow::PlanWindow, NOW, &|| Some(reset), &utc);
    let expected = Chosen {
        kind: "plan_window",
        range: None,
        from_s: Some(H + 3 * 86_400 - WEEK_S),
        until_s: H + 3 * 86_400 + 3600,
    };
    assert_eq!(chosen, Ok(expected));
    let none = choose(TokensWindow::PlanWindow, NOW, &|| None, &utc);
    assert_eq!(none, Err("no seven-day plan window is saved".to_string()));
    // A reset long past is refused for being past, before the hourly history is looked at.
    let old = choose(
        TokensWindow::PlanWindow,
        NOW,
        &|| Some(NOW - 2 * WEEK_S),
        &utc,
    );
    assert_eq!(old, Err(passed(NOW - 2 * WEEK_S)));
}

fn passed(reset: u64) -> String {
    format!(
        "the saved seven-day plan window reset at {reset}; it is renewed when Claude Code next \
         reports it"
    )
}

#[test]
fn a_plan_window_whose_reset_is_not_in_the_future_is_refused() {
    let plan = |reset: u64| choose(TokensWindow::PlanWindow, NOW, &move || Some(reset), &utc);
    assert_eq!(plan(NOW), Err(passed(NOW)));
    assert_eq!(plan(NOW - 1), Err(passed(NOW - 1)));
    assert_eq!(plan(0), Err(passed(0)));
    let next = plan(NOW + 1).unwrap();
    assert_eq!((next.from_s, next.until_s), (Some(H - WEEK_S), H + 3600));
}

#[test]
fn bounds_at_the_ends_of_the_clock_do_not_overflow() {
    let top = u64::MAX / 3600 * 3600;
    assert_eq!(ceil_hour(u64::MAX), top);
    assert_eq!(ceil_hour(0), 0);
    assert_eq!(ceil_hour(1), 3600);
    let chosen = between(H, Some(u64::MAX)).unwrap();
    assert_eq!(chosen.until_s, top);
    let early = choose(
        TokensWindow::Between {
            since: 0,
            until: None,
        },
        10,
        &never,
        &utc,
    );
    assert_eq!(early, Ok(since(0, 3600)));
}
