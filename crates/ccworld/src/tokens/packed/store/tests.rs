//! Tests for the ids in a scratch: what is read for them, what is given back, and what is
//! left when the scratch fails.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::fake::{self, Faults};
use super::*;
use crate::tokens::packed::{Entries, Packer};
use crate::tokens::{Cursor, IdSet, Position};

/// `files` cursors of `each` ids, no two the same.
fn cursors(files: u64, each: u64) -> BTreeMap<PathBuf, Cursor> {
    let cursor = |f: u64| Cursor {
        at: Position {
            len: f,
            ..Position::default()
        },
        ids: (0..each).map(|n| f * 100_000 + n).collect::<IdSet>(),
        last_counted: None,
    };
    let path = |f| PathBuf::from(format!("/p/{f:02}"));
    (0..files).map(|f| (path(f), cursor(f))).collect()
}

fn filed(map: &BTreeMap<PathBuf, Cursor>) -> Settled {
    fake::fail(Faults::default());
    let mut packer = Packer::filed(fake::scratch());
    packer.extend(map.clone());
    packer.finish()
}

fn sets(settled: &Settled) -> Vec<Vec<u64>> {
    let mut all = Vec::new();
    assert!(!settled.find_set(|set| {
        all.push(set.to_vec());
        false
    }));
    all
}

fn wanted(map: &BTreeMap<PathBuf, Cursor>) -> Vec<Vec<u64>> {
    map.values().map(|c| c.ids.to_vec()).collect()
}

/// Folds in the cursor of `file` with `id` added, and says so in `map`.
fn grow(settled: &mut Settled, map: &mut BTreeMap<PathBuf, Cursor>, file: &str, id: u64) {
    let file = PathBuf::from(file);
    let mut cursor = settled.take(&file).unwrap();
    cursor.ids.insert(id);
    map.insert(file.clone(), cursor.clone());
    settled.fold(&mut BTreeMap::from([(file, cursor)]));
}

#[test]
fn sets_that_lie_together_are_read_together() {
    // 10,000 ids are two stretches and a part.
    let mut map = cursors(10, 1_000);
    let mut settled = filed(&map);
    assert!(settled.is_filed() && settled.ids.is_empty() && settled.ids.capacity() == 0);
    assert_eq!((settled.id_len(), settled.set_ids()), (10_000, 10_000));

    let (before, bytes) = (fake::reads(), fake::bytes_read());
    assert_eq!(sets(&settled), wanted(&map));
    assert_eq!(fake::reads() - before, 3);
    assert_eq!(fake::bytes_read() - bytes, 10_000 * 8);

    let before = fake::reads();
    let live = BTreeMap::new();
    let listed: Vec<Vec<u64>> = Entries::new(&settled, &live)
        .map(|e| e.1.ids.into_owned())
        .collect();
    assert_eq!(listed, wanted(&map));
    assert_eq!(fake::reads() - before, 3);

    // A set that moved to the end costs a read there and one to come back.
    grow(&mut settled, &mut map, "/p/02", 7);
    assert_eq!(settled.spare, 1_000);
    let (before, bytes) = (fake::reads(), fake::bytes_read());
    assert_eq!(sets(&settled), wanted(&map));
    assert_eq!(fake::reads() - before, 4);
    assert_eq!(fake::bytes_read() - bytes, 10_001 * 8);
    assert_eq!(settled.to_map(), map);
    assert_eq!(settled.set_ids(), 10_001);
}

#[test]
fn a_stretch_is_filled_to_its_end_and_an_empty_set_does_not_end_it() {
    let mut map = cursors(8, 1_024);
    map.insert(PathBuf::from("/p/02a"), Cursor::default());
    let settled = filed(&map);
    let before = fake::reads();
    assert_eq!(sets(&settled), wanted(&map));
    assert_eq!(fake::reads() - before, 2);
}

#[test]
fn sets_that_have_moved_cost_no_more_bytes_than_they_hold() {
    let mut map = cursors(40, 300);
    let mut settled = filed(&map);
    for f in (0..40).step_by(5) {
        grow(&mut settled, &mut map, &format!("/p/{f:02}"), 9_999_000 + f);
    }
    let live = 40 * 300 + 8;
    assert!(settled.spare > 0);
    let bytes = fake::bytes_read();
    assert_eq!(sets(&settled), wanted(&map));
    assert_eq!(fake::bytes_read() - bytes, live * 8);

    let (bytes, held) = (fake::bytes_read(), BTreeMap::new());
    fake::largest_read();
    let listed = Entries::new(&settled, &held).map(|e| e.1.ids.into_owned());
    assert_eq!(listed.collect::<Vec<_>>(), wanted(&map));
    assert_eq!(fake::bytes_read() - bytes, live * 8);
    assert!(fake::largest_read() <= STRETCH * 8);
}

