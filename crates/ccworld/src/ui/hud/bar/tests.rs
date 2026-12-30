//! Tests of where the top bar gives up its countdowns: first the seven-day window's, then the
//! five-hour window's, before a notice is cut or the bar is, at the smallest window of 136
//! columns and in 12-hour time.

use super::*;
use crate::clock::Hours;
use crate::model::types::{FleetView, PlanLimit, Usage, UsageWindow};
use crate::ui::hud::draw_hud;
use crate::ui::labels::{MIN_COLS, MIN_ROWS, TextGrid};
use crate::ui::text::LocalTime;

/// 2023-11-15 00:00:00 UTC, a Wednesday.
const DAY0: u64 = 1_700_006_400;
const NOW_MS: u64 = (DAY0 + 10 * 3600) * 1000;

fn view(hidden: bool) -> FleetView {
    let window = |used_pct, resets_at_s| UsageWindow {
        used_pct,
        resets_at_s,
    };
    let mut v = FleetView {
        usage: Some(Usage {
            five_hour: Some(window(61, DAY0 + 23 * 3600 + 5 * 60)),
            seven_day: Some(window(20, DAY0 + 5 * 86_400 + 15 * 3600 + 45 * 60)),
        }),
        ..FleetView::default()
    };
    if hidden {
        v.hidden = ["a", "b"].map(String::from).into();
    }
    v
}

fn local() -> LocalTime<'static> {
    LocalTime::utc().with_hours(Hours::Twelve)
}

fn row0(v: &FleetView, notices: &[String]) -> String {
    let mut grid = TextGrid::new(MIN_COLS, MIN_ROWS);
    let hud = Hud {
        view: v,
        selected: None,
        rename: None,
        notices,
        now_ms: NOW_MS,
        local: local(),
    };
    draw_hud(&mut grid, &hud);
    (0..grid.cols())
        .map(|c| grid.get(c, 0).map_or(' ', |(ch, _)| ch))
        .collect()
}

/// Cells of the bar with `counting`.
fn bar_cells(v: &FleetView, counting: Counting) -> usize {
    cells(&top_bar_counting(v, NOW_MS, local(), counting))
}

#[test]
fn with_room_to_spare_both_windows_show_their_countdown() {
    let row = row0(&view(false), &[]);
    assert!(row.contains("resets 11:05 PM (13h 05m 00s)"), "{row}");
    assert!(row.contains("resets Mon 3:45 PM (5d 5h)"), "{row}");
}

#[test]
fn the_smallest_window_with_a_notice_hides_the_seven_day_countdown_first() {
    let notices = ["no hooks: run ccworld setup".to_string()];
    let row = row0(&view(false), &notices);
    assert!(row.contains("(13h 05m 00s)"), "{row}");
    assert!(!row.contains("(5d 5h)"), "{row}");
    assert!(
        row.trim_end().ends_with("no hooks: run ccworld setup"),
        "{row}"
    );
}

#[test]
fn a_notice_that_does_not_fit_beside_the_five_hour_countdown_takes_it_too() {
    // With the bar's `+2 hidden` there is room for the notice only beside the plain bar.
    let notices = ["no hooks: run ccworld setup".to_string()];
    let row = row0(&view(true), &notices);
    assert!(!row.contains('('), "{row}");
    assert!(row.contains("+2 hidden"), "{row}");
    assert!(
        row.trim_end().ends_with("no hooks: run ccworld setup"),
        "{row}"
    );
}

#[test]
fn a_countdown_goes_exactly_when_the_notice_would_lose_a_cell_to_it() {
    let v = view(false);
    let edge = usize::from(MIN_COLS) - 1;
    // The widest notice that leaves the bar `counting` its three-cell gap.
    let room = |counting| edge - (1 + bar_cells(&v, counting)) - 3;
    let [both, five, none] = Counting::LADDER.map(room);
    assert!(both < five && five < none);
    for (len, parens) in [
        (both, 2),
        (both + 1, 1),
        (five, 1),
        (five + 1, 0),
        (none, 0),
    ] {
        let notice = vec!["n".repeat(len)];
        let row = row0(&v, &notice);
        assert_eq!(row.matches('(').count(), parens, "{len}: {row}");
        assert!(row.trim_end().ends_with(&notice[0]), "{len}: {row}");
        assert!(!row.contains('…'), "{len}: {row}");
    }
}

#[test]
fn a_notice_too_long_even_for_the_plain_bar_is_cut_as_it_always_was() {
    let row = row0(&view(false), &["x".repeat(300)]);
    assert!(!row.contains('('), "{row}");
    assert!(row.trim_end().ends_with('…'), "{row}");
}

#[test]
fn a_bar_wider_than_the_window_loses_its_countdowns_before_it_is_cut() {
    let mut v = view(true);
    v.plan_limit = Some(PlanLimit {
        window: "5h".into(),
        resets_at_s: DAY0 + 23 * 3600,
        hit_ms: 0,
    });
    let room = usize::from(MIN_COLS) - 2;
    assert!(bar_cells(&v, Counting::LADDER[0]) > room);
    assert!(bar_cells(&v, Counting::LADDER[1]) > room);
    assert!(bar_cells(&v, Counting::NONE) <= room);
    let row = row0(&v, &[]);
    assert!(!row.contains('('), "{row}");
    assert!(row.contains("+2 hidden"), "{row}");
    assert!(!row.contains('…'), "{row}");
}
