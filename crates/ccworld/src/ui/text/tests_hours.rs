//! Tests that every time the words show follows the clock setting.

use super::*;
use crate::clock::Hours;
use crate::model::notify::{Notice, NoticeKind};
use crate::model::types::{PlanLimit, Usage};
use std::path::PathBuf;

/// 2023-11-15 00:00:00 UTC, a Wednesday.
const DAY0: u64 = 1_700_006_400;
const NOW_S: u64 = DAY0 + 10 * 3600;
const NOW_MS: u64 = NOW_S * 1000;
/// 13:05 the same day.
const AT_1305: u64 = DAY0 + 13 * 3600 + 300;

fn twelve() -> LocalTime<'static> {
    LocalTime::utc().with_hours(Hours::Twelve)
}

fn words(segs: &[Seg]) -> String {
    segs.iter().map(|(t, _)| t.as_str()).collect()
}

fn view_with(usage: Option<Usage>, plan_limit: Option<PlanLimit>) -> FleetView {
    FleetView {
        usage,
        plan_limit,
        ..FleetView::default()
    }
}

fn window(resets_at_s: u64) -> UsageWindow {
    UsageWindow {
        used_pct: 40,
        resets_at_s,
    }
}

fn limited(resets_at_s: u64) -> Session {
    Session {
        id: "s1".into(),
        pid: 1,
        cwd: PathBuf::from("x"),
        name: "api".into(),
        activity: Activity::Limited {
            since_ms: 0,
            resets_at_s,
        },
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 0,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
        sign_ms: None,
    }
}

#[test]
fn a_reset_today_is_written_in_the_chosen_hours() {
    assert_eq!(reset_text(AT_1305, NOW_S, LocalTime::utc()), "resets 13:05");
    assert_eq!(reset_text(AT_1305, NOW_S, twelve()), "resets 1:05 PM");
    assert_eq!(reset_text(DAY0 + 300, NOW_S, twelve()), "resets 12:05 AM");
}

#[test]
fn a_reset_on_another_day_keeps_the_weekday_in_front_of_the_hours() {
    let next = AT_1305 + 86_400;
    assert_eq!(reset_text(next, NOW_S, twelve()), "resets Thu 1:05 PM");
    assert_eq!(
        reset_text(next, NOW_S, LocalTime::utc()),
        "resets Thu 13:05"
    );
}

#[test]
fn the_top_bar_windows_and_the_plan_limit_follow_the_setting() {
    let usage = Usage {
        five_hour: Some(window(AT_1305)),
        seven_day: Some(window(AT_1305 + 86_400)),
    };
    let bar = words(&top_bar(&view_with(Some(usage), None), NOW_MS, twelve()));
    assert!(bar.contains("5h 40% · resets 1:05 PM"), "{bar}");
    assert!(bar.contains("7d 40% · resets Thu 1:05 PM"), "{bar}");
    assert!(!bar.contains("13:05"), "{bar}");
    let limit = PlanLimit {
        window: "5h".into(),
        resets_at_s: AT_1305,
        hit_ms: NOW_MS,
    };
    let bar = words(&top_bar(&view_with(None, Some(limit)), NOW_MS, twelve()));
    assert!(bar.starts_with("plan limit · resets 1:05 PM"), "{bar}");
}

#[test]
fn a_limited_ships_label_and_panel_line_follow_the_setting() {
    let s = limited(AT_1305);
    let label = words(&ship_label(&s, NOW_MS));
    assert_eq!(label, "api limit");
    assert!(!label.contains("resets"), "{label}");
    let (one, _) = detail_lines(&s, &view_with(None, None), NOW_MS, twelve());
    let one = words(&one);
    assert!(one.contains("resets 1:05 PM"), "{one}");
    let keeper = words(&keeper_label(&s, NOW_MS));
    assert_eq!(keeper, "api limit");
}

#[test]
fn the_plan_limit_notification_follows_the_setting() {
    let notice = Notice {
        id: "n".into(),
        kind: NoticeKind::PlanLimit(PlanLimit {
            window: "5h".into(),
            resets_at_s: AT_1305,
            hit_ms: NOW_MS,
        }),
        session_id: None,
        pid: None,
        since_ms: 0,
    };
    let v = view_with(None, None);
    let (title, body) = notice_text(&notice, &v, NOW_S, twelve());
    assert_eq!(title, "Plan limit reached");
    assert_eq!(body, "resets 1:05 PM");
    let (_, body) = notice_text(&notice, &v, NOW_S, LocalTime::utc());
    assert_eq!(body, "resets 13:05");
}
