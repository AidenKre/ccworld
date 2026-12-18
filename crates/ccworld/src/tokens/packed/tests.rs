//! Tests for the settled cursors against a map of them: the order of paths, what a file edited
//! by hand may give, and what is left when records go.

use super::*;
use crate::tokens::{Position, id_hash};

fn cursor(session: &str, names: &[&str]) -> Cursor {
    Cursor {
        at: Position {
            ino: 7,
            len: 90,
            mtime_ms: 1_100,
            offset: 80,
            stream: StreamState {
                first_seen_main: true,
                first_seen_sidechain: false,
            },
            started: [Starter::User, Starter::Other],
            session: session.to_string(),
        },
        ids: names.iter().map(|n| id_hash(n)).collect(),
        last_counted: None,
    }
}

/// In the order of a path's parts, which is not that of its bytes: `a/b` is before `a.b` by
/// parts, after it by bytes.
fn paths() -> [&'static str; 5] {
    ["/p/a/b", "/p/a/c", "/p/a.b", "/p/b", "/p/é"]
}

fn map() -> BTreeMap<PathBuf, Cursor> {
    let names = [
        &[][..],
        &["m3"],
        &["m1", "m2"],
        &["m1", "m4", "m5"],
        &["m6"],
    ];
    let sessions = ["s1", "s1", "s2", "", "s1"];
    paths()
        .iter()
        .zip(names)
        .zip(sessions)
        .map(|((p, n), s)| (PathBuf::from(p), cursor(s, n)))
        .collect()
}

fn packed(map: &BTreeMap<PathBuf, Cursor>) -> Settled {
    let mut packer = Packer::default();
    packer.extend(map.clone());
    packer.finish()
}

#[test]
fn settled_cursors_come_back_as_they_went_in_in_the_order_of_their_paths() {
    let want = map();
    let settled = packed(&want);
    assert_eq!(settled.to_map(), want);
    let live = BTreeMap::new();
    let listed: Vec<PathBuf> = Entries::new(&settled, &live)
        .map(|e| e.0.into_owned())
        .collect();
    assert_eq!(listed, want.keys().cloned().collect::<Vec<_>>());
    assert!(listed[1] < listed[2] && listed[1].to_str() > listed[2].to_str());
    assert_eq!(settled.paths().count(), 5);
    assert_eq!(
        settled.sets().map(<[u64]>::len).collect::<Vec<_>>(),
        [0, 1, 2, 3, 1]
    );
    for (file, c) in &want {
        assert_eq!(settled.stamp(file), Some([7, 90, 1_100]), "{file:?}");
        assert!(settled.find(file).is_ok());
        assert_eq!(
            c.ids.len(),
            settled
                .view(&settled.records[settled.find(file).unwrap()])
                .ids
                .len()
        );
    }
    assert_eq!(settled.stamp(Path::new("/p/zz")), None);
    assert_eq!(settled.last_path().as_deref(), Some(Path::new("/p/é")));
}

#[test]
fn a_session_name_said_by_the_record_before_is_held_once() {
    let settled = packed(&map());
    // Two folders, said once each however many files are in them.
    let folders = "/p/a/".len() + "/p/".len();
    let files: usize = ["b", "c", "a.b", "b", "é"].iter().map(|n| n.len()).sum();
    // s1 twice in a row, s2, none, s1: three names of two bytes, not four.
    assert_eq!(settled.text.len(), folders + files + 3 * 2);
}

#[test]
fn a_packer_keeps_the_last_of_a_path_and_takes_them_in_any_order() {
    let (a, b, c) = (
        cursor("a", &["m1"]),
        cursor("b", &["m2"]),
        cursor("c", &["m3"]),
    );
    let order = |entries: [(&str, &Cursor); 4]| {
        let mut packer = Packer::default();
        packer.extend(entries.map(|(p, c)| (PathBuf::from(p), c.clone())));
        packer.finish().to_map()
    };
    let want = BTreeMap::from([
        (PathBuf::from("/p/a"), c.clone()),
        (PathBuf::from("/p/b"), b.clone()),
    ]);
    assert_eq!(
        order([("/p/b", &b), ("/p/a", &a), ("/p/a", &c), ("/p/b", &b)]),
        want
    );
    // Ordered at first, then not.
    assert_eq!(
        order([("/p/a", &a), ("/p/b", &b), ("/p/a", &c), ("/p/b", &b)]),
        want
    );
}

