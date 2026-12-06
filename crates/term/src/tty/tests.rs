//! Tests for `tty`. A fake `Runner` stands in for `stty`; no test touches the real terminal.

use super::{
    ENTER, LEAVE, Runner, SttyRunner, restore, run_with_deadline, save_and_raw, size, spawn_reader,
    write_all_blocking, write_all_within,
};
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::{Duration, Instant};

/// Records every call and answers from a script, one reply per call.
struct Fake {
    calls: Mutex<Vec<Vec<String>>>,
    replies: Mutex<Vec<io::Result<String>>>,
}

impl Fake {
    fn new(replies: Vec<io::Result<String>>) -> Fake {
        let calls = Mutex::new(Vec::new());
        let replies = Mutex::new(replies.into_iter().rev().collect());
        Fake { calls, replies }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }
}

impl Runner for Fake {
    fn run(&self, args: &[&str]) -> io::Result<String> {
        let args = args.iter().map(|a| (*a).to_string()).collect();
        self.calls.lock().unwrap().push(args);
        self.replies
            .lock()
            .unwrap()
            .pop()
            .unwrap_or_else(|| Ok(String::new()))
    }
}

fn failed() -> io::Error {
    io::Error::other("stty failed")
}

#[test]
fn save_and_raw_saves_first_then_switches_to_raw_and_returns_the_trimmed_state() {
    let fake = Fake::new(vec![Ok("  500:5:bf:8a3b\n".to_string()), Ok(String::new())]);
    assert_eq!(save_and_raw(&fake).unwrap(), "500:5:bf:8a3b");
    assert_eq!(fake.calls(), vec![vec!["-g"], vec!["raw", "-echo"]]);
}

#[test]
fn save_and_raw_does_not_switch_when_saving_fails() {
    let fake = Fake::new(vec![Err(failed())]);
    let err = save_and_raw(&fake).unwrap_err();
    assert_eq!(err.to_string(), "stty failed");
    assert_eq!(fake.calls(), vec![vec!["-g"]]);
}

#[test]
fn save_and_raw_reports_a_failed_switch() {
    let fake = Fake::new(vec![Ok("500:5\n".to_string()), Err(failed())]);
    assert_eq!(save_and_raw(&fake).unwrap_err().to_string(), "stty failed");
    assert_eq!(fake.calls().len(), 3);
}

#[test]
fn save_and_raw_restores_the_saved_state_when_the_switch_fails() {
    let fake = Fake::new(vec![
        Ok("500:5\n".to_string()),
        Err(failed()),
        Err(failed()),
    ]);
    assert_eq!(save_and_raw(&fake).unwrap_err().to_string(), "stty failed");
    assert_eq!(
        fake.calls(),
        vec![vec!["-g"], vec!["raw", "-echo"], vec!["500:5"]]
    );
}

#[test]
fn restore_passes_the_saved_state_as_the_only_argument() {
    let fake = Fake::new(vec![Ok("ignored\n".to_string())]);
    restore(&fake, "500:5:bf:8a3b").unwrap();
    assert_eq!(fake.calls(), vec![vec!["500:5:bf:8a3b"]]);
}

#[test]
fn restore_reports_a_runner_error() {
    let fake = Fake::new(vec![Err(failed())]);
    assert_eq!(restore(&fake, "x").unwrap_err().to_string(), "stty failed");
}

#[test]
fn size_reads_rows_then_cols_and_returns_cols_first() {
    let fake = Fake::new(vec![Ok("40 136\n".to_string())]);
    assert_eq!(size(&fake), Some((136, 40)));
    assert_eq!(fake.calls(), vec![vec!["size"]]);
}

#[test]
fn size_accepts_one_by_one() {
    let fake = Fake::new(vec![Ok("1 1\n".to_string())]);
    assert_eq!(size(&fake), Some((1, 1)));
}

#[test]
fn size_is_none_for_junk_a_zero_or_a_runner_error() {
    for reply in [
        "",
        "junk\n",
        "40\n",
        "40 136 7\n",
        "40 x\n",
        "-1 80\n",
        "70000 80\n",
    ] {
        let fake = Fake::new(vec![Ok(reply.to_string())]);
        assert_eq!(size(&fake), None, "reply {reply:?}");
    }
    for reply in ["0 80\n", "24 0\n"] {
        let fake = Fake::new(vec![Ok(reply.to_string())]);
        assert_eq!(size(&fake), None, "reply {reply:?}");
    }
    assert_eq!(size(&Fake::new(vec![Err(failed())])), None);
}

