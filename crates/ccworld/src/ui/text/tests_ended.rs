//! Tests for the words of a turn that ended with background work running.

use super::tests::{NOW_MS, line1, session};
use super::*;

fn ended(agents: u32, tasks: u32, seen: bool) -> Session {
    let mut s = session(Activity::Background {
        since_ms: NOW_MS - 240_000,
        agents,
        tasks,
        seen,
    });
    s.subagents = agents;
    s
}

fn said(segs: &[Seg]) -> String {
    segs.iter().map(|(text, _)| text.as_str()).collect()
}

fn label(s: &Session) -> String {
    said(&ship_label(s, NOW_MS))
}

fn panel(s: &Session) -> (String, Tone) {
    line1(s).remove(0)
}

#[test]
fn the_label_is_short_and_the_panel_says_what_runs() {
    let rows = [
        (
            ended(2, 0, false),
            "api ended 4m · 2 agents",
            ("turn ended 4m ago · 2 agents still working", Tone::Text),
        ),
        (
            ended(1, 1, false),
            "api ended 4m · 1 agent",
            (
                "turn ended 4m ago · 1 agent still working · 1 task still running",
                Tone::Text,
            ),
        ),
        (
            ended(0, 1, false),
            "api done 4m · 1 task",
            ("turn ended 4m ago · 1 task still running", Tone::Good),
        ),
        (
            ended(0, 2, true),
            "api · 2 tasks",
            ("turn ended 4m ago · 2 tasks still running", Tone::Quiet),
        ),
    ];
    for (s, under, (line, tone)) in rows {
        assert_eq!(label(&s), under);
        assert_eq!(panel(&s), (line.to_string(), tone));
    }
}
