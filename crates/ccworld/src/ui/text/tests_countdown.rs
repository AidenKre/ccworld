//! Tests of the countdowns in the top bar: where they stand, which windows get one, that the
//! bar without them is the bar as it was, and that a second moves only their digits.

use super::*;
use crate::model::types::Usage;
use crate::prefs::Prefs;

fn utc() -> LocalTime<'static> {
    LocalTime::new(&|_| 0, 0, Prefs::default().hours)
}

/// 2023-11-15 10:00:00 UTC, a Wednesday.
const NOW_S: u64 = 1_700_042_400;
const NOW_MS: u64 = NOW_S * 1000;

fn view(five: Option<u64>, seven: Option<u64>) -> FleetView {
    let window = |resets_at_s| UsageWindow {
        used_pct: 40,
        resets_at_s,
    };
    FleetView {
        usage: Some(Usage {
            five_hour: five.map(window),
            seven_day: seven.map(window),
        }),
        ..FleetView::default()
    }
}

fn bar(v: &FleetView, now_ms: u64, counting: Counting) -> String {
    top_bar_counting(v, now_ms, utc(), counting)
        .iter()
        .map(|(t, _)| t.as_str())
        .collect()
}

const BOTH: Counting = Counting::LADDER[0];

#[test]
fn each_window_has_its_countdown_right_after_its_reset_time() {
    let v = view(
        Some(NOW_S + 3 * 3600 + 5),
        Some(NOW_S + 3 * 86_400 + 5 * 3600),
    );
    let text = bar(&v, NOW_MS, BOTH);
    assert!(
        text.starts_with(
            "5h 40% · resets 13:00 (3h 00m 05s) · 7d 40% · resets Sat 15:00 (3d 5h) · "
        ),
        "{text}"
    );
}

#[test]
fn the_bar_without_countdowns_is_the_bar_it_was() {
    let v = view(Some(NOW_S + 3600), Some(NOW_S + 86_400));
    let plain = top_bar(&v, NOW_MS, utc());
    assert_eq!(plain, top_bar_counting(&v, NOW_MS, utc(), Counting::NONE));
    let text: String = plain.iter().map(|(t, _)| t.as_str()).collect();
    assert!(!text.contains('('), "{text}");
}

#[test]
fn only_the_windows_asked_for_get_one() {
    let v = view(Some(NOW_S + 3600), Some(NOW_S + 86_400));
    let five = bar(&v, NOW_MS, Counting::LADDER[1]);
    assert!(
        five.contains("(1h 00m 00s)") && !five.contains("(1d"),
        "{five}"
    );
    let seven = bar(
        &v,
        NOW_MS,
        Counting {
            five: false,
            seven: true,
        },
    );
    assert!(
        !seven.contains("(1h") && seven.contains("(1d 00h 00m 00s)"),
        "{seven}"
    );
}

#[test]
fn a_window_that_has_reset_or_is_missing_has_none() {
    let v = view(Some(NOW_S), None);
    let text = bar(&v, NOW_MS, BOTH);
    assert!(
        text.starts_with("5h 40% · resets 10:00 · 0 sessions"),
        "{text}"
    );
    let v = view(Some(NOW_S - 60), Some(NOW_S + 90));
    let text = bar(&v, NOW_MS, BOTH);
    assert!(
        text.contains("resets 09:59 · 7d") && text.contains("(1m 30s)"),
        "{text}"
    );
    assert_eq!(text.matches('(').count(), 1, "{text}");
}

#[test]
fn the_plan_limit_has_no_countdown() {
    let mut v = view(None, None);
    v.plan_limit = Some(crate::model::types::PlanLimit {
        window: "5h".into(),
        resets_at_s: NOW_S + 600,
        hit_ms: NOW_MS,
    });
    let text = bar(&v, NOW_MS, BOTH);
    assert!(
        text.starts_with("plan limit · resets 10:10 · 0 sessions"),
        "{text}"
    );
}

#[test]
fn a_second_changes_only_the_countdowns_last_digit_and_a_stretch_of_the_second_nothing() {
    let v = view(Some(NOW_S + 7205), Some(NOW_S + 3 * 86_400 + 1800));
    let at = |ms| bar(&v, NOW_MS + ms, BOTH);
    assert_eq!(at(0), at(999));
    let (a, b) = (at(0), at(1000));
    assert!(
        a.contains("(2h 00m 05s)") && b.contains("(2h 00m 04s)"),
        "{a} / {b}"
    );
    assert!(a.contains("(3d 0h)") && b.contains("(3d 0h)"), "{a} / {b}");
    assert_eq!(a.len(), b.len());
    let differing = a.chars().zip(b.chars()).filter(|(x, y)| x != y).count();
    assert_eq!(differing, 1, "{a} / {b}");
}
