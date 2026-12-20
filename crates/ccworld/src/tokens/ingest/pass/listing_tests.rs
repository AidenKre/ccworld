//! Tests for a pass that is given only the part of the listing that can have changed.

use std::fs;

use super::tests::{LATE, fresh, home};
use super::*;
use crate::tokens::ingest::tests::{big, line, sum};

#[test]
fn a_new_transcript_is_read_by_a_pass_that_lists_only_what_can_have_changed() {
    let h = home("pass-new-file");
    let gone = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    assert!(c.settled);
    h.transcript("p/s2/subagents/agent-x.jsonl", &[line("m2", 6)]);
    h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(sum(&c, "s2").counts.output, 6);
    assert_eq!(c.ledger().cursors().len(), 2);
    fs::remove_file(&gone).unwrap();
    h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(c.ledger().cursors().len(), 1);
}

#[test]
fn a_history_replaced_during_a_partial_look_is_taken_and_the_next_look_is_whole() {
    let h = home("pass-stale-look");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut a = fresh();
    h.run(&mut a, &big(), LATE).unwrap();
    h.transcript("p/s2.jsonl", &[line("m2", 6)]);
    let mut b = fresh();
    h.run(&mut b, &big(), LATE).unwrap();
    assert!(a.settled);
    let part = Part {
        files: &[],
        found: 2,
        prune: false,
        whole: false,
        fold: true,
    };
    let pass = a
        .run_part(&part, &h.settings(0), &big(), LATE, &|_| Some(0), &|| 0)
        .unwrap();
    assert!(pass.changed);
    assert_eq!(sum(&a, "s2").counts.output, 6);
    assert!(!a.settled);
}
