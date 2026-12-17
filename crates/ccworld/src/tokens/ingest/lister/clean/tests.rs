//! Tests that a path read from its bytes means what the walk by components says it means, for
//! named paths and for many made up ones, odd ones included.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;

use super::*;
use crate::claude::transcript::tree::Seen;
use crate::tokens::ingest::FileMeta;
use crate::tokens::ingest::file_meta::Folders;
use crate::tokens::ingest::lister::{meta, meta_by_components};

fn path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes.to_vec()))
}

fn seen(bytes: &[u8]) -> Seen {
    Seen {
        path: path(bytes),
        at_ms: 11,
        len: 22,
        born_ms: 33,
    }
}

#[test]
fn a_session_file_is_cut_into_its_folder_and_name() {
    let parts = split(Path::new("/p"), Path::new("/p/proj/s1.jsonl")).unwrap();
    assert_eq!(
        parts,
        Parts {
            dir: b"/p/proj",
            second: b"s1.jsonl",
            name: b"s1.jsonl",
            deeper: false,
        }
    );
}

#[test]
fn a_file_below_a_sessions_folder_names_the_session() {
    let parts = split(
        Path::new("/p"),
        Path::new("/p/proj/s1/subagents/w/agent-a.jsonl"),
    )
    .unwrap();
    assert_eq!(parts.dir, b"/p/proj/s1/subagents/w");
    assert_eq!(parts.second, b"s1");
    assert_eq!(parts.name, b"agent-a.jsonl");
    assert!(parts.deeper);
}

#[test]
fn a_relative_projects_folder_and_one_with_dots_in_its_names_are_cut_the_same() {
    let parts = split(Path::new("p"), Path::new("p/proj/s.jsonl")).unwrap();
    assert_eq!(parts.dir, b"p/proj");
    let parts = split(Path::new("/.a/b.c"), Path::new("/.a/b.c/.h/s.jsonl")).unwrap();
    assert_eq!(parts.dir, b"/.a/b.c/.h");
    assert_eq!(parts.name, b"s.jsonl");
}

#[test]
fn a_path_that_is_not_plain_bytes_between_single_slashes_is_not_cut() {
    let projects = Path::new("/p");
    for odd in [
        "/p/proj//s.jsonl",
        "//p/proj/s.jsonl",
        "/p//proj/s.jsonl",
        "/p/proj/s.jsonl/",
        "/p/./proj/s.jsonl",
        "/p/proj/./s.jsonl",
        "/p/proj/../s.jsonl",
        "/p/../s.jsonl",
        "/p/proj/s/subagents/.",
        "/pp/proj/s.jsonl",
        "/q/proj/s.jsonl",
        "/p",
        "/p/",
        "/p/proj",
        "/p/proj/",
    ] {
        assert_eq!(split(projects, Path::new(odd)), None, "{odd}");
    }
}

#[test]
fn a_projects_folder_that_is_empty_or_ends_in_a_slash_cuts_nothing() {
    assert_eq!(split(Path::new(""), Path::new("/proj/s.jsonl")), None);
    assert_eq!(split(Path::new("/p/"), Path::new("/p/proj/s.jsonl")), None);
    assert_eq!(split(Path::new("/"), Path::new("//proj/s.jsonl")), None);
}

#[test]
fn the_parts_of_a_path_that_is_not_utf8_are_still_cut() {
    let file = path(b"/p/pr\xFFoj/s.jsonl");
    let parts = split(Path::new("/p"), &file).unwrap();
    assert_eq!(parts.dir, b"/p/pr\xFFoj");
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

const PIECES: [&[u8]; 14] = [
    b"proj",
    b"-p-q",
    b"s1.jsonl",
    b"s2.jsonl",
    b"s1",
    b"subagents",
    b"agent-a.jsonl",
    b".h",
    b".",
    b"..",
    b"",
    b"x.txt",
    b"\xFFx",
    b"\xC3\xA9.jsonl",
];

const ROOTS: [&[u8]; 8] = [
    b"/p", b"/p/", b"/p/q", b"p", b"/p/./q", b"/", b"", b"/p\xFF",
];

/// A path made from a root and up to six pieces, which are odd about one time in four.
fn made(rng: &mut Rng, root: &[u8]) -> Vec<u8> {
    let mut bytes = root.to_vec();
    for _ in 0..=rng.below(6) {
        if rng.below(5) != 0 || !bytes.ends_with(b"/") {
            bytes.push(b'/');
        }
        let piece = loop {
            let piece = PIECES.get(rng.below(PIECES.len())).copied().unwrap();
            if rng.below(4) == 0 || !matches!(piece, b"" | b"." | b"..") {
                break piece;
            }
        };
        bytes.extend_from_slice(piece);
    }
    if rng.below(12) == 0 {
        bytes.push(b'/');
    }
    bytes
}

/// For each file, the index of the first file before it (or itself) that has the same folder
/// allocation.
fn sharing(files: &[Option<FileMeta>]) -> Vec<Option<usize>> {
    files
        .iter()
        .enumerate()
        .map(|(i, file)| {
            let (folder, _) = file.as_ref()?.parts();
            files.iter().take(i + 1).position(|other| {
                other
                    .as_ref()
                    .is_some_and(|o| std::ptr::eq(o.parts().0, folder))
            })
        })
        .collect()
}

#[test]
fn every_made_up_path_is_the_file_the_walk_by_components_says() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let (mut cut, mut files) = (0, 0);
    for _ in 0..400 {
        let root = ROOTS.get(rng.below(ROOTS.len())).copied().unwrap();
        let bytes: Vec<Vec<u8>> = (0..24).map(|_| made(&mut rng, root)).collect();
        let (mut new, mut old) = (Folders::default(), Folders::default());
        let mut now = Vec::new();
        let mut before = Vec::new();
        for bytes in &bytes {
            let seen = seen(bytes);
            cut += usize::from(split(&path(root), &seen.path).is_some());
            now.push(meta(&path(root), &seen, &mut new));
            before.push(meta_by_components(&path(root), &seen, &mut old));
        }
        files += now.iter().flatten().count();
        assert_eq!(now, before, "{root:?} {bytes:?}");
        assert_eq!(sharing(&now), sharing(&before), "{root:?}");
    }
    assert!(cut > 300 && files > 300, "{cut} cut, {files} files");
}

#[test]
fn a_run_of_one_folders_files_shares_its_folder_and_a_change_of_folder_does_not() {
    let root = path(b"/p");
    let mut folders = Folders::default();
    let a = meta(&root, &seen(b"/p/proj/s1.jsonl"), &mut folders).unwrap();
    let b = meta(&root, &seen(b"/p/proj/s2.jsonl"), &mut folders).unwrap();
    let c = meta(&root, &seen(b"/p/other/s3.jsonl"), &mut folders).unwrap();
    assert!(std::ptr::eq(a.parts().0, b.parts().0));
    assert!(!std::ptr::eq(a.parts().0, c.parts().0));
    assert_eq!(a.session(), "s1");
    assert!(!a.subagent);
    assert_eq!((a.mtime_ms, a.len, a.born_ms), (11, 22, 33));
    let agent = meta(
        &root,
        &seen(b"/p/proj/s1/subagents/agent-a.jsonl"),
        &mut folders,
    )
    .unwrap();
    assert!(agent.subagent);
    assert_eq!(agent.session(), "s1");
    assert_eq!(agent.parts().0, Path::new("/p/proj/s1/subagents"));
}
