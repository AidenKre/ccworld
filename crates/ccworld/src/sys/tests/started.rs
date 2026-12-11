//! Tests for a process started and collected later.

use super::*;
use crate::testutil::answered;

/// Whether `ps` still knows the process `pid`.
fn known(pid: u32) -> bool {
    let args = ["-o", "stat=", "-p", &pid.to_string()];
    let ps = run_with_deadline("ps", &args, None, LONG).unwrap();
    !ps.stdout.is_empty()
}

#[test]
fn a_started_process_is_not_waited_for_and_is_collected_once_it_ends() {
    let mut started = start("cat", &[], Some(b"fed in"), LONG).unwrap();
    let ran = answered(|| started.try_finish()).unwrap();
    assert_eq!(
        (ran.status, ran.stdout.as_slice()),
        (Some(0), &b"fed in"[..])
    );
    assert!(started.ran() > Duration::ZERO);

    let mut slow = start("sleep", &["30"], None, LONG).unwrap();
    assert!(slow.try_finish().is_none());
    assert_eq!(slow.ran(), Duration::ZERO);
}

#[test]
fn dropping_a_started_process_leaves_nothing_behind() {
    let started = start("sleep", &["30"], None, LONG).unwrap();
    let pid = started.child.id();
    assert!(known(pid));
    drop(started);
    assert!(!known(pid), "still there, running or a zombie");
}

#[test]
fn a_started_process_past_its_deadline_is_a_time_out() {
    for script in ["exec sleep 30", "sleep 1 & echo x"] {
        let mut started = start("sh", &["-c", script], None, SHORT).unwrap();
        let err = answered(|| started.try_finish()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::TimedOut, "{script}");
    }
}