fn only(paths: &'static [&'static str]) -> impl Fn(&Path) -> bool {
    move |p: &Path| paths.iter().any(|q| p == Path::new(q))
}

#[test]
fn locate_takes_the_first_stty_on_path() {
    let exists = only(&["/nix/b/stty", "/nix/c/stty", "/bin/stty"]);
    let r = SttyRunner::locate(Some("/nix/a:/nix/b:/nix/c"), &exists).unwrap();
    assert_eq!(r.program, PathBuf::from("/nix/b/stty"));
}

#[test]
fn locate_skips_empty_and_relative_path_entries() {
    let exists = |p: &Path| p.ends_with("stty");
    let r = SttyRunner::locate(Some(":bin:./x:/opt/y"), &exists).unwrap();
    assert_eq!(r.program, PathBuf::from("/opt/y/stty"));
}

#[test]
fn locate_falls_back_to_bin_stty() {
    let exists = only(&["/bin/stty"]);
    let r = SttyRunner::locate(Some("/nix/a"), &exists).unwrap();
    assert_eq!(r.program, PathBuf::from("/bin/stty"));
    let r = SttyRunner::locate(None, &exists).unwrap();
    assert_eq!(r.program, PathBuf::from("/bin/stty"));
}

#[test]
fn locate_without_any_stty_says_it_was_not_found() {
    let err = SttyRunner::locate(Some("/nix/a:/nix/b"), &only(&[])).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
    assert!(err.to_string().contains("stty was not found"), "{err}");
    let err = SttyRunner::locate(None, &only(&[])).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::NotFound);
}

#[test]
fn run_with_deadline_returns_stdout_on_success() {
    let out = run_with_deadline("printf", &["hi"], false, Duration::from_secs(10)).unwrap();
    assert_eq!(out, "hi");
}

#[test]
fn run_with_deadline_reads_output_larger_than_a_pipe_buffer() {
    let out = run_with_deadline(
        "head",
        &["-c", "200000", "/dev/zero"],
        false,
        Duration::from_secs(10),
    );
    assert_eq!(out.unwrap().len(), 200_000);
}

#[test]
fn run_with_deadline_fails_on_a_nonzero_exit() {
    let err = run_with_deadline("false", &[], false, Duration::from_secs(10)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Other);
    assert!(err.to_string().starts_with("false exited with"), "{err}");
}

#[test]
fn run_with_deadline_fails_when_the_program_is_missing() {
    let err = run_with_deadline("/nonexistent/stty", &[], false, Duration::from_secs(10));
    assert_eq!(err.unwrap_err().kind(), io::ErrorKind::NotFound);
}

