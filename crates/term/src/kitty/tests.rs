//! Tests for `kitty`. A shared byte buffer stands in for the terminal's output, a channel
//! scripted by each test for its input, and a fake `Runner` for `stty`.

mod busy;
mod drain;
mod escape;
mod leave;
mod panic_hook;
mod resize;
mod signals;
mod stats;

use super::{Incoming, Kitty, Parts, REMOTE_OFF};
use crate::diff::diff;
use crate::textsize::PROBE;
use crate::tty::{ENTER, LEAVE, MARK, Runner, UNMARK};
use crate::{Caps, Cell, Frame, Input, Key, Notification, Rgb, Style, Terminal};
use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SAVED: &str = "500:5:bf:8a3b";
const PROBE_TIMEOUT: Duration = Duration::from_millis(30);

/// The terminal's output, kept after the `Kitty` that wrote it is dropped. Fails every
/// write while `fail` is set.
#[derive(Clone, Default)]
struct Out {
    bytes: Arc<Mutex<Vec<u8>>>,
    fail: Arc<AtomicBool>,
}

impl Out {
    fn bytes(&self) -> Vec<u8> {
        self.bytes.lock().unwrap().clone()
    }

    fn len(&self) -> usize {
        self.bytes.lock().unwrap().len()
    }

    fn failing() -> Out {
        let out = Out::default();
        out.fail.store(true, Ordering::Relaxed);
        out
    }
}

impl Write for Out {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.fail.load(Ordering::Relaxed) {
            return Err(io::Error::other("closed"));
        }
        self.bytes.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// `stty`: answers `-g` with `SAVED` and `size` with `size`; fails `raw -echo` when
/// `raw_fails`. Every call is logged with its words joined by spaces.
#[derive(Clone)]
struct Stty {
    calls: Arc<Mutex<Vec<String>>>,
    size: Option<&'static str>,
    raw_fails: bool,
}

impl Stty {
    fn new() -> Stty {
        let calls = Arc::default();
        Stty {
            calls,
            size: Some("24 80\n"),
            raw_fails: false,
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Runner for Stty {
    fn run(&self, args: &[&str]) -> io::Result<String> {
        let call = args.join(" ");
        self.calls.lock().unwrap().push(call.clone());
        match call.as_str() {
            "-g" => Ok(format!("{SAVED}\n")),
            "raw -echo" if self.raw_fails => Err(io::Error::other("raw failed")),
            "size" => self
                .size
                .map(str::to_string)
                .ok_or(io::ErrorKind::Other.into()),
            _ => Ok(String::new()),
        }
    }
}

fn parts(out: &Out, stty: &Stty) -> (Parts, Sender<Incoming>) {
    let (tx, incoming) = mpsc::channel();
    let parts = Parts {
        out: Box::new(out.clone()),
        incoming,
        runner: Box::new(stty.clone()),
        probe_timeout: PROBE_TIMEOUT,
        signalled: Arc::default(),
    };
    (parts, tx)
}

fn bytes(tx: &Sender<Incoming>, b: &[u8]) {
    tx.send(Incoming::Bytes(b.to_vec(), Instant::now()))
        .unwrap();
}

/// The cursor reports kitty sends back for `PROBE` when it scales text.
fn scaled_replies(tx: &Sender<Incoming>) {
    bytes(tx, b"\x1b[5;1R\x1b[5;3R");
    bytes(tx, b"\x1b[5;5R");
}

/// A started `Kitty` whose probe found scaled text, with its start-up output cleared.
fn started() -> (Kitty, Out, Sender<Incoming>) {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    scaled_replies(&tx);
    let kitty = Kitty::start(parts).unwrap();
    out.bytes.lock().unwrap().clear();
    (kitty, out, tx)
}

fn glyph(ch: char) -> Cell {
    let style = Style {
        fg: Rgb::new(200, 200, 200),
        bg: Rgb::new(0, 0, 40),
        bold: false,
    };
    Cell::Glyph { ch, style }
}

#[test]
fn start_saves_and_raws_then_writes_enter_and_the_probe_and_reads_the_size() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    scaled_replies(&tx);
    let kitty = Kitty::start(parts).unwrap();
    assert_eq!(out.bytes(), [ENTER, MARK, PROBE].concat());
    assert_eq!(stty.calls(), ["-g", "raw -echo", "size"]);
    assert_eq!(kitty.size(), (80, 24));
    assert_eq!(kitty.caps(), Caps { text_scale: true });
    assert_eq!(kitty.saved_mode(), Some(SAVED));
}

#[test]
fn drop_writes_leave_and_restores_the_saved_mode() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    scaled_replies(&tx);
    let kitty = Kitty::start(parts).unwrap();
    drop(kitty);
    assert_eq!(out.bytes(), [ENTER, MARK, PROBE, LEAVE, UNMARK].concat());
    assert_eq!(stty.calls(), ["-g", "raw -echo", "size", SAVED]);
}

#[test]
fn drop_does_nothing_once_the_panic_hook_put_the_terminal_back() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    let kitty = Kitty::start(parts).unwrap();
    kitty
        .restored
        .store(true, std::sync::atomic::Ordering::SeqCst);
    drop(kitty);
    assert_eq!(out.bytes(), [ENTER, MARK, PROBE].concat());
    assert_eq!(stty.calls(), ["-g", "raw -echo", "size"]);
}

#[test]
fn no_probe_reply_means_no_text_scale_after_the_probe_timeout() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    let begun = Instant::now();
    let kitty = Kitty::start(parts).unwrap();
    assert!(begun.elapsed() >= PROBE_TIMEOUT);
    assert_eq!(kitty.caps(), Caps { text_scale: false });
}

