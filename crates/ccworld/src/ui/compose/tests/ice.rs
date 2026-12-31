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
        hit_ms: NOW_MS,
    }
}

#[test]
fn the_ice_follows_the_chosen_window_and_auto_prefers_the_five_hour_one() {
    let both = usage(Some(61), Some(23));
    assert_eq!(ice_share(Some(&both), None, SeaIce::Auto, 0), 610);
    assert_eq!(ice_share(Some(&both), None, SeaIce::FiveHour, 0), 610);
    assert_eq!(ice_share(Some(&both), None, SeaIce::SevenDay, 0), 230);
}

#[test]
fn a_plan_without_a_five_hour_limit_falls_back_to_weekly_on_auto_only() {
    let weekly = usage(None, Some(23));
    assert_eq!(ice_share(Some(&weekly), None, SeaIce::Auto, 0), 230);
    assert_eq!(ice_share(Some(&weekly), None, SeaIce::FiveHour, 0), 0);
    assert_eq!(ice_share(Some(&weekly), None, SeaIce::SevenDay, 0), 230);
    let hourly = usage(Some(40), None);
    assert_eq!(ice_share(Some(&hourly), None, SeaIce::SevenDay, 0), 0);
}

#[test]
fn unknown_usage_shows_no_ice_and_a_plan_limit_shows_full_ice() {
    for choice in [SeaIce::Auto, SeaIce::FiveHour, SeaIce::SevenDay] {
        assert_eq!(ice_share(None, None, choice, 0), 0);
        assert_eq!(ice_share(None, Some(&limit()), choice, 0), 1000);
        let low = usage(Some(1), Some(1));
        assert_eq!(ice_share(Some(&low), Some(&limit()), choice, 0), 1000);
    }
}

#[test]
fn the_ice_is_full_at_one_hundred_percent_and_stays_full_beyond() {
    let share = |pct| ice_share(Some(&usage(Some(pct), None)), None, SeaIce::Auto, 0);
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
        c.compose(&i, 136, 40);
        assert_eq!(c.ice_shown(), want, "{choice:?}");
    }
}

