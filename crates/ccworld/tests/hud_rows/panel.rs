//! R37: the detail panel's two lines, from hand-made sessions and from hook events.

use ccworld::events::EventLine;
use ccworld::model::fleet::Fleet;
use ccworld::model::types::Context;
use ccworld::ui::keys;
use ccworld::ui::text::LocalTime;
use ccworld::ui::text::detail_lines;

use super::fleet::{START, ev, file, fleet, snap};
use super::*;

/// R37: line two lists the known facts in the spec's order, each once.
#[test]
fn line_two_keeps_the_spec_order() {
    let mut s = session("a", Activity::Working);
    s.context = Some(Context {
        used_tokens: 41_000,
        point_tokens: Some(100_000),
    });
    s.tokens_per_min = 12;
    s.subagents = 2;
    s.turn_started_ms = Some(NOW_MS - 14 * 60_000);
    s.branch = Some("main".into());
    s.model = Some("claude-opus-5-5".into());
    s.usage_share_pct = Some(9);
    let (_, two) = detail_lines(&s, &view_of(vec![]), NOW_MS, LocalTime::utc());
    assert_eq!(
        text(&two),
        "context 41k/100k tokens (41%) · 12/min · 2 subagents · turn 14m · main · claude-opus-5-5 · 9% of usage"
    );
}

/// R37: line two shows the context as `used/point tokens (p%)`, each count shortened, and as
/// `used tokens` when the compaction point is unknown or zero.
#[test]
fn line_two_context_shows_tokens_and_percent_with_a_point() {
    let mut s = session("a", Activity::Working);
    let mut with = |used_tokens, point_tokens| {
        s.context = Some(Context {
            used_tokens,
            point_tokens,
        });
        text(&detail_lines(&s, &view_of(vec![]), NOW_MS, LocalTime::utc()).1)
    };
    assert_eq!(
        with(84_200, Some(167_000)),
        "context 84k/167k tokens (50%) · 0/min"
    );
    assert_eq!(with(800, Some(900)), "context 800/900 tokens (88%) · 0/min");
    assert_eq!(
        with(800, Some(1_000)),
        "context 800/1k tokens (80%) · 0/min"
    );
    assert_eq!(
        with(150_000, Some(100_000)),
        "context 150k/100k tokens (150%) · 0/min"
    );
    assert_eq!(with(120_000, Some(0)), "context 120k tokens · 0/min");
    assert_eq!(with(120_000, None), "context 120k tokens · 0/min");
}

/// A working session states its rate even at 0; the others name a rate only while there is one.
#[test]
fn only_a_working_session_states_a_rate_of_zero() {
    let two = |activity: Activity, rate: u32| {
        let mut s = session("a", activity);
        s.tokens_per_min = rate;
        text(&detail_lines(&s, &view_of(vec![]), NOW_MS, LocalTime::utc()).1)
    };
    assert_eq!(two(Activity::Working, 0), "0/min");
    assert_eq!(two(Activity::Working, 7), "7/min");
    assert_eq!(two(Activity::Anchored { since_ms: 0 }, 0), "");
    assert_eq!(two(Activity::Anchored { since_ms: 0 }, 7), "7/min");
}

/// R37: line one for each state, with the exact spec wording.
#[test]
fn line_one_reads_each_state_in_the_spec_words() {
    let one = |s: &Session| text(&detail_lines(s, &view_of(vec![]), NOW_MS, LocalTime::utc()).0);
    let mut p = session(
        "a",
        blocked(
            BlockReason::Permission {
                tool: "Bash".into(),
            },
            1,
        ),
    );
    p.doing = Some("Bash: npm test".into());
    assert_eq!(one(&p), "wants Bash: npm test");
    p.doing = None;
    assert_eq!(one(&p), "wants Bash");
    let mut w = session("a", Activity::Working);
    w.doing = Some("Edit main.rs".into());
    assert_eq!(one(&w), "working: Edit main.rs");
    let done = session(
        "a",
        Activity::Done {
            since_ms: NOW_MS - 300_000,
        },
    );
    assert_eq!(one(&done), "finished 5m ago");
    let idle = session(
        "a",
        Activity::Anchored {
            since_ms: NOW_MS - 2 * 3_600_000 - 59_000,
        },
    );
    assert_eq!(one(&idle), "idle 2h");
    let lim = session(
        "a",
        Activity::Limited {
            resets_at_s: AT_1305,
            since_ms: 0,
        },
    );
    assert_eq!(one(&lim), "limit · resets 13:05");
    let plan = session("a", blocked(BlockReason::Plan, 1));
    assert_eq!(one(&plan), "plan ready for approval");
}

/// R37 with R22: a question of hostile text far wider than the panel keeps the panel's frame
/// whole: the top border is exactly 136 cells, ends in its corner, holds no control char, and
/// a wide char at the cut is never split.
#[test]
fn a_huge_hostile_question_keeps_the_panel_frame() {
    let mut s = session("a", blocked(BlockReason::Question, 1));
    let q = format!(
        "{}\u{1b}]52;c;Zm9v\u{7}{}",
        "海".repeat(200),
        "x".repeat(5000)
    );
    s.doing = Some(q);
    let v = view_of(vec![s.clone()]);
    let grid = draw(&v, Some(&s), &[]);
    let top = MIN_ROWS - 3;
    assert_eq!(grid.get(MIN_COLS - 1, top).map(|c| c.0), Some('╮'));
    assert_eq!(grid.get(0, top).map(|c| c.0), Some('╭'));
    for col in 0..MIN_COLS {
        let ch = grid.get(col, top).map(|c| c.0);
        assert!(ch.is_some(), "hole at column {col}");
        assert!(
            !ch.unwrap().is_control() || ch == Some(COVERED),
            "control at {col}"
        );
    }
    let row = row_text(&grid, top);
    // `clean` keeps a known two-cell char, so the cut lands between two of them.
    assert!(row.contains("asks: 海海"), "{row}");
    assert!(!row.contains("Zm9v"), "{row}");
    assert!(row.contains('…'), "{row}");
}

