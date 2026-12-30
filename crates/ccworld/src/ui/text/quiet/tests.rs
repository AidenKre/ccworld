//! The words for a working session that has shown no sign of life for ten minutes: its ship's
//! label, the panel and the keeper's label.

use std::collections::BTreeMap;

use crate::model::types::{
    Activity, BlockReason, CacheClock, Clash, FleetView, QUIET_AFTER_MS, Session,
};
use crate::ui::hud::{Hud, draw_hud};
use crate::ui::labels::TextGrid;
use crate::ui::text::tests::{NOW_MS, session, view};
use crate::ui::text::{LocalTime, Seg, Tone, detail_lines, keeper_label, keeper_room, ship_label};

const MIN: u64 = 60_000;

/// A working session whose last sign was `ago_ms` before `NOW_MS`.
fn silent(ago_ms: u64) -> Session {
    Session {
        sign_ms: Some(NOW_MS - ago_ms),
        tokens_per_min: 41,
        ..session(Activity::Working)
    }
}

fn words(segs: &[Seg]) -> String {
    segs.iter().map(|(t, _)| t.as_str()).collect()
}

fn label(s: &Session) -> String {
    words(&ship_label(s, NOW_MS))
}

fn one(s: &Session, view: &FleetView) -> String {
    words(&detail_lines(s, view, NOW_MS, LocalTime::utc()).0)
}

#[test]
fn the_rate_gives_way_at_ten_minutes_and_not_a_millisecond_before() {
    let before = silent(QUIET_AFTER_MS - 1);
    assert_eq!(label(&before), "api 41/min");
    assert_eq!(one(&before, &view()), "working");
    let at = silent(10 * MIN);
    assert_eq!(label(&at), "api quiet 10m");
    assert_eq!(one(&at, &view()), "quiet 10m · working");
    assert_eq!(label(&silent(18 * MIN + 59_999)), "api quiet 18m");
    assert_eq!(label(&silent(3 * 3600 * 1000)), "api quiet 3h");
    assert_eq!(label(&silent(47 * 3600 * 1000)), "api quiet 47h");
    assert_eq!(label(&silent(48 * 3600 * 1000)), "api quiet 2d");
}

#[test]
fn the_words_take_the_rates_tone_and_keep_the_agents_and_the_second_line() {
    let s = Session {
        subagents: 2,
        doing: Some("Bash cargo test".into()),
        ..silent(18 * MIN)
    };
    let label = ship_label(&s, NOW_MS);
    assert_eq!(words(&label), "api quiet 18m · 2 agents");
    assert_eq!(label[1], (" quiet 18m".to_string(), Tone::Text));
    let (first, second) = detail_lines(&s, &view(), NOW_MS, LocalTime::utc());
    assert_eq!(words(&first), "quiet 18m · working: Bash cargo test");
    assert_eq!(first[0].1, Tone::Text);
    assert_eq!(words(&second), "41/min · 2 subagents");
}

#[test]
fn only_a_working_session_is_ever_quiet() {
    let since_ms = NOW_MS - 3600 * 1000;
    let states = [
        Activity::Blocked {
            reason: BlockReason::Question,
            since_ms,
        },
        Activity::Done { since_ms },
        Activity::Anchored { since_ms },
        Activity::Limited {
            resets_at_s: NOW_MS / 1000 + 3600,
            since_ms,
        },
        Activity::Error {
            message: "boom".into(),
            since_ms,
        },
    ];
    for activity in states {
        let s = Session {
            activity,
            turn_started_ms: Some(since_ms),
            ..silent(3600 * 1000)
        };
        assert_eq!(s.quiet_ms(NOW_MS), None, "{:?}", s.activity);
        assert!(!label(&s).contains("quiet"), "{}", label(&s));
        assert!(!one(&s, &view()).contains("quiet"), "{:?}", s.activity);
    }
}

