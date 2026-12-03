//! Tests for `sys`, each inside its own `TempDir`.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::symlink;
use std::path::PathBuf;

const LONG: Duration = Duration::from_secs(5);
const SHORT: Duration = Duration::from_millis(50);

#[test]
fn read_capped_takes_max_bytes_and_refuses_one_more() {
    let dir = TempDir::new("cap");
    let file = dir.write("f", "abcd");
    assert_eq!(read_capped(&file, 5).unwrap().as_deref(), Some("abcd"));
    assert_eq!(read_capped(&file, 4).unwrap().as_deref(), Some("abcd"));
    assert_eq!(read_capped(&file, 3).unwrap(), None);
}

#[test]
fn read_capped_is_none_for_missing_paths_and_text_that_is_not_utf8() {
    let dir = TempDir::new("missing");
    let file = dir.path().join("f");
    fs::write(&file, [0x66, 0xff]).unwrap();
    assert_eq!(read_capped(&file, 10).unwrap(), None);
    assert_eq!(
        read_capped_bytes(&file, 10).unwrap(),
        Some(vec![0x66, 0xff])
    );
    assert_eq!(read_capped(&dir.path().join("nope"), 10).unwrap(), None);
    assert_eq!(read_capped(&file.join("below"), 10).unwrap(), None);
}

#[test]
fn read_capped_opens_only_regular_files_but_follows_links_to_them() {
    let dir = TempDir::new("special");
    let fifo = dir.path().join("fifo");
    let made = run_with_deadline("mkfifo", &[fifo.to_str().unwrap()], None, LONG).unwrap();
    assert_eq!(made.status, Some(0));
    let zero = dir.path().join("zero");
    symlink("/dev/zero", &zero).unwrap();
    let link = dir.path().join("link");
    symlink(dir.write("f", "hello"), &link).unwrap();
    assert_eq!(read_capped(dir.path(), 10).unwrap(), None);
    assert_eq!(read_capped(&fifo, 10).unwrap(), None);
    assert_eq!(read_capped(&zero, 10).unwrap(), None);
    assert_eq!(read_capped(&link, 10).unwrap().as_deref(), Some("hello"));
}

