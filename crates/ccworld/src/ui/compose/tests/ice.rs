//! Tests for the sea ice's share: which limit it follows and what reaches the scene.

use super::*;
use crate::model::types::{Usage, UsageWindow};

fn window(used_pct: u32) -> UsageWindow {
    UsageWindow {
        used_pct,
        resets_at_s: 1_700_010_000,
    }
}

fn usage(five_hour: Option<u32>, seven_day: Option<u32>) -> Usage {
    Usage {
        five_hour: five_hour.map(window),
        seven_day: seven_day.map(window),
    }
}

fn limit() -> PlanLimit {
    PlanLimit {
        window: "5h".into(),
        resets_at_s: 1_700_010_000,
    }
}

#[test]
fn the_ice_follows_the_chosen_window_and_auto_prefers_the_five_hour_one() {
    let both = usage(Some(61), Some(23));
    assert_eq!(ice_share(Some(&both), None, SeaIce::Auto), 610);
    assert_eq!(ice_share(Some(&both), None, SeaIce::FiveHour), 610);
    assert_eq!(ice_share(Some(&both), None, SeaIce::SevenDay), 230);
}

#[test]
fn a_plan_without_a_five_hour_limit_falls_back_to_weekly_on_auto_only() {
    let weekly = usage(None, Some(23));
    assert_eq!(ice_share(Some(&weekly), None, SeaIce::Auto), 230);
    assert_eq!(ice_share(Some(&weekly), None, SeaIce::FiveHour), 0);
    assert_eq!(ice_share(Some(&weekly), None, SeaIce::SevenDay), 230);
    let hourly = usage(Some(40), None);
    assert_eq!(ice_share(Some(&hourly), None, SeaIce::SevenDay), 0);
}

#[test]
fn unknown_usage_shows_no_ice_and_a_plan_limit_shows_full_ice() {
    for choice in [SeaIce::Auto, SeaIce::FiveHour, SeaIce::SevenDay] {
        assert_eq!(ice_share(None, None, choice), 0);
        assert_eq!(ice_share(None, Some(&limit()), choice), 1000);
        let low = usage(Some(1), Some(1));
        assert_eq!(ice_share(Some(&low), Some(&limit()), choice), 1000);
    }
}

#[test]
fn the_ice_is_full_at_one_hundred_percent_and_stays_full_beyond() {
    let share = |pct| ice_share(Some(&usage(Some(pct), None)), None, SeaIce::Auto);
    for pct in [100, 101, 150, u32::MAX] {
        assert_eq!(share(pct), 1000, "{pct}");
    }
    assert_eq!(share(99), 990);
    assert_eq!(share(0), 0);
}

#[test]
fn the_scene_gets_the_share_of_the_chosen_limit() {
    let mut v = two();
    v.usage = Some(usage(Some(61), Some(23)));
    for (choice, want) in [
        (SeaIce::Auto, 610),
        (SeaIce::FiveHour, 610),
        (SeaIce::SevenDay, 230),
    ] {
        let mut c = Composer::new();
        let i = ComposeInput {
            sea_ice: choice,
            ..input(&v, None)
        };
        c.compose(&i, 136, 40, NONE);
        assert_eq!(c.ice_shown(), want, "{choice:?}");
    }
}

#[test]
fn a_plan_limit_closes_the_ice_in_the_composed_scene() {
    let mut v = two();
    v.plan_limit = Some(limit());
    let mut c = Composer::new();
    c.compose(&input(&v, None), 136, 40, NONE);
    assert_eq!(c.ice_shown(), 1000);
}

/// WCAG contrast ratio of two colours.
fn contrast(a: Rgb, b: Rgb) -> f64 {
    let lum = |c: Rgb| {
        let f = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn quiet_text_stays_readable_over_full_ice() {
    let limited = Activity::Limited {
        resets_at_s: 1_700_010_000,
        since_ms: NOW_MS,
    };
    let mut v = view(
        (0..8)
            .map(|i| session(&format!("s{i}"), &format!("ship{i}"), limited.clone()))
            .collect(),
    );
    v.plan_limit = Some(limit());
    let mut c = Composer::new();
    let f = c.compose(&input(&v, None), 136, 40, NONE);
    let quiet = tone_rgb(Tone::Quiet);
    let ratios: Vec<f64> = (0..40)
        .flat_map(|r| (0..136).map(move |col| (col, r)))
        .filter_map(|(col, r)| match f.get(col, r) {
            Some(Cell::Glyph { ch, style }) if ch != ' ' && style.fg == quiet => {
                Some(contrast(style.fg, style.bg))
            }
            _ => None,
        })
        .collect();
    assert!(ratios.len() > 10, "{}", ratios.len());
    let worst = ratios.iter().copied().fold(f64::MAX, f64::min);
    assert!(worst >= 4.0, "{worst} over {}", ratios.len());
}
