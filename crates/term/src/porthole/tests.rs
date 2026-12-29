//! Kitty is a fake socket served by a thread in a `TempDir`, whose windows a test changes
//! under the porthole's feet; a session's environment comes from a fake table. No test
//! reaches a real kitty.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use ccworld_json::{Value, parse};

use super::*;
use crate::pane::ScreenText;
use crate::testutil::TempDir;

mod echo;
mod held;
mod scrolling;

const WAIT: Duration = Duration::from_secs(5);
const SHELL: u32 = 90;

/// What the fake kitty has: windows by id with their foreground pids, and what it was sent.
#[derive(Default)]
struct Has {
    windows: BTreeMap<u64, Vec<u32>>,
    screen: String,
    /// Every command as (name, payload).
    calls: Vec<(String, Value)>,
    /// A command of this name gets no answer.
    mute: Option<&'static str>,
    /// What `ls` says of every window's screen; `None` leaves it unsaid.
    alternate: Option<bool>,
    /// What `ls` says of every window's size; `None` leaves it unsaid.
    size: Option<(u16, u16)>,
    held: Vec<UnixStream>,
}

#[derive(Clone)]
struct Kitty(Arc<Mutex<Has>>);

impl Kitty {
    fn serve(path: &PathBuf) -> Kitty {
        let listener = UnixListener::bind(path).unwrap();
        let has = Arc::new(Mutex::new(Has::default()));
        let shared = Arc::clone(&has);
        thread::spawn(move || {
            for stream in listener.incoming() {
                answer(stream.unwrap(), &shared);
            }
        });
        Kitty(has)
    }

    fn window(&self, id: u64, pids: &[u32]) {
        self.0.lock().unwrap().windows.insert(id, pids.to_vec());
    }

    fn close(&self, id: u64) {
        self.0.lock().unwrap().windows.remove(&id);
    }

    fn shows(&self, text: &str) {
        self.0.lock().unwrap().screen = text.to_string();
    }

    fn mute(&self, cmd: &'static str) {
        self.0.lock().unwrap().mute = Some(cmd);
    }

    fn calls(&self) -> Vec<(String, Value)> {
        self.0.lock().unwrap().calls.clone()
    }

    fn names(&self) -> Vec<String> {
        self.calls().into_iter().map(|c| c.0).collect()
    }

    /// The commands that put something into a window, as `cmd match what`.
    fn sent(&self) -> Vec<String> {
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap().to_string();
        self.calls()
            .into_iter()
            .filter_map(|(cmd, p)| match cmd.as_str() {
                "send-text" => Some(format!(
                    "text {} {} {}",
                    text(&p, "match"),
                    text(&p, "bracketed_paste"),
                    text(&p, "data")
                )),
                "send-key" => {
                    let keys = p.get("keys").and_then(Value::as_array).unwrap();
                    let keys: Vec<&str> = keys.iter().map(|k| k.as_str().unwrap()).collect();
                    let key = keys.join(" ");
                    Some(format!("key {} {key}", text(&p, "match")))
                }
                _ => None,
            })
            .collect()
    }
}

