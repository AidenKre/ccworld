//! The words for the keeper's session: its label by the lighthouse, and its place in the top
//! bar's figures although it is no ship (docs/decisions/0043).

use super::*;
use std::path::PathBuf;

const NOW_MS: u64 = 1_700_000_000_000;

fn keeper(activity: Activity) -> Session {
    Session {
        id: "k".into(),
        pid: 40,
        cwd: PathBuf::from("/srv/keeper"),
        name: "keeper".into(),
        activity,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: 9,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
    }
}

fn words(label: &[Seg]) -> String {
    label.iter().map(|(t, _)| t.as_str()).collect()
}

#[test]
fn the_keepers_label_says_what_it_is_doing_in_the_words_of_a_ship_label() {
    let label = |a| words(&keeper_label(&keeper(a), NOW_MS, LocalTime::utc()));
    assert_eq!(label(Activity::Working), "keeper 9/min");
    assert_eq!(label(Activity::Anchored { since_ms: 0 }), "keeper idle");
    let asks = Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "SendMessage".into(),
        },
        since_ms: NOW_MS - 120_000,
    };
    assert_eq!(label(asks.clone()), "keeper permission 2m");
    let tone = keeper_label(&keeper(asks), NOW_MS, LocalTime::utc())[1].1;
    assert_eq!(tone, Tone::Alert, "as noticeable as a blocked ship");
    let done = Activity::Done {
        since_ms: NOW_MS - 60_000,
    };
    assert_eq!(label(done), "keeper done 1m");
    let mut busy = keeper(Activity::Working);
    busy.subagents = 2;
    let label = keeper_label(&busy, NOW_MS, LocalTime::utc());
    assert_eq!(words(&label), "keeper 9/min · 2 agents");
    assert_eq!(label[1], (" 9/min".to_string(), Tone::Text));
    let idle = keeper_label(
        &keeper(Activity::Anchored { since_ms: 0 }),
        NOW_MS,
        LocalTime::utc(),
    );
    assert_eq!(idle[1], (" idle".to_string(), Tone::Quiet));
}

#[test]
fn the_room_a_keepers_label_is_placed_by_ignores_its_figures_and_agents() {
    let room = |tokens_per_min, subagents| {
        let busy = Session {
            tokens_per_min,
            subagents,
            ..keeper(Activity::Working)
        };
        keeper_room(&keeper_label(&busy, NOW_MS, LocalTime::utc()))
    };
    // "keeper NNNN/min".
    for rate in [0, 9, 999, 1_000, 4_200, 9_999, 10_000, 999_999] {
        assert_eq!((room(rate, 0), room(rate, 12)), (15, 15), "{rate}");
    }
    let idle = keeper_label(
        &keeper(Activity::Anchored { since_ms: 0 }),
        NOW_MS,
        LocalTime::utc(),
    );
    assert_eq!(keeper_room(&idle), "keeper idle".len());
    // Two figures, each counted alike; the separator inside the limit's words stays in.
    let limited = Activity::Limited {
        resets_at_s: NOW_MS / 1000,
        since_ms: NOW_MS,
    };
    let label = keeper_label(&keeper(limited), NOW_MS, LocalTime::utc());
    assert_eq!(words(&label), "keeper limit · resets 22:13");
    assert_eq!(keeper_room(&label), words(&label).chars().count() + 2);
}

#[test]
fn the_top_bar_counts_the_keepers_rate_and_question_but_not_it_as_a_session() {
    let mut ship = keeper(Activity::Working);
    ship.tokens_per_min = 5;
    let asks = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms: NOW_MS,
    };
    let view = FleetView {
        ships: vec![ship],
        total: 1,
        keeper: Some(keeper(asks)),
        ..FleetView::default()
    };
    let bar = words(&top_bar(&view, NOW_MS, LocalTime::utc()));
    assert!(bar.ends_with("1 session · 14/min · 1 need you"), "{bar}");
    let calm = FleetView {
        keeper: Some(keeper(Activity::Working)),
        ..view
    };
    let bar = words(&top_bar(&calm, NOW_MS, LocalTime::utc()));
    assert!(bar.ends_with("1 session · 14/min · 0 need you"), "{bar}");
}

#[test]
fn a_notice_about_the_keeper_names_it() {
    let view = FleetView {
        keeper: Some(keeper(Activity::Working)),
        ..FleetView::default()
    };
    let notice = Notice {
        id: "n".into(),
        kind: NoticeKind::Blocked(BlockReason::Question),
        session_id: Some("k".into()),
        pid: Some(40),
        since_ms: NOW_MS,
    };
    let (title, _) = notice_text(&notice, &view, NOW_MS / 1000, LocalTime::utc());
    assert_eq!(title, "keeper needs you");
}

#[test]
fn only_a_session_that_a_restart_could_help_is_told_it_has_no_hooks() {
    let silent = |id: &str| Session {
        id: id.into(),
        hooks_seen: false,
        ..keeper(Activity::Working)
    };
    let view = FleetView {
        ships: vec![silent("s")],
        keeper: Some(silent("k")),
        hooks_installed: true,
        ..FleetView::default()
    };
    let told = |view: &FleetView, id: &str| {
        let session = view.session(id).expect("a session of the view");
        words(&detail_lines(session, view, NOW_MS, LocalTime::utc()).1).contains("no hooks")
    };
    assert!(!told(&view, "k"), "a keeper ccworld launched");
    assert!(told(&view, "s"), "a ship beside it");
    let adopted = FleetView {
        keeper_adopted: true,
        ..view
    };
    assert!(told(&adopted, "k"), "it runs with the user's own settings");
}