#[test]
fn replies_that_show_no_scaling_mean_no_text_scale() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    bytes(&tx, b"\x1b[5;1R\x1b[5;3R\x1b[5;4R");
    assert!(!Kitty::start(parts).unwrap().caps().text_scale);
}

#[test]
fn the_probe_stops_waiting_once_three_reports_arrived() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    let parts = Parts {
        probe_timeout: Duration::from_secs(60),
        ..parts
    };
    scaled_replies(&tx);
    // A correct probe returns in milliseconds; the 30 s margin cannot flake, and a probe
    // that waits out its 60 s fails here instead of hanging.
    let begun = Instant::now();
    let kitty = Kitty::start(parts).unwrap();
    assert!(begun.elapsed() < Duration::from_secs(30));
    assert_eq!(out.bytes(), [ENTER, MARK, PROBE].concat());
    assert!(kitty.caps().text_scale);
}

#[test]
fn input_during_the_probe_is_kept_and_a_later_report_is_dropped() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    bytes(&tx, b"j\x1b[48;30;100;600;1000t");
    tx.send(Incoming::Reply(Input::Focused { pids: vec![4] }))
        .unwrap();
    scaled_replies(&tx);
    bytes(&tx, b"\x1b[5;7Rk");
    let mut kitty = Kitty::start(parts).unwrap();
    assert!(kitty.caps().text_scale);
    let want = vec![
        Input::Key(Key::Char('j')),
        Input::Resize {
            cols: 100,
            rows: 30,
        },
        Input::Focused { pids: vec![4] },
        Input::Key(Key::Char('k')),
    ];
    assert_eq!(kitty.poll_input(Duration::from_millis(20)), want);
}

#[test]
fn a_resize_during_the_probe_wins_over_stty_size() {
    let (out, stty) = (Out::default(), Stty::new());
    let (parts, tx) = parts(&out, &stty);
    bytes(&tx, b"\x1b[48;30;100;600;1000t");
    scaled_replies(&tx);
    assert_eq!(Kitty::start(parts).unwrap().size(), (100, 30));
}

#[test]
fn a_failed_size_query_falls_back_to_80_by_24() {
    let out = Out::default();
    let stty = Stty {
        size: None,
        ..Stty::new()
    };
    let (parts, tx) = parts(&out, &stty);
    scaled_replies(&tx);
    assert_eq!(Kitty::start(parts).unwrap().size(), (80, 24));
}

#[test]
fn a_failed_raw_switch_fails_start_and_leaves_nothing_raw() {
    let out = Out::default();
    let stty = Stty {
        raw_fails: true,
        ..Stty::new()
    };
    let (parts, _tx) = parts(&out, &stty);
    let err = Kitty::start(parts).err().unwrap();
    assert_eq!(err.to_string(), "raw failed");
    assert_eq!(out.bytes(), [LEAVE, UNMARK].concat());
    assert_eq!(stty.calls(), ["-g", "raw -echo", SAVED]);
}

