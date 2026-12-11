//! How a rate in tokens per minute is written, which labels, the panel and the top bar share.

use super::*;
use std::path::PathBuf;

fn utc(_: u64) -> i32 {
    0
}

fn working(rate: u32) -> Session {
    Session {
        id: "a".into(),
        pid: 1,
        cwd: PathBuf::from("/srv/api"),
        name: "api".into(),
        activity: Activity::Working,
        model: None,
        branch: None,
        context: None,
        tokens_per_min: rate,
        subagents: 0,
        turn_started_ms: None,
        doing: None,
        usage_share_pct: None,
        hooks_seen: true,
        compaction: None,
        cache: None,
    }
}

/// Cut off, never rounded up, so no figure below a million is wider than four cells.
#[test]
fn a_rate_is_written_short() {
    for (rate, said) in [
        (840, " 840 t/min"),
        (999, " 999 t/min"),
        (1_000, " 1.0k t/min"),
        (1_449, " 1.4k t/min"),
        (9_999, " 9.9k t/min"),
        (10_000, " 10k t/min"),
        (14_900, " 14k t/min"),
        (999_999, " 999k t/min"),
    ] {
        let label = ship_label(&working(rate), 0, &utc);
        assert_eq!(label[1], (said.to_string(), Tone::Text), "{rate}");
    }
}
