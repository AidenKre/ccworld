use super::*;
use crate::testutil::TempDir;
use std::cell::Cell;
use std::io::Write;
use std::path::{Path, PathBuf};

fn append(path: &Path, bytes: &[u8]) {
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(bytes).unwrap();
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| (*x).to_string()).collect()
}

#[test]
fn partial_lines_wait_for_their_newline() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&[]));
    assert!(!t.exists());
    append(&p, b"a\nb");
    assert!(t.exists());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a"]));
    assert_eq!(t.offset(), 3);
    append(&p, b"c\n");
    assert_eq!(t.read_lines(1000).unwrap(), s(&["bc"]));
    assert_eq!(t.read_lines(1000).unwrap(), s(&[]));
}

#[test]
fn truncation_and_replacement_restart_at_zero() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"one\ntwo\nthree\n");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap().len(), 3);
    fs::write(&p, b"x\n").unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&["x"]));
    let other = d.write("other", "n1\nn2\nn3\n");
    fs::rename(&other, &p).unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&["n1", "n2", "n3"]));
}

#[test]
fn rotation_drains_the_old_file_first() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    let old = d.path().join("f.1");
    append(&p, b"a\n");
    let mut t = Tail::new(p.clone()).rotated_to(old.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a"]));
    append(&p, b"b\nc\n");
    fs::rename(&p, &old).unwrap();
    append(&p, b"d\ne\n");
    assert_eq!(t.read_lines(1000).unwrap(), s(&["b", "c", "d", "e"]));
    assert_eq!(t.read_lines(1000).unwrap(), s(&[]));
}

#[test]
fn rotation_drain_respects_the_byte_budget() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    let old = d.path().join("f.1");
    append(&p, b"a\n");
    let mut t = Tail::new(p.clone()).rotated_to(old.clone());
    t.read_lines(1000).unwrap();
    append(&p, b"bb\ncc\n");
    fs::rename(&p, &old).unwrap();
    append(&p, b"d\n");
    assert_eq!(t.read_lines(3).unwrap(), s(&["bb"]));
    assert_eq!(t.read_lines(3).unwrap(), s(&["cc"]));
    assert_eq!(t.read_lines(3).unwrap(), s(&["d"]));
    assert_eq!(t.read_lines(3).unwrap(), s(&[]));
}

#[test]
fn rotation_without_the_old_file_starts_the_new_one() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"a\n");
    let mut t = Tail::new(p.clone()).rotated_to(d.path().join("gone"));
    t.read_lines(1000).unwrap();
    fs::remove_file(&p).unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&[]));
    append(&p, b"z\n");
    assert_eq!(t.read_lines(1000).unwrap(), s(&["z"]));
}

#[test]
fn a_byte_budget_loses_and_repeats_nothing() {
    let d = TempDir::new("jl");
    let p = d.write("f", "aaaa\nbb\n");
    let mut t = Tail::new(p);
    let mut all = Vec::new();
    for _ in 0..6 {
        all.extend(t.read_lines(4).unwrap());
    }
    assert_eq!(all, s(&["aaaa", "bb"]));
}

#[test]
fn from_end_starts_on_a_whole_line() {
    let d = TempDir::new("jl");
    let p = d.write("f", "line1\nline2\nline3\n");
    let read = |w| Tail::from_end(p.clone(), w).read_lines(1000).unwrap();
    assert_eq!(read(6), s(&["line3"]));
    assert_eq!(read(8), s(&["line3"]));
    assert_eq!(read(100), s(&["line1", "line2", "line3"]));
    assert_eq!(read(18), s(&["line1", "line2", "line3"]));
}

#[test]
fn endless_line_is_dropped_and_buffer_stays_bounded() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    let chunk = vec![b'x'; 1024 * 1024];
    let mut t = Tail::new(p.clone());
    for _ in 0..10 {
        append(&p, &chunk);
        assert_eq!(t.read_lines(1024 * 1024).unwrap(), s(&[]));
        assert!(t.partial.len() <= MAX_LINE + 1024 * 1024);
    }
    append(&p, b"x\n");
    assert_eq!(t.read_lines(1024 * 1024).unwrap(), s(&[]));
    append(&p, b"y\n");
    assert_eq!(t.read_lines(1024 * 1024).unwrap(), s(&["y"]));
}

