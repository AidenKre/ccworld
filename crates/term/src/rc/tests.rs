use super::{MAX_REPLY, NewTab, Remote, decode_reply, encode_command, tolerate_shut};
use crate::ls::{OsWindow, parse_ls};
use crate::testutil::TempDir;
use ccworld_json::{Value, parse, write::quote};
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

fn uid_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().uid()
}

fn remote_at(path: PathBuf) -> Remote {
    let uid = uid_of(&path);
    Remote::new(path, uid)
}

fn bind(path: &Path) -> UnixListener {
    UnixListener::bind(path).unwrap()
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

/// A fake kitty that serves one connection after another: `answer` gets each command and
/// gives the body of the reply to it. Returns the socket; the thread lives as long as the
/// test process.
pub(crate) fn serving_kitty(
    dir: &TempDir,
    mut answer: impl FnMut(&Value) -> String + Send + 'static,
) -> PathBuf {
    let path = dir.path().join("kitty-1");
    let listener = bind(&path);
    thread::spawn(move || {
        for conn in listener.incoming() {
            let mut conn = conn.unwrap();
            let sent = read_command(&mut conn);
            let body = sent.strip_prefix(b"\x1bP@kitty-cmd").unwrap();
            let body = body.strip_suffix(b"\x1b\\").unwrap();
            let command = parse(std::str::from_utf8(body).unwrap()).unwrap();
            conn.write_all(&frame(&answer(&command))).unwrap();
        }
    });
    path
}

const DEADLINE: Duration = Duration::from_secs(5);

#[test]
fn close_window_sends_the_expected_frame() {
    let dir = TempDir::new("close");
    let (path, rx, h) = fake_kitty(&dir, |c| {
        c.write_all(&frame(r#"{"ok":true}"#)).unwrap();
    });
    assert_eq!(remote_at(path).close_window(8, DEADLINE), Ok(()));
    let payload = parse(r#"{"match":"id:8","ignore_no_match":true}"#).unwrap();
    assert_eq!(rx.recv().unwrap(), encode_command("close-window", &payload));
    h.join().unwrap();
}

#[test]
fn launch_tab_sends_the_expected_frame_and_reports_a_refusal() {
    let dir = TempDir::new("launch");
    let (path, rx, h) = fake_kitty(&dir, |c| {
        c.write_all(&frame(r#"{"ok":false,"error":"no"}"#)).unwrap();
    });
    let args = ["/bin/agent".to_string(), "--flag".to_string()];
    let env = ["PATH=/bin".to_string()];
    let tab = NewTab {
        args: &args,
        cwd: "/srv/work",
        var: "mark=1",
        env: &env,
    };
    let got = remote_at(path).launch_tab(&tab, DEADLINE);
    assert_eq!(got, Err("kitty refused: no".to_string()));
    let payload = parse(
        r#"{"args":["/bin/agent","--flag"],"type":"tab","cwd":"/srv/work",
            "var":["mark=1"],"env":["PATH=/bin"]}"#,
    )
    .unwrap();
    assert_eq!(rx.recv().unwrap(), encode_command("launch", &payload));
    h.join().unwrap();
}

#[test]
fn focus_window_sends_the_expected_frame() {
    let dir = TempDir::new("focus");
    let (path, rx, h) = fake_kitty(&dir, |c| {
        c.write_all(&frame(r#"{"ok":true}"#)).unwrap();
    });
    let remote = remote_at(path.clone());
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
    let got = remote_at(path).focus_window(9, DEADLINE);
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
    assert_eq!(remote_at(path).ls(DEADLINE), Ok(ls_want()));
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
    let got = remote_at(path).ls(DEADLINE);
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
    assert_eq!(remote_at(path).ls(DEADLINE), Ok(ls_want()));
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
    let got = remote_at(path).call("x", &Value::Null, DEADLINE);
    assert_eq!(got, Ok(Some(Value::from("x"))));
    h.join().unwrap();
}

#[test]
fn a_connection_closed_before_the_reply_is_an_error() {
    let dir = TempDir::new("closed");
    let (path, _rx, h) = fake_kitty(&dir, |c| {
        c.write_all(b"\x1bP@kitty-cmd{\"ok\"").unwrap();
    });
    let err = remote_at(path)
        .call("x", &Value::Null, DEADLINE)
        .unwrap_err();
    assert!(err.contains("closed the connection"), "{err}");
    h.join().unwrap();
}

#[test]
fn no_socket_is_an_error_naming_kitty() {
    let dir = TempDir::new("nosock");
    let err = Remote::new(dir.path().join("kitty-1"), uid_of(dir.path()))
        .call("x", &Value::Null, DEADLINE)
        .unwrap_err();
    assert!(err.starts_with("cannot reach kitty"), "{err}");
}

#[test]
fn a_socket_that_vanished_after_open_reads_as_unreachable() {
    let dir = TempDir::new("vanished");
    let (remote, _listener) = trusted_remote(&dir);
    fs::remove_file(remote.path()).unwrap();
    let err = remote.call("x", &Value::Null, DEADLINE).unwrap_err();
    assert!(err.starts_with("cannot reach kitty"), "{err}");
}

/// Binds a socket in `dir`, checks that a call reaches it, then returns the listener (now
/// non-blocking) so a test can see whether a later call connected.
fn trusted_remote(dir: &TempDir) -> (Remote, UnixListener) {
    let path = dir.path().join("kitty-1");
    let listener = bind(&path);
    listener.set_nonblocking(true).unwrap();
    (Remote::new(path, uid_of(dir.path())), listener)
}

fn assert_untrusted_without_connecting(remote: &Remote, listener: &UnixListener) {
    let err = remote.call("x", &Value::Null, DEADLINE).unwrap_err();
    assert!(err.ends_with("is not a kitty socket of this user"), "{err}");
    let accepted = listener.accept().map(|_| ());
    assert_eq!(accepted.unwrap_err().kind(), io::ErrorKind::WouldBlock);
}

#[test]
fn a_socket_in_a_directory_that_became_writable_fails_the_next_call_without_connecting() {
    let dir = TempDir::new("dir-open");
    let (remote, listener) = trusted_remote(&dir);
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o777)).unwrap();
    assert_untrusted_without_connecting(&remote, &listener);
}

#[test]
fn a_socket_replaced_by_a_plain_file_fails_the_next_call_without_connecting() {
    let dir = TempDir::new("replaced");
    let (remote, listener) = trusted_remote(&dir);
    let path = remote.path().to_path_buf();
    fs::remove_file(&path).unwrap();
    fs::write(&path, b"").unwrap();
    assert_untrusted_without_connecting(&remote, &listener);
}

#[test]
fn a_socket_of_another_owner_fails_the_call_without_connecting() {
    let dir = TempDir::new("owner");
    let path = dir.path().join("kitty-1");
    let listener = bind(&path);
    listener.set_nonblocking(true).unwrap();
    let remote = Remote::new(path, uid_of(dir.path()) + 1);
    assert_untrusted_without_connecting(&remote, &listener);
}

#[test]
fn a_zero_deadline_fails_without_sending() {
    let dir = TempDir::new("zero");
    let path = dir.path().join("kitty-1");
    let listener = bind(&path);
    let got = remote_at(path).call("x", &Value::Null, Duration::ZERO);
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
    let got = remote_at(path).call("x", &Value::Null, Duration::from_millis(50));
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
    let got = remote_at(path).call("x", &Value::Null, Duration::from_millis(100));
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
        // One byte first, so the reads never add up to exactly MAX_REPLY: only a "more
        // than" test on the length stops the call, not an "equal to" one.
        c.write_all(b"a").unwrap();
        thread::sleep(Duration::from_millis(20));
        let chunk = vec![b'a'; 1024 * 1024];
        for _ in 0..17 {
            if c.write_all(&chunk).is_err() {
                break;
            }
        }
    });
    let got = remote_at(path).call("x", &Value::Null, DEADLINE);
    assert_eq!(got, Err("kitty's reply is too large".to_string()));
    h.join().unwrap();
}

#[test]
fn only_einval_from_a_socket_option_is_passed_over() {
    assert_eq!(tolerate_shut(Ok(())), Ok(()));
    assert_eq!(tolerate_shut(Err(io::Error::from_raw_os_error(22))), Ok(()));
    let err = tolerate_shut(Err(io::ErrorKind::OutOfMemory.into())).unwrap_err();
    assert!(err.starts_with("lost the connection to kitty"), "{err}");
}

#[test]
fn a_full_cap_without_a_terminator_fails_at_once_not_at_the_deadline() {
    let dir = TempDir::new("cap-quiet");
    let (done_tx, done_rx) = mpsc::channel::<()>();
    let (path, _rx, h) = fake_kitty(&dir, move |c| {
        c.write_all(&vec![b'a'; MAX_REPLY]).unwrap();
        // Then quiet, with the connection open, until the test has its answer.
        done_rx.recv_timeout(Duration::from_secs(10)).ok();
    });
    let start = Instant::now();
    let got = remote_at(path).call("x", &Value::Null, Duration::from_secs(5));
    let took = start.elapsed();
    done_tx.send(()).unwrap();
    assert_eq!(got, Err("kitty's reply is too large".to_string()));
    assert!(took < Duration::from_secs(3), "{took:?}");
    h.join().unwrap();
}

#[test]
fn launch_tab_sends_no_argument_that_kitty_would_replace() {
    let args = ["/bin/true", "@active-kitty-window-id"].map(String::from);
    let tab = NewTab {
        args: &args,
        cwd: "/",
        var: "mark=x",
        env: &[],
    };
    // Nothing is there, so a call that got as far as the socket would say so.
    let got = Remote::new(PathBuf::from("/nowhere/socket"), 0).launch_tab(&tab, DEADLINE);
    let want = "kitty would replace the argument @active-kitty-window-id, which starts with @";
    assert_eq!(got, Err(want.to_string()));
}
