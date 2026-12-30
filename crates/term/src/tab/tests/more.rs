//! What must be left alone or survive: live windows that are not on record, a record that
//! cannot be rewritten, a lock that is never let go, and arguments the terminal would change.

use super::*;
use crate::rc::encode_command;
use std::io::Cursor;

#[test]
fn a_live_marked_window_that_is_not_on_record_is_left_alone() {
    let known = "old\n50\nat noon\n";
    let live = [
        // Another session's.
        (vec![win(7, 60, &[60], Some("stray"))], known),
        // The recorded session, in a window started as another process.
        (vec![win(7, 60, &[60], Some("old"))], known),
        // The record is lost.
        (vec![win(7, 50, &[50], Some("old"))], ""),
        // A dead one beside a live one: neither is touched.
        (
            vec![win(6, 40, &[], Some("a")), win(7, 60, &[60], Some("stray"))],
            known,
        ),
    ];
    for (windows, record) in live {
        let ids: Vec<u64> = windows.iter().map(|w| w.id).collect();
        let w = World::new(windows);
        w.set_record(record);
        let got = run(&w.request(), &Procs::default(), &mut never);
        assert_eq!(got, Err(Reason::Unrecorded), "{record}");
        assert_eq!(w.commands(), ["ls"]);
        assert_eq!(w.window_ids(), ids);
        assert_eq!(w.record(), record);
    }
}

#[test]
fn a_window_whose_process_runs_behind_another_is_left_alone() {
    let w = World::new(vec![win(7, 60, &[61], Some("stray"))]);
    let got = run(&w.request(), &running(60, "at noon"), &mut never);
    assert_eq!(got, Err(Reason::Unrecorded));
    assert_eq!(w.window_ids(), [7]);
}

#[test]
fn a_window_is_not_dead_unless_that_can_be_known() {
    struct Unreadable;
    impl ProcessInfo for Unreadable {
        fn environ(&self, _pid: u32) -> Option<String> {
            None
        }
        fn parent(&self, _pid: u32, _end: Instant) -> Option<u32> {
            None
        }
    }
    let window = |pid| Window {
        id: 7,
        is_focused: false,
        pid,
        foreground_pids: Vec::new(),
        in_alternate_screen: None,
        cells: None,
        user_vars: BTreeMap::new(),
    };
    assert!(dead(&window(Some(50)), &Procs::default()));
    assert!(!dead(&window(Some(50)), &Unreadable));
    assert!(!dead(&window(None), &Procs::default()));
}

/// A record file in memory that takes `writes` writes and then none.
struct Flaky {
    data: Cursor<Vec<u8>>,
    writes: usize,
}

impl Read for Flaky {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.data.read(buf)
    }
}

impl Write for Flaky {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writes = self
            .writes
            .checked_sub(1)
            .ok_or_else(|| io::Error::other("disk full"))?;
        self.data.write(buf)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for Flaky {
    fn seek(&mut self, to: io::SeekFrom) -> io::Result<u64> {
        self.data.seek(to)
    }
}

impl Store for Flaky {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        self.data.get_mut().truncate(usize::try_from(len).unwrap());
        Ok(())
    }
}

#[test]
fn a_record_that_cannot_be_rewritten_after_the_launch_keeps_the_session() {
    let w = World::new(Vec::new());
    let remote = reach(&w.env, w.uid).unwrap();
    let mut file = Flaky {
        data: Cursor::new(Vec::new()),
        writes: 1,
    };
    let procs = Procs::default();
    let mut plan = || Ok(program("new"));
    let got = held(&w.request(), &remote, &procs, &mut plan, &mut file);
    assert_eq!(got, Ok(Outcome::Opened));
    assert_eq!(file.data.into_inner(), b"new\n\n\n");
}

#[test]
fn a_shorter_record_leaves_nothing_of_the_longer_one() {
    let w = World::new(Vec::new());
    w.set_record("a-much-longer-session-id\n50\nsome long time ago indeed\n");
    w.fake.lock().unwrap().refuse = Some("launch");
    assert!(w.ask(&Procs::default()).is_err());
    assert_eq!(w.record(), "new\n\n\n");
}

#[test]
fn a_lock_that_is_not_let_go_is_given_up_on() {
    let dir = TempDir::new("tab-lock");
    let path = dir.path().join("mark.tab");
    let first = locked(&path, LOCK_WAIT).unwrap();
    let (done, result) = mpsc::channel();
    thread::scope(|scope| {
        scope.spawn(|| {
            let got = locked(&path, Duration::from_millis(50));
            done.send(got.map(drop).map_err(|e| e.to_string())).unwrap();
        });
        let got = result.recv_timeout(Duration::from_secs(5));
        // Let go before asserting, so that a call still waiting ends.
        drop(first);
        let words = "another call has held the lock too long".to_string();
        assert_eq!(got, Ok(Err(words)));
    });
}

