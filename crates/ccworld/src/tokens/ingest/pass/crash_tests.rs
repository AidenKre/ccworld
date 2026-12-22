//! Tests for what a process that dies between two saves leaves behind (record 0173): the file
//! holds the totals and the places read up to, so the next start loses nothing the transcripts
//! still hold.

use super::tests::{LATE, append, fresh, home};
use super::*;
use crate::tokens::ingest::tests::{big, line, sum, text};

#[test]
fn a_process_that_dies_between_saves_is_made_whole_by_the_next_start_reading_on() {
    let h = home("pass-crash");
    let file = h.transcript("p/s1.jsonl", &[line("m1", 5)]);
    let every = 120_000;
    let settings = h.settings(every);
    let run = |c: &mut Collector, now_ms: u64| {
        c.run(&settings, &big(), now_ms, &|_| Some(0), &|| 0)
            .unwrap()
    };
    let mut doomed = fresh();
    run(&mut doomed, LATE);
    let saved = tokens_file::stamp(&h.tokens_dir());
    append(&file, &text(&[line("m2", 6)]));
    run(&mut doomed, LATE + every - 1);
    // Counted in memory, not in the file: the process is killed here, with no flush.
    assert_eq!(sum(&doomed, "s1").counts.output, 11);
    assert_eq!(tokens_file::stamp(&h.tokens_dir()), saved);
    drop(doomed);
    let mut next = fresh();
    run(&mut next, LATE + every + 1);
    assert_eq!(sum(&next, "s1").counts.output, 11);
    assert_eq!(next.ledger().cursors().len(), 1);
}