#[test]
fn a_failed_enter_write_fails_start_and_still_restores() {
    let (out, stty) = (Out::failing(), Stty::new());
    let (parts, _tx) = parts(&out, &stty);
    assert_eq!(Kitty::start(parts).err().unwrap().to_string(), "closed");
    assert_eq!(stty.calls().last().map(String::as_str), Some(SAVED));
}

#[test]
fn presenting_the_same_frame_twice_writes_nothing_the_second_time() {
    let (mut kitty, out, _tx) = started();
    let frame = Frame::new(4, 2, glyph('~'));
    kitty.present(&frame).unwrap();
    let mut want = Vec::new();
    diff(None, &frame, Caps { text_scale: true }, &mut want);
    assert_eq!(out.bytes(), want);
    kitty.present(&frame).unwrap();
    assert_eq!(out.len(), want.len());
}

#[test]
fn a_changed_cell_writes_exactly_the_diff() {
    let (mut kitty, out, _tx) = started();
    let first = Frame::new(4, 2, glyph('~'));
    let mut next = first.clone();
    assert!(next.set(2, 1, glyph('A')));
    kitty.present(&first).unwrap();
    let before = out.len();
    kitty.present(&next).unwrap();
    let mut want = Vec::new();
    diff(Some(&first), &next, Caps { text_scale: true }, &mut want);
    assert_eq!(out.bytes().get(before..).unwrap(), want);
}

#[test]
fn a_failed_present_reports_the_error_and_the_next_one_repaints_everything() {
    let (mut kitty, out, _tx) = started();
    let frame = Frame::new(3, 1, glyph('o'));
    out.fail.store(true, Ordering::Relaxed);
    assert_eq!(kitty.present(&frame).unwrap_err().to_string(), "closed");
    out.fail.store(false, Ordering::Relaxed);
    kitty.present(&frame).unwrap();
    let mut want = Vec::new();
    diff(None, &frame, Caps { text_scale: true }, &mut want);
    assert_eq!(out.bytes(), want);
}

#[test]
fn poll_input_decodes_keys_split_resizes_and_passes_replies_through() {
    let (mut kitty, _out, tx) = started();
    bytes(&tx, b"j\x1b[48;40;1");
    bytes(&tx, b"20;800;1200t");
    tx.send(Incoming::Reply(Input::Focused { pids: vec![3] }))
        .unwrap();
    let want = vec![
        Input::Key(Key::Char('j')),
        Input::Resize {
            cols: 120,
            rows: 40,
        },
        Input::Focused { pids: vec![3] },
    ];
    assert_eq!(kitty.poll_input(Duration::from_millis(200)), want);
    assert_eq!(kitty.size(), (120, 40));
}

#[test]
fn poll_input_returns_empty_once_the_timeout_runs_out() {
    let (mut kitty, _out, _tx) = started();
    let begun = Instant::now();
    assert_eq!(kitty.poll_input(Duration::from_millis(80)), Vec::new());
    assert!(begun.elapsed() >= Duration::from_millis(80));
}

#[test]
fn poll_input_waits_out_the_timeout_even_when_the_input_is_gone() {
    let (mut kitty, _out, tx) = started();
    drop(tx);
    let begun = Instant::now();
    assert_eq!(kitty.poll_input(Duration::from_millis(30)), Vec::new());
    assert!(begun.elapsed() >= Duration::from_millis(30));
}

#[test]
fn poll_input_with_a_zero_timeout_returns_what_is_ready() {
    let (mut kitty, _out, tx) = started();
    assert_eq!(kitty.poll_input(Duration::ZERO), Vec::new());
    bytes(&tx, b"q");
    assert_eq!(
        kitty.poll_input(Duration::ZERO),
        [Input::Key(Key::Char('q'))]
    );
}

#[test]
fn a_lone_escape_becomes_esc_once_no_byte_follows_within_the_idle_wait() {
    let (mut kitty, _out, tx) = started();
    bytes(&tx, b"\x1b");
    // Returns after the 50 ms idle wait when correct; a poll that sleeps out its 60 s fails
    // the margin.
    let begun = Instant::now();
    assert_eq!(
        kitty.poll_input(Duration::from_secs(60)),
        [Input::Key(Key::Esc)]
    );
    assert!(begun.elapsed() < Duration::from_secs(30));
}