#[test]
fn an_argument_the_terminal_would_replace_is_refused_before_anything_is_closed() {
    let w = World::new(vec![win(7, 50, &[], Some("old"))]);
    let bad = TabProgram {
        args: vec!["@selection".into()],
        ..program("new")
    };
    let got = run(&w.request(), &Procs::default(), &mut || Ok(bad.clone()));
    let words = got.unwrap_err().to_string();
    assert!(words.contains("@selection"), "{words}");
    assert_eq!(w.commands(), ["ls"]);
    assert_eq!(w.window_ids(), [7]);
}

const TOO_LARGE: &str = "the launch is over the 60 KiB kitty is sent in one command";

#[test]
fn a_launch_too_large_to_send_is_refused_before_anything_is_closed() {
    let w = World::new(vec![win(7, 50, &[], Some("old"))]);
    w.set_record("old\n50\nat noon\n");
    // A quote is two bytes once escaped, so these are under the limit only unencoded.
    let large = TabProgram {
        args: vec!["\"".repeat(31 << 10).into()],
        ..program("new")
    };
    let got = run(&w.request(), &Procs::default(), &mut || Ok(large.clone()));
    assert_eq!(got, Err(Reason::Refused(TOO_LARGE.to_string())));
    assert_eq!(w.commands(), ["ls"]);
    assert_eq!(w.window_ids(), [7]);
    assert_eq!(w.record(), "old\n50\nat noon\n");
}

#[test]
fn a_launch_command_may_be_60_kib_and_no_more() {
    // Nothing is there, so a launch that got as far as the socket says so.
    let launch = |length: usize| {
        let args = ["x".repeat(length)];
        let tab = NewTab {
            args: &args,
            cwd: "/",
            var: "mark=1",
            env: &[],
        };
        let remote = Remote::new(PathBuf::from("/nowhere/socket"), 0);
        remote.launch_tab(&tab, CALL).unwrap_err()
    };
    let empty = r#"{"args":[""],"type":"tab","cwd":"/","var":["mark=1"],"env":[]}"#;
    let room = (60 << 10) - encode_command("launch", &parse(empty).unwrap()).len();
    let fits = launch(room);
    assert!(fits.starts_with("cannot reach kitty"), "{fits}");
    assert_eq!(launch(room + 1), TOO_LARGE);
}

#[test]
fn the_last_launch_is_read_with_when_it_was_written() {
    let dir = TempDir::new("tab-launch");
    assert_eq!(last_launch(dir.path(), MARK), None, "no record yet");
    let file = dir.path().join(format!("{MARK}.tab"));
    fs::write(&file, "sess\n4321\nat noon\n").unwrap();
    let written = fs::metadata(&file).unwrap().mtime();
    let got = last_launch(dir.path(), MARK).unwrap();
    assert_eq!(got.session, "sess");
    assert_eq!(got.pid, Some(4321));
    assert_eq!(i64::try_from(got.written_s).unwrap(), written);
    fs::write(&file, "sess\n\n\n").unwrap();
    assert_eq!(
        last_launch(dir.path(), MARK).unwrap().pid,
        None,
        "pid not known yet"
    );
    fs::write(&file, "").unwrap();
    assert_eq!(last_launch(dir.path(), MARK), None, "an empty record");
    assert_eq!(last_launch(dir.path(), "other"), None, "another mark's");
}

#[test]
fn a_marked_window_is_focused_whoever_started_it_and_nothing_is_written() {
    // Not the recorded session, and no record at all.
    let w = World::new(vec![
        win(6, 40, &[40], None),
        win(7, 60, &[60], Some("started elsewhere")),
    ]);
    assert_eq!(focus_marked(&w.request()), Ok(Outcome::Focused));
    assert_eq!(w.commands(), ["ls", "focus-window"]);
    let focus = w.payload("focus-window");
    assert_eq!(focus.get("match").and_then(Value::as_str), Some("id:7"));
    assert!(
        !w.dir.path().join("mark.tab").exists(),
        "no record, no lock"
    );
}

#[test]
fn with_no_marked_window_nothing_is_focused_opened_or_closed() {
    let w = World::new(vec![win(6, 40, &[40], None)]);
    let got = focus_marked(&w.request());
    assert_eq!(got, Err(Reason::Unmarked("mark".to_string())));
    assert_eq!(got.unwrap_err().to_string(), "no tab carries the mark mark");
    assert_eq!(w.commands(), ["ls"]);
    assert_eq!(w.window_ids(), [6]);
}

#[test]
fn a_terminal_that_cannot_be_commanded_is_no_place_to_focus() {
    let dir = TempDir::new("tab-none");
    let env = env(&dir, &[]);
    let request = TabRequest {
        env: &env,
        own_uid: 1,
        state_dir: dir.path(),
        mark: MARK,
    };
    assert_eq!(focus_marked(&request), Err(Reason::Unsupported));
}
