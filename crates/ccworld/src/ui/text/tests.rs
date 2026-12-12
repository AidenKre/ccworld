//! Tests for the words the screen shows.

use super::*;
use crate::model::types::{Context, PlanLimit, Usage};
use std::path::PathBuf;

const DAY0: u64 = 1_700_006_400; // 2023-11-15 00:00:00 UTC, a Wednesday
const NOW_S: u64 = DAY0 + 10 * 3600;
const NOW_MS: u64 = NOW_S * 1000;
const AT_1305: u64 = DAY0 + 13 * 3600 + 300;

fn session(activity: Activity) -> Session {
    Session {
        id: "s1".into(),
        pid: 1,
        cwd: PathBuf::from("x"),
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
        cache: None,
    }
}

fn label(s: &Session) -> Vec<Seg> {
    ship_label(s, NOW_MS, LocalTime::utc())
}

fn blocked(reason: BlockReason, secs: u64) -> Activity {
    Activity::Blocked {
        reason,
        since_ms: NOW_MS - secs * 1000,
    }
}

fn one(name: &str, text: &str, tone: Tone) -> Vec<Seg> {
    vec![(name.to_string(), Tone::Bright), (text.to_string(), tone)]
}

#[test]
fn working_label_shows_speed() {
    let mut s = session(Activity::Working);
    s.tokens_per_min = 41;
    assert_eq!(label(&s), one("api", " 41/min", Tone::Text));
    s.tokens_per_min = 0;
    assert_eq!(label(&s), one("api", " 0/min", Tone::Text));
}

#[test]
fn blocked_labels_name_reason_and_wait() {
    let p = BlockReason::Permission {
        tool: "Bash".into(),
    };
    assert_eq!(
        label(&session(blocked(p, 120))),
        one("api", " permission 2m", Tone::Alert)
    );
    assert_eq!(
        label(&session(blocked(BlockReason::Question, 40))),
        one("api", " question 40s", Tone::Alert)
    );
    assert_eq!(
        label(&session(blocked(BlockReason::Plan, 5))),
        one("api", " plan 5s", Tone::Alert)
    );
    let mut w = session(blocked(BlockReason::Waiting, 125));
    assert_eq!(label(&w), one("api", " waiting 2m", Tone::Alert));
    w.doing = Some("Bash: ls".into());
    assert_eq!(line1(&w), vec![("waiting for you".into(), Tone::Alert)]);
    let n = notice(NoticeKind::Blocked(BlockReason::Waiting), Some("s1"));
    let v = FleetView {
        ships: vec![w],
        ..view()
    };
    let want = ("api needs you".to_string(), "waiting for you".to_string());
    assert_eq!(notice_text(&n, &v, NOW_S, LocalTime::utc()), want);
}

#[test]
fn done_error_limited_anchored_labels() {
    let done = Activity::Done {
        since_ms: NOW_MS - 300_000,
    };
    assert_eq!(label(&session(done)), one("api", " done 5m", Tone::Good));
    let err = Activity::Error {
        message: "x".into(),
        since_ms: 0,
    };
    assert_eq!(label(&session(err)), one("api", " error", Tone::Danger));
    let lim = Activity::Limited {
        resets_at_s: AT_1305,
        since_ms: 0,
    };
    assert_eq!(
        label(&session(lim)),
        vec![
            ("api".to_string(), Tone::Quiet),
            (" limit · resets 13:05".to_string(), Tone::Quiet)
        ]
    );
    let anc = Activity::Anchored { since_ms: 0 };
    assert_eq!(label(&session(anc)), vec![("api".to_string(), Tone::Quiet)]);
}

#[test]
fn name_is_cleaned() {
    let mut s = session(Activity::Working);
    s.name = "a\u{1b}[2Jb".into();
    assert!(!label(&s)[0].0.contains('\u{1b}'));
}

#[test]
fn reset_text_uses_offset_at_the_reset_instant() {
    let offset = |t: u64| if t == AT_1305 { 3600 } else { 0 };
    assert_eq!(
        reset_text(AT_1305, DAY0 + 3600, LocalTime::new(&offset, 0)),
        "resets 14:05"
    );
    let next = AT_1305 + 86_400;
    assert_eq!(
        reset_text(next, AT_1305, LocalTime::utc()),
        "resets Thu 13:05"
    );
    // The offset in force now would put 23:30 UTC on the next local day; the reset's own does not.
    let late = DAY0 + 23 * 3600 + 1800;
    let by_instant = |t: u64| if t == late { 0 } else { 7200 };
    assert_eq!(
        reset_text(late, DAY0 + 20 * 3600, LocalTime::new(&by_instant, 7200)),
        "resets 23:30"
    );
}

