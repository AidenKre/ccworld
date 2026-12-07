//! Single-rule checks of the no-hook fallback that the case table does not express.

use super::run;

#[test]
fn limited_asks_for_no_attention() {
    let (t, _) = run("busy", &["2000 idle 1600 | | quota=1500"]);
    assert!(!t.activity().needs_attention());
}

#[test]
fn a_busy_turn_without_hooks_starts_at_the_status_change() {
    let (t, _) = run("idle", &["2000 busy 1500"]);
    assert_eq!(t.turn_started_ms(), Some(1500));
    let (t, _) = run("busy", &["2000 busy -"]);
    assert_eq!(t.turn_started_ms(), Some(2000));
}
