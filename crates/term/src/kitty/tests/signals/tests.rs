//! Tests that signal a child process: the test runner itself never registers a handler and
//! never raises a signal. The child is this test binary, run on `child` only.

use signal_hook::consts::{SIGHUP, SIGQUIT, SIGTERM};
use std::io::{BufRead, BufReader, Lines};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const CHILD: &str = "CCW_SIGNAL_CHILD";
const THIS_TEST: &str = "kitty::tests::signals::tests::child";

/// Runs only inside a child spawned below, in the mode the environment names. `open` builds
/// its `Parts` the way `open` does and exits normally once the flag is set; `hang` registers
/// the signals and keeps looping, so only a second signal can end it, and prints the number
/// `first_signal` gives each time it changes. On its own it does nothing. `die` ends the
/// process through `end_by_signal`, with no handler registered.
#[test]
fn child() {
    let Ok(mode) = std::env::var(CHILD) else {
        return;
    };
    if mode == "die" {
        crate::end_by_signal(SIGHUP);
        return;
    }
    let (_tx, incoming) = std::sync::mpsc::channel();
    let flag = if mode == "open" {
        let stty = Box::new(super::Stty::new());
        crate::kitty::Parts::stdout(incoming, stty)
            .unwrap()
            .signalled
    } else {
        let flag = std::sync::Arc::default();
        crate::kitty::register_signals(&flag).unwrap();
        flag
    };
    println!("ready");
    let begun = Instant::now();
    let first = std::sync::OnceLock::new();
    let mut said = None;
    while begun.elapsed() < Duration::from_secs(20) {
        let number = if mode == "open" {
            i32::try_from(flag.load(Ordering::SeqCst))
                .ok()
                .filter(|n| *n != 0)
        } else {
            crate::kitty::first_signal(&flag, &first)
        };
        if number.is_some() && number != said {
            said = number;
            println!("signalled {}", number.unwrap_or(0));
            if mode == "open" {
                return;
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn spawn(mode: &str) -> (Child, Lines<BufReader<ChildStdout>>) {
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(exe)
        .args(["--exact", THIS_TEST, "--nocapture", "--test-threads=1"])
        .env(CHILD, mode)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    (child, lines)
}

/// Reads the child's output until a line ends with `word`. The harness prints "test <name>
/// ... " before the first output, on the same line.
fn wait_for(lines: &mut Lines<BufReader<ChildStdout>>, word: &str) {
    for line in lines.by_ref() {
        if line.unwrap().ends_with(word) {
            return;
        }
    }
    panic!("the child ended before saying {word}");
}

fn signal(child: &Child, name: &str) {
    let status = Command::new("kill")
        .args([&format!("-{name}"), &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn each_termination_signal_sets_the_flag_open_registers_and_the_child_ends_normally() {
    for (number, name) in [(SIGTERM, "TERM"), (SIGHUP, "HUP"), (SIGQUIT, "QUIT")] {
        let (mut child, mut lines) = spawn("open");
        wait_for(&mut lines, "ready");
        signal(&child, name);
        wait_for(&mut lines, &format!("signalled {number}"));
        let status = child.wait().unwrap();
        assert_eq!(status.code(), Some(0), "signal {number} ({name})");
    }
}

#[test]
fn a_second_signal_ends_a_process_whose_loop_hangs() {
    let begun = Instant::now();
    let (mut child, mut lines) = spawn("hang");
    wait_for(&mut lines, "ready");
    signal(&child, "TERM");
    wait_for(&mut lines, &format!("signalled {SIGTERM}"));
    signal(&child, "TERM");
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(begun.elapsed() < Duration::from_secs(15));
}

#[test]
fn a_second_signal_of_another_kind_leaves_the_loop_to_restore_the_terminal() {
    let (mut child, mut lines) = spawn("hang");
    wait_for(&mut lines, "ready");
    signal(&child, "TERM");
    wait_for(&mut lines, &format!("signalled {SIGTERM}"));
    signal(&child, "HUP");
    std::thread::sleep(Duration::from_millis(300));
    let alive = child.try_wait().unwrap().is_none();
    // Only a repeat of the same kind may end it; this also stops the child at the end.
    signal(&child, "TERM");
    let status = child.wait().unwrap();
    assert!(alive, "a different signal ended the process: {status:?}");
    assert_eq!(status.code(), Some(1));
    // The HUP's number, stored over the TERM's, must not become the one reported.
    let rest: Vec<String> = lines.map(Result::unwrap).collect();
    let hup = format!("signalled {SIGHUP}");
    assert!(!rest.iter().any(|l| l.ends_with(&hup)), "{rest:?}");
}

#[test]
fn end_by_signal_kills_the_process_by_that_signal() {
    use std::os::unix::process::ExitStatusExt;
    let (mut child, _lines) = spawn("die");
    let status = child.wait().unwrap();
    assert_eq!(status.signal(), Some(SIGHUP));
}