#[test]
fn line_limit_is_exact() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    let mut exact = vec![b'a'; MAX_LINE];
    exact.push(b'\n');
    let mut over = vec![b'b'; MAX_LINE + 1];
    over.push(b'\n');
    append(&p, &exact);
    append(&p, &over);
    append(&p, b"c\n");
    let lines = Tail::new(p).read_lines(u64::MAX).unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].len(), MAX_LINE);
    assert_eq!(lines[1], "c");
}

#[test]
fn crlf_and_invalid_utf8_are_cleaned() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"a\r\nb\xff\n\r\n");
    assert_eq!(
        Tail::new(p).read_lines(100).unwrap(),
        s(&["a", "b\u{fffd}", ""])
    );
}

#[test]
fn a_directory_gives_no_lines() {
    let d = TempDir::new("jl");
    let mut t = Tail::new(d.path().to_path_buf());
    assert_eq!(t.read_lines(100).unwrap(), s(&[]));
    assert!(!t.exists());
}

#[test]
fn a_file_that_vanished_and_came_back_is_read_from_the_start() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"a\nb\n");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a", "b"]));
    fs::remove_file(&p).unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&[]));
    // Longer than the old offset, so only the gone flag can tell it is new, whatever the inode.
    append(&p, b"c\nd\ne\n");
    assert_eq!(t.read_lines(1000).unwrap(), s(&["c", "d", "e"]));
}

#[test]
fn a_fifo_is_never_opened() {
    let d = TempDir::new("jl");
    let p = d.path().join("fifo");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&p)
            .status()
            .unwrap()
            .success()
    );
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut t = Tail::new(p);
        tx.send(t.read_lines(100).unwrap()).unwrap();
    });
    let got = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    assert_eq!(got, s(&[]));
}

#[test]
fn a_device_gives_no_lines() {
    let mut t = Tail::new(PathBuf::from("/dev/zero"));
    assert_eq!(t.read_lines(100).unwrap(), s(&[]));
}

/// Sets the permission bits of `p` to `mode`.
fn chmod(p: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_file_that_did_not_grow_is_not_opened_again() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"a\n");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a"]));
    // Unreadable, the file can still be looked at, but opening it fails.
    chmod(&p, 0o000);
    let unchanged = t.read_lines(1000);
    chmod(&p, 0o600);
    assert_eq!(unchanged.unwrap(), s(&[]));
    append(&p, b"b\n");
    assert_eq!(t.read_lines(1000).unwrap(), s(&["b"]));
}

#[test]
fn a_file_that_grew_is_opened_and_read() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"a\n");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a"]));
    append(&p, b"b\n");
    chmod(&p, 0o000);
    let grown = t.read_lines(1000);
    chmod(&p, 0o600);
    assert!(grown.is_err());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["b"]));
}

#[test]
fn a_file_replaced_by_one_of_the_same_length_is_read_from_its_start() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"a\n");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a"]));
    let other = d.write("other", "z\n");
    fs::rename(&other, &p).unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&["z"]));
}

#[test]
fn a_file_that_vanished_and_came_back_at_the_same_length_is_read_again() {
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(&p, b"a\n");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a"]));
    fs::remove_file(&p).unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&[]));
    append(&p, b"y\n");
    assert_eq!(t.read_lines(1000).unwrap(), s(&["y"]));
}

fn ino_of(p: &Path) -> u64 {
    fs::metadata(p).unwrap().ino()
}

