//! What must be left alone or survive: live windows that are not on record, a record that
//! cannot be rewritten, a lock that is never let go, and arguments the terminal would change.

use super::*;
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
