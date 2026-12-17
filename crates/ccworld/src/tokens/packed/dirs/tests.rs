//! Tests of the split paths: joined they are as they were, and they order as paths do.

use std::cmp::Ordering;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::{Probe, common, compare, compare_by_components, join, plain_folder, split};

/// [`compare`] against a probe made for the one comparison.
fn fast(folder: &[u8], name: &[u8], file: &Path) -> Ordering {
    compare(folder, name, &Probe::new(file))
}

const PATHS: [&str; 22] = [
    "/a/b/c.jsonl",
    "/a/b/c",
    "/a/b/c/d.jsonl",
    "/a/b/",
    "/a/b//c",
    "/a/b/./c",
    "/a/b/..",
    "/a/b/.",
    "/a",
    "/",
    "c.jsonl",
    "./c.jsonl",
    "",
    "/a/é/ü.jsonl",
    "/a/.h/x",
    "/a/.h/",
    "/a/b/.x",
    "/a/b/./c/d",
    "/a/b/c/./d",
    "/a/b/c//d",
    "/a/bb/c",
    "/a/b/c/d/e",
];

#[test]
fn split_ends_after_the_last_separator() {
    assert_eq!(split(b"/a/b/c"), (&b"/a/b/"[..], &b"c"[..]));
    assert_eq!(split(b"c"), (&b""[..], &b"c"[..]));
    assert_eq!(split(b"/a/"), (&b"/a/"[..], &b""[..]));
    assert_eq!(split(b""), (&b""[..], &b""[..]));
}

#[test]
fn joined_it_is_the_path_byte_for_byte() {
    for text in PATHS {
        let (folder, name) = split(text.as_bytes());
        assert_eq!(join(folder, name).as_os_str().as_bytes(), text.as_bytes());
    }
}

#[test]
fn it_is_copied_only_when_both_parts_are_there() {
    assert!(matches!(join(b"/a/", b""), std::borrow::Cow::Borrowed(_)));
    assert!(matches!(join(b"", b"c"), std::borrow::Cow::Borrowed(_)));
    assert!(matches!(join(b"/a/", b"c"), std::borrow::Cow::Owned(_)));
}

#[test]
fn it_orders_against_every_path_as_the_path_does() {
    for held in PATHS {
        let (folder, name) = split(held.as_bytes());
        for other in PATHS {
            let other = Path::new(OsStr::new(other));
            assert_eq!(
                fast(folder, name, other),
                Path::new(held).cmp(other),
                "{held:?} against {other:?}"
            );
        }
    }
}

const EDGES: [(&str, &str); 14] = [
    ("a/b", "a-b"),
    ("a/b", "a0b"),
    ("a/b", "a.b"),
    ("a", "a/b"),
    ("a/b", "a"),
    ("a/b/", "a/b"),
    ("a//b", "a/b"),
    ("a/./b", "a/b"),
    ("a/b/..", "a/b"),
    ("a/b/.", "a/b"),
    ("/a/b", "a/b"),
    ("a/\u{e9}", "a/e"),
    ("a/b", "a/b/"),
    ("a/bc", "a/b/c"),
];

/// How `held` orders against `other` by every road there is.
fn orders(held: &[u8], other: &[u8]) -> [std::cmp::Ordering; 3] {
    let (folder, name) = split(held);
    let other = Path::new(OsStr::from_bytes(other));
    [
        fast(folder, name, other),
        compare_by_components(folder, name, other),
        Path::new(OsStr::from_bytes(held)).cmp(other),
    ]
}

#[test]
fn the_named_edge_cases_order_as_paths_do() {
    for (held, other) in EDGES {
        for (held, other) in [(held, other), (other, held)] {
            let [fast, before, path] = orders(held.as_bytes(), other.as_bytes());
            assert_eq!((fast, before), (path, path), "{held:?} against {other:?}");
        }
    }
    for (held, other) in [
        (&b"a/\xFF"[..], &b"a/b"[..]),
        (&b"a/b\xFF/c"[..], &b"a/b\xFE/c"[..]),
    ] {
        let [fast, before, path] = orders(held, other);
        assert_eq!((fast, before), (path, path));
    }
}

#[test]
fn a_slash_orders_below_every_other_byte_and_an_ended_path_below_both() {
    for other in ["a-b", "a0b", "a.b", "a b", "a\u{1}b"] {
        assert_eq!(fast(b"a/", b"b", Path::new(other)), Ordering::Less);
        assert_eq!(
            fast(b"", other.as_bytes(), Path::new("a/b")),
            Ordering::Greater
        );
    }
    assert_eq!(fast(b"", b"a", Path::new("a/b")), Ordering::Less);
    assert_eq!(fast(b"a/", b"b", Path::new("a")), Ordering::Greater);
    assert_eq!(fast(b"a/", b"b", Path::new("a/b")), Ordering::Equal);
}

/// Every string of `0..=len` bytes over `alphabet`.
fn strings(alphabet: &[u8], len: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut last = all.clone();
    for _ in 0..len {
        last = last
            .iter()
            .flat_map(|s| {
                alphabet.iter().map(|&b| {
                    let mut longer = s.clone();
                    longer.push(b);
                    longer
                })
            })
            .collect();
        all.extend(last.clone());
    }
    all
}