#[test]
fn an_escape_whose_sequence_arrives_in_the_next_read_is_not_a_lone_esc() {
    let (mut kitty, _out, tx) = started();
    bytes(&tx, b"\x1b");
    bytes(&tx, b"[A");
    assert_eq!(
        kitty.poll_input(Duration::from_secs(1)),
        [Input::Key(Key::Up)]
    );
}

#[test]
fn an_escape_is_not_given_up_on_while_other_input_is_drained() {
    let (mut kitty, _out, tx) = started();
    bytes(&tx, b"j\x1b");
    assert_eq!(
        kitty.poll_input(Duration::from_secs(1)),
        [Input::Key(Key::Char('j'))]
    );
    bytes(&tx, b"[B");
    assert_eq!(
        kitty.poll_input(Duration::from_secs(1)),
        [Input::Key(Key::Down)]
    );
}

#[test]
fn an_idle_wait_clears_an_overflowed_sequence_so_later_keys_arrive() {
    let (mut kitty, _out, tx) = started();
    let mut junk = b"\x1b]99;".to_vec();
    junk.extend(std::iter::repeat_n(b'x', 5000));
    bytes(&tx, &junk);
    assert_eq!(kitty.poll_input(Duration::from_millis(120)), Vec::new());
    bytes(&tx, b"j");
    assert_eq!(
        kitty.poll_input(Duration::from_millis(200)),
        [Input::Key(Key::Char('j'))]
    );
}

#[test]
fn cursor_reports_outside_the_probe_are_dropped() {
    let (mut kitty, _out, tx) = started();
    bytes(&tx, b"\x1b[3;9Rx");
    assert_eq!(
        kitty.poll_input(Duration::from_millis(200)),
        [Input::Key(Key::Char('x'))]
    );
}

#[test]
fn focus_session_answers_at_once_that_switching_is_not_set_up() {
    let (mut kitty, _out, _tx) = started();
    assert_eq!(kitty.remote_status().as_deref(), Some(REMOTE_OFF));
    assert_eq!(REMOTE_OFF, "window switching is not set up");
    kitty.focus_session(7);
    // The answer is ready at once; a poll that sleeps out its 60 s fails the margin.
    let begun = Instant::now();
    let want = Input::Switched {
        pid: 7,
        result: Err(REMOTE_OFF.to_string()),
    };
    assert_eq!(kitty.poll_input(Duration::from_secs(60)), [want]);
    assert!(begun.elapsed() < Duration::from_secs(30));
}

#[test]
fn request_focused_gets_no_answer_while_switching_is_not_set_up() {
    let (mut kitty, _out, _tx) = started();
    kitty.request_focused(&[1, 2]);
    assert_eq!(kitty.poll_input(Duration::from_millis(20)), Vec::new());
}

#[test]
fn notify_writes_the_notification_bytes() {
    let (mut kitty, out, _tx) = started();
    let n = Notification {
        id: "s-1".to_string(),
        title: "Ship waits".to_string(),
        body: "needs a yes".to_string(),
    };
    kitty.notify(&n).unwrap();
    assert_eq!(out.bytes(), crate::notify::notification_bytes(&n).unwrap());
}

#[test]
fn notify_with_a_bad_id_fails_and_writes_nothing() {
    let (mut kitty, out, _tx) = started();
    let n = Notification {
        id: "a;b".to_string(),
        title: "t".to_string(),
        body: "b".to_string(),
    };
    let err = kitty.notify(&n).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    assert_eq!(out.len(), 0);
}

#[test]
fn poll_input_returns_as_soon_as_input_arrives_after_an_idle_wait() {
    let (mut kitty, _out, tx) = started();
    let sender = std::thread::spawn(move || {
        bytes(&tx, b"j");
        tx
    });
    // Returns in milliseconds when correct; a poll that sleeps out its 60 s fails the margin.
    let begun = Instant::now();
    assert_eq!(
        kitty.poll_input(Duration::from_secs(60)),
        [Input::Key(Key::Char('j'))]
    );
    assert!(begun.elapsed() < Duration::from_secs(30));
    assert_eq!(kitty.poll_input(Duration::ZERO), Vec::new());
    drop(sender.join().unwrap());
}