#[test]
fn a_cursor_taken_is_thawed_until_the_live_ones_are_folded_in() {
    let want = map();
    let mut settled = packed(&want);
    let file = Path::new("/p/a/c");
    let mut taken = settled.take(file).unwrap();
    assert_eq!(taken, want[file]);
    assert_eq!((settled.take(file), settled.stamp(file)), (None, None));
    assert!(settled.take(Path::new("/p/nothing")).is_none());
    let live_len = Entries::new(&settled, &BTreeMap::new()).count();
    assert_eq!(live_len, 4);

    taken.ids.insert(id_hash("m9"));
    taken.at.session = "another".to_string();
    taken.at.len = 99;
    taken.last_counted = Some(5);
    let mut live = BTreeMap::from([
        (PathBuf::from(file), taken.clone()),
        (PathBuf::from("/p/a/aa"), cursor("new", &["m7"])),
        (PathBuf::from("/zzz"), cursor("last", &[])),
    ]);
    settled.fold(&mut live);
    assert!(live.is_empty());
    let mut want = want;
    want.insert(PathBuf::from(file), taken);
    want.insert(PathBuf::from("/p/a/aa"), cursor("new", &["m7"]));
    want.insert(PathBuf::from("/zzz"), cursor("last", &[]));
    assert_eq!(settled.to_map(), want);
    assert_eq!(settled.stamp(file), Some([7, 99, 1_100]));
}

#[test]
fn ids_moved_to_the_end_are_closed_up_when_a_quarter_is_left_behind() {
    let names: Vec<String> = (0..40).map(|n| format!("m{n}")).collect();
    let mut want: BTreeMap<PathBuf, Cursor> = (0..6)
        .map(|f| {
            let own: Vec<&str> = names[f * 6..f * 6 + 6].iter().map(String::as_str).collect();
            (PathBuf::from(format!("/p/{f}")), cursor("s", &own))
        })
        .collect();
    let mut settled = packed(&want);
    let total = |m: &BTreeMap<PathBuf, Cursor>| m.values().map(|c| c.ids.len()).sum::<usize>();
    for round in 0..8 {
        let file = PathBuf::from(format!("/p/{}", round % 3));
        let mut c = settled.take(&file).unwrap();
        c.ids.insert(id_hash(&format!("extra{round}")));
        want.insert(file.clone(), c.clone());
        settled.fold(&mut BTreeMap::from([(file, c)]));
        assert_eq!(settled.to_map(), want, "round {round}");
        assert!(settled.spare <= settled.ids.len() / 4, "round {round}");
        assert_eq!(
            settled.ids.len() - settled.spare,
            total(&want),
            "round {round}"
        );
    }
}

#[test]
fn records_that_are_dropped_take_their_names_and_ids_with_them() {
    let mut want = map();
    let mut settled = packed(&want);
    let (names_before, ids_before) = (settled.text.len(), settled.ids.len());
    assert!(!settled.retain(|_| true));
    assert_eq!(
        (settled.text.len(), settled.ids.len()),
        (names_before, ids_before)
    );

    assert!(settled.retain(|p| p != Path::new("/p/a.b") && p != Path::new("/p/b")));
    want.remove(Path::new("/p/a.b"));
    want.remove(Path::new("/p/b"));
    assert_eq!(settled.to_map(), want);
    assert_eq!(settled.ids.len(), 2);
    // Two folders, three file names and the one session name left, held once for the three
    // records that say it.
    let files: usize = ["b", "c", "é"].iter().map(|n| n.len()).sum();
    assert_eq!(settled.text.len(), "/p/a/".len() + "/p/".len() + files + 2);
    assert_eq!(settled.spare, 0);
}

#[test]
fn a_cursor_that_is_not_given_can_be_made_a_cursor_again() {
    let mut c = cursor("s", &["m1", "m2"]);
    c.last_counted = Some(id_hash("m2"));
    assert_eq!(CursorRef::from(&c).to_cursor(), c);
}