fn view() -> FleetView {
    FleetView {
        total: 2,
        ..FleetView::default()
    }
}

fn texts(v: &[Seg]) -> Vec<&str> {
    v.iter().map(|(t, _)| t.as_str()).collect()
}

fn win(pct: u32) -> UsageWindow {
    UsageWindow {
        used_pct: pct,
        resets_at_s: NOW_S + 3600,
    }
}

#[test]
fn top_bar_both_windows_and_counts() {
    let mut v = view();
    v.usage = Some(Usage {
        five_hour: Some(win(61)),
        seven_day: Some(win(10)),
    });
    let mut busy = session(Activity::Working);
    busy.tokens_per_min = 7;
    v.ships = vec![busy, session(Activity::Done { since_ms: 0 })];
    let bar = top_bar(&v, NOW_MS, LocalTime::utc());
    let joined = texts(&bar).concat();
    assert!(joined.starts_with("5h 61% · resets 11:00"));
    assert!(joined.contains("7d 10% · resets 11:00"));
    assert!(joined.ends_with("2 sessions · 7/min · 1 need you"));
    assert!(bar.contains(&("1 need you".to_string(), Tone::Alert)));
    assert!(bar.contains(&(" · ".to_string(), Tone::Dim)));
}

#[test]
fn top_bar_missing_usage() {
    let mut v = view();
    assert_eq!(
        top_bar(&v, NOW_MS, LocalTime::utc())[0],
        ("usage unknown".to_string(), Tone::Quiet)
    );
    v.usage = Some(Usage {
        five_hour: None,
        seven_day: Some(win(5)),
    });
    let t = texts(&top_bar(&v, NOW_MS, LocalTime::utc())).concat();
    assert!(t.starts_with("7d 5%") && !t.contains("5h") && !t.contains("unknown"));
}

#[test]
fn top_bar_usage_tone_flips_at_ninety() {
    let mut v = view();
    v.usage = Some(Usage {
        five_hour: Some(win(89)),
        seven_day: Some(win(90)),
    });
    let bar = top_bar(&v, NOW_MS, LocalTime::utc());
    assert_eq!(bar[0], ("5h 89%".to_string(), Tone::Text));
    assert!(bar.contains(&("7d 90%".to_string(), Tone::Alert)));
}

#[test]
fn top_bar_plan_limit_and_hidden_count() {
    let mut v = view();
    v.plan_limit = Some(PlanLimit {
        window: "5h".into(),
        resets_at_s: AT_1305,
    });
    v.hidden = (0..3).map(|i| format!("h{i}")).collect();
    let bar = top_bar(&v, NOW_MS, LocalTime::utc());
    assert_eq!(
        bar[0],
        ("plan limit · resets 13:05".to_string(), Tone::Danger)
    );
    assert!(!texts(&bar).contains(&"usage unknown"));
    assert_eq!(bar.last().unwrap(), &("+3 hidden".to_string(), Tone::Quiet));
    v.hidden.clear();
    let t = texts(&top_bar(&v, NOW_MS, LocalTime::utc())).concat();
    assert!(!t.contains("hidden") && !t.contains('+'));
}

#[test]
fn top_bar_limited_ship_does_not_need_you() {
    let mut v = view();
    v.total = 1;
    v.ships = vec![session(Activity::Limited {
        resets_at_s: NOW_S,
        since_ms: 0,
    })];
    let bar = top_bar(&v, NOW_MS, LocalTime::utc());
    assert!(bar.contains(&("0 need you".to_string(), Tone::Text)));
    assert!(bar.contains(&("1 session".to_string(), Tone::Text)));
}

fn line1(s: &Session) -> Vec<Seg> {
    detail_lines(s, &view(), NOW_MS, LocalTime::utc()).0
}

