//! A launch in a terminal that cannot open tabs.

use super::*;

#[test]
fn another_terminal_gets_its_reason_and_nothing_is_prepared() {
    let w = World::new();
    let profile = w.profile();
    let rules = w.tmp.write("work/.claude/settings.local.json", ALLOW);
    let keeper = w.keeper(&ccworld_term::open_or_focus);
    assert_eq!(
        keeper.open_or_focus(&profile, 1_000),
        Err(Reason::Unsupported)
    );
    assert!(!w.settings().exists());
    assert_eq!(fs::read_to_string(rules).unwrap(), ALLOW);
}
