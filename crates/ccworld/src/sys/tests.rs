//! Tests for `sys`, each inside its own `TempDir`.

mod opened;
mod started;

use super::*;
use crate::testutil::TempDir;
use std::io::Read;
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
fn a_file_is_read_into_a_buffer_of_its_own_size() {
    let dir = TempDir::new("sized");
    let file = dir.write("f", &"x".repeat(100_000));
    let bytes = read_capped_bytes(&file, 1 << 20).unwrap().unwrap();
    assert_eq!((bytes.len(), bytes.capacity()), (100_000, 100_000));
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
fn read_capped_is_an_error_for_a_symlink_loop() {
    let dir = TempDir::new("loop");
    symlink("b", dir.path().join("a")).unwrap();
    symlink("a", dir.path().join("b")).unwrap();
    assert!(read_capped(&dir.path().join("a"), 10).is_err());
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
    // On a thread, so that a read which blocks on the FIFO fails the test instead of hanging.
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(read_capped(&fifo, 10).unwrap()).unwrap());
    assert_eq!(rx.recv_timeout(LONG).unwrap(), None);
    assert_eq!(read_capped(&zero, 10).unwrap(), None);
    assert_eq!(read_capped(&link, 10).unwrap().as_deref(), Some("hello"));
}

#[test]
fn read_capped_does_not_block_on_a_file_swapped_for_a_fifo_after_the_check() {
    let dir = TempDir::new("swap");
    let path = dir.write("settings.json", "{}");
    let (tx, rx) = mpsc::channel();
    // On a thread, so that an open which blocks on the FIFO fails the test instead of hanging.
    thread::spawn(move || {
        let read = read_regular_after_stat(&path, 10, || {
            fs::remove_file(&path).unwrap();
            let made = run_with_deadline("mkfifo", &[path.to_str().unwrap()], None, LONG).unwrap();
            assert_eq!(made.status, Some(0));
        });
        tx.send(read.unwrap()).unwrap();
    });
    assert_eq!(rx.recv_timeout(LONG).unwrap(), None);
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
fn run_with_deadline_takes_max_stdout_bytes_and_refuses_one_more() {
    let max = MAX_STDOUT.to_string();
    let full = run_with_deadline("head", &["-c", &max, "/dev/zero"], None, LONG).unwrap();
    assert_eq!(full.stdout.len() as u64, MAX_STDOUT);
    let over = (MAX_STDOUT + 1).to_string();
    let err = run_with_deadline("head", &["-c", &over, "/dev/zero"], None, LONG).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn run_with_deadline_refuses_a_deadline_past_the_end_of_time() {
    let err = run_with_deadline("true", &[], None, Duration::MAX).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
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
fn run_with_deadline_leaves_no_zombie_after_a_timeout() {
    let dir = TempDir::new("zombie");
    let pid_file = dir.path().join("pid");
    let script = format!("echo $$ > '{}'; exec sleep 60", pid_file.display());
    // A loaded machine can kill the shell before it writes its pid, so the deadline doubles
    // until the pid is there; only a child that got that far says anything about reaping.
    let mut deadline = SHORT;
    let pid = loop {
        let start = Instant::now();
        let err = run_with_deadline("sh", &["-c", &script], None, deadline).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut);
        // Far below the 60 s the child would sleep, so the kill came from the deadline.
        assert!(start.elapsed() < Duration::from_secs(30));
        // A pid without its newline is a shell killed in the middle of the write.
        match fs::read_to_string(&pid_file) {
            Ok(pid) if pid.ends_with('\n') => break pid,
            _ => {
                assert!(
                    deadline < Duration::from_secs(10),
                    "the shell never wrote its pid"
                );
                deadline *= 2;
            }
        }
    };
    let ps = run_with_deadline("ps", &["-o", "stat=", "-p", pid.trim()], None, LONG).unwrap();
    assert_ne!(
        ps.status,
        Some(0),
        "still listed: {:?}",
        String::from_utf8_lossy(&ps.stdout)
    );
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
}

#[test]
fn ensure_private_dir_refuses_a_dir_other_users_can_read_or_enter() {
    let dir = TempDir::new("readable");
    let uid = own_uid(&dir);
    for mode in [0o755, 0o750, 0o705, 0o740, 0o701] {
        let path = dir_with_mode(&dir, &format!("s{mode:o}"), mode);
        let err = ensure_private_dir(&path, uid).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied, "mode {mode:o}");
    }
    ensure_private_dir(&dir_with_mode(&dir, "s500", 0o500), uid).unwrap();
}

#[test]
fn the_refusal_of_a_readable_dir_says_how_to_fix_it() {
    let dir = TempDir::new("hint");
    let path = dir_with_mode(&dir, "open", 0o755);
    let text = ensure_private_dir(&path, own_uid(&dir))
        .unwrap_err()
        .to_string();
    assert!(
        text.ends_with(&format!("(chmod 700 {})", path.display())),
        "{text}"
    );
}

#[test]
fn ensure_private_dir_accepts_a_sticky_open_parent_and_refuses_an_open_one() {
    let dir = TempDir::new("parents");
    let uid = own_uid(&dir);
    let sticky = dir_with_mode(&dir, "sticky", 0o1777);
    ensure_private_dir(&sticky.join("state"), uid).unwrap();
    let open = dir_with_mode(&dir, "open", 0o777);
    let err = ensure_private_dir(&open.join("state"), uid).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    let err = ensure_private_dir(&open.join("a/b/state"), uid).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn check_ancestors_refuses_parents_owned_by_another_user_but_not_root() {
    let dir = TempDir::new("owners");
    let err = check_ancestors(&dir.path().join("state"), own_uid(&dir) + 1).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    // The directories above the temp dir belong to root, which is accepted, and to us.
    check_ancestors(&dir.path().join("state"), own_uid(&dir)).unwrap();
}

#[test]
fn check_ancestors_of_a_bare_name_checks_the_current_directory() {
    let err = check_ancestors(Path::new("state"), u32::MAX).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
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

/// Plants links to `target` at the first `count` temp names a fresh counter gives for `f`.
fn plant(dir: &Path, count: u64, target: &Path) {
    let pid = std::process::id();
    for n in 0..count {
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
fn parent_dir_is_the_containing_directory_or_the_current_one() {
    assert_eq!(parent_dir(Path::new("/a/b/f")), Path::new("/a/b"));
    assert_eq!(parent_dir(Path::new("f")), Path::new("."));
    assert_eq!(parent_dir(Path::new("/f")), Path::new("/"));
}

#[test]
fn sync_dir_works_on_a_directory_and_fails_on_a_missing_one() {
    let dir = TempDir::new("syncdir");
    assert!(sync_dir(dir.path()).is_ok());
    assert!(sync_dir(&dir.path().join("missing")).is_err());
}

#[test]
fn write_atomic_unsynced_replaces_the_content_with_the_given_mode_and_leaves_no_temp() {
    let dir = TempDir::new("unsynced");
    let file = dir.write("snap.json", "old and longer");
    write_atomic_unsynced(&file, b"new", 0o600).unwrap();
    assert_eq!(read_with_mode(&file), (b"new".to_vec(), 0o600));
    assert_eq!(temp_files(dir.path()), 0);
    let missing_name = dir.path().join("..");
    assert!(write_atomic_unsynced(&missing_name, b"x", 0o600).is_err());
}

#[test]
fn create_temp_steps_over_planted_links_without_following_them() {
    let dir = TempDir::new("planted");
    let victim = dir.write("victim", "untouched");
    plant(dir.path(), TEMP_TRIES - 1, &victim);
    let seq = AtomicU64::new(0);
    let (tmp, mut file) = create_temp(&dir.path().join("f"), OsStr::new("f"), 0o600, &seq).unwrap();
    let last = TEMP_TRIES - 1;
    assert_eq!(
        tmp,
        dir.path()
            .join(format!("f.{}.{last}.tmp", std::process::id()))
    );
    file.write_all(b"mine").unwrap();
    assert_eq!(fs::read(&tmp).unwrap(), b"mine");
    assert_eq!(fs::read(&victim).unwrap(), b"untouched");
}

#[test]
fn create_temp_gives_up_when_every_name_it_tries_is_taken() {
    let dir = TempDir::new("taken");
    let victim = dir.write("victim", "untouched");
    plant(dir.path(), TEMP_TRIES, &victim);
    let seq = AtomicU64::new(0);
    let err = create_temp(&dir.path().join("f"), OsStr::new("f"), 0o600, &seq).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(seq.load(Ordering::Relaxed), TEMP_TRIES);
    assert_eq!(fs::read(&victim).unwrap(), b"untouched");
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

#[test]
fn open_regular_opens_files_and_follows_links_to_them() {
    let dir = TempDir::new("openreg");
    let file = dir.write("f", "hello");
    let mut text = String::new();
    open_regular(&file)
        .unwrap()
        .unwrap()
        .read_to_string(&mut text)
        .unwrap();
    assert_eq!(text, "hello");
    let link = dir.path().join("l");
    symlink(&file, &link).unwrap();
    assert!(open_regular(&link).unwrap().is_some());
}

#[test]
fn open_regular_is_none_for_missing_paths_directories_and_devices() {
    let dir = TempDir::new("openreg-none");
    assert!(open_regular(&dir.path().join("none")).unwrap().is_none());
    let file = dir.write("f", "x");
    assert!(open_regular(&file.join("below")).unwrap().is_none());
    assert!(open_regular(dir.path()).unwrap().is_none());
    assert!(open_regular(Path::new("/dev/zero")).unwrap().is_none());
}

#[test]
fn open_regular_returns_at_once_for_a_fifo_without_a_writer() {
    let dir = TempDir::new("openreg-fifo");
    let fifo = dir.path().join("fifo");
    let made = run_with_deadline("mkfifo", &[fifo.to_str().unwrap()], None, LONG).unwrap();
    assert_eq!(made.status, Some(0));
    // On a thread, so that an open which blocks fails the test instead of hanging.
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || tx.send(open_regular(&fifo).unwrap().is_none()).unwrap());
    assert!(rx.recv_timeout(LONG).unwrap());
}

#[test]
fn open_regular_is_an_error_for_a_symlink_loop() {
    let dir = TempDir::new("openreg-loop");
    let a = dir.path().join("a");
    symlink(&a, &a).unwrap();
    assert!(open_regular(&a).is_err());
}

#[test]
fn default_profile_create_once_never_replaces_what_is_there() {
    let dir = TempDir::new("create-once");
    let file = dir.path().join("f");
    assert!(create_once(&file, b"first", 0o640).unwrap());
    assert_eq!(fs::read(&file).unwrap(), b"first");
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
    assert!(!create_once(&file, b"second", 0o600).unwrap());
    assert_eq!(fs::read(&file).unwrap(), b"first");
    // Neither call leaves its temp file behind.
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn default_profile_create_once_reports_what_it_cannot_write() {
    let dir = TempDir::new("create-once-err");
    let missing = dir.path().join("none/f");
    assert!(create_once(&missing, b"x", 0o600).is_err());
    assert!(create_once(Path::new("/"), b"x", 0o600).is_err());
}

#[test]
fn a_detached_program_gets_its_own_arguments_directory_and_environment_and_no_terminal() {
    let dir = crate::testutil::TempDir::new("detached");
    let script = dir.write(
        "run",
        "#!/bin/sh\n{ echo \"cwd=$(pwd -P)\"; echo \"args=$#:$1:$2\"; echo \"var=$ONLY\"; \
         echo \"home=${HOME:-none}\"; ps -o pid=,pgid= -p $$; \
         if read -r l; then echo stdin=readable; else echo stdin=eof; fi; } > out.tmp\n\
         mv out.tmp out\n",
    );
    fs::set_permissions(&script, Permissions::from_mode(0o755)).unwrap();
    let env = BTreeMap::from([
        ("ONLY".to_string(), "set".to_string()),
        ("PATH".to_string(), "/bin:/usr/bin".to_string()),
    ]);
    let args = ["a b".to_string(), "$HOME".to_string()];
    spawn_detached(&script, &args, dir.path(), &env).unwrap();
    let out = dir.path().join("out");
    let end = Instant::now() + Duration::from_secs(20);
    while !out.exists() && Instant::now() < end {
        thread::sleep(Duration::from_millis(20));
    }
    let text = fs::read_to_string(&out).unwrap();
    let cwd = fs::canonicalize(dir.path()).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some(format!("cwd={}", cwd.display()).as_str())
    );
    assert_eq!(lines.next(), Some("args=2:a b:$HOME"));
    assert_eq!(lines.next(), Some("var=set"));
    assert_eq!(lines.next(), Some("home=none"));
    let ids: Vec<&str> = lines.next().unwrap().split_whitespace().collect();
    assert_eq!(ids[0], ids[1], "leads a process group of its own");
    assert_eq!(lines.next(), Some("stdin=eof"));
    let missing = dir.path().join("none");
    let err = spawn_detached(&missing, &[], dir.path(), &env).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::NotFound);
}