#[test]
fn line_one_permission_and_question() {
    let mut s = session(blocked(
        BlockReason::Permission {
            tool: "Bash".into(),
        },
        1,
    ));
    s.doing = Some("Bash: npm test".into());
    assert_eq!(
        line1(&s),
        vec![("wants Bash: npm test".to_string(), Tone::Alert)]
    );
    s.doing = None;
    assert_eq!(line1(&s)[0].0, "wants Bash");

    let mut q = session(blocked(BlockReason::Question, 1));
    q.doing = Some("which one?".into());
    assert_eq!(line1(&q)[0].0, "asks: which one?");
    q.doing = None;
    assert_eq!(line1(&q)[0].0, "asks a question");

    assert_eq!(
        line1(&session(blocked(BlockReason::Plan, 1))),
        vec![("plan ready for approval".to_string(), Tone::Alert)]
    );
}

#[test]
fn line_one_other_states() {
    let mut w = session(Activity::Working);
    assert_eq!(line1(&w)[0].0, "working");
    w.doing = Some("Edit main.rs".into());
    assert_eq!(
        line1(&w),
        vec![("working: Edit main.rs".to_string(), Tone::Text)]
    );

    let done = session(Activity::Done {
        since_ms: NOW_MS - 300_000,
    });
    assert_eq!(
        line1(&done),
        vec![("finished 5m ago".to_string(), Tone::Good)]
    );

    let err = session(Activity::Error {
        message: "rate_limit".into(),
        since_ms: 0,
    });
    assert_eq!(
        line1(&err),
        vec![("error: rate_limit".to_string(), Tone::Danger)]
    );

    let anchored = session(Activity::Anchored {
        since_ms: NOW_MS - 7_200_000,
    });
    assert_eq!(line1(&anchored), vec![("idle 2h".to_string(), Tone::Quiet)]);

    let limited = session(Activity::Limited {
        resets_at_s: AT_1305,
        since_ms: 0,
    });
    assert_eq!(
        line1(&limited),
        vec![("limit · resets 13:05".to_string(), Tone::Quiet)]
    );
}

fn line2(s: &Session, v: &FleetView) -> String {
    texts(&detail_lines(s, v, NOW_MS, LocalTime::utc()).1).concat()
}

#[test]
fn line_two_joins_known_parts() {
    let mut s = session(Activity::Working);
    assert_eq!(line2(&s, &view()), "0/min");
    s.context = Some(Context {
        used_tokens: 41_000,
        point_tokens: Some(100_000),
    });
    s.tokens_per_min = 12;
    s.subagents = 2;
    s.turn_started_ms = Some(NOW_MS - 840_000);
    s.branch = Some("main".into());
    s.model = Some("opus".into());
    s.usage_share_pct = Some(9);
    assert_eq!(
        line2(&s, &view()),
        "context 41% · 12/min · 2 subagents · turn 14m · main · opus · 9% of usage"
    );
    s.subagents = 1;
    assert!(line2(&s, &view()).contains("1 subagent ·"));
    let (_, two) = detail_lines(&s, &view(), NOW_MS, LocalTime::utc());
    assert_eq!(two[1], (" · ".to_string(), Tone::Dim));
}

#[test]
fn line_two_context_without_point() {
    let mut s = session(Activity::Working);
    s.context = Some(Context {
        used_tokens: 120_000,
        point_tokens: None,
    });
    assert_eq!(line2(&s, &view()), "context 120k tokens · 0/min");
    s.context = Some(Context {
        used_tokens: 800,
        point_tokens: None,
    });
    assert_eq!(line2(&s, &view()), "context 800 tokens · 0/min");
}

#[test]
fn hooks_hint_only_when_installed_and_unseen() {
    let mut s = session(Activity::Working);
    let mut v = view();
    let hint = "no hooks in this session: restart it to see when it is blocked";
    s.hooks_seen = false;
    assert_eq!(line2(&s, &v), "0/min");
    v.hooks_installed = true;
    assert_eq!(line2(&s, &v), format!("0/min · {hint}"));
    s.hooks_seen = true;
    assert_eq!(line2(&s, &v), "0/min");
}

#[test]
fn raw_branch_and_model_lose_control_text() {
    let mut s = session(Activity::Working);
    s.branch = Some("a\u{1b}[2Jb\u{202e}".into());
    s.model = Some("m\u{1b}x".into());
    let two = line2(&s, &view());
    assert!(!two.contains('\u{1b}') && !two.contains('\u{202e}'));
    assert!(two.contains("mx"));
}