#[test]
fn a_plan_limit_closes_the_ice_in_the_composed_scene() {
    let mut v = two();
    v.plan_limit = Some(limit());
    let mut c = Composer::new();
    c.compose(&input(&v, None), 136, 40);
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
    let f = c.compose(&input(&v, None), 136, 40);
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

/// Whether `f` is the 136 x 40 picture of a scene painted with `ice` at `t_ms` and no ships, the
/// bar and panel darkened, and, when `shaded`, every non-space text glyph's cell darkened
/// exactly: every cell is the plain encode or a text cell on its backing.
pub(super) fn shows_ice(f: &Frame, ice: u16, t_ms: u64, shaded: bool) -> bool {
    let mut scene = Scene::new(1);
    let (canvas, _) = scene.paint(&SceneInput {
        t_ms,
        ships: &[],
        spotlight: None,
        alarm: false,
        ice,
    });
    canvas.rect((0, 0), (271, 3), SHADE, BAR_ALPHA);
    canvas.rect((0, 148), (271, 159), SHADE, PANEL_ALPHA);
    let is_text = |col, row| {
        let cell = f.get(col, row);
        matches!(cell, Some(Cell::Glyph { ch, .. }) if ch != ' ') && shown(cell).is_none()
    };
    if shaded {
        for (col, row) in (0..40).flat_map(|r| (0..136).map(move |c| (c, r))) {
            if is_text(col, row) {
                let (left, top) = (i32::from(col) * 2, i32::from(row) * 4);
                canvas.rect((left, top), (left + 1, top + 3), SHADE, ICE_TEXT_ALPHA);
            }
        }
    }
    let mut expect = blank(136, 40);
    encode(canvas, &mut expect, 0, 0);
    (0..40).all(|row| {
        (0..136).all(|col| {
            let got = f.get(col, row);
            // A blank text cell is a space on its backing, which an encode never makes.
            let on_backing = matches!(got, Some(Cell::Glyph { style, .. })
                if style.bg == text_backing(canvas, col, row));
            if is_text(col, row) {
                on_backing
            } else {
                shown(got) == shown(expect.get(col, row)) || on_backing
            }
        })
    })
}

/// A view of no ships whose 5-hour window is `pct` used.
pub(super) fn empty_at(pct: Option<u32>) -> FleetView {
    let mut v = view(Vec::new());
    v.usage = pct.map(|p| usage(Some(p), None));
    v
}

#[test]
fn text_over_ice_is_shaded_on_exactly_its_own_cells() {
    let v = empty_at(Some(100));
    let f = Composer::new().compose(&input(&v, None), 136, 40);
    let texts = (0..40)
        .flat_map(|r| (0..136).map(move |c| (c, r)))
        .filter(|&(c, r)| matches!(f.get(c, r), Some(Cell::Glyph { ch, .. }) if ch != ' ' && shown(f.get(c, r)).is_none()))
        .count();
    assert!(texts > 10, "{texts}");
    assert!(shows_ice(&f, 1000, T0, true));
    assert!(!shows_ice(&f, 1000, T0, false), "the shade is really there");
}

#[test]
fn the_shade_leaves_with_the_last_of_the_ice() {
    let mut c = Composer::new();
    let at = |c: &mut Composer, pct: Option<u32>, t_ms: u64| {
        let v = empty_at(pct);
        let i = ComposeInput {
            t_ms,
            ..input(&v, None)
        };
        c.compose(&i, 136, 40)
    };
    at(&mut c, Some(61), 0);
    at(&mut c, None, 1000);
    let f = at(&mut c, None, 100_000);
    assert_eq!(c.ice_shown(), 0);
    assert!(shows_ice(&f, 0, 100_000, false), "no shade on open water");
}

/// The share at `start` with the 5-hour window `pct` used.
fn share_from(start: u8, pct: u32) -> u16 {
    ice_share(Some(&usage(Some(pct), None)), None, SeaIce::Auto, start)
}

#[test]
fn no_ice_forms_until_the_start_and_it_is_full_at_one_hundred() {
    for (start, pct, want) in [
        (0, 0, 0),
        (0, 1, 10),
        (0, 50, 500),
        (0, 100, 1000),
        (75, 0, 0),
        (75, 74, 0),
        (75, 75, 0),
        (75, 76, 40),
        (75, 80, 200),
        (75, 95, 800),
        (75, 99, 960),
        (75, 100, 1000),
        (90, 89, 0),
        (90, 90, 0),
        (90, 91, 100),
        (90, 95, 500),
        (90, 100, 1000),
        (99, 50, 0),
        (99, 99, 0),
        (99, 100, 1000),
        (99, 250, 1000),
    ] {
        assert_eq!(share_from(start, pct), want, "start {start}, used {pct}");
    }
}

#[test]
fn a_start_of_zero_is_the_share_used() {
    for pct in 0..=100 {
        assert_eq!(share_from(0, pct), u16::try_from(pct * 10).unwrap());
    }
}

#[test]
fn a_start_past_the_largest_is_taken_as_the_largest() {
    for start in [100, 200, u8::MAX] {
        assert_eq!(share_from(start, 99), 0, "{start}");
        assert_eq!(share_from(start, 100), 1000, "{start}");
    }
}

#[test]
fn the_start_leaves_the_plan_limit_full_and_unknown_usage_empty() {
    for start in [0, 75, 90, 99] {
        assert_eq!(ice_share(None, None, SeaIce::Auto, start), 0);
        let low = usage(Some(1), None);
        assert_eq!(
            ice_share(Some(&low), Some(&limit()), SeaIce::Auto, start),
            1000
        );
        let weekly = usage(None, Some(95));
        assert_eq!(ice_share(Some(&weekly), None, SeaIce::FiveHour, start), 0);
    }
}

#[test]
fn the_scene_gets_the_share_past_the_start() {
    let v = empty_at(Some(95));
    for (start, want) in [(0, 950), (75, 800), (90, 500), (99, 0)] {
        let mut c = Composer::new();
        let i = ComposeInput {
            ice_start: start,
            ..input(&v, None)
        };
        c.compose(&i, 136, 40);
        assert_eq!(c.ice_shown(), want, "{start}");
    }
}