#[test]
fn run_with_deadline_kills_and_reaps_a_child_that_overruns() {
    let mut child = super::spawn("sleep", &["5"], false).unwrap();
    let pid = child.id().to_string();
    let err =
        super::wait_until(&mut child, Instant::now() + Duration::from_millis(50)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    // `kill -0` still succeeds on a zombie, so this fails unless the child was reaped.
    let probe = run_with_deadline("kill", &["-0", &pid], false, Duration::from_secs(10));
    assert!(probe.is_err(), "pid {pid} is still there");
}

#[test]
fn run_with_deadline_bounds_the_read_when_a_grandchild_holds_the_pipe() {
    let args = ["-c", "sleep 5 & echo hi"];
    let err = run_with_deadline("sh", &args, false, Duration::from_millis(200)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert!(err.to_string().starts_with("sh: "), "{err}");
}

#[test]
fn run_with_deadline_keeps_output_up_to_the_cap() {
    let cap = super::MAX_STDOUT.to_string();
    let args = ["-c", &cap, "/dev/zero"];
    let out = run_with_deadline("head", &args, false, Duration::from_secs(10)).unwrap();
    assert_eq!(out.len() as u64, super::MAX_STDOUT);
}

#[test]
fn run_with_deadline_refuses_output_past_the_cap() {
    let over = (super::MAX_STDOUT + 1).to_string();
    let args = ["-c", &over, "/dev/zero"];
    let err = run_with_deadline("head", &args, false, Duration::from_secs(10)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn run_with_deadline_refuses_output_that_is_not_utf8() {
    let err = run_with_deadline("printf", &["\\377"], false, Duration::from_secs(10));
    assert_eq!(err.unwrap_err().kind(), io::ErrorKind::InvalidData);
}

#[test]
fn stty_runner_runs_its_program_with_the_given_arguments() {
    let r = SttyRunner {
        program: PathBuf::from("printf"),
    };
    assert_eq!(r.run(&["%s|", "a", "b"]).unwrap(), "a|b|");
}

#[test]
fn run_with_deadline_times_out() {
    let err = run_with_deadline("sleep", &["5"], false, Duration::from_millis(50)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::TimedOut);
    assert!(err.to_string().contains("sleep"), "{err}");
}

#[test]
fn enter_and_leave_are_pinned() {
    assert_eq!(
        ENTER,
        b"\x1b[?1049h\x1b[?25l\x1b[?1004h\x1b[?2004h\x1b[?2048h\x1b[H\x1b[2J"
    );
    assert_eq!(
        LEAVE,
        b"\x1b[?2026l\x1b[?2048l\x1b[?2004l\x1b[?1004l\x1b[?25h\x1b[?1049l\x1b[0m"
    );
}

#[test]
fn bracketed_paste_is_turned_on_at_enter_and_off_at_leave() {
    let has = |bytes: &[u8], needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    assert!(has(ENTER, b"\x1b[?2004h"));
    assert!(!has(ENTER, b"\x1b[?2004l"));
    assert!(has(LEAVE, b"\x1b[?2004l"));
    assert!(!has(LEAVE, b"\x1b[?2004h"));
}

fn collect(rx: &mpsc::Receiver<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut got = Vec::new();
    loop {
        match rx.recv_timeout(Duration::from_secs(10)) {
            Ok(chunk) => got.push(chunk),
            Err(mpsc::RecvTimeoutError::Disconnected) => return got,
            Err(mpsc::RecvTimeoutError::Timeout) => panic!("the reader thread did not stop"),
        }
    }
}

#[test]
fn spawn_reader_sends_every_byte_then_stops_at_eof() {
    let (tx, rx) = mpsc::channel();
    let data: Vec<u8> = (0..10_000u32)
        .map(|i| u8::try_from(i % 251).unwrap())
        .collect();
    spawn_reader(Cursor::new(data.clone()), move |b| tx.send(b).is_ok()).unwrap();
    let got = collect(&rx);
    assert!(got.iter().all(|c| !c.is_empty()));
    assert_eq!(got.concat(), data);
}

/// Answers every read with one byte, forever, after an interruption first.
struct Endless {
    interrupted: bool,
}

impl Read for Endless {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.interrupted {
            self.interrupted = true;
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        buf[0] = b'k';
        Ok(1)
    }
}

#[test]
fn spawn_reader_retries_an_interrupted_read_and_stops_when_send_says_so() {
    let (tx, rx) = mpsc::channel();
    let mut left = 3;
    spawn_reader(Endless { interrupted: false }, move |b| {
        left -= 1;
        tx.send(b).is_ok() && left > 0
    })
    .unwrap();
    assert_eq!(collect(&rx), vec![b"k".to_vec(); 3]);
}

/// Fails every read.
struct Broken;

impl Read for Broken {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("gone"))
    }
}

#[test]
fn spawn_reader_stops_on_a_read_error() {
    let (tx, rx) = mpsc::channel();
    spawn_reader(Broken, move |b| tx.send(b).is_ok()).unwrap();
    assert_eq!(collect(&rx), Vec::<Vec<u8>>::new());
}

/// Claims to have read more bytes than the buffer holds.
struct Liar;

impl Read for Liar {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        Ok(buf.len() + 1)
    }
}

#[test]
fn spawn_reader_stops_rather_than_send_an_impossible_chunk() {
    let (tx, rx) = mpsc::channel();
    spawn_reader(Liar, move |b| tx.send(b).is_ok()).unwrap();
    assert_eq!(collect(&rx), Vec::<Vec<u8>>::new());
}

/// Reports that no byte is ready once, as a tty another program left non-blocking does,
/// then gives `q`.
struct NotReadyOnce {
    reads: u8,
}

impl Read for NotReadyOnce {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.reads += 1;
        match (self.reads, buf.first_mut()) {
            (1, _) => Err(io::Error::from(io::ErrorKind::WouldBlock)),
            (2, Some(first)) => {
                *first = b'q';
                Ok(1)
            }
            _ => Ok(0),
        }
    }
}

