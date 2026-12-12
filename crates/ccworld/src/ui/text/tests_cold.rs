//! The words for a session whose prompt cache goes cold: its ship label, the panel and the
//! keeper's label, and the urgent words that keep priority over them.

use super::*;
use crate::model::types::CacheClock;

const NOW_MS: u64 = 1_700_000_000_000;
const MIN: u64 = 60_000;

/// A session named `api` in `activity` whose hour-long cache of 158k tokens expires
/// `expires_in` from `NOW_MS`; negative is ago.
fn chilled(activity: Activity, expires_in: i64) -> Session {
    let expires = NOW_MS.saturating_add_signed(expires_in);
    Session {
        id: "a".into(),
        pid: 1,
        cwd: "x".into(),
        name: "api".into(),
        activity,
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
        cache: Some(CacheClock {
            sent_ms: expires - 3_600_000,
            lifetime_ms: 3_600_000,
            tokens: 158_000,
        }),
    }
}

fn words(label: &[Seg]) -> String {
    label.iter().map(|(t, _)| t.as_str()).collect()
}

fn done() -> Activity {
    Activity::Done {
        since_ms: NOW_MS - 20 * MIN,
    }
}

#[test]
fn the_label_counts_down_to_cold_and_then_says_what_it_will_cost() {
    let label = |e| ship_label(&chilled(done(), e), NOW_MS, LocalTime::utc());
    assert_eq!(words(&label(7 * 60_000 + 30_000)), "api cold in 8m");
    assert_eq!(label(7 * 60_000).last().map(|s| s.1), Some(Tone::Alert));
    assert_eq!(words(&label(0)), "api cold 158k");
    assert_eq!(words(&label(-5 * 60_000)), "api cold 158k");
    assert_eq!(label(-1).last().map(|s| s.1), Some(Tone::Text));
    // Before the last ten minutes the label is the ordinary one.
    assert_eq!(words(&label(11 * 60_000)), "api done 20m");
}

#[test]
fn permission_question_and_error_keep_their_words() {
    let label = |a| {
        words(&ship_label(
            &chilled(a, -MIN.cast_signed()),
            NOW_MS,
            LocalTime::utc(),
        ))
    };
    let permission = Activity::Blocked {
        reason: BlockReason::Permission {
            tool: "Bash".into(),
        },
        since_ms: NOW_MS - MIN,
    };
    assert_eq!(label(permission), "api permission 1m");
    let question = Activity::Blocked {
        reason: BlockReason::Question,
        since_ms: NOW_MS - MIN,
    };
    assert_eq!(label(question), "api question 1m");
    let error = Activity::Error {
        message: "boom".into(),
        since_ms: NOW_MS - MIN,
    };
    assert_eq!(label(error), "api error");
    assert_eq!(label(Activity::Working), "api cold 158k");
    // A plan limit is told as it is, never as a cold cache.
    let limited = Activity::Limited {
        resets_at_s: NOW_MS / 1000 + 3_600,
        since_ms: NOW_MS - MIN,
    };
    let said = label(limited);
    assert!(!said.contains("cold"), "{said}");
    assert!(said.starts_with("api "), "{said}");
}

#[test]
fn the_panel_says_how_long_is_left_and_what_to_do() {
    let view = FleetView::default();
    let line = |e| words(&detail_lines(&chilled(done(), e), &view, NOW_MS, LocalTime::utc()).0);
    assert_eq!(
        line(8 * 60_000),
        "finished 20m ago · Cold in 8m. Any message keeps it warm; /compact is cheap now."
    );
    assert_eq!(
        line(-MIN.cast_signed()),
        "finished 20m ago · Cold. Next message re-reads 158k. /clear if you don't need the history."
    );
    assert_eq!(line(20 * 60_000), "finished 20m ago");
}

#[test]
fn the_keepers_label_takes_the_cold_words_too() {
    let mut keeper = chilled(Activity::Working, 3 * 60_000);
    keeper.name = "keeper".into();
    assert_eq!(
        words(&keeper_label(&keeper, NOW_MS, LocalTime::utc())),
        "keeper cold in 3m"
    );
    keeper.cache = None;
    keeper.tokens_per_min = 42;
    assert_eq!(
        words(&keeper_label(&keeper, NOW_MS, LocalTime::utc())),
        "keeper 42/min"
    );
}