/// R37: the hooks hint shows only when hooks are installed and this session sent none; with
/// no hooks installed the top bar's notice says it instead.
#[test]
fn the_hooks_hint_needs_hooks_installed_and_none_seen() {
    let mut s = session("a", Activity::Working);
    s.hooks_seen = false;
    let hint = "no hooks in this session: restart it to see when it is blocked";
    let mut v = view_of(vec![]);
    assert!(text(&detail_lines(&s, &v, NOW_MS, LocalTime::utc()).1).ends_with(hint));
    v.hooks_installed = false;
    assert!(!text(&detail_lines(&s, &v, NOW_MS, LocalTime::utc()).1).contains("no hooks"));
    v.hooks_installed = true;
    s.hooks_seen = true;
    assert!(!text(&detail_lines(&s, &v, NOW_MS, LocalTime::utc()).1).contains("no hooks"));
}

/// R37: hook events give the panel the spec's words: a permission request names the tool and
/// command, a question quotes it, a tool result says what it worked on, and a rate-limit
/// failure left alone for a minute reads `error: rate_limit`.
#[test]
fn hook_events_give_the_panel_the_spec_words() {
    let mut f = fleet();
    let files = [file("a", 1, true, 1)];
    let one = |f: &Fleet, now: u64| {
        let v = f.view(now);
        text(&detail_lines(&v.ships[0], &v, now, LocalTime::utc()).0)
    };
    let perm = EventLine {
        tool: Some("Bash".to_owned()),
        detail: Some("npm test".to_owned()),
        ..ev("a", START + 1, "PermissionRequest")
    };
    f.update(&snap(START + 10, &files, vec![perm]));
    assert_eq!(one(&f, START + 10), "wants Bash: npm test");
    let done = EventLine {
        tool: Some("Bash".to_owned()),
        detail: Some("npm test".to_owned()),
        ..ev("a", START + 20, "PostToolUse")
    };
    let edit = EventLine {
        tool: Some("Edit".to_owned()),
        detail: Some("main.rs".to_owned()),
        ..ev("a", START + 30, "PostToolUse")
    };
    f.update(&snap(START + 40, &files, vec![done, edit]));
    assert_eq!(one(&f, START + 40), "working: Edit main.rs");
    let ask = EventLine {
        tool: Some("AskUserQuestion".to_owned()),
        tool_use_id: Some("toolu_q1".to_owned()),
        detail: Some("Paint the hull red?".to_owned()),
        ..ev("a", START + 50, "PreToolUse")
    };
    f.update(&snap(START + 60, &files, vec![ask]));
    assert_eq!(one(&f, START + 60), "asks: Paint the hull red?");
    let answer = EventLine {
        tool: Some("AskUserQuestion".to_owned()),
        tool_use_id: Some("toolu_q1".to_owned()),
        ..ev("a", START + 65, "PostToolUse")
    };
    let fail = EventLine {
        error: Some("rate_limit".to_owned()),
        ..ev("a", START + 70, "StopFailure")
    };
    f.update(&snap(START + 80, &files, vec![answer, fail]));
    assert!(matches!(
        f.view(START + 80).ships[0].activity,
        Activity::Working
    ));
    let later = START + 70 + 61_000;
    f.update(&snap(later, &files, vec![]));
    assert!(matches!(
        f.view(later).ships[0].activity,
        Activity::Error { .. }
    ));
    assert_eq!(one(&f, later), "error: rate_limit");
}

/// R37: the hooks hint follows this session's own events: another session's hooks do not
/// silence it, and this session's first event does.
#[test]
fn the_hooks_hint_follows_this_sessions_own_events() {
    let mut f = fleet();
    let files = [file("a", 1, true, 1), file("b", 2, true, 2)];
    f.update(&snap(
        START,
        &files,
        vec![ev("b", START, "UserPromptSubmit")],
    ));
    let hint = "no hooks in this session";
    let two = |f: &Fleet, id: &str| {
        let v = f.view(START + 10);
        let s = v.ships.iter().find(|s| s.id == id).unwrap().clone();
        text(&detail_lines(&s, &v, START + 10, LocalTime::utc()).1)
    };
    assert!(two(&f, "a").contains(hint));
    assert!(!two(&f, "b").contains(hint));
    f.update(&snap(
        START + 10,
        &files,
        vec![ev("a", START + 5, "UserPromptSubmit")],
    ));
    assert!(!two(&f, "a").contains(hint));
}

/// The bottom border names the settings and usage keys with the others, and the grid is wide enough for the
/// whole hint.
#[test]
fn the_bottom_border_names_the_settings_key_and_cuts_nothing() {
    let bottom = row_text(&draw(&view_of(vec![]), None, &[]), MIN_ROWS - 1);
    assert!(
        bottom.contains(" · L lighthouse · s settings · u usage · w watch · q quit "),
        "{bottom}"
    );
    assert!(
        bottom.contains(&format!("─ {} ─", keys::hint(false))),
        "{bottom}"
    );
    assert!(!bottom.contains('…'), "{bottom}");
}