#[test]
fn a_set_longer_than_a_stretch_is_read_whole() {
    let map = cursors(2, 5_000);
    let settled = filed(&map);
    assert_eq!(sets(&settled), wanted(&map));
    assert_eq!(settled.to_map(), map);
}

#[test]
fn the_search_ends_at_the_set_it_is_told_to() {
    let settled = filed(&cursors(3, 4));
    let mut seen = 0;
    assert!(settled.find_set(|set| {
        seen += 1;
        set.contains(&100_001)
    }));
    assert_eq!(seen, 2);
}

#[test]
fn what_is_left_behind_is_closed_up_into_new_room() {
    let mut map = cursors(6, 6);
    let mut settled = filed(&map);
    for round in 0..8 {
        grow(
            &mut settled,
            &mut map,
            &format!("/p/0{}", round % 3),
            50 + round,
        );
        assert_eq!(sets(&settled), wanted(&map), "round {round}");
        assert!(settled.is_filed());
        assert!(settled.spare <= settled.id_len() / 4, "round {round}");
        assert_eq!(
            settled.id_len() - settled.spare,
            36 + usize::try_from(round).unwrap() + 1
        );
    }
    assert!(settled.retain(|p| p != Path::new("/p/02")));
    map.remove(Path::new("/p/02"));
    assert!(settled.is_filed());
    assert_eq!((settled.spare, settled.id_len()), (0, settled.set_ids()));
    assert_eq!(settled.to_map(), map);
}

#[test]
fn the_last_set_grows_where_it_is() {
    let mut map = cursors(3, 4);
    let mut settled = filed(&map);
    grow(&mut settled, &mut map, "/p/02", 1);
    grow(&mut settled, &mut map, "/p/02", 2);
    assert_eq!((settled.spare, settled.id_len()), (0, 14));
    assert_eq!(sets(&settled), wanted(&map));
}

#[test]
fn ids_come_back_into_memory_when_the_scratch_cannot_be_written() {
    let mut map = cursors(3, 4);
    let mut settled = filed(&map);
    fake::fail(Faults {
        write: true,
        ..Faults::default()
    });
    grow(&mut settled, &mut map, "/p/00", 9);
    assert!(!settled.is_filed() && !settled.broken());
    assert_eq!(settled.to_map(), map);

    let mut settled = Settled::default();
    settled.push(Path::new("/p/a"), &map[Path::new("/p/00")]);
    settled.file_ids(fake::scratch());
    assert!(!settled.is_filed() && !settled.broken());
    assert_eq!(sets(&settled), [map[Path::new("/p/00")].ids.to_vec()]);
}

#[test]
fn ids_come_back_into_memory_when_there_is_no_new_room() {
    let mut map = cursors(3, 4);
    let mut settled = filed(&map);
    fake::fail(Faults {
        another: true,
        ..Faults::default()
    });
    assert!(settled.retain(|p| p != Path::new("/p/01")));
    map.remove(Path::new("/p/01"));
    assert!(!settled.is_filed() && !settled.broken());
    assert_eq!(settled.to_map(), map);
    assert_eq!(settled.id_len(), 8);
}

#[test]
fn ids_filed_already_stay_in_their_room() {
    let map = cursors(2, 4);
    let mut settled = filed(&map);
    settled.file_ids(fake::scratch());
    assert_eq!(settled.to_map(), map);
}

#[test]
fn a_read_that_fails_breaks_the_store_and_its_copies() {
    let map = cursors(3, 4);
    let settled = filed(&map);
    let copy = settled.clone();
    assert!(!copy.is_filed() && !copy.broken());
    assert_eq!(copy.to_map(), map);
    fake::fail(Faults {
        read: true,
        ..Faults::default()
    });
    assert!(!settled.broken());
    assert!(settled.clone().broken());
    assert!(settled.broken());
}

#[test]
fn a_file_given_twice_leaves_none_of_its_first_ids_behind() {
    let (first, last) = (cursors(1, 4), cursors(2, 2));
    let file = PathBuf::from("/p/01");
    let mut settled = {
        fake::fail(Faults::default());
        let mut packer = Packer::filed(fake::scratch());
        packer.extend([(file.clone(), first[Path::new("/p/00")].clone())]);
        packer.extend(last.clone());
        packer.finish()
    };
    assert!(settled.is_filed());
    assert_eq!(settled.id_len(), 4);
    assert_eq!(sets(&settled), wanted(&last));
    assert_eq!(settled.to_map(), last);
    assert_eq!(settled.take(&file), Some(last[&file].clone()));
}