#[test]
fn without_a_sign_the_turns_start_counts_and_without_either_nothing_does() {
    let turn = |sign: Option<u64>, turn: Option<u64>| Session {
        sign_ms: sign.map(|ago| NOW_MS - ago),
        turn_started_ms: turn.map(|ago| NOW_MS - ago),
        ..session(Activity::Working)
    };
    assert_eq!(turn(None, None).quiet_ms(NOW_MS), None);
    assert_eq!(turn(None, Some(11 * MIN)).quiet_ms(NOW_MS), Some(11 * MIN));
    assert_eq!(turn(None, Some(9 * MIN)).quiet_ms(NOW_MS), None);
    // A turn that began after the last line was written is the newer of the two.
    assert_eq!(turn(Some(60 * MIN), Some(MIN)).quiet_ms(NOW_MS), None);
    assert_eq!(
        turn(Some(12 * MIN), Some(60 * MIN)).quiet_ms(NOW_MS),
        Some(12 * MIN)
    );
}

#[test]
fn a_clock_stepped_back_or_a_sign_in_the_future_never_makes_a_session_quiet() {
    let s = silent(18 * MIN);
    assert_eq!(s.quiet_ms(NOW_MS - 17 * MIN), None);
    assert_eq!(s.quiet_ms(0), None);
    let ahead = Session {
        sign_ms: Some(NOW_MS + 3600 * 1000),
        ..session(Activity::Working)
    };
    assert_eq!(ahead.quiet_ms(NOW_MS), None);
}

/// `s`, named `api`, shares `routes.rs` with a session called `web`.
fn shared(s: &Session) -> FleetView {
    let other = Session {
        id: "other".to_owned(),
        name: "web".to_owned(),
        ..session(Activity::Working)
    };
    let clash = Clash {
        other: other.id.clone(),
        file: "routes.rs".to_owned(),
        at_ms: NOW_MS - 3 * MIN,
        until_ms: NOW_MS + 1,
        weak: false,
        tangle: 0,
    };
    FleetView {
        ships: vec![s.clone(), other],
        clashes: BTreeMap::from([(s.id.clone(), clash)]),
        ..view()
    }
}

#[test]
fn a_shared_file_is_named_before_the_quiet_words() {
    let s = Session {
        doing: Some("Bash cargo test".into()),
        ..silent(18 * MIN)
    };
    assert_eq!(
        one(&s, &shared(&s)),
        "also edited by web: routes.rs, 3m ago · quiet 18m · working: Bash cargo test"
    );
}

#[test]
fn a_narrow_panel_cuts_the_command_and_not_the_quiet_words() {
    let s = Session {
        doing: Some(format!("Bash {}", "cargo test ".repeat(20))),
        ..silent(18 * MIN)
    };
    for width in [80, 136] {
        let mut grid = TextGrid::new(width, 6);
        let view = view();
        let hud = Hud {
            view: &view,
            selected: Some(&s),
            rename: None,
            notices: &[],
            now_ms: NOW_MS,
            local: LocalTime::utc(),
        };
        draw_hud(&mut grid, &hud);
        let cells = grid.cells().into_iter().filter(|&(_, row, ..)| row == 3);
        let top: String = cells.map(|(_, _, ch, _)| ch).collect();
        assert!(
            top.starts_with("╭─ api ── quiet 18m · working: Bash cargo test"),
            "{width}: {top}"
        );
    }
}

#[test]
fn a_cold_cache_keeps_the_label_and_the_panel_says_both() {
    let s = Session {
        cache: Some(CacheClock {
            sent_ms: NOW_MS - 18 * MIN,
            lifetime_ms: 5 * MIN,
            tokens: 158_000,
        }),
        ..silent(18 * MIN)
    };
    assert_eq!(label(&s), "api cold 158k");
    assert_eq!(
        one(&s, &view()),
        "quiet 18m · working · Cold. Next message re-reads 158k. /clear if you don't need the history."
    );
}

#[test]
fn the_keeper_is_quiet_by_the_same_rule() {
    let s = Session {
        name: "keeper".into(),
        ..silent(18 * MIN)
    };
    let label = keeper_label(&s, NOW_MS);
    assert_eq!(words(&label), "keeper quiet 18m");
    assert_eq!(keeper_room(&label), "keeper quiet ".len() + 3 + 1);
    assert_eq!(one(&s, &view()), "quiet 18m · working");
}