#[test]
fn run_with_deadline_returns_stdout_and_exit_code() {
    let ran = run_with_deadline("printf", &["hi"], None, LONG).unwrap();
    assert_eq!((ran.status, ran.stdout), (Some(0), b"hi".to_vec()));
    let failed = run_with_deadline("sh", &["-c", "exit 3"], None, LONG).unwrap();
    assert_eq!(failed.status, Some(3));
    let missing = run_with_deadline("ccworld-no-such-program", &[], None, LONG);
    assert_eq!(missing.unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn run_with_deadline_feeds_stdin_or_closes_it() {
    let fed = run_with_deadline("cat", &[], Some(b"fed in"), LONG).unwrap();
    assert_eq!(fed.stdout, b"fed in");
    let closed = run_with_deadline("cat", &[], None, LONG).unwrap();
    assert_eq!((closed.status, closed.stdout), (Some(0), Vec::new()));
}

#[test]
fn run_with_deadline_times_out_on_a_slow_program_or_a_held_pipe() {
    let slow = run_with_deadline("sleep", &["5"], None, SHORT);
    assert_eq!(slow.unwrap_err().kind(), io::ErrorKind::TimedOut);
    // The shell exits at once, but the background `sleep` keeps standard output open.
    let held = run_with_deadline("sh", &["-c", "sleep 1 & echo x"], None, SHORT);
    assert_eq!(held.unwrap_err().kind(), io::ErrorKind::TimedOut);
}

#[test]
fn wait_until_kills_and_reaps_at_the_deadline_and_not_before() {
    let mut slow = Command::new("sleep").arg("5").spawn().unwrap();
    let err = wait_until(&mut slow, Instant::now() + SHORT).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert_eq!(slow.try_wait().unwrap().unwrap().code(), None);
    let mut quick = Command::new("true").spawn().unwrap();
    let status = wait_until(&mut quick, Instant::now() + LONG).unwrap();
    assert_eq!(status.code(), Some(0));
}

fn own_uid(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn mode_of(path: &Path) -> u32 {
    fs::symlink_metadata(path).unwrap().mode() & 0o777
}

fn read_with_mode(path: &Path) -> (Vec<u8>, u32) {
    (fs::read(path).unwrap(), mode_of(path))
}

fn dir_with_mode(dir: &TempDir, name: &str, mode: u32) -> PathBuf {
    let path = dir.path().join(name);
    fs::create_dir(&path).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(mode)).unwrap();
    path
}

#[test]
fn ensure_private_dir_creates_0700_and_accepts_dirs_nobody_else_can_write() {
    let dir = TempDir::new("private");
    let uid = own_uid(&dir);
    let state = dir.path().join("a/events");
    ensure_private_dir(&state, uid).unwrap();
    assert!(state.is_dir());
    assert_eq!(mode_of(&state), 0o700);
    ensure_private_dir(&state, uid).unwrap();
    ensure_private_dir(&dir_with_mode(&dir, "s", 0o755), uid).unwrap();
}

#[test]
fn ensure_private_dir_refuses_open_dirs_links_and_other_owners() {
    let dir = TempDir::new("refused");
    let uid = own_uid(&dir);
    let link = dir.path().join("link");
    symlink(dir_with_mode(&dir, "real", 0o700), &link).unwrap();
    let refused = [
        ensure_private_dir(&dir_with_mode(&dir, "s777", 0o777), uid),
        ensure_private_dir(&dir_with_mode(&dir, "s770", 0o770), uid),
        ensure_private_dir(&dir_with_mode(&dir, "s702", 0o702), uid),
        ensure_private_dir(&link, uid),
        ensure_private_dir(&dir.path().join("new"), uid + 1),
    ];
    let kinds = refused.map(|result| result.unwrap_err().kind());
    assert_eq!(kinds, [io::ErrorKind::PermissionDenied; 5]);
    let file = dir.write("f", "x");
    assert!(ensure_private_dir(&file.join("s"), uid).is_err());
    assert!(ensure_private_dir(&file, uid).is_err());
}

fn temp_files(dir: &Path) -> usize {
    let names = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path());
    names
        .filter(|p| p.extension().is_some_and(|ext| ext == "tmp"))
        .count()
}

fn plant(dir: &Path, count: u64, target: &Path) {
    let (next, pid) = (TEMP_SEQ.load(Ordering::Relaxed), std::process::id());
    for n in next..next + count {
        symlink(target, dir.join(format!("f.{pid}.{n}.tmp"))).unwrap();
    }
}

#[test]
fn write_atomic_replaces_the_content_with_the_given_mode_and_leaves_no_temp() {
    let dir = TempDir::new("atomic");
    let file = dir.write("names.json", "old and longer");
    write_atomic(&file, b"new", 0o600).unwrap();
    assert_eq!(read_with_mode(&file), (b"new".to_vec(), 0o600));
    write_atomic(&file, b"newer", 0o640).unwrap();
    assert_eq!(read_with_mode(&file), (b"newer".to_vec(), 0o640));
    assert_eq!(temp_files(dir.path()), 0);
}

#[test]
fn write_atomic_steps_over_planted_links_and_gives_up_when_all_are_taken() {
    let dir = TempDir::new("planted");
    let victim = dir.write("victim", "untouched");
    let file = dir.path().join("f");
    plant(dir.path(), TEMP_TRIES - 1, &victim);
    write_atomic(&file, b"mine", 0o600).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"mine");
    assert_eq!(fs::read(&victim).unwrap(), b"untouched");
    // Tests running alongside take numbers too, so far more names are planted than one
    // call tries.
    plant(dir.path(), 4 * TEMP_TRIES, &victim);
    let err = write_atomic(&file, b"again", 0o600).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&file).unwrap(), b"mine");
}

#[test]
fn write_atomic_racing_writers_both_succeed_and_the_last_wins() {
    let dir = TempDir::new("race");
    let file = dir.path().join("f");
    let writers = [b"aaaa", b"bbbb"].map(|bytes| {
        let file = file.clone();
        thread::spawn(move || (0..20).try_for_each(|_| write_atomic(&file, bytes, 0o600)))
    });
    for writer in writers {
        writer.join().unwrap().unwrap();
    }
    let raced = fs::read(&file).unwrap();
    assert!(raced == b"aaaa" || raced == b"bbbb");
    write_atomic(&file, b"last", 0o600).unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"last");
    assert_eq!(temp_files(dir.path()), 0);
}

#[test]
fn write_atomic_cleans_up_after_a_failed_rename_and_refuses_a_nameless_path() {
    let dir = TempDir::new("fail");
    let target = dir.path().join("taken");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("inside"), "x").unwrap();
    assert!(write_atomic(&target, b"x", 0o600).is_err());
    assert_eq!(temp_files(dir.path()), 0);
    let nameless = write_atomic(&dir.path().join(".."), b"x", 0o600);
    assert_eq!(nameless.unwrap_err().kind(), io::ErrorKind::InvalidInput);
}
