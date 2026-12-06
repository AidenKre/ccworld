//! Tests of rule 5 on what counts as a new event: entries that send a notice, and the plan
//! limit's single notice.

use ccworld_term::Notification;
use ccworld_term::notify::notification_bytes;
use ccworld_term::tty::ENTER;

use super::tests::{PANEL, TICK_MS, fails, known, notice, paint, watch, working};
use super::window_tests::{harbour_working, picture};
use super::{State, Tick, Watch};

#[test]
fn rule_5_only_blocked_and_error_entries_allow_a_repeat() {
    // R50: a finished turn sends no notice, so entering Done earns no repeat of one.
    let need = "usage unknown · 1 session · 0 t/s · 1 need you";
    let cases = [
        (
            State::Done,
            "harbour done 1s",
            "harbour ── finished 1s ago",
            false,
        ),
        (State::Error, "harbour error", "harbour ── error: x", true),
    ];
    for (state, label, panel, allowed) in cases {
        let mut w = watch();
        let mut tick = |writes: &[Vec<u8>], state| {
            let k = [known(state)];
            let sizes = (1, 0, 0, 0, 0);
            w.check(&Tick {
                writes,
                known: Some(&k),
                event: false,
                sizes,
            })
        };
        assert_eq!(tick(&working(), State::Working), Ok(()));
        let rows = [(0, need), (4, label), (PANEL, panel)];
        let twice = [paint(&rows), notice("ccw-1", "x"), notice("ccw-2", "x")];
        match (tick(&twice, state), allowed) {
            (Ok(()), true) => {}
            (Err(e), false) => assert!(e.starts_with("rule 5: 1 notices repeat"), "{e}"),
            (got, _) => panic!("{state:?}: {got:?}"),
        }
    }
}

#[test]
fn rule_5_the_plan_limits_notice_never_repeats_whatever_the_entries() {
    let limit = |id: &str, body: &str| {
        let n = Notification {
            id: id.to_string(),
            title: "Plan limit reached".to_string(),
            body: body.to_string(),
        };
        notification_bytes(&n).unwrap()
    };
    let mut w = watch();
    (0..5).for_each(|_| w.enter());
    let tick = |w: &mut Watch, writes: &[Vec<u8>]| {
        w.check(&Tick {
            writes,
            known: None,
            event: false,
            sizes: (0, 0, 0, 0, 0),
        })
    };
    let two_resets = [
        limit("ccw-1", "resets 05:00"),
        limit("ccw-2", "resets 06:00"),
    ];
    assert_eq!(tick(&mut w, &two_resets), Ok(()));
    let again = [limit("ccw-3", "resets 05:00")];
    fails(tick(&mut w, &again), "rule 5: the plan limit's notice");
}

#[test]
fn rule_5_a_run_that_reports_its_entries_owes_each_notice_one() {
    let at = |entries: usize, notices: usize| {
        let mut w = Watch::in_window(150, 45, TICK_MS);
        (0..entries).for_each(|_| w.enter());
        let mut writes = vec![ENTER.to_vec(), picture((7, 2), &harbour_working())];
        writes.extend((0..notices).map(|i| notice(&format!("ccw-{i}"), "question waiting")));
        w.check(&Tick {
            writes: &writes,
            known: None,
            event: false,
            sizes: (0, 0, 0, 0, 0),
        })
    };
    assert_eq!(at(0, 0), Ok(()));
    fails(at(0, 1), "rule 5: 1 notices, 0 new events");
    fails(at(1, 2), "rule 5: 2 notices, 1 new events");
    fails(at(0, 2), "rule 5: 1 notices repeat");
    assert_eq!(at(2, 2), Ok(()));
}
