//! The sets, and the ledger over them against one that keeps a tree of ids per file and counts
//! the files holding each: every answer must be the same, or a total would change.

use super::{IdSet, Known};
use crate::tokens::{Counts, Cursor, Ledger, Reply, id_hash};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// A fixed stream of numbers, so a failure comes back.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }
}

/// The ledger as the plainest collections have it.
#[derive(Default)]
struct Model {
    files: BTreeMap<PathBuf, (BTreeSet<u64>, Option<u64>)>,
    refs: HashMap<u64, u32>,
}

impl Model {
    fn note(&mut self, file: &Path, id: u64) {
        if self
            .files
            .entry(file.to_path_buf())
            .or_default()
            .0
            .insert(id)
        {
            *self.refs.entry(id).or_insert(0) += 1;
        }
    }

    fn admit(&mut self, file: &Path, id: u64, top_up: bool) -> bool {
        if top_up {
            return self.files.entry(file.to_path_buf()).or_default().1 == Some(id);
        }
        let new = !self.refs.contains_key(&id);
        self.files.entry(file.to_path_buf()).or_default().1 = new.then_some(id);
        self.note(file, id);
        new
    }

    fn admit_key(&mut self, file: &Path, id: u64) -> bool {
        let new = !self.refs.contains_key(&id);
        self.note(file, id);
        new
    }

    fn forget_missing(&mut self, present: &BTreeSet<PathBuf>) {
        let gone: Vec<PathBuf> = self
            .files
            .keys()
            .filter(|file| !present.contains(*file))
            .cloned()
            .collect();
        for file in gone {
            for id in self.files.remove(&file).unwrap().0 {
                let n = self.refs.get_mut(&id).unwrap();
                *n -= 1;
                if *n == 0 {
                    self.refs.remove(&id);
                }
            }
        }
    }
}

/// `ledger` as a load would give it back: the same ids, listed twice over and backwards.
fn reloaded(ledger: &Ledger) -> Ledger {
    let cursors = ledger.cursors().iter().map(|(file, c)| {
        let twice = c.ids.iter().rev().chain(c.ids.iter()).copied();
        let cursor = Cursor {
            at: c.at.clone(),
            ids: twice.collect(),
            last_counted: None,
        };
        (file.clone(), cursor)
    });
    Ledger::from_cursors(cursors.collect())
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
fn the_ledger_answers_as_plain_collections_do() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let names: Vec<String> = (0..300).map(|n| format!("msg_{n}")).collect();
    let files: Vec<PathBuf> = (0..6).map(|n| PathBuf::from(format!("/p/{n}"))).collect();
    let (mut ledger, mut model) = (Ledger::default(), Model::default());
    let (mut counted, mut refused) = (0, 0);
    for step in 0..20_000 {
        let file = &files[usize::try_from(dice.roll(6)).unwrap()];
        let name = &names[usize::try_from(dice.roll(300)).unwrap()];
        let id = id_hash(name);
        let answer = match dice.roll(100) {
            0..60 => {
                let got = ledger.admit(file, &reply(name, false));
                assert_eq!(got, model.admit(file, id, false), "step {step}");
                Some(got)
            }
            60..70 => {
                let got = ledger.admit(file, &reply(name, true));
                assert_eq!(got, model.admit(file, id, true), "step {step}");
                None
            }
            70..97 => {
                let got = ledger.admit_key(file, name);
                assert_eq!(got, model.admit_key(file, id), "step {step}");
                Some(got)
            }
            97..99 => {
                let present: BTreeSet<PathBuf> =
                    files.iter().filter(|_| dice.roll(3) > 0).cloned().collect();
                ledger.forget_missing(&present);
                model.forget_missing(&present);
                None
            }
            _ => {
                ledger = reloaded(&ledger);
                model.files.values_mut().for_each(|f| f.1 = None);
                None
            }
        };
        counted += u32::from(answer == Some(true));
        refused += u32::from(answer == Some(false));
        assert_eq!(ledger.seen(id), model.refs.contains_key(&id), "step {step}");
    }
    assert!(counted > 500 && refused > 500, "{counted} {refused}");
    assert_eq!(ledger.cursors().len(), model.files.len());
    for (file, cursor) in ledger.cursors() {
        let ids: Vec<u64> = model.files[file].0.iter().copied().collect();
        assert_eq!(cursor.ids.to_vec(), ids, "{file:?}");
    }
    for name in &names {
        let id = id_hash(name);
        assert_eq!(ledger.seen(id), model.refs.contains_key(&id), "{name}");
    }
}

#[test]
fn a_set_keeps_ids_once_in_order_with_little_to_spare() {
    let mut set = IdSet::default();
    let mut dice = Dice(7);
    let mut plain = BTreeSet::new();
    for _ in 0..5000 {
        let id = dice.roll(8000);
        assert_eq!(set.insert(id), plain.insert(id), "{id}");
        assert!(set.holds(id));
    }
    assert_eq!(set.to_vec(), plain.iter().copied().collect::<Vec<_>>());
    assert!(!set.holds(8000));
    assert!(set.0.capacity() <= set.len() + set.len() / 8 + 4);
    let loaded: IdSet = [9, 3, 9, 1].into_iter().collect();
    assert_eq!(loaded.to_vec(), [1, 3, 9]);
    assert_eq!(loaded.0.capacity(), 3);
}

#[test]
fn ids_are_known_in_many_even_parts() {
    let ids: Vec<u64> = (0..20_000).map(|n| id_hash(&format!("msg_{n}"))).collect();
    let known: Known = ids.iter().chain(&ids).collect();
    assert!(ids.iter().all(|id| known.holds(*id)));
    assert!(!known.holds(id_hash("msg_20000")));
    assert!(!Known::default().holds(0));
    let sizes: Vec<usize> = known.0.values().map(|part| part.len()).collect();
    assert_eq!(sizes.iter().sum::<usize>(), 20_000, "each id once");
    assert!(sizes.len() > 1000 && sizes.len() <= 1024, "{}", sizes.len());
    assert!(sizes.iter().all(|n| *n < 60), "{sizes:?}");
}