#[test]
fn a_resumed_tail_goes_on_from_the_saved_offset_of_the_same_file() {
    let d = TempDir::new("jl");
    let p = d.write("f", "a\nb\n");
    let mut t = Tail::resume(p.clone(), ino_of(&p), 2);
    assert_eq!((t.ino(), t.offset(), t.committed_offset()), (None, 2, 2));
    assert_eq!(t.read_lines(1000).unwrap(), s(&["b"]));
    assert_eq!((t.ino(), t.committed_offset()), (Some(ino_of(&p)), 4));

    let mut at_end = Tail::resume(p.clone(), ino_of(&p), 4);
    assert_eq!(at_end.read_lines(1000).unwrap(), s(&[]));
    assert_eq!(at_end.committed_offset(), 4);
    append(&p, b"c\n");
    assert_eq!(at_end.read_lines(1000).unwrap(), s(&["c"]));
}

#[test]
fn a_resumed_tail_starts_over_when_the_file_is_another_or_shorter() {
    let d = TempDir::new("jl");
    let p = d.write("f", "a\nb\n");
    let all = s(&["a", "b"]);
    for (ino, offset) in [(ino_of(&p) + 1, 2), (ino_of(&p), 5), (ino_of(&p), 0)] {
        let mut t = Tail::resume(p.clone(), ino, offset);
        assert_eq!(t.read_lines(1000).unwrap(), all, "{offset}");
        assert_eq!(t.committed_offset(), 4, "{offset}");
    }
}

#[test]
fn a_resumed_tail_waits_for_a_file_that_is_away() {
    let d = TempDir::new("jl");
    let p = d.write("f", "a\nb\n");
    let ino = ino_of(&p);
    let away = d.path().join("away");
    fs::rename(&p, &away).unwrap();
    let mut t = Tail::resume(p.clone(), ino, 2);
    assert_eq!(t.read_lines(1000).unwrap(), s(&[]));
    fs::rename(&away, &p).unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&["b"]));
}

#[test]
fn the_offset_to_save_leaves_out_an_unfinished_line() {
    let d = TempDir::new("jl");
    let p = d.write("f", "a\nbc");
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(1000).unwrap(), s(&["a"]));
    assert_eq!((t.offset(), t.committed_offset()), (4, 2));
    append(&p, b"d\n");
    let mut again = Tail::resume(p.clone(), ino_of(&p), t.committed_offset());
    assert_eq!(again.read_lines(1000).unwrap(), s(&["bcd"]));
}

#[test]
fn a_resume_inside_a_line_drops_the_rest_of_it() {
    let d = TempDir::new("jl");
    let p = d.write("f", "abc\nd\n");
    let mut t = Tail::resume(p.clone(), ino_of(&p), 2);
    assert_eq!(t.read_lines(1000).unwrap(), s(&["d"]));
}

#[test]
fn the_offset_to_save_moves_past_a_line_too_long_to_keep() {
    let d = TempDir::new("jl");
    let long = vec![b'x'; MAX_LINE + 10];
    let p = d.path().join("f");
    append(&p, &long);
    let mut t = Tail::new(p.clone());
    assert_eq!(t.read_lines(u64::MAX).unwrap(), s(&[]));
    assert_eq!(t.committed_offset(), long.len() as u64);
    append(&p, b"xx\ny\n");
    let mut again = Tail::resume(p.clone(), ino_of(&p), t.committed_offset());
    assert_eq!(again.read_lines(u64::MAX).unwrap(), s(&["y"]));
}

#[test]
fn lines_read_counts_lines_handed_out_and_starts_again_with_a_new_file() {
    let d = TempDir::new("jl-lines");
    let p = d.path().join("f");
    let mut t = Tail::new(p.clone());
    assert_eq!((t.lines_read(), t.path()), (0, p.as_path()));
    append(
        &p, b"a
b
c",
    );
    assert_eq!(t.read_lines(1000).unwrap().len(), 2);
    assert_eq!(t.lines_read(), 2);
    append(
        &p, b"
",
    );
    t.read_lines(1000).unwrap();
    assert_eq!(t.lines_read(), 3);
    fs::write(
        &p, b"z
",
    )
    .unwrap();
    fs::remove_file(&p).unwrap();
    fs::write(
        &p, b"new
",
    )
    .unwrap();
    assert_eq!(t.read_lines(1000).unwrap(), s(&["new"]));
    assert_eq!(t.lines_read(), 1);
}

