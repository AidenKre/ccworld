//! Tests for `open_for_read`: the files it hands out and those it does not.

use super::*;

#[test]
fn a_regular_file_is_handed_out_to_be_read_from_its_start() {
    let dir = TempDir::new("open-read");
    let file = dir.write("f", "hello");
    let mut text = String::new();
    open_for_read(&file)
        .unwrap()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "hello");
    let link = dir.path().join("l");
    symlink(&file, &link).unwrap();
    assert!(open_for_read(&link).unwrap().is_some());
}

#[test]
fn what_is_missing_or_not_a_regular_file_is_none() {
    let dir = TempDir::new("open-read-none");
    assert!(open_for_read(&dir.path().join("none")).unwrap().is_none());
    let file = dir.write("f", "x");
    assert!(open_for_read(&file.join("below")).unwrap().is_none());
    assert!(open_for_read(dir.path()).unwrap().is_none());
    assert!(open_for_read(Path::new("/dev/zero")).unwrap().is_none());
}

#[test]
fn a_fifo_is_never_opened() {
    let dir = TempDir::new("open-read-fifo");
    let fifo = dir.path().join("fifo");
    let made = run_with_deadline("mkfifo", &[fifo.to_str().unwrap()], None, LONG).unwrap();
    assert_eq!(made.status, Some(0));
    // On a thread, so that an open which blocks fails the test instead of hanging.
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(open_for_read(&fifo).unwrap().is_none()).unwrap());
    assert!(rx.recv_timeout(LONG).unwrap());
}

#[test]
fn a_symlink_loop_is_an_error() {
    let dir = TempDir::new("open-read-loop");
    let a = dir.path().join("a");
    symlink(&a, &a).unwrap();
    assert!(open_for_read(&a).is_err());
}