#[test]
fn every_short_triple_over_the_bytes_that_matter_orders_as_before_and_as_paths_do() {
    let alphabet = b"a-0./";
    let folders: Vec<_> = strings(alphabet, 1)
        .into_iter()
        .map(|mut f| {
            if !f.is_empty() {
                f.push(b'/');
            }
            f
        })
        .collect();
    let (names, files) = (strings(alphabet, 2), strings(alphabet, 5));
    for folder in &folders {
        for name in &names {
            let held = [folder.as_slice(), name].concat();
            for file in &files {
                let other = Path::new(OsStr::from_bytes(file));
                let by_path = join(folder, name).as_ref().cmp(other);
                assert_eq!(
                    fast(folder, name, other),
                    compare_by_components(folder, name, other),
                    "{held:?} against {file:?}"
                );
                if !name.contains(&b'/') && !matches!(name.as_slice(), b"" | b"." | b"..") {
                    assert_eq!(fast(folder, name, other), by_path, "{held:?} {file:?}");
                }
            }
        }
    }
}

/// A deterministic stream of numbers.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(n).unwrap()).unwrap()
    }
}

/// Up to `max` bytes, drawn from the ones that order oddly, after the shared `head`.
fn random_path(rng: &mut Rng, head: &[u8], max: usize) -> Vec<u8> {
    const BYTES: [u8; 8] = [0x01, b' ', b'-', b'.', b'/', b'0', b'a', 0xFF];
    let mut path = head.to_vec();
    for _ in 0..rng.below(max) {
        path.push(BYTES.get(rng.below(BYTES.len())).copied().unwrap());
    }
    path
}

#[test]
fn random_triples_that_share_a_head_order_as_before() {
    let mut rng = Rng(0x2545_F491_4F6C_DD1D);
    for _ in 0..60_000 {
        let shared = random_path(&mut rng, b"", 14);
        let held = random_path(&mut rng, &shared, 24);
        let file = random_path(&mut rng, &shared, 24);
        let (folder, name) = split(&held);
        let other = Path::new(OsStr::from_bytes(&file));
        assert_eq!(
            fast(folder, name, other),
            compare_by_components(folder, name, other),
            "{held:?} against {other:?}"
        );
    }
}

#[test]
fn a_ledger_in_path_order_finds_every_member_and_every_near_miss_where_it_did() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut ledger: Vec<Vec<u8>> = (0..400)
        .map(|_| {
            let mut path = b"/p/".to_vec();
            for _ in 0..=rng.below(3) {
                path.extend(b"-ab0.x"[..=rng.below(5)].iter());
                path.push(b'/');
            }
            path.extend(b"s-0.jsonl"[..=rng.below(8)].iter());
            path
        })
        .collect();
    ledger.sort_by(|a, b| Path::new(OsStr::from_bytes(a)).cmp(Path::new(OsStr::from_bytes(b))));
    ledger.dedup();
    let find = |by: fn(&[u8], &[u8], &Path) -> Ordering, file: &Path| {
        ledger.binary_search_by(|held| {
            let (folder, name) = split(held);
            by(folder, name, file)
        })
    };
    for held in &ledger {
        let mut near = held.clone();
        near.push(b'x');
        let mut under = held.clone();
        under.pop();
        for file in [held, &near, &under] {
            let file = Path::new(OsStr::from_bytes(file));
            assert_eq!(find(fast, file), find(compare_by_components, file));
        }
        assert!(find(fast, Path::new(OsStr::from_bytes(held))).is_ok());
    }
}

#[test]
fn the_bytes_two_paths_share_are_counted_across_the_chunks_and_the_tail() {
    let long = b"/srv/data/projects/-a-b/0123456789";
    for at in 0..long.len() {
        let mut other = long.to_vec();
        if let Some(byte) = other.get_mut(at) {
            *byte = b'#';
        }
        assert_eq!(common(long, &other), at, "{at}");
        assert_eq!(common(&other, long), at, "{at}");
        assert_eq!(common(long, long.get(..at).unwrap()), at);
    }
    assert_eq!(common(long, long), long.len());
    assert_eq!(common(b"", b"abc"), 0);
    assert_eq!(common(b"abcdefgh", b"abcdefgh"), 8);
    assert_eq!(common(b"abcdefghi", b"abcdefgh"), 8);
}

#[test]
fn a_probe_is_plain_only_after_its_last_doubled_slash_or_hidden_component() {
    let from = |path: &str| Probe::new(Path::new(path)).plain_from;
    assert_eq!(from("/a/b/c"), 0);
    assert_eq!(from("a/b"), 0);
    assert_eq!(from("/a/.b/c"), 3);
    assert_eq!(from("/a//b/c"), 3);
    assert_eq!(from("/a/.b/./c"), 6);
    assert_eq!(from("/a/b/.."), 5);
    assert_eq!(from("/a/b/"), usize::MAX);
    assert_eq!(from("."), 0);
}

#[test]
fn a_folder_is_plain_when_it_is_whole_components_with_slashes_between_and_none_hidden() {
    for plain in ["", "a/", "a/b/", "-Users-x/", "é/b/"] {
        assert!(plain_folder(plain.as_bytes()), "{plain:?}");
    }
    for odd in [
        "/", "/a/", "a", "a/b", "a//", "a//b/", ".a/", "a/.b/", "a/./", "./", "a/../",
    ] {
        assert!(!plain_folder(odd.as_bytes()), "{odd:?}");
    }
}
