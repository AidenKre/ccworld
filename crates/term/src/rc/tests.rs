use super::{MAX_REPLY, Remote, decode_reply, encode_command, find_socket, trusted_socket};
use crate::ls::{OsWindow, parse_ls};
use crate::testutil::TempDir;
use ccworld_json::{Value, parse, write::quote};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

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
fn the_glob_picks_the_lowest_live_pid_when_several_are_alive() {
    let dir = TempDir::new("glob-many");
    let _a = bind(&dir.path().join("kitty-30"));
    let low = dir.path().join("kitty-9");
    let _b = bind(&low);
    let _c = bind(&dir.path().join("kitty-100"));
    let e = env(&[("TMPDIR", s(dir.path()))]);
    assert_eq!(find_socket(&e, uid_of(&dir), &always), Ok(low));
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
    // TMPDIR falls back to /tmp, where kitty on macOS never puts its socket and CI has none.
    let uid = fs::metadata(std::env::temp_dir()).unwrap().uid();
    assert!(find_socket(&BTreeMap::new(), uid, &always).is_err());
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

fn frame(body: &str) -> Vec<u8> {
    [b"\x1bP@kitty-cmd", body.as_bytes(), b"\x1b\\"].concat()
}

#[test]
fn focus_window_is_encoded_byte_for_byte() {
    let payload = parse(r#"{"match":"id:7"}"#).unwrap();
    let want = b"\x1bP@kitty-cmd{\"cmd\":\"focus-window\",\"version\":[0,14,2],\"payload\":{\"match\":\"id:7\"}}\x1b\\";
    assert_eq!(encode_command("focus-window", &payload), want.to_vec());
}

#[test]
fn the_command_name_is_quoted() {
    let got = encode_command("a\"b", &Value::Object(vec![]));
    assert_eq!(
        got,
        frame(r#"{"cmd":"a\"b","version":[0,14,2],"payload":{}}"#)
    );
}

#[test]
fn an_ok_reply_with_data_gives_the_data() {
    let got = decode_reply(&frame(r#"{"ok":true,"data":"[1]"}"#));
    assert_eq!(got, Ok(Some(Value::from("[1]"))));
}

#[test]
fn an_ok_reply_without_data_or_with_null_gives_none() {
    assert_eq!(decode_reply(&frame(r#"{"ok":true}"#)), Ok(None));
    assert_eq!(decode_reply(&frame(r#"{"ok":true,"data":null}"#)), Ok(None));
}

#[test]
fn a_refusal_carries_kittys_words() {
    let got = decode_reply(&frame(r#"{"ok":false,"error":"No matching windows"}"#));
    assert_eq!(got, Err("kitty refused: No matching windows".to_string()));
    let got = decode_reply(&frame(r#"{"ok":false}"#));
    assert_eq!(got, Err("kitty refused: no reason given".to_string()));
}

#[test]
fn malformed_frames_are_errors() {
    let unterminated = b"\x1bP@kitty-cmd{\"ok\":true}".to_vec();
    let unopened = b"{\"ok\":true}\x1b\\".to_vec();
    let mut trailing = frame(r#"{"ok":true}"#);
    trailing.push(b'x');
    for bad in [
        unterminated,
        unopened,
        trailing,
        frame("junk"),
        frame(r#"{"ok":"yes"}"#),
        frame("[]"),
        [b"\x1bP@kitty-cmd".as_slice(), &[0xff, 0xfe], b"\x1b\\"].concat(),
        Vec::new(),
    ] {
        assert!(decode_reply(&bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_reply_over_the_cap_is_refused_and_one_at_the_cap_is_read() {
    let wrap = |len: usize| {
        let head = r#"{"ok":true,"data":""#;
        let tail = r#""}"#;
        let pad = len - 14 - head.len() - tail.len();
        frame(&format!("{head}{}{tail}", "a".repeat(pad)))
    };
    assert_eq!(MAX_REPLY, 16_777_216);
    let at_cap = wrap(MAX_REPLY);
    assert_eq!(at_cap.len(), MAX_REPLY);
    assert!(decode_reply(&at_cap).unwrap().is_some());
    let over = wrap(MAX_REPLY + 1);
    assert_eq!(over.len(), MAX_REPLY + 1);
    assert_eq!(
        decode_reply(&over),
        Err("kitty's reply is too large".to_string())
    );
}

/// Reads one command frame from `conn`, up to its terminator.
fn read_command(conn: &mut UnixStream) -> Vec<u8> {
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    while !got.ends_with(b"\x1b\\") {
        if conn.read(&mut byte).unwrap() == 0 {
            break;
        }
        got.push(byte[0]);
    }
    got
}

/// A fake kitty that accepts one connection, sends what it received to the test, and then
/// runs `reply` on the connection.
fn fake_kitty(
    dir: &TempDir,
    reply: impl FnOnce(&mut UnixStream) + Send + 'static,
) -> (PathBuf, mpsc::Receiver<Vec<u8>>, JoinHandle<()>) {
    let path = dir.path().join("kitty-1");
    let listener = bind(&path);
    let (tx, rx) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut conn, _) = listener.accept().unwrap();
        tx.send(read_command(&mut conn)).unwrap();
        reply(&mut conn);
    });
    (path, rx, handle)
}

const DEADLINE: Duration = Duration::from_secs(5);

#[test]
fn focus_window_sends_the_expected_frame() {
    let dir = TempDir::new("focus");
    let (path, rx, h) = fake_kitty(&dir, |c| {
        c.write_all(&frame(r#"{"ok":true}"#)).unwrap();
    });
    let remote = Remote::new(path.clone());
    assert_eq!(remote.path(), path.as_path());
    assert_eq!(remote.focus_window(7, DEADLINE), Ok(()));
    let payload = parse(r#"{"match":"id:7"}"#).unwrap();
    assert_eq!(rx.recv().unwrap(), encode_command("focus-window", &payload));
    h.join().unwrap();
}

#[test]
fn focus_window_reports_a_refusal() {
    let dir = TempDir::new("focus-no");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        c.write_all(&frame(r#"{"ok":false,"error":"No matching windows"}"#))
            .unwrap();
    });
    let got = Remote::new(path).focus_window(9, DEADLINE);
    assert_eq!(got, Err("kitty refused: No matching windows".to_string()));
    h.join().unwrap();
}

const LS: &str = r#"[{"id":1,"is_focused":false,"tabs":[{"id":11,"is_focused":true,
  "windows":[{"id":111,"is_focused":true,"pid":500,"foreground_processes":[{"pid":501}]}]}]},
  {"id":2,"is_focused":true,"tabs":[{"id":21,"is_focused":true,"windows":[
  {"id":211,"is_focused":false,"pid":600,"foreground_processes":[]}]}]}]"#;

/// The two OS windows of `LS`; `parse_ls` itself is tested in `ls`.
fn ls_want() -> Vec<OsWindow> {
    let want = parse_ls(&parse(LS).unwrap());
    let ids: Vec<u64> = want.iter().map(|w| w.id).collect();
    assert_eq!(ids, [1, 2]);
    assert_eq!(want[1].tabs[0].windows[0].pid, Some(600));
    want
}

#[test]
fn ls_reads_a_two_os_window_reply() {
    let dir = TempDir::new("ls");
    let (path, rx, h) = fake_kitty(&dir, |c| {
        let json = format!(r#"{{"ok":true,"data":{}}}"#, quote(LS));
        c.write_all(&frame(&json)).unwrap();
    });
    assert_eq!(Remote::new(path).ls(DEADLINE), Ok(ls_want()));
    let sent = rx.recv().unwrap();
    assert_eq!(sent, encode_command("ls", &Value::Object(vec![])));
    h.join().unwrap();
}

#[test]
fn ls_without_data_is_an_error() {
    let dir = TempDir::new("ls-none");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        c.write_all(&frame(r#"{"ok":true}"#)).unwrap();
    });
    let got = Remote::new(path).ls(DEADLINE);
    assert_eq!(got, Err("kitty sent no window list".to_string()));
    h.join().unwrap();
}

#[test]
fn a_reply_split_across_writes_is_reassembled() {
    let dir = TempDir::new("split");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        let json = format!(r#"{{"ok":true,"data":{}}}"#, quote(LS));
        let whole = frame(&json);
        // Split inside the terminator too, so it straddles two reads.
        let (a, rest) = whole.split_at(20);
        let (b, end) = rest.split_at(rest.len() - 1);
        for part in [a, b, end] {
            c.write_all(part).unwrap();
            c.flush().unwrap();
            thread::sleep(Duration::from_millis(20));
        }
    });
    assert_eq!(Remote::new(path).ls(DEADLINE), Ok(ls_want()));
    h.join().unwrap();
}

#[test]
fn bytes_after_the_terminator_are_ignored() {
    let dir = TempDir::new("after");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        let mut bytes = frame(r#"{"ok":true,"data":"x"}"#);
        bytes.extend_from_slice(b"\x1bP@kitty-cmd{");
        c.write_all(&bytes).unwrap();
    });
    let got = Remote::new(path).call("x", &Value::Null, DEADLINE);
    assert_eq!(got, Ok(Some(Value::from("x"))));
    h.join().unwrap();
}

#[test]
fn a_connection_closed_before_the_reply_is_an_error() {
    let dir = TempDir::new("closed");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        c.write_all(b"\x1bP@kitty-cmd{\"ok\"").unwrap();
    });
    let err = Remote::new(path)
        .call("x", &Value::Null, DEADLINE)
        .unwrap_err();
    assert!(err.contains("closed the connection"), "{err}");
    h.join().unwrap();
}

#[test]
fn no_socket_is_an_error_naming_kitty() {
    let dir = TempDir::new("nosock");
    let err = Remote::new(dir.path().join("kitty-1"))
        .call("x", &Value::Null, DEADLINE)
        .unwrap_err();
    assert!(err.starts_with("cannot reach kitty"), "{err}");
}

#[test]
fn a_zero_deadline_fails_without_sending() {
    let dir = TempDir::new("zero");
    let path = dir.path().join("kitty-1");
    let listener = bind(&path);
    let got = Remote::new(path).call("x", &Value::Null, Duration::ZERO);
    assert_eq!(got, Err("no reply from kitty in time".to_string()));
    listener.set_nonblocking(true).unwrap();
    let (mut conn, _) = listener.accept().unwrap();
    conn.set_nonblocking(false).unwrap();
    let mut rest = Vec::new();
    conn.read_to_end(&mut rest).unwrap();
    assert_eq!(rest, Vec::<u8>::new());
}

#[test]
fn a_silent_kitty_fails_at_the_deadline() {
    let dir = TempDir::new("silent");
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let (path, _rx, h) = fake_kitty(&dir, move |_| {
        // Hold the connection open, silent, until the test has its answer.
        done_rx.recv_timeout(Duration::from_secs(5)).ok();
    });
    let start = Instant::now();
    let got = Remote::new(path).call("x", &Value::Null, Duration::from_millis(50));
    let took = start.elapsed();
    done_tx.send(()).unwrap();
    assert_eq!(got, Err("no reply from kitty in time".to_string()));
    assert!(took >= Duration::from_millis(50), "{took:?}");
    assert!(took < Duration::from_millis(1000), "{took:?}");
    h.join().unwrap();
}

#[test]
fn a_kitty_dribbling_bytes_fails_at_the_overall_deadline() {
    let dir = TempDir::new("dribble");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        c.write_all(b"\x1bP@kitty-cmd").unwrap();
        // Each byte comes well inside a per-read timeout, so only an overall deadline ends
        // the call. The loop stops when the client hangs up, or after 5 s at most.
        for _ in 0..250 {
            thread::sleep(Duration::from_millis(20));
            if c.write_all(b" ").is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    let got = Remote::new(path).call("x", &Value::Null, Duration::from_millis(100));
    let took = start.elapsed();
    assert_eq!(got, Err("no reply from kitty in time".to_string()));
    assert!(took >= Duration::from_millis(100), "{took:?}");
    assert!(took < Duration::from_millis(1000), "{took:?}");
    h.join().unwrap();
}

#[test]
fn a_reply_with_no_terminator_past_the_cap_is_refused() {
    let dir = TempDir::new("flood");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        let chunk = vec![b'a'; 1024 * 1024];
        for _ in 0..17 {
            if c.write_all(&chunk).is_err() {
                break;
            }
        }
    });
    let got = Remote::new(path).call("x", &Value::Null, DEADLINE);
    assert_eq!(got, Err("kitty's reply is too large".to_string()));
    h.join().unwrap();
}
