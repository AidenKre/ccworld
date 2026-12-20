//! Tests of the events only a newer Claude Code knows: which versions get them.

use super::{EXE, installed, json};
use crate::claude::settings::{hooks_installed, install_without_later, knows_later_events};

#[test]
fn only_claude_code_2_1_335_and_later_knows_the_later_events() {
    for printed in [
        "2.1.335 (Claude Code)\n",
        "2.1.400 (Claude Code)",
        "2.2.0 (Claude Code)",
        "3.0.0 (Claude Code)",
    ] {
        assert!(knows_later_events(printed), "{printed}");
    }
    for printed in [
        "2.1.334 (Claude Code)",
        "2.1.101 (Claude Code)",
        "2.0.999 (Claude Code)",
        "1.9.999 (Claude Code)",
        "2.2 (Claude Code)",
        "2.1.335.1 (Claude Code)",
        "2.1.x (Claude Code)",
        "2.1.400",
        "9.9.9 (another program)",
        "",
    ] {
        assert!(!knows_later_events(printed), "{printed}");
    }
}

#[test]
fn an_older_claude_code_gets_no_later_event_and_loses_one_it_had() {
    let fresh = install_without_later(&json("{}"), EXE, false);
    assert_eq!(fresh.changes.len(), 14);
    assert!(fresh.value.get("hooks").unwrap().get("Interrupt").is_none());
    assert!(hooks_installed(&fresh.value, EXE));
    let had = install_without_later(&installed("{}", false), EXE, false);
    assert_eq!(had.changes, ["remove hook Interrupt: '/opt/ccworld' hook"]);
    assert_eq!(had.value, fresh.value);
    let theirs =
        json(r#"{"hooks":{"Interrupt":[{"hooks":[{"type":"command","command":"mine"}]}]}}"#);
    let kept = install_without_later(&theirs, EXE, false).value;
    let after = kept.get("hooks").unwrap().get("Interrupt");
    assert_eq!(after, theirs.get("hooks").unwrap().get("Interrupt"));
}
