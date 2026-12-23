//! Tests that the copy kept up to date by patching equals a whole copy after every step of a
//! long run of edits, whether or not the screen still holds the copy before.

use super::*;
use crate::tokens::{Counts, Label, Reply};

/// Steps of a pseudo-random sequence: the same on every run, and spread over its range.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

fn reply(id: u64, hour: u64, output: u64) -> Reply {
    Reply {
        id: format!("m{id}"),
        ts_ms: (1_767_322_800 + hour * 3600) * 1000,
        counts: Counts {
            input: 1,
            cache_write: 2,
            cache_read: 30,
            output,
        },
        cold: Some(false),
        subagent: false,
        top_up: false,
        cwd_folder: None,
        cwd: None,
        model: Some("m".to_owned()),
    }
}

fn history_of(sessions: u64) -> History {
    let mut history = History::default();
    for n in 0..sessions {
        history.add(&format!("s{n}"), &reply(n, n % 5, 7));
    }
    history
}

#[test]
fn a_copy_made_by_patching_equals_a_whole_copy_after_every_random_edit() {
    let mut dice = Dice(7);
    let mut history = history_of(40);
    let mut mirror = Mirror::default();
    let mut held: Vec<Arc<History>> = Vec::new();
    let mut touched = Touched::default();
    for step in 0..600_u64 {
        for _ in 0..dice.below(4) {
            let id = format!("s{}", dice.below(60));
            match dice.below(5) {
                0 | 1 => history.add(&id, &reply(1_000 + step, dice.below(9), dice.below(50))),
                2 => history.label(
                    &id,
                    &Label {
                        name: format!("n{step}"),
                        folder: String::new(),
                        keeper: dice.below(2) == 0,
                    },
                ),
                3 => history.set_repo(&id, "repo"),
                _ => {
                    history.backfill_done = !history.backfill_done;
                }
            }
            touched.mark(&id);
        }
        if dice.below(40) == 0 {
            // A replaced history or a fold names no session.
            history.sessions.retain(|id, _| id != "s3");
            touched = Touched::All;
        }
        let copy = mirror.next(&history, std::mem::take(&mut touched));
        assert_eq!(*copy, history.without_detail(), "step {step}");
        // The screen keeps some copies for a while, and lets go of the rest at once.
        match dice.below(3) {
            0 => held.push(copy),
            1 => held.clear(),
            _ => {}
        }
        if dice.below(10) == 0 {
            mirror.rest();
            assert!(!mirror.has_spare(), "step {step}");
        }
    }
}

#[test]
fn a_copy_the_screen_still_holds_is_never_changed_under_it() {
    let mut history = history_of(40);
    let mut mirror = Mirror::default();
    let first = mirror.next(&history, Touched::All);
    let second = mirror.next(&history, Touched::default());
    history.add("s1", &reply(500, 0, 9));
    let mut touched = Touched::default();
    touched.mark("s1");
    let third = mirror.next(&history, touched);
    assert_eq!(*first, *second);
    assert_ne!(*first, *third);
    assert_eq!(*third, history.without_detail());
}

#[test]
fn a_session_not_named_is_not_looked_at_when_the_copy_before_is_free_to_patch() {
    let mut history = history_of(40);
    let mut mirror = Mirror::default();
    drop(mirror.next(&history, Touched::All));
    drop(mirror.next(&history, Touched::default()));
    // Changed without being named: the caller broke its promise, and only what is named is
    // copied, so the change is missed. This shows the patch is what runs.
    history.add("s5", &reply(502, 1, 3));
    let missed = mirror.next(&history, Touched::default());
    assert_ne!(*missed, history.without_detail());
    // The same edit with the copy before still held is found, by a whole copy.
    let mut kept = Mirror::default();
    let first = kept.next(&history, Touched::All);
    kept.next(&history, Touched::default());
    history.add("s5", &reply(503, 1, 3));
    let found = kept.next(&history, Touched::default());
    assert_eq!(*found, history.without_detail());
    drop(first);
}

#[test]
fn the_detail_of_a_session_is_not_copied() {
    let mut history = history_of(20);
    let mut mirror = Mirror::default();
    drop(mirror.next(&history, Touched::All));
    drop(mirror.next(&history, Touched::default()));
    history.add("s4", &reply(600, 2, 1));
    let mut touched = Touched::default();
    touched.mark("s4");
    let copy = mirror.next(&history, touched);
    assert!(!history.sessions["s4"].hour_detail.is_empty());
    assert!(copy.sessions["s4"].hour_detail.is_empty());
}

#[test]
fn most_sessions_touched_is_a_whole_copy() {
    let mut history = history_of(8);
    let mut mirror = Mirror::default();
    drop(mirror.next(&history, Touched::All));
    drop(mirror.next(&history, Touched::default()));
    let mut touched = Touched::default();
    for n in 0..4 {
        let id = format!("s{n}");
        history.add(&id, &reply(700 + n, 0, 2));
        touched.mark(&id);
    }
    let copy = mirror.next(&history, touched);
    assert_eq!(*copy, history.without_detail());
}

#[test]
fn a_quarter_of_the_sessions_named_is_a_whole_copy_and_fewer_are_patched() {
    for (named, whole) in [(1, false), (2, true)] {
        let mut history = history_of(8);
        let mut mirror = Mirror::default();
        drop(mirror.next(&history, Touched::All));
        drop(mirror.next(&history, Touched::default()));
        let mut touched = Touched::default();
        for n in 0..named {
            touched.mark(&format!("s{n}"));
        }
        // Changed without being named, so only a whole copy holds it.
        history.add("s7", &reply(800, 1, 3));
        let copy = mirror.next(&history, touched);
        assert_eq!(*copy == history.without_detail(), whole, "{named} named");
    }
}

#[test]
fn a_copy_after_the_spare_is_let_go_is_a_whole_one_and_the_spare_is_not_held() {
    let mut history = history_of(40);
    let mut mirror = Mirror::default();
    drop(mirror.next(&history, Touched::All));
    drop(mirror.next(&history, Touched::default()));
    assert!(mirror.has_spare());
    mirror.rest();
    assert!(!mirror.has_spare());
    // Unnamed, as above, and found now: no patch ran, the whole history was copied.
    history.add("s5", &reply(900, 1, 3));
    let copy = mirror.next(&history, Touched::default());
    assert_eq!(*copy, history.without_detail());
    assert!(mirror.has_spare());
}
