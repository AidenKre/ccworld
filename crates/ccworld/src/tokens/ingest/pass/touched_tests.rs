//! Tests that the sessions a collector says it touched are every one that a pass changed, by
//! checking a patched copy against a whole one after real passes.

use std::sync::Arc;

use super::tests::{LATE, append, fresh, home};
use super::*;
use crate::tokens::ingest::tests::{big, line, sum, text};
use crate::tokens::worker::mirror::Mirror;
use crate::tokens::{History, Label};

#[test]
fn passes_name_each_session_they_change_and_the_copies_follow() {
    let h = home("pass-touched");
    let a = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let b = h.transcript("p/s2.jsonl", &[line("m2", 6)]);
    h.transcript("p/s3.jsonl", &[line("m3", 7)]);
    let mut c = fresh();
    let mut mirror = Mirror::default();
    let mut copies: Vec<Arc<History>> = Vec::new();
    let mut check = |c: &mut Collector| {
        let touched = c.take_touched();
        let copy = mirror.next(c.history(), touched);
        assert_eq!(*copy, c.history().without_detail());
        copies.push(copy);
        copies.truncate(1);
    };
    h.run(&mut c, &big(), LATE).unwrap();
    check(&mut c);
    for (n, file) in [&a, &b, &a, &a, &b].into_iter().enumerate() {
        append(file, &text(&[line(&format!("n{n}"), 10 + n as u64)]));
        h.run(&mut c, &big(), LATE).unwrap();
        check(&mut c);
        h.run(&mut c, &big(), LATE).unwrap();
        check(&mut c);
    }
}

#[test]
fn a_pass_that_reads_nothing_names_no_session() {
    let h = home("pass-touched-none");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(c.take_touched(), Touched::All);
    h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(c.take_touched(), Touched::default());
}

#[test]
fn a_reply_in_a_file_cut_shorter_than_its_reader_stood_names_the_session() {
    let h = home("pass-touched-cut");
    let a = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    // The reader holds an unfinished line, so it stands past the offset the ledger keeps.
    append(&a, "{\"type\":");
    h.run(&mut c, &big(), LATE).unwrap();
    c.take_touched();
    // The same file, now one whole line: no shorter than the ledger's offset, so the reader
    // is kept, and shorter than where the reader stood.
    h.transcript("p/s1.jsonl", &[line("m2", 9)]);
    h.run(&mut c, &big(), LATE).unwrap();
    assert_eq!(sum(&c, "s1").counts.output, 14);
    let mut named = Touched::default();
    named.mark("s1");
    assert_eq!(c.take_touched(), named);
}

#[test]
fn a_session_read_is_named_and_so_is_one_a_label_reaches() {
    let h = home("pass-touched-label");
    let a = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    h.transcript("p/s2.jsonl", &[line("m2", 6)]);
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    c.take_touched();
    append(&a, &text(&[line("m4", 1)]));
    h.run(&mut c, &big(), LATE).unwrap();
    let mut named = Touched::default();
    named.mark("s1");
    assert_eq!(c.take_touched(), named);
    let label = Label {
        name: "two".to_owned(),
        ..Label::default()
    };
    c.want_labels(Labels::from([("s2".to_owned(), label)]));
    h.run(&mut c, &big(), LATE).unwrap();
    let mut named = Touched::default();
    named.mark("s2");
    assert_eq!(c.take_touched(), named);
}

#[test]
fn another_writers_history_and_a_fold_name_every_session() {
    let h = home("pass-touched-all");
    h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let mut a = fresh();
    h.run(&mut a, &big(), LATE).unwrap();
    a.take_touched();
    let mut b = fresh();
    h.run(&mut b, &big(), LATE).unwrap();
    // `a` finds the file `b` saved changed and takes it whole.
    h.transcript("p/s1.jsonl", &[line("m1", 5), line("m2", 4)]);
    h.run(&mut b, &big(), LATE).unwrap();
    h.run(&mut a, &big(), LATE).unwrap();
    assert_eq!(a.take_touched(), Touched::All);
    // Ten days on, the hours are old and are folded into days.
    let later = LATE + 10 * 86_400_000;
    let mut c = fresh();
    h.run(&mut c, &big(), LATE).unwrap();
    c.take_touched();
    c.run(&h.settings(0), &big(), later, &|_| Some(0), &|| 0)
        .unwrap();
    assert_eq!(c.take_touched(), Touched::All);
}