/// A source that records how far into it has been read.
struct Counted<'a> {
    inner: io::Cursor<Vec<u8>>,
    read: &'a Cell<usize>,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read.set(self.read.get() + n);
        Ok(n)
    }
}

impl Seek for Counted<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.inner.seek(to)
    }
}

#[test]
fn a_line_is_handed_over_before_the_rest_of_the_file_is_read() {
    let text = "abcdefg\n".repeat(100_000).into_bytes();
    let read = Cell::new(0);
    let mut source = Counted {
        inner: io::Cursor::new(text.clone()),
        read: &read,
    };
    let mut tail = Tail::new(PathBuf::from("f"));
    let mut ahead = Vec::new();
    let moved = tail
        .pump(&mut source, u64::MAX, &mut |n, line| {
            assert_eq!(line, "abcdefg");
            let done = usize::try_from(n).unwrap() * 8;
            ahead.push(read.get() - done);
        })
        .unwrap();
    assert_eq!(moved, text.len() as u64);
    assert_eq!(tail.offset(), text.len() as u64);
    assert_eq!(ahead.len(), 100_000);
    assert!(ahead.iter().all(|&held| held <= 64 * 1024), "{}", ahead[0]);
}

#[test]
fn lines_across_the_reads_of_a_file_arrive_whole_and_numbered() {
    let lines: Vec<String> = ["a", "b", "c"].iter().map(|c| c.repeat(150_000)).collect();
    let d = TempDir::new("jl");
    let p = d.path().join("f");
    append(
        &p,
        format!("{}\r\n{}\n{}\ntail", lines[0], lines[1], lines[2]).as_bytes(),
    );
    let mut tail = Tail::new(p);
    let mut got = Vec::new();
    tail.each_line(u64::MAX, &mut |n, line| got.push((n, line.to_string())))
        .unwrap();
    let want: Vec<(u64, String)> = (1..).zip(lines).collect();
    assert_eq!(got, want);
    assert_eq!(tail.offset() - tail.committed_offset(), 4);
    assert_eq!(tail.lines_read(), 3);
}

#[test]
fn characters_and_line_endings_split_by_a_chunk_edge_come_out_whole() {
    let d = TempDir::new("jl");
    // Two, three and four byte characters, then CRLF: each byte of them in turn is the first
    // of the second chunk.
    let tail = "\u{e9}\u{20ac}\u{1f600}\r\n";
    for pad in CHUNK - tail.len()..=CHUNK {
        let path = d.path().join(format!("{pad}.jsonl"));
        let long = "a".repeat(pad);
        append(&path, format!("{long}{tail}next\r\n").as_bytes());
        let want = s(&[&format!("{long}\u{e9}\u{20ac}\u{1f600}"), "next"]);
        let mut tail = Tail::new(path.clone());
        assert_eq!(tail.read_lines(u64::MAX).unwrap(), want, "pad {pad}");
        // The same when the budget, not the buffer, stops at the edge.
        let mut tail = Tail::new(path);
        let mut lines = tail.read_lines(CHUNK as u64).unwrap();
        lines.extend(tail.read_lines(u64::MAX).unwrap());
        assert_eq!(lines, want, "pad {pad}, in two reads");
    }
}

/// A source whose every read fails.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("the disk went away"))
    }
}

impl Seek for Broken {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Ok(0)
    }
}

#[test]
fn a_first_read_that_fails_does_not_count_as_a_read() {
    let mut tail = Tail::new(PathBuf::from("f"));
    tail.start(7, 4);
    assert!(tail.pump(&mut Broken, u64::MAX, &mut |_, _| ()).is_err());
    assert!(!tail.has_read());
    let mut mended = io::Cursor::new(b"a\n".to_vec());
    tail.pump(&mut mended, u64::MAX, &mut |_, _| ()).unwrap();
    assert!(tail.has_read());
}
