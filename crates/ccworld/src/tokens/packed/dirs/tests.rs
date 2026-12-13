//! Tests of the split paths: joined they are as they were, and they order as paths do.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::{compare, join, split};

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
                compare(folder, name, other),
                Path::new(held).cmp(other),
                "{held:?} against {other:?}"
            );
        }
    }
}