#[test]
fn spawn_reader_waits_out_a_read_that_would_block() {
    let (tx, rx) = mpsc::channel();
    spawn_reader(NotReadyOnce { reads: 0 }, move |b| tx.send(b).is_ok()).unwrap();
    assert_eq!(collect(&rx), vec![b"q".to_vec()]);
}

/// Takes at most two bytes on every second call, and says `WouldBlock` on the calls between;
/// the first flush says it too.
struct Choked {
    got: Vec<u8>,
    calls: u32,
    flushes: u32,
}

impl io::Write for Choked {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.calls += 1;
        if self.calls % 2 == 1 {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        let n = buf.len().min(2);
        self.got.extend_from_slice(buf.get(..n).unwrap_or_default());
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.flushes == 1 {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        Ok(())
    }
}

#[test]
fn write_all_blocking_finishes_a_write_that_would_block() {
    let mut out = Choked {
        got: Vec::new(),
        calls: 0,
        flushes: 0,
    };
    write_all_blocking(&mut out, b"abcde").unwrap();
    assert_eq!(out.got, b"abcde");
    assert_eq!(out.flushes, 2);
}

/// Fails every write with `kind`.
struct Refuses(io::ErrorKind);

impl io::Write for Refuses {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::from(self.0))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_all_blocking_reports_other_errors_at_once() {
    let err = write_all_blocking(&mut Refuses(io::ErrorKind::BrokenPipe), b"x").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::BrokenPipe);
}

#[test]
fn write_all_within_gives_up_on_a_write_that_never_unblocks_after_the_deadline() {
    let begun = Instant::now();
    let err = write_all_within(
        &mut Refuses(io::ErrorKind::WouldBlock),
        b"x",
        Duration::from_millis(40),
        Duration::from_millis(1),
    )
    .unwrap_err();
    let took = begun.elapsed();
    assert_eq!(err.kind(), io::ErrorKind::WouldBlock);
    assert!(took >= Duration::from_millis(40), "{took:?}");
    assert!(took < Duration::from_secs(10), "{took:?}");
}

/// Takes one byte per call, and says `WouldBlock` for `pause` first on each call.
struct Slow {
    got: Vec<u8>,
    pause: Duration,
    last: Option<Instant>,
}

impl io::Write for Slow {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let since = self.last.get_or_insert_with(Instant::now);
        if since.elapsed() < self.pause {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        self.last = None;
        self.got.extend_from_slice(buf.get(..1).unwrap_or_default());
        Ok(1)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_all_within_counts_the_deadline_from_the_last_byte_taken() {
    // Five bytes at 60 ms each take longer than the 250 ms limit in all, but never 250 ms
    // without progress.
    let mut out = Slow {
        got: Vec::new(),
        pause: Duration::from_millis(60),
        last: None,
    };
    let (limit, wait) = (Duration::from_millis(250), Duration::from_millis(1));
    write_all_within(&mut out, b"abcde", limit, wait).unwrap();
    assert_eq!(out.got, b"abcde");
}

/// Interrupts the first write and the first flush, then takes everything.
#[derive(Default)]
struct Interrupted {
    got: Vec<u8>,
    writes: u32,
    flushes: u32,
}

impl io::Write for Interrupted {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.writes += 1;
        if self.writes == 1 {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        self.got.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.flushes == 1 {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        Ok(())
    }
}

#[test]
fn write_all_blocking_retries_an_interrupted_write_and_flush() {
    let mut out = Interrupted::default();
    write_all_blocking(&mut out, b"abc").unwrap();
    assert_eq!(out.got, b"abc");
    assert_eq!((out.writes, out.flushes), (2, 2));
}

/// Takes no byte and reports none refused.
struct Zero;

impl io::Write for Zero {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Ok(0)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn write_all_blocking_fails_on_a_write_of_zero_bytes() {
    let err = write_all_blocking(&mut Zero, b"x").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::WriteZero);
}
