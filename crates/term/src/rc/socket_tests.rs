use super::{NO_REMOTE, find_socket, trusted_dir, trusted_socket};
use crate::testutil::TempDir;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};

fn uid_of(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn bind(path: &Path) -> UnixListener {
    UnixListener::bind(path).unwrap()
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn not_found() -> Result<PathBuf, String> {
    Err("kitty remote control socket not found".to_string())
}

fn always(_: u32) -> bool {
    true
}

#[test]
fn the_ccworld_override_wins_over_everything_else() {
    let dir = TempDir::new("override");
    let ours = dir.path().join("mine");
    let _l1 = bind(&ours);
    let other = dir.path().join("kitty-5");
    let _l2 = bind(&other);
    let e = env(&[
        ("CCWORLD_KITTY_SOCKET", s(&ours)),
        ("KITTY_LISTEN_ON", &format!("unix:{}", s(&other))),
        ("KITTY_PID", "5"),
        ("TMPDIR", s(dir.path())),
    ]);
    assert_eq!(find_socket(&e, uid_of(&dir), &always), Ok(ours));
}

#[test]
fn the_no_remote_entry_finds_nothing_and_asks_about_no_kitty() {
    let dir = TempDir::new("no-remote");
    let _l = bind(&dir.path().join("kitty-5"));
    let e = env(&[NO_REMOTE, ("KITTY_PID", "5"), ("TMPDIR", s(dir.path()))]);
    let asked = RefCell::new(0);
    let alive = |_| {
        *asked.borrow_mut() += 1;
        true
    };
    assert!(find_socket(&e, uid_of(&dir), &alive).is_err());
    assert_eq!(*asked.borrow(), 0);
}

#[test]
fn an_override_that_is_not_our_socket_is_an_error() {
    let dir = TempDir::new("override-bad");
    let file = dir.write("plain", "x");
    let _l = bind(&dir.path().join("kitty-5"));
    let e = env(&[
        ("CCWORLD_KITTY_SOCKET", s(&file)),
        ("TMPDIR", s(dir.path())),
    ]);
    let err = find_socket(&e, uid_of(&dir), &always).unwrap_err();
    assert!(err.contains("not a kitty socket of this user"), "{err}");
}

#[test]
fn listen_on_unix_path_gives_that_path() {
    let dir = TempDir::new("listen");
    let p = dir.path().join("sock");
    let _l = bind(&p);
    let e = env(&[
        ("KITTY_LISTEN_ON", &format!("unix:{}", s(&p))),
        ("KITTY_PID", "1"),
    ]);
    assert_eq!(find_socket(&e, uid_of(&dir), &|_| false), Ok(p));
}

#[test]
fn listen_on_unix_path_of_another_user_is_an_error() {
    let dir = TempDir::new("listen-uid");
    let p = dir.path().join("sock");
    let _l = bind(&p);
    let e = env(&[("KITTY_LISTEN_ON", &format!("unix:{}", s(&p)))]);
    assert!(find_socket(&e, uid_of(&dir) + 1, &always).is_err());
}

#[test]
fn listen_on_forms_other_than_a_unix_path_are_errors() {
    let dir = TempDir::new("listen-forms");
    let _l = bind(&dir.path().join("kitty-5"));
    for addr in ["unix:@x", "fd:3", "tcp:localhost:5000", "garbage"] {
        let e = env(&[
            ("KITTY_LISTEN_ON", addr),
            ("KITTY_PID", "5"),
            ("TMPDIR", s(dir.path())),
        ]);
        let err = find_socket(&e, uid_of(&dir), &always).unwrap_err();
        assert!(err.contains(addr), "{addr}: {err}");
    }
}

#[test]
fn kitty_pid_finds_its_socket_in_tmpdir() {
    let dir = TempDir::new("pid");
    let p = dir.path().join("kitty-42");
    let _l = bind(&p);
    let _l2 = bind(&dir.path().join("kitty-7"));
    let e = env(&[("KITTY_PID", "42"), ("TMPDIR", s(dir.path()))]);
    assert_eq!(find_socket(&e, uid_of(&dir), &always), Ok(p));
}

#[test]
fn kitty_pid_without_a_socket_falls_back_to_the_glob() {
    let dir = TempDir::new("pid-missing");
    let p = dir.path().join("kitty-7");
    let _l = bind(&p);
    let e = env(&[("KITTY_PID", "42"), ("TMPDIR", s(dir.path()))]);
    assert_eq!(find_socket(&e, uid_of(&dir), &always), Ok(p));
}

#[test]
fn kitty_pid_that_is_not_a_number_is_not_joined_to_tmpdir() {
    let dir = TempDir::new("pid-bad");
    let _l = bind(&dir.path().join("kitty-x"));
    let e = env(&[("KITTY_PID", "x"), ("TMPDIR", s(dir.path()))]);
    assert!(find_socket(&e, uid_of(&dir), &always).is_err());
}

#[test]
fn the_glob_picks_the_socket_of_the_live_kitty() {
    let dir = TempDir::new("glob");
    let _dead = bind(&dir.path().join("kitty-10"));
    let live = dir.path().join("kitty-20");
    let _l = bind(&live);
    let e = env(&[("TMPDIR", s(dir.path()))]);
    assert_eq!(find_socket(&e, uid_of(&dir), &|pid| pid == 20), Ok(live));
}

#[test]
fn the_glob_refuses_to_guess_when_several_kittys_are_alive() {
    let dir = TempDir::new("glob-many");
    let _a = bind(&dir.path().join("kitty-30"));
    let _b = bind(&dir.path().join("kitty-9"));
    let _c = bind(&dir.path().join("kitty-100"));
    let e = env(&[("TMPDIR", s(dir.path()))]);
    let want = "several kitty instances are listening; set CCWORLD_KITTY_SOCKET";
    assert_eq!(
        find_socket(&e, uid_of(&dir), &always),
        Err(want.to_string())
    );
    let one = find_socket(&e, uid_of(&dir), &|pid| pid == 100);
    assert_eq!(one, Ok(dir.path().join("kitty-100")));
}

#[test]
fn the_glob_asks_about_liveness_only_for_trusted_sockets() {
    let dir = TempDir::new("glob-order");
    dir.write("kitty-1", "not a socket");
    let _l = bind(&dir.path().join("kitty-4"));
    let asked = RefCell::new(Vec::new());
    let e = env(&[("TMPDIR", s(dir.path()))]);
    let alive = |pid| {
        asked.borrow_mut().push(pid);
        true
    };
    let got = find_socket(&e, uid_of(&dir), &alive);
    assert_eq!(got, Ok(dir.path().join("kitty-4")));
    assert_eq!(*asked.borrow(), vec![4]);
}

#[test]
fn the_glob_skips_regular_files_other_users_and_other_names() {
    let dir = TempDir::new("glob-skip");
    dir.write("kitty-1", "not a socket");
    let _l = bind(&dir.path().join("kitty-2x"));
    let _m = bind(&dir.path().join("other-3"));
    let e = env(&[("TMPDIR", s(dir.path()))]);
    let uid = uid_of(&dir);
    assert_eq!(find_socket(&e, uid, &always), not_found());
    let live = dir.path().join("kitty-4");
    let _n = bind(&live);
    assert!(find_socket(&e, uid + 1, &always).is_err());
    assert_eq!(find_socket(&e, uid, &always), Ok(live));
}

#[test]
fn a_missing_tmpdir_is_not_found() {
    let dir = TempDir::new("no-tmp");
    let e = env(&[("TMPDIR", s(&dir.path().join("gone")))]);
    assert_eq!(find_socket(&e, uid_of(&dir), &always), not_found());
}

#[test]
fn an_empty_map_never_reads_the_process_environment() {
    // TMPDIR falls back to /tmp. No socket there is owned by u32::MAX, so even a machine
    // running kitty with its socket in /tmp gives no answer.
    assert!(find_socket(&BTreeMap::new(), u32::MAX, &always).is_err());
}

#[test]
fn trusted_socket_wants_our_own_socket() {
    let dir = TempDir::new("trust");
    let uid = uid_of(&dir);
    let sock = dir.path().join("s");
    let _l = bind(&sock);
    assert!(trusted_socket(&sock, uid));
    assert!(!trusted_socket(&sock, uid + 1));
    assert!(!trusted_socket(&dir.write("f", "x"), uid));
    assert!(!trusted_socket(dir.path(), uid));
    assert!(!trusted_socket(&dir.path().join("missing"), uid));
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&sock, &link).unwrap();
    assert!(!trusted_socket(&link, uid));
}

/// Our socket `s` in a directory of its own, given `mode` once the socket is there.
fn socket_in_dir_of_mode(dir: &TempDir, mode: u32) -> (PathBuf, UnixListener) {
    let sub = dir.path().join(format!("d{mode:o}"));
    fs::create_dir(&sub).unwrap();
    let sock = sub.join("s");
    let listener = bind(&sock);
    fs::set_permissions(&sub, fs::Permissions::from_mode(mode)).unwrap();
    (sock, listener)
}

#[test]
fn a_socket_in_a_directory_others_can_write_to_is_not_trusted() {
    let dir = TempDir::new("trust-dir");
    let uid = uid_of(&dir);
    for mode in [0o720, 0o702, 0o770, 0o777] {
        let (sock, _l) = socket_in_dir_of_mode(&dir, mode);
        assert!(!trusted_socket(&sock, uid), "mode {mode:o}");
    }
}

#[test]
fn a_socket_in_a_private_or_sticky_directory_of_ours_is_trusted() {
    let dir = TempDir::new("trust-dir-ok");
    let uid = uid_of(&dir);
    // The sticky bit stops others renaming or removing our socket, as in Linux's `/tmp`.
    for mode in [0o700, 0o755, 0o750, 0o1777, 0o1770] {
        let (sock, _l) = socket_in_dir_of_mode(&dir, mode);
        assert!(trusted_socket(&sock, uid), "mode {mode:o}");
    }
}

#[test]
fn the_socket_directory_must_be_ours_or_roots() {
    let dir = TempDir::new("trust-dir-owner");
    let uid = uid_of(&dir);
    assert!(trusted_dir(dir.path(), uid));
    assert!(!trusted_dir(dir.path(), uid + 1));
    // `/` belongs to root and only root writes to it.
    assert!(trusted_dir(Path::new("/"), uid + 1));
    assert!(!trusted_dir(&dir.path().join("missing"), uid));
    assert!(!trusted_dir(Path::new(""), uid));
}
