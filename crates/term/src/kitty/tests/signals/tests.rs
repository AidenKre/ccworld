//! The second-signal test: a child process, never the test runner, is signalled twice.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const CHILD: &str = "CCW_SIGNAL_CHILD";
const THIS_TEST: &str = "kitty::tests::signals::tests::child";

/// Runs only inside the child spawned below: registers the signals, announces itself, then
/// loops without acting on the flag until the second signal ends the process. On its own it
/// does nothing.
#[test]
fn child() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    let flag = Arc::new(AtomicBool::new(false));
    crate::kitty::register_signals(&flag).unwrap();
    println!("ready");
    let begun = Instant::now();
    let mut said = false;
    while begun.elapsed() < Duration::from_secs(20) {
        if flag.load(Ordering::SeqCst) && !said {
            said = true;
            println!("signalled");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn signal(pid: u32) {
    let status = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn a_second_signal_ends_a_process_whose_loop_hangs() {
    let exe = std::env::current_exe().unwrap();
    let mut child = Command::new(exe)
        .args(["--exact", THIS_TEST, "--nocapture", "--test-threads=1"])
        .env(CHILD, "1")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut wait_for = |word: &str| {
        for line in lines.by_ref() {
            // The harness prints "test <name> ... " before the first output, on the same line.
            if line.unwrap().ends_with(word) {
                return;
            }
        }
        panic!("the child ended before saying {word}");
    };
    let begun = Instant::now();
    wait_for("ready");
    signal(child.id());
    wait_for("signalled");
    signal(child.id());
    let status = child.wait().unwrap();
    assert_eq!(status.code(), Some(1));
    assert!(begun.elapsed() < Duration::from_secs(15));
}
