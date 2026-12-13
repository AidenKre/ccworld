//! Tests for where the ledger keeps a cursor: settled, or live while it is read.

use super::*;
use crate::tokens::{Counts, id_hash};

fn file(n: usize) -> PathBuf {
    PathBuf::from(format!("/p/{n:04}.jsonl"))
}

/// A ledger of `files` settled files that each hold the reply `m<n>`.
fn settled(files: usize) -> Ledger {
    let mut ledger = Ledger::default();
    for n in 0..files {
        assert!(ledger.admit_key(&file(n), &format!("m{n}")));
        ledger.position(&file(n)).len = n as u64 + 1;
    }
    ledger.rest();
    assert!(ledger.live.is_empty());
    ledger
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

#[test]
fn the_cursors_of_files_read_are_their_own_until_the_ledger_rests() {
    let mut ledger = settled(5);
    let before = ledger.cursors();
    assert_eq!(before.len(), 5);
    assert_eq!(ledger.stamp(&file(3)), Some([0, 4, 0]));

    assert!(ledger.admit_key(&file(3), "extra"));
    assert!(!ledger.admit_key(&file(4), "m3"));
    ledger.position(&file(7)).len = 8;
    assert_eq!(ledger.live.len(), 3);
    assert_eq!(ledger.cursors().len(), 6);
    assert_eq!(ledger.stamp(&file(3)), Some([0, 4, 0]));
    assert_eq!(ledger.stamp(&file(7)), Some([0, 8, 0]));
    assert_eq!(ledger.paths().count(), 5 + 3);
    let mid = ledger.cursors();

    ledger.rest();
    assert!(ledger.live.is_empty());
    assert_eq!(ledger.cursors(), mid);
    assert_eq!(ledger.entries().count(), 6);
    assert!(ledger.seen(id_hash("extra")) && ledger.seen(id_hash("m4")));
    assert!(!ledger.seen(id_hash("nothing")));
}

#[test]
fn a_top_up_is_counted_after_a_reply_counted_even_across_a_rest() {
    let mut ledger = settled(3);
    assert!(ledger.admit(&file(1), &reply("r1", false)));
    ledger.rest();
    assert!(ledger.admit(&file(1), &reply("r1", true)));
    assert!(!ledger.admit(&file(2), &reply("r1", true)));
    assert!(!ledger.admit(&file(1), &reply("r2", true)));
}

#[test]
fn live_cursors_go_among_the_settled_ones_before_there_are_too_many() {
    let mut ledger = Ledger::default();
    let n = LIVE_MOST * 2 + 40;
    for f in 0..n {
        assert!(ledger.admit_key(&file(f), &format!("m{f}")));
        assert!(ledger.live.len() <= LIVE_MOST);
    }
    assert_eq!(ledger.cursors().len(), n);
    assert!(
        ledger
            .cursors()
            .iter()
            .all(|(p, c)| c.ids.len() == 1 && p.is_absolute())
    );
    for f in 0..n {
        assert!(ledger.seen(id_hash(&format!("m{f}"))));
        assert!(!ledger.admit_key(&file(n - 1 - f), &format!("m{f}")));
    }
}

#[test]
fn forgetting_files_drops_them_settled_or_live() {
    let mut ledger = settled(6);
    assert!(ledger.admit_key(&file(2), "again"));
    assert!(ledger.admit_key(&file(9), "new"));
    let present: BTreeSet<PathBuf> = [file(0), file(2), file(5), file(9)].into();
    assert!(ledger.forget_missing(&present));
    let kept: Vec<PathBuf> = ledger.cursors().into_keys().collect();
    assert_eq!(kept, [file(0), file(2), file(5), file(9)]);
    assert!(
        !ledger.seen(id_hash("m1")) && ledger.seen(id_hash("m5")) && ledger.seen(id_hash("new"))
    );
    assert!(!ledger.forget_missing(&present));
    let live_only: BTreeSet<PathBuf> = [file(0), file(2), file(5)].into();
    assert!(ledger.forget_missing(&live_only));
    assert!(!ledger.seen(id_hash("new")));
    assert_eq!(ledger.paths().count(), 3 + 1);
}

#[test]
fn ledgers_are_equal_when_their_cursors_are() {
    let (a, b) = (settled(4), settled(4));
    assert_eq!(a, b);
    let mut c = settled(4);
    c.position(&file(1)).len = 50;
    assert_ne!(a, c);
    c.position(&file(1)).len = 2;
    assert_eq!(a, c);
    assert_ne!(a, settled(5));
    assert_eq!(Ledger::from_cursors(a.cursors()), a);
}
