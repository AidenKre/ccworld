//! R34: the label under each ship, at the edges of its figure and with hostile names.

use super::*;
use ccworld::ui::text::LocalTime;

/// R34: the wait in a label counts whole seconds, then whole minutes from 60 s, then whole
/// hours: one millisecond short of a boundary still reads the smaller unit.
#[test]
fn label_waits_round_down_at_each_unit_boundary() {
    let q = |ms| label(&session("a", blocked(BlockReason::Question, ms)));
    assert_eq!(q(0), "a question 0s");
    assert_eq!(q(40_000), "a question 40s");
    assert_eq!(q(59_999), "a question 59s");
    assert_eq!(q(60_000), "a question 1m");
    assert_eq!(q(3_599_999), "a question 59m");
    assert_eq!(q(3_600_000), "a question 1h");
    let p = session(
        "a",
        blocked(
            BlockReason::Permission {
                tool: "Bash".into(),
            },
            120_000,
        ),
    );
    assert_eq!(label(&p), "a permission 2m");
    assert_eq!(
        label(&session("a", blocked(BlockReason::Plan, 60_000))),
        "a plan 1m"
    );
    let done = Activity::Done {
        since_ms: NOW_MS - 300_000,
    };
    assert_eq!(label(&session("a", done)), "a done 5m");
}

/// R34: a state stamped after the clock (a skewed event) reads zero, never a huge wait.
#[test]
fn a_since_after_now_reads_zero_seconds() {
    let later = NOW_MS + 90_000;
    let done = session("a", Activity::Done { since_ms: later });
    assert_eq!(label(&done), "a done 0s");
    let b = session(
        "a",
        Activity::Blocked {
            reason: BlockReason::Plan,
            since_ms: u64::MAX,
        },
    );
    assert_eq!(label(&b), "a plan 0s");
}

/// R34: the label figure is the word only: an error never shows its message and a permission
/// never shows its tool or command, whatever the panel knows.
#[test]
fn labels_never_leak_the_message_tool_or_command() {
    let err = session(
        "a",
        Activity::Error {
            message: "rate_limit".into(),
            since_ms: NOW_MS - 1,
        },
    );
    assert_eq!(
        ship_label(&err, NOW_MS, LocalTime::utc()),
        vec![
            ("a".to_string(), Tone::Bright),
            (" error".to_string(), Tone::Danger)
        ]
    );
    let mut p = session(
        "a",
        blocked(
            BlockReason::Permission {
                tool: "Bash".into(),
            },
            2_000,
        ),
    );
    p.doing = Some("Bash: rm -rf build".into());
    assert_eq!(label(&p), "a permission 2s");
}

/// R34: anchored is the name only and limited shows only its reset, even while the transcript
/// still reports speed; a working ship shows its speed.
#[test]
fn idle_labels_ignore_a_lingering_speed() {
    let mut a = session("a", Activity::Anchored { since_ms: 0 });
    a.tokens_per_min = 99;
    assert_eq!(
        ship_label(&a, NOW_MS, LocalTime::utc()),
        vec![("a".to_string(), Tone::Quiet)]
    );
    let mut l = session(
        "a",
        Activity::Limited {
            resets_at_s: AT_1305,
            since_ms: 0,
        },
    );
    l.tokens_per_min = 99;
    assert_eq!(label(&l), "a limit · resets 13:05");
    let mut w = session("a", Activity::Working);
    w.tokens_per_min = u32::MAX;
    assert_eq!(label(&w), "a 4294967k/min");
}

/// R34 with R22: a hostile name reaches the label without escape, bidi or zero-width chars,
/// and a wide char becomes `?`.
#[test]
fn a_hostile_name_is_cleaned_in_the_label() {
    let s = session(
        "ke\u{1b}[31mel\u{202e}\u{200b}\u{7f}\u{9b}\u{1f6a2}",
        Activity::Working,
    );
    let shown = label(&s);
    assert_eq!(shown, "ke[31mel? 0/min");
}

/// A session with `n` subagents.
fn crewed(activity: Activity, n: u32) -> Session {
    let mut s = session("a", activity);
    s.subagents = n;
    s
}

/// With subagents every state's label ends in how many, after its own figure.
#[test]
fn every_state_ends_in_the_number_of_agents() {
    let working = Activity::Working;
    assert_eq!(label(&crewed(working.clone(), 1)), "a 0/min · 1 agent");
    assert_eq!(label(&crewed(working, 3)), "a 0/min · 3 agents");
    let asking = blocked(BlockReason::Question, 40_000);
    assert_eq!(label(&crewed(asking, 2)), "a question 40s · 2 agents");
    let done = Activity::Done {
        since_ms: NOW_MS - 300_000,
    };
    assert_eq!(label(&crewed(done, 12)), "a done 5m · 12 agents");
    let anchored = Activity::Anchored { since_ms: 0 };
    assert_eq!(label(&crewed(anchored, 1)), "a · 1 agent");
    let error = Activity::Error {
        message: "x".into(),
        since_ms: 0,
    };
    assert_eq!(label(&crewed(error, 2)), "a error · 2 agents");
    let limited = Activity::Limited {
        resets_at_s: AT_1305,
        since_ms: 0,
    };
    assert_eq!(
        label(&crewed(limited, 4)),
        "a limit · resets 13:05 · 4 agents"
    );
}

/// The separator is dim and the count plain, so neither reads as an alert.
#[test]
fn the_agent_count_follows_a_dim_separator() {
    let s = crewed(blocked(BlockReason::Plan, 5_000), 2);
    assert_eq!(
        ship_label(&s, NOW_MS, LocalTime::utc()),
        vec![
            ("a".to_string(), Tone::Bright),
            (" plan 5s".to_string(), Tone::Alert),
            (" · ".to_string(), Tone::Dim),
            ("2 agents".to_string(), Tone::Text),
        ]
    );
}