#[test]
fn the_blocks_keep_their_place_while_the_room_lasts() {
    let mut want = map();
    let mut settled = packed(&want);
    let place = |s: &Settled| (s.records.as_ptr(), s.text.as_ptr(), s.ids.as_ptr());
    let at = place(&settled);

    // New files before, among and after the held ones.
    let new = ["/p/0", "/p/a/bb", "/p/a/bc", "/zzz"];
    let mut live: BTreeMap<PathBuf, Cursor> = new
        .iter()
        .map(|p| (PathBuf::from(p), cursor("n", &["x1", "x2"])))
        .collect();
    want.extend(live.clone());
    settled.fold(&mut live);
    assert_eq!(settled.to_map(), want);
    assert_eq!(place(&settled), at);

    // Ids that grow until what they leave behind is closed up.
    let mut closed = false;
    for round in 0..40 {
        let file = PathBuf::from(new[round % 3]);
        let mut c = settled.take(&file).unwrap();
        c.ids.insert(id_hash(&format!("more{round}")));
        want.insert(file.clone(), c.clone());
        let before = settled.spare;
        settled.fold(&mut BTreeMap::from([(file, c)]));
        closed |= settled.spare < before;
    }
    assert!(closed);
    assert_eq!(settled.to_map(), want);
    assert_eq!(place(&settled), at);

    // A file that is gone.
    assert!(settled.retain(|p| p != Path::new("/p/a/bb") && p != Path::new("/p/b")));
    want.remove(Path::new("/p/a/bb"));
    want.remove(Path::new("/p/b"));
    assert_eq!(settled.to_map(), want);
    assert_eq!(place(&settled), at);
}

#[test]
fn files_of_folders_that_alternate_say_each_folder_once() {
    // A session's subagents' folder comes before the session's own file, so folders alternate.
    let c = cursor("s", &[]);
    let paths = [
        "/p/x/s1/subagents/a1.jsonl",
        "/p/x/s1/subagents/a2.jsonl",
        "/p/x/s1.jsonl",
        "/p/x/s2/subagents/a1.jsonl",
        "/p/x/s2.jsonl",
    ];
    let want: BTreeMap<PathBuf, Cursor> = paths
        .iter()
        .map(|p| (PathBuf::from(p), c.clone()))
        .collect();
    let settled = packed(&want);
    assert_eq!(settled.to_map(), want);
    let folders = ["/p/x/s1/subagents/", "/p/x/", "/p/x/s2/subagents/"];
    let names = ["a1.jsonl", "a2.jsonl", "s1.jsonl", "a1.jsonl", "s2.jsonl"];
    let held: usize = folders.iter().chain(&names).map(|t| t.len()).sum();
    assert_eq!(settled.text.len(), held + 1);
}

#[test]
fn a_file_is_found_where_a_search_of_the_paths_finds_it_whatever_the_order_of_the_lookups() {
    let mut map = BTreeMap::new();
    for session in ["a", "a.jsonl", "a-b", "ab", "b"] {
        for agent in 0..4 {
            let path = format!("/p/{session}/subagents/agent-{agent}.jsonl");
            map.insert(PathBuf::from(path), cursor("s", &[]));
        }
        map.insert(
            PathBuf::from(format!("/p/{session}.jsonl")),
            cursor("s", &[]),
        );
    }
    let settled = packed(&map);
    let keys: Vec<&PathBuf> = map.keys().collect();
    // Present ones, and ones that go between and beyond them.
    let mut probes: Vec<PathBuf> = map.keys().cloned().collect();
    for key in &keys {
        probes.push(PathBuf::from(format!("{}.x", key.display())));
    }
    probes.push(PathBuf::from("/"));
    probes.push(PathBuf::from("/zz"));
    let mut orders = vec![probes.clone(), probes.iter().rev().cloned().collect()];
    orders.push(
        (0..probes.len())
            .map(|i| probes[(i * 29) % probes.len()].clone())
            .collect(),
    );
    for order in orders {
        for probe in order.iter().chain(&order) {
            let expect = keys.binary_search_by(|k| (*k).as_path().cmp(probe));
            assert_eq!(settled.find(probe), expect, "{probe:?}");
        }
    }
    assert_eq!(settled.stamp(Path::new("/p/a.jsonl")), Some([7, 90, 1_100]));
    assert_eq!(settled.stamp(Path::new("/p/a.jsonl.x")), None);
}
