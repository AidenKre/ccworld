//! Tests for the unnamed file in a temporary directory: no name, the owner's alone, bytes
//! back from where they were put.

use std::os::unix::fs::MetadataExt;

use super::*;
use crate::testutil::TempDir;

fn names(dir: &Path) -> usize {
    fs::read_dir(dir).unwrap().count()
}

#[test]
fn the_file_has_no_name_and_is_the_owners_alone() {
    let tmp = TempDir::new("ids-unnamed");
    // Left by a process killed before it took the name away.
    fs::write(tmp.path().join(NAME), "left over").unwrap();
    let room = unnamed(tmp.path()).unwrap();
    assert_eq!(names(tmp.path()), 0);
    let meta = room.file.metadata().unwrap();
    assert_eq!(
        (meta.len(), meta.nlink(), meta.mode() & 0o777),
        (0, 0, 0o600)
    );
}

#[test]
fn bytes_come_back_from_where_they_were_put_and_another_room_is_its_own() {
    let tmp = TempDir::new("ids-bytes");
    let room = ids_file(tmp.path()).unwrap();
    room.write_at(b"abcdef", 0).unwrap();
    room.write_at(b"XY", 4).unwrap();
    room.write_at(b"z", 9).unwrap();
    let mut buf = [0; 10];
    room.read_at(&mut buf, 0).unwrap();
    assert_eq!(&buf, b"abcdXY\0\0\0z");
    let mut two = [0; 2];
    room.read_at(&mut two, 4).unwrap();
    assert_eq!(&two, b"XY");
    assert!(room.read_at(&mut two, 9).is_err(), "past the end");

    let other = room.another().unwrap();
    assert!(other.read_at(&mut two, 0).is_err(), "empty");
    other.write_at(b"no", 0).unwrap();
    room.read_at(&mut two, 0).unwrap();
    assert_eq!(&two, b"ab");
    assert_eq!(names(tmp.path()), 0);
}

#[test]
fn where_no_file_can_be_made_there_is_no_room() {
    let tmp = TempDir::new("ids-nowhere");
    assert!(ids_file(&tmp.path().join("missing")).is_err());
    // A directory in the way is not removed.
    fs::create_dir(tmp.path().join(NAME)).unwrap();
    assert!(ids_file(tmp.path()).is_err());
    assert!(tmp.path().join(NAME).is_dir());
}
