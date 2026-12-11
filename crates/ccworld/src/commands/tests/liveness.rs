//! Tests for how the fleet's periodic probes are started.

use super::*;
use crate::app::sources::LIVENESS_MS_PS;
use crate::testutil::{TempDir, answered};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::time::Duration;

#[test]
fn the_periodic_probe_is_asked_aside_only_where_it_costs_a_ps() {
    assert!(liveness_aside(true, None).is_none());
    let dir = TempDir::new("aside");
    let ps = dir.script("ps", "echo '42 00:05'");
    let mut ask = liveness_aside(false, Some(ps)).unwrap();
    let mut pending = ask(&[42], 100);
    let answer = answered(&mut pending);
    assert_eq!(answer, Some(BTreeMap::from([(42, 95)])));
}

#[test]
fn a_ps_still_unanswered_is_ended_before_a_signal_ends_the_process() {
    let w = World::new();
    let session = r#"{"pid":4242,"sessionId":"s1","cwd":"/work","startedAt":1}"#;
    w.dir.write(".claude/sessions/4242.json", session);
    // The first question about the session is answered; the periodic one never is.
    let env = stand_in_ps(
        &w,
        r#"case "$4" in
*4242*) if [ -e "$d/answered" ]; then echo $$ > "$d/pid.new"; /bin/mv "$d/pid.new" "$d/pid"
        exec /bin/sleep 30; fi
        : > "$d/answered"; echo "4242 00:05" ;;
esac"#,
    );
    let shared = script(vec![]);
    let open = |_: &OpenArgs| -> io::Result<Box<dyn Terminal>> { Ok(Box::new(shared.clone())) };
    let asked = w.dir.path().join("pid");
    // Each frame shown moves the clock one liveness period on; after the second, whose tick
    // asked, the signal arrives.
    let clock = || {
        let frames = shared.term.borrow().frames.len() as u64;
        if frames >= 2 && shared.term.borrow().signalled.is_none() {
            answered(|| asked.exists().then_some(()));
            shared.term.borrow_mut().signalled = Some(15);
        }
        1_700_000_000_000 + frames * LIVENESS_MS_PS
    };
    let left = RefCell::new(None);
    let at_signal = |_| {
        let pid = crate::sys::read_capped(&asked, 64).unwrap().unwrap();
        let args = ["-o", "pid=", "-p", pid.trim()];
        let wait = Duration::from_secs(5);
        let ps = crate::sys::run_with_deadline("/bin/ps", &args, None, wait).unwrap();
        *left.borrow_mut() = Some(String::from_utf8_lossy(&ps.stdout).into_owned());
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = Ctx {
        env,
        stdin: &mut io::empty(),
        stdout: &mut out,
        stderr: &mut err,
        now_ms: &clock,
        exe: PathBuf::new(),
        uid: w.uid,
        stdin_tty: true,
        stdout_tty: true,
        proc_exists: false,
        open: &open,
        end_by_signal: &at_signal,
    };
    run_args(&[], &mut ctx);
    assert_eq!(
        left.borrow().as_deref(),
        Some(""),
        "the ps outlived ccworld"
    );
}
