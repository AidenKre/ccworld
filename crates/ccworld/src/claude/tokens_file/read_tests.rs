//! Tests for how `load` and `read_saved` take the file: its size, its bytes and the reading
//! of it, in temporary directories.

use super::*;
use crate::testutil::TempDir;
use std::io::Write;
use std::os::unix::fs::symlink;

fn locked(tmp: &TempDir) -> (PathBuf, Lock) {
    let d = dir(tmp.path());
    let uid = fs::metadata(tmp.path()).unwrap().uid();
    let held = lock(&d, uid, 0).unwrap().unwrap();
    (d, held)
}

/// A file of exactly `len` bytes whose text is a valid empty history and then white space.
fn padded(path: &Path, len: u64) {
    let text =
        format!(r#"{{"version":{VERSION},"backfill_done":true,"sessions":{{}},"files":{{}}}}"#);
    let mut file = fs::File::create(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
    let mut left = len - text.len() as u64;
    let block = vec![b' '; 1 << 20];
    while left > 0 {
        let n = left.min(block.len() as u64) as usize;
        file.write_all(&block[..n]).unwrap();
        left -= n as u64;
    }
}

#[test]
fn a_file_of_the_cap_is_read_and_one_byte_more_is_set_aside() {
    let tmp = TempDir::new("tokens-cap");
    let (d, held) = locked(&tmp);
    padded(&d.join(FILE), MAX_FILE);
    assert!(matches!(load(&held, &d, 1).unwrap(), Loaded::Ok(..)));
    padded(&d.join(FILE), MAX_FILE + 1);
    assert!(matches!(load(&held, &d, 2).unwrap(), Loaded::SetAside(_)));
}

#[test]
fn a_file_that_is_not_utf8_is_set_aside_and_a_saved_one_is_not_read() {
    let good = r#"{"version":1,"backfill_done":true,"sessions":{},"files":{},"x":"é"}"#.as_bytes();
    let cut = good.len() - 5;
    let cases: [Vec<u8>; 3] = [
        [&good[..cut], b"\xff", &good[cut..]].concat(),
        [&good[..], b" \xc3"].concat(),
        good.iter().copied().filter(|&b| b != 0xA9).collect(),
    ];
    let tmp = TempDir::new("tokens-bytes");
    let (d, held) = locked(&tmp);
    fs::write(d.join(FILE), good).unwrap();
    assert!(read_saved(&d).is_some());
    for (n, bytes) in cases.iter().enumerate() {
        fs::write(d.join(FILE), bytes).unwrap();
        assert!(read_saved(&d).is_none(), "case {n}");
        assert!(d.join(FILE).exists(), "case {n}");
        let ms = 10 + n as u64;
        assert!(
            matches!(load(&held, &d, ms).unwrap(), Loaded::SetAside(_)),
            "case {n}"
        );
    }
}

#[test]
fn a_file_that_cannot_be_opened_is_an_error_and_is_left_where_it_is() {
    let tmp = TempDir::new("tokens-loop");
    let (d, held) = locked(&tmp);
    symlink(d.join(FILE), d.join(FILE)).unwrap();
    assert!(load(&held, &d, 1).is_err());
    assert!(read_saved(&d).is_none());
    assert!(fs::symlink_metadata(d.join(FILE)).is_ok());
}
