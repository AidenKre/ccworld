//! The sets, the union of them, and the ledger over both against one that keeps a tree of ids
//! per file and counts the files holding each: every answer must be the same, or a total would
//! change.

use super::{BITS, IdSet, LEAST_BITS, SCANS, Union};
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
    let cursors = ledger.cursors().into_iter().map(|(file, c)| {
        let twice = c.ids.iter().rev().chain(c.ids.iter()).copied();
        let cursor = Cursor {
            ids: twice.collect(),
            last_counted: None,
            ..c
        };
        (file, cursor)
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
            99 if dice.roll(2) == 0 => {
                ledger.rest();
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
        let ids: Vec<u64> = model.files[&file].0.iter().copied().collect();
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

fn ids(name: &str, count: u64) -> IdSet {
    (0..count)
        .map(|n| id_hash(&format!("{name}_{n}")))
        .collect()
}

#[test]
fn a_union_of_many_ids_takes_few_absent_ones_for_a_maybe() {
    let held = ids("msg", 100_000);
    let union = Union::of(&[&*held].into_iter());
    assert!(held.iter().all(|id| union.sure(*id).is_none()));
    let maybes = ids("absent", 100_000)
        .iter()
        .filter(|id| union.sure(**id) != Some(false))
        .count();
    // Ten bits and a half an id and seven probes: 0.65% expected.
    assert!(maybes > 0 && maybes < 1000, "{maybes}");
    assert_eq!(union.filter.words.len() * 64, 1 << 20);
}

#[test]
fn the_filter_grows_with_the_ids_and_denies_none_of_them() {
    let mut union = Union::default();
    assert_eq!(union.sure(id_hash("msg_0")), Some(false));
    let mut set = IdSet::default();
    let mut sizes = BTreeSet::new();
    for n in 0..5000 {
        let id = id_hash(&format!("msg_{n}"));
        union.add(id, &[&*set].into_iter());
        set.insert(id);
        let bits = union.filter.words.len() * 64;
        // Built again as soon as it is full, so at most one id is ever over.
        assert!(bits + BITS > set.len() * BITS, "{n}: {bits}");
        assert!(bits <= LEAST_BITS.max(set.len() * 4 * BITS), "{n}: {bits}");
        sizes.insert(bits);
    }
    assert!(sizes.len() > 2 && sizes.len() < 6, "{sizes:?}");
    assert!(set.iter().all(|id| union.sure(*id).is_none()));

    // One with room left is not built again: the sets, empty here, are not read.
    let mut small = Union::of(&std::iter::empty());
    for id in set.iter().take(LEAST_BITS / BITS) {
        small.add(*id, &std::iter::empty());
    }
    let mut first = set.iter().take(LEAST_BITS / BITS);
    assert!(first.all(|id| small.sure(*id).is_none()));
}

#[test]
fn searches_are_counted_until_the_ids_are_copied() {
    let (a, b): (IdSet, IdSet) = (ids("a", 3), ids("b", 3));
    let sets = || [&*a, &*b].into_iter();
    let (first, later) = (id_hash("a_0"), id_hash("b_0"));
    let mut union = Union::of(&sets());
    assert!(union.find(first, &sets()));
    // The set that answered answers for its other ids at once.
    assert_eq!(union.sure(id_hash("a_1")), Some(true));
    assert_eq!(union.sure(later), None);
    for _ in 1..SCANS {
        assert!(union.find(later, &sets()));
    }
    assert!(!union.copied());
    assert!(union.find(first, &sets()));
    assert!(union.copied());
    assert_eq!(union.sure(first), Some(true));
    assert!(union.holds(later, &sets()));
    // What is added later is in the copy too.
    let added = id_hash("new");
    union.add(added, &sets());
    assert_eq!(union.sure(added), Some(true));

    union.rest();
    assert!(!union.copied());
    assert_eq!(union.sure(later), None);
    for _ in 0..SCANS {
        assert!(union.find(later, &sets()));
    }
    assert!(!union.copied(), "counted from nothing again");
}

#[test]
fn searches_that_find_nothing_are_not_counted() {
    let held = ids("msg", 5000);
    let sets = || std::iter::once(&*held);
    let mut union = Union::of(&sets());
    let absent = (0..1_000_000)
        .map(|n| id_hash(&format!("absent_{n}")))
        .find(|&id| union.sure(id).is_none())
        .unwrap();
    for _ in 0..=SCANS {
        assert!(!union.find(absent, &sets()));
    }
    assert!(!union.copied());
}

#[test]
fn a_maybe_that_no_set_holds_is_a_no() {
    let held = ids("msg", 800);
    let mut ledger = Ledger::default();
    for n in 0..800 {
        assert!(ledger.admit_key(Path::new("/p/a"), &format!("msg_{n}")));
    }
    let absent = (0..1_000_000)
        .map(|n| format!("absent_{n}"))
        .find(|name| ledger.union.sure(id_hash(name)).is_none())
        .unwrap();
    assert!(!held.holds(id_hash(&absent)));
    assert!(!ledger.seen(id_hash(&absent)));
    assert!(ledger.admit_key(Path::new("/p/b"), &absent));
    assert!(ledger.seen(id_hash(&absent)));
}

/// Files of one reply each, more than a union searches, and their replies' names.
fn many_files() -> (Ledger, Vec<String>) {
    let names: Vec<String> = (0..SCANS + 100).map(|n| format!("msg_{n}")).collect();
    let mut ledger = Ledger::default();
    for name in &names {
        assert!(ledger.admit_key(&Path::new("/p").join(name), name));
    }
    (ledger, names)
}

#[test]
fn replies_copied_from_one_file_cost_no_copy_and_scattered_ones_do() {
    let (mut ledger, names) = many_files();
    for n in 0..2000 {
        assert!(ledger.admit_key(Path::new("/p/original"), &format!("run_{n}")));
    }
    for n in 0..2000 {
        assert!(!ledger.admit_key(Path::new("/p/resumed"), &format!("run_{n}")));
    }
    assert!(!ledger.union.copied());
    for name in &names {
        assert!(!ledger.admit_key(Path::new("/p/scattered"), name));
    }
    assert!(ledger.union.copied());
    let held = ledger.cursors()[Path::new("/p/scattered")].ids.len();
    assert_eq!(held, names.len());
    ledger.rest();
    assert!(!ledger.union.copied());
}