fn answer(mut stream: UnixStream, has: &Arc<Mutex<Has>>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    while !buf.ends_with(b"\x1b\\") {
        let n = stream.read(&mut chunk).unwrap();
        assert!(n > 0);
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = &buf["\x1bP@kitty-cmd".len()..buf.len() - 2];
    let command = parse(std::str::from_utf8(body).unwrap()).unwrap();
    let cmd = command
        .get("cmd")
        .and_then(Value::as_str)
        .unwrap()
        .to_string();
    let payload = command.get("payload").unwrap().clone();
    let mut has = has.lock().unwrap();
    has.calls.push((cmd.clone(), payload.clone()));
    if has.mute == Some(cmd.as_str()) {
        has.held.push(stream);
        return;
    }
    let id = payload.get("match").and_then(Value::as_str);
    let id: Option<u64> = id.map(|m| m.strip_prefix("id:").unwrap().parse().unwrap());
    let reply = if id.is_some_and(|id| !has.windows.contains_key(&id)) {
        r#"{"ok":false,"error":"No matching windows"}"#.to_string()
    } else {
        match cmd.as_str() {
            "ls" => {
                let windows: Vec<String> = has
                    .windows
                    .iter()
                    .filter(|(w, _)| id.is_none_or(|id| id == **w))
                    .map(|(w, pids)| {
                        let pids: Vec<String> =
                            pids.iter().map(|p| format!(r#"{{"pid":{p}}}"#)).collect();
                        let size = has.size.map_or_else(String::new, |(c, r)| {
                            format!(r#""columns":{c},"lines":{r},"#)
                        });
                        format!(
                            r#"{{"id":{w},"pid":{SHELL},{size}{}"foreground_processes":[{}]}}"#,
                            has.alternate.map_or_else(String::new, |on| format!(
                                r#""in_alternate_screen":{on},"#
                            )),
                            pids.join(",")
                        )
                    })
                    .collect();
                let windows = windows.join(",");
                format!(
                    r#"{{"ok":true,"data":[{{"id":1,"tabs":[{{"id":2,"windows":[{windows}]}}]}}]}}"#
                )
            }
            "get-text" => {
                let text = Value::from(has.screen.as_str()).to_compact();
                format!(r#"{{"ok":true,"data":{text}}}"#)
            }
            _ => r#"{"ok":true}"#.to_string(),
        }
    };
    write!(stream, "\x1bP@kitty-cmd{reply}\x1b\\").ok();
}

/// Environments by pid.
struct Procs(HashMap<u32, String>);

impl ProcessInfo for Procs {
    fn environ(&self, pid: u32) -> Option<String> {
        self.0.get(&pid).cloned()
    }

    fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
        None
    }
}

struct Rig {
    dir: TempDir,
    kitty: Kitty,
    porthole: Porthole,
    replies: Receiver<Incoming>,
}

/// A porthole over one fake kitty, for sessions 100 and 200 whose environments name
/// windows 3 and 4.
fn rig(main_socket: bool) -> Rig {
    rig_with(main_socket, Duration::from_millis(30))
}

/// [`rig`] with a main socket, settling after `settle`.
fn rig_settling(settle: Duration) -> Rig {
    rig_with(true, settle)
}

fn rig_with(main_socket: bool, settle: Duration) -> Rig {
    let dir = TempDir::new("porthole");
    let path = dir.path().join("kitty-1");
    let kitty = Kitty::serve(&path);
    let uid = fs::metadata(dir.path()).unwrap().uid();
    let env = |w: u64| {
        format!(
            "claude KITTY_WINDOW_ID={w} KITTY_LISTEN_ON=unix:{}",
            path.display()
        )
    };
    let procs = Procs(HashMap::from([(100, env(3)), (200, env(4))]));
    let (tx, replies) = mpsc::channel();
    let porthole = Porthole::new(PortholeParts {
        remote: main_socket.then(|| Remote::new(path.clone(), uid)),
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(procs),
        own_uid: uid,
        reply: tx,
        deadline: Duration::from_millis(300),
        settle,
    });
    kitty.window(3, &[100]);
    kitty.window(4, &[200]);
    kitty.shows("hello\r\n");
    Rig {
        dir,
        kitty,
        porthole,
        replies,
    }
}

impl Rig {
    fn next(&self) -> Input {
        match self.replies.recv_timeout(WAIT).unwrap() {
            Incoming::Reply(input) => input,
            other @ Incoming::Bytes(..) => panic!("{other:?}"),
        }
    }

    /// Reads `pid`'s window, which must work, and gives its screen.
    fn look(&mut self, pid: u32) -> ScreenText {
        self.porthole.read(pid);
        match self.next() {
            Input::Screen { pid: p, result } if p == pid => result.unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn refusal(&mut self, pid: u32) -> &'static str {
        self.porthole.read(pid);
        match self.next() {
            Input::Screen { result, .. } => result.unwrap_err(),
            other => panic!("{other:?}"),
        }
    }

    fn not_sent(&self) -> &'static str {
        match self.next() {
            Input::SendFailed { why, .. } => why,
            other => panic!("{other:?}"),
        }
    }

    /// The screen read after a send settled.
    fn echo(&self) -> ScreenText {
        match self.next() {
            Input::Screen { result, .. } => result.unwrap(),
            other => panic!("{other:?}"),
        }
    }
}

fn words(screen: &ScreenText) -> String {
    screen.rows[0].iter().filter_map(|c| c.ch).collect()
}

fn key(k: Key) -> Typed {
    Typed::Key(k)
}

#[test]
fn a_read_asks_for_the_pids_own_window_by_id_and_checks_it_each_time() {
    let mut rig = rig(true);
    let screen = rig.look(100);
    assert_eq!(words(&screen), "hello");
    assert_eq!(rig.look(100).window, screen.window);
    assert_eq!(rig.kitty.names(), ["ls", "get-text", "ls", "get-text"]);
    for (cmd, payload) in rig.kitty.calls() {
        let matching = payload.get("match").and_then(Value::as_str);
        assert_eq!(matching, Some("id:3"), "{cmd}");
    }
    let (_, get) = &rig.kitty.calls()[1];
    for member in ["ansi", "cursor", "wrap_markers"] {
        assert_eq!(
            get.get(member).and_then(Value::as_bool),
            Some(true),
            "{member}"
        );
    }
    assert_eq!(get.get("extent").and_then(Value::as_str), Some("screen"));
}

#[test]
fn a_window_that_went_or_lost_the_pid_is_said_so_and_never_read() {
    for change in [
        |k: &Kitty| k.close(3),
        // The session stopped or ended, and its shell is in front again.
        |k: &Kitty| k.window(3, &[SHELL]),
    ] {
        let mut rig = rig(true);
        rig.look(100);
        change(&rig.kitty);
        let reads = rig.kitty.names().len();
        assert_eq!(rig.refusal(100), WINDOW_GONE);
        assert_eq!(rig.kitty.names()[reads..], ["ls"]);
        // No window has it now, not even the one its environment names.
        assert_eq!(rig.refusal(100), NO_WINDOW);
        assert_eq!(
            rig.kitty
                .names()
                .iter()
                .filter(|c| *c == "get-text")
                .count(),
            1
        );
    }
}

#[test]
fn a_session_found_again_has_a_new_window_number() {
    let mut rig = rig(true);
    let first = rig.look(100);
    rig.kitty.close(3);
    rig.refusal(100);
    rig.kitty.window(9, &[100]);
    assert_ne!(rig.look(100).window, first.window);
}

#[test]
fn a_session_under_a_multiplexer_or_without_a_socket_is_refused() {
    let mut rig = rig(true);
    // Pid 300 has no environment and sits in no window.
    assert_eq!(rig.refusal(300), NO_WINDOW);
    let mut rig = self::rig(false);
    assert_eq!(rig.refusal(300), REMOTE_IS_OFF);
    // Its own socket still serves a session without a main one.
    rig.look(100);
}

#[test]
fn a_kitty_that_does_not_answer_is_said_so_without_its_words() {
    let mut rig = rig(true);
    rig.kitty.mute("get-text");
    assert_eq!(rig.refusal(100), NO_ANSWER);
}

#[test]
fn keys_and_pastes_reach_that_window_in_order_and_once() {
    let mut rig = rig(true);
    let window = rig.look(100).window;
    for what in [
        key(Key::Char('h')),
        key(Key::Char('é')),
        key(Key::Enter),
        key(Key::Tab),
        key(Key::BackTab),
        key(Key::Esc),
        key(Key::Backspace),
        key(Key::Up),
        key(Key::Down),
        key(Key::Left),
        key(Key::Right),
        key(Key::PageUp),
        key(Key::PageDown),
        key(Key::End),
        key(Key::CtrlC),
        key(Key::Ctrl('a')),
        key(Key::Ctrl(']')),
        Typed::Paste("a\nb\tc\x1b[201~\x03\r".to_string()),
    ] {
        rig.porthole.send(100, window, what);
    }
    rig.echo();
    let paste = format!("base64:{}", crate::graphics::base64(b"a\nb\tc[201~\r"));
    let sent = rig.kitty.sent();
    let got: Vec<&str> = sent.iter().map(String::as_str).collect();
    assert_eq!(
        got,
        [
            "text id:3 disable base64:aA==",
            "text id:3 disable base64:w6k=",
            "key id:3 enter",
            "key id:3 tab",
            "key id:3 shift+tab",
            "key id:3 escape",
            "key id:3 backspace",
            "key id:3 up",
            "key id:3 down",
            "key id:3 left",
            "key id:3 right",
            "key id:3 page_up",
            "key id:3 page_down",
            "key id:3 end",
            "key id:3 ctrl+c",
            "key id:3 ctrl+a",
            &format!("text id:3 auto {paste}"),
        ]
    );
    // Every send was checked for the window and the pid first.
    let names = rig.kitty.names();
    for (at, name) in names.iter().enumerate() {
        if name.starts_with("send-") {
            assert_eq!(names[at - 1], "ls", "{names:?}");
        }
    }
}

#[test]
fn nothing_is_sent_to_a_window_that_went_or_holds_another_pid() {
    for change in [
        |k: &Kitty| k.close(3),
        |k: &Kitty| k.window(3, &[SHELL]),
        |k: &Kitty| k.window(3, &[200]),
    ] {
        let mut rig = rig(true);
        let window = rig.look(100).window;
        change(&rig.kitty);
        rig.porthole.send(100, window, key(Key::Char('y')));
        rig.porthole.send(100, window, key(Key::Enter));
        assert_eq!(rig.not_sent(), WINDOW_GONE);
        assert_eq!(rig.not_sent(), MOVED);
        assert_eq!(rig.kitty.sent(), Vec::<String>::new());
    }
}

#[test]
fn a_send_for_another_screen_than_the_bound_one_goes_nowhere() {
    let mut rig = rig(true);
    let first = rig.look(100).window;
    let second = rig.look(200).window;
    assert_ne!(first, second);
    // The box showed session 100; the thread has since bound to 200's window.
    rig.porthole.send(100, first, key(Key::Enter));
    assert_eq!(rig.not_sent(), MOVED);
    // And an old number of the right pid is refused too.
    let third = rig.look(200).window;
    rig.porthole.send(200, third + 1, key(Key::Enter));
    assert_eq!(rig.not_sent(), MOVED);
    rig.porthole.close();
    rig.porthole.send(200, third, key(Key::Enter));
    assert_eq!(rig.not_sent(), MOVED);
    assert_eq!(rig.kitty.sent(), Vec::<String>::new());
}

#[test]
fn a_send_that_fails_is_not_tried_again_and_stops_those_behind_it() {
    let mut rig = rig(true);
    let window = rig.look(100).window;
    rig.kitty.mute("send-text");
    rig.porthole.send(100, window, key(Key::Char('a')));
    rig.porthole.send(100, window, key(Key::Enter));
    assert_eq!(rig.not_sent(), NO_ANSWER);
    assert_eq!(rig.not_sent(), MOVED);
    assert_eq!(rig.kitty.sent().len(), 1);
}

#[test]
fn a_paste_too_long_for_one_command_is_not_sent_at_all() {
    let mut rig = rig(true);
    let window = rig.look(100).window;
    rig.porthole
        .send(100, window, Typed::Paste("x".repeat(MAX_PASTE + 1)));
    assert_eq!(rig.not_sent(), PASTE_TOO_LONG);
    assert_eq!(rig.kitty.sent(), Vec::<String>::new());
}

#[test]
fn the_screen_is_read_again_once_after_keys_and_not_on_its_own() {
    let mut rig = rig(true);
    let window = rig.look(100).window;
    rig.kitty.shows("typed\r\n");
    rig.porthole.send(100, window, key(Key::Char('t')));
    assert_eq!(words(&rig.echo()), "typed");
    let quiet = rig.replies.recv_timeout(Duration::from_millis(150));
    assert!(quiet.is_err(), "{quiet:?}");
}

#[test]
fn a_porthole_that_was_never_opened_has_no_thread() {
    let mut rig = rig(true);
    rig.porthole.close();
    assert!(rig.porthole.requests.is_none());
    assert_eq!(rig.kitty.names(), Vec::<String>::new());
}
