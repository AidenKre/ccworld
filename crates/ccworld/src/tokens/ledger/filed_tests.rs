//! The ledger with its ids in a scratch against one with them in memory, given the same
//! calls: every answer and every cursor must be the same, or a total would change.

use std::collections::BTreeSet;

use super::*;
use crate::tokens::Counts;
use crate::tokens::fake::{self, Faults};

fn file(n: u64) -> PathBuf {
    PathBuf::from(format!("/p/{n}"))
}

fn reply(id: &str, top_up: bool) -> Reply {
    Reply {
        id: id.to_string(),
        ts_ms: 0,
        counts: Counts::default(),
        cold: None,
        subagent: false,
        top_up,
        cwd_folder: None,
        cwd: None,
        model: None,
    }
}

/// A ledger with its ids outside memory.
fn filed() -> Ledger {
    fake::fail(Faults::default());
    let mut ledger = Ledger::default();
    ledger.file_ids(fake::scratch());
    ledger
}

/// `ledger` as a load with a scratch gives it back, its files listed backwards and the first
/// of them twice, so that the packer must start again.
fn reloaded(ledger: &Ledger) -> Ledger {
    let cursors: Vec<(PathBuf, Cursor)> = ledger.cursors().into_iter().rev().collect();
    let mut packer = Packer::filed(fake::scratch());
    let stale = cursors.first().map(|(p, _)| (p.clone(), Cursor::default()));
    packer.extend(stale);
    packer.extend(cursors);
    Ledger::settled(packer.finish())
}

fn roll(state: &mut u64, sides: u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state % sides
}

#[test]
fn a_filed_ledger_answers_as_a_held_one_does() {
    let mut dice = 0x2545_f491_4f6c_dd1d_u64;
    let (mut held, mut out) = (Ledger::default(), filed());
    let (mut counted, mut refused) = (0, 0);
    for step in 0..12_000 {
        let file = file(roll(&mut dice, 9));
        // More names as it goes, so that many are new, and old ones keep coming back.
        let name = format!("msg_{}", roll(&mut dice, 50 + step / 4));
        let answer = match roll(&mut dice, 100) {
            0..60 => Some((
                held.admit(&file, &reply(&name, false)),
                out.admit(&file, &reply(&name, false)),
            )),
            60..70 => Some((
                held.admit(&file, &reply(&name, true)),
                out.admit(&file, &reply(&name, true)),
            )),
            70..95 => Some((held.admit_key(&file, &name), out.admit_key(&file, &name))),
            95..97 => {
                let present: BTreeSet<PathBuf> = (0..9)
                    .filter(|_| roll(&mut dice, 4) > 0)
                    .map(self::file)
                    .collect();
                let gone = held.forget_missing(&present);
                assert_eq!(out.forget_missing(&present), gone, "step {step}");
                None
            }
            97..99 => {
                held.rest();
                out.rest();
                None
            }
            _ => {
                held = Ledger::from_cursors(held.cursors());
                out = reloaded(&out);
                None
            }
        };
        if let Some((want, got)) = answer {
            assert_eq!(got, want, "step {step}");
            counted += u32::from(got);
            refused += u32::from(!got);
        }
        let id = id_hash(&name);
        assert_eq!(out.seen(id), held.seen(id), "step {step}");
    }
    assert!(counted > 500 && refused > 500, "{counted} {refused}");
    assert!(out.is_filed() && !out.broken() && !held.is_filed());
    assert_eq!(out.cursors(), held.cursors());
    assert_eq!(out, held);
}

#[test]
fn many_replies_of_other_files_are_found_in_the_scratch_and_then_in_a_copy() {
    let mut ledger = filed();
    let files = 1_100;
    for n in 0..files {
        assert!(ledger.admit_key(&file(n), &format!("m{n}")));
    }
    ledger.rest();
    let other = file(files);
    for n in 0..files {
        assert!(!ledger.admit_key(&other, &format!("m{n}")), "{n}");
    }
    assert!(ledger.union.copied());
    assert!(ledger.is_filed() && !ledger.broken());
    assert!(ledger.admit_key(&other, "new"));
}

#[test]
fn a_resumed_session_reads_no_more_than_five_times_the_ids() {
    let mut ledger = filed();
    let (files, each) = (200_u64, 100_u64);
    for f in 0..files {
        for n in 0..each {
            ledger.admit_key(&file(f), &format!("{f}-{n}"));
        }
    }
    ledger.rest();
    // Some grow, and their ids move: what lies together is no longer in path order.
    for f in (0..files).step_by(3) {
        ledger.admit_key(&file(f), &format!("{f}-late"));
    }
    ledger.rest();
    let ids = usize::try_from(files * each + files.div_ceil(3)).unwrap();
    // New ids the filter takes for held: each search for one reads every set.
    let strangers: Vec<String> = (0..)
        .map(|n| format!("new-{n}"))
        .filter(|key| ledger.union.sure(id_hash(key)).is_none())
        .take(8)
        .collect();

    let other = file(files);
    let before = fake::bytes_read();
    for key in &strangers {
        assert!(ledger.admit_key(&other, key), "{key}");
    }
    // The replies of one file after another, so that no copy of one set answers for long.
    for n in 0..each {
        for f in (0..files).rev() {
            assert!(!ledger.admit_key(&other, &format!("{f}-{n}")), "{f}-{n}");
        }
    }
    let read = fake::bytes_read() - before;
    assert!(read <= 5 * ids * 8, "{read} of {}", ids * 8);
    assert!(ledger.union.copied());
    ledger.pause();
    assert!(!ledger.union.copied());
}

#[test]
fn only_ids_outside_memory_are_copied_so_soon_and_dropped_at_a_pause() {
    for (mut ledger, soon) in [(Ledger::default(), false), (filed(), true)] {
        for n in 0..20 {
            assert!(ledger.admit_key(&file(n), &format!("m{n}")));
        }
        ledger.rest();
        for n in 0..20 {
            assert!(!ledger.admit_key(&file(20), &format!("m{n}")));
        }
        assert_eq!(ledger.union.copied(), soon);
        // What is in the copy and what came after it are both known.
        assert!(ledger.admit_key(&file(20), "after"));
        assert!(!ledger.admit_key(&file(21), "after"));
        assert!(!ledger.admit_key(&file(21), "m3"));
        ledger.pause();
        assert!(!ledger.union.copied());
    }
    let mut ledger = Ledger::default();
    for n in 0..1_100 {
        ledger.admit_key(&file(n), &format!("m{n}"));
    }
    for n in 0..1_100 {
        ledger.admit_key(&file(2_000), &format!("m{n}"));
    }
    ledger.pause();
    assert!(ledger.union.copied(), "ids in memory keep their copy");
}

#[test]
fn nothing_is_counted_once_ids_cannot_be_read() {
    let mut ledger = filed();
    assert!(ledger.admit_key(&file(1), "one"));
    assert!(ledger.admit_key(&file(2), "two"));
    ledger.rest();
    fake::fail(Faults {
        read: true,
        ..Faults::default()
    });
    assert!(!ledger.broken());
    // Its cursor is read to be written to.
    assert!(!ledger.admit_key(&file(1), "three"));
    assert!(ledger.broken());
    assert!(!ledger.admit_key(&file(3), "four"));
    assert!(!ledger.admit(&file(3), &reply("five", false)));
    fake::fail(Faults::default());
    assert!(ledger.broken(), "for good");
    assert!(!ledger.admit_key(&file(4), "six"));
}