fn notice(kind: NoticeKind, sid: Option<&str>) -> Notice {
    Notice {
        id: "ccw-1".into(),
        kind,
        session_id: sid.map(String::from),
        pid: None,
        since_ms: 0,
    }
}

fn text_of(n: &Notice, v: &FleetView) -> (String, String) {
    notice_text(n, v, NOW_S, LocalTime::utc())
}

#[test]
fn notice_text_each_kind() {
    let mut v = view();
    v.ships = vec![session(Activity::Working)];
    let perm = notice(
        NoticeKind::Blocked(BlockReason::Permission {
            tool: "Bash".into(),
        }),
        Some("s1"),
    );
    assert_eq!(
        text_of(&perm, &v),
        ("api needs you".into(), "permission: Bash".into())
    );
    let ask = notice(NoticeKind::Blocked(BlockReason::Question), Some("s1"));
    assert_eq!(text_of(&ask, &v).1, "question waiting");
    let plan = notice(NoticeKind::Blocked(BlockReason::Plan), Some("s1"));
    assert_eq!(text_of(&plan, &v).1, "plan ready for approval");
    let failed = notice(NoticeKind::Errored("rate_limit".into()), Some("s1"));
    assert_eq!(
        text_of(&failed, &v),
        ("api stopped with an error".into(), "rate_limit".into())
    );
    let limit = PlanLimit {
        window: "5h".into(),
        resets_at_s: AT_1305,
    };
    let capped = notice(NoticeKind::PlanLimit(limit), None);
    assert_eq!(
        text_of(&capped, &v),
        ("Plan limit reached".into(), "resets 13:05".into())
    );
}

#[test]
fn a_blank_error_message_reads_plainly() {
    let mut v = view();
    v.ships = vec![session(Activity::Working)];
    for message in ["", "  \t", "\u{7}", "error"] {
        let err = session(Activity::Error {
            message: message.into(),
            since_ms: 0,
        });
        assert_eq!(
            line1(&err),
            vec![("error".into(), Tone::Danger)],
            "{message:?}"
        );
        let failed = notice(NoticeKind::Errored(message.into()), Some("s1"));
        let words = ("api stopped with an error".into(), "see the session".into());
        assert_eq!(text_of(&failed, &v), words, "{message:?}");
    }
}

#[test]
fn permission_body_never_has_the_command() {
    let mut s = session(Activity::Working);
    s.doing = Some("Bash: rm -rf secret".into());
    let mut v = view();
    v.ships = vec![s];
    let n = notice(
        NoticeKind::Blocked(BlockReason::Permission {
            tool: "Bash".into(),
        }),
        Some("s1"),
    );
    assert!(!text_of(&n, &v).1.contains("secret"));
}

#[test]
fn notice_unknown_session_and_long_name() {
    let mut v = view();
    let n = notice(NoticeKind::Blocked(BlockReason::Question), Some("zz"));
    assert_eq!(text_of(&n, &v).0, "a session needs you");
    let mut s = session(Activity::Working);
    s.name = "n".repeat(200);
    v.ships = vec![s];
    let q = notice(NoticeKind::Blocked(BlockReason::Question), Some("s1"));
    let (title, _) = text_of(&q, &v);
    let name = title.strip_suffix(" needs you").unwrap();
    assert_eq!(name.chars().count(), 120);
    assert!(name.ends_with('…'));
}

#[test]
fn tone_boldness() {
    let all = [
        Tone::Text,
        Tone::Bright,
        Tone::Quiet,
        Tone::Dim,
        Tone::Alert,
        Tone::Danger,
        Tone::Good,
    ];
    let bold: Vec<_> = all.iter().map(|t| t.is_bold()).collect();
    assert_eq!(bold, [false, true, false, false, true, true, false]);
}

#[test]
fn cjk_is_cut_on_a_cell_boundary() {
    let mut s = session(Activity::Working);
    s.branch = Some("漢".repeat(100));
    let line = line2(&s, &view());
    let two = line.strip_prefix("0/min · ").unwrap();
    assert!(crate::text::width(two) <= 120 && two.ends_with('…'));
}
