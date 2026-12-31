//! R38: the notices beside the top bar.

use ccworld::app::run::NO_HOOKS;
use ccworld::ui::countdown::Counting;
use ccworld::ui::hud::MIN_NOTICE_COLS;
use ccworld::ui::text::{LocalTime, top_bar_counting};

use super::*;

/// R38: notices sit flush right on row 0, joined in order, cleaned of controls, empty ones
/// skipped, and never touching the bar.
#[test]
fn notices_sit_flush_right_cleaned_and_joined() {
    let v = view_of(vec![]);
    let notices = vec![
        String::new(),
        "\u{1b}\u{7}\u{200b}\u{202e}".into(),
        "remote control is off\u{1b}[0m\u{9b}".into(),
        NO_HOOKS.into(),
    ];
    let grid = draw(&v, None, &notices);
    let row = row_text(&grid, 0);
    // The escape goes and its printable tail stays, so the notice cannot drive the terminal.
    let want = format!("remote control is off[0m · {NO_HOOKS}");
    assert!(row.ends_with(&format!("{want}.")), "{row}");
    assert_eq!(grid.get(MIN_COLS - 2, 0).map(|c| c.1), Some(Tone::Alert));
    assert!(
        row.contains("usage unknown · 0 sessions · 0/min · 0 need you...."),
        "{row}"
    );
}

/// The widest usage bar: both windows at 100%, the second reset on another day, and a fleet
/// of 40 sessions.
fn widest_bar() -> FleetView {
    let mut v = view_of(vec![]);
    v.total = 40;
    v.usage = Some(Usage {
        five_hour: Some(win(100, AT_1305)),
        seven_day: Some(win(100, DAY0 + 2 * 86_400 + 9 * 3600)),
    });
    v
}

/// Row 0 of the top bar of `v` on a grid of `cols` by `rows`.
fn row_of(v: &FleetView, cols: u16, rows: u16, notices: &[String]) -> String {
    let mut grid = TextGrid::new(cols, rows);
    let hud = Hud {
        view: v,
        selected: None,
        rename: None,
        notices,
        now_ms: NOW_MS,
        local: LocalTime::utc(),
    };
    draw_hud(&mut grid, &hud);
    row_text(&grid, 0)
}

/// R38: beside the widest usage bar the no-hooks notice is shown whole, never cut, at 136
/// columns and at 272. The 136-column row has no room for the seven-day window's countdown beside
/// the notice and keeps the five-hour window's; at 272 both stay.
#[test]
fn the_no_hooks_notice_is_whole_beside_the_widest_bar() {
    let v = widest_bar();
    let local = LocalTime::utc();
    for ((cols, rows), counting) in [
        ((MIN_COLS, MIN_ROWS), Counting::LADDER[1]),
        ((2 * MIN_COLS, 2 * MIN_ROWS), Counting::LADDER[0]),
    ] {
        let bar = text(&top_bar_counting(&v, NOW_MS, local, counting));
        let row = row_of(&v, cols, rows, &[NO_HOOKS.to_string()]);
        assert!(row.starts_with(&format!(".{bar}")), "{row}");
        assert!(row.ends_with(&format!("{NO_HOOKS}.")), "{row}");
        assert!(!row.contains('…'), "{row}");
    }
}

/// R38: when the bar leaves fewer than a notice's minimum columns the notice is dropped
/// rather than drawn over the bar.
#[test]
fn a_notice_never_overwrites_the_bar() {
    let mut v = widest_bar();
    v.hidden = (0..28).map(|i| format!("h{i}")).collect();
    v.plan_limit = Some(PlanLimit {
        window: "five_hour".into(),
        resets_at_s: AT_1305,
        hit_ms: NOW_MS,
    });
    let grid = draw(&v, None, &[NO_HOOKS.to_string()]);
    let row = row_text(&grid, 0);
    assert!(row.contains("+28 hidden"), "{row}");
    assert!(!row.contains("no hooks"), "{row}");
}

/// R38: a notice is dropped, not cut, when its room is one column under the minimum.
#[test]
fn a_notice_with_too_little_room_is_dropped_whole() {
    let v = widest_bar();
    let bar = text(&top_bar(&v, NOW_MS, LocalTime::utc()));
    // The bar starts at column 1 and the panel's border takes the last column (2 in all); the
    // notice keeps 3 blank columns from the bar, then needs MIN_NOTICE_COLS.
    let (padding, gap) = (2, 3);
    let cols = u16::try_from(bar.chars().count()).unwrap() + padding + gap + MIN_NOTICE_COLS - 1;
    let row = row_of(&v, cols, MIN_ROWS, &[NO_HOOKS.to_string()]);
    assert!(row.starts_with(&format!(".{bar}")), "{row}");
    assert!(!row.contains("no hooks"), "{row}");
    assert!(!row.contains('…'), "{row}");
}
