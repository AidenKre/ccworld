//! Tests for a switch's parent walk: where it stops, and the deadline it runs under.

use super::{FakeKitty, LS_A, Procs, Rig, switched, uid_of};
use crate::Input;
use crate::locate::ProcessInfo;
use crate::testutil::TempDir;
use crate::worker::{NO_WINDOW, StopAt, Worker, WorkerParts};
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Below the walk's own one-second deadline in `locate`, so a walk that kept its own
/// deadline would be seen with more time left than the switch had.
const SWITCH: Duration = Duration::from_millis(600);

/// A process table with no kitty environment whose parent steps each take `step`, but never
/// past the `end` they are given, as `ps` run under that deadline does. Records the time
/// each step had left.
#[derive(Clone, Default)]
struct SlowProcs {
    parents: HashMap<u32, u32>,
    step: Duration,
    left: Arc<Mutex<Vec<Duration>>>,
}

impl SlowProcs {
    fn left(&self) -> Vec<Duration> {
        self.left.lock().unwrap().clone()
    }
}

impl ProcessInfo for SlowProcs {
    fn environ(&self, _pid: u32) -> Option<String> {
        Some("claude --resume".to_string())
    }

    fn parent(&self, pid: u32, end: Instant) -> Option<u32> {
        let left = end.saturating_duration_since(Instant::now());
        self.left.lock().unwrap().push(left);
        thread::sleep(self.step.min(left));
        let parent = self.parents.get(&pid).copied();
        parent.filter(|_| Instant::now() < end)
    }
}

/// A worker whose switches have `SWITCH` in all, through the main socket `kitty`.
fn rig(kitty: &FakeKitty, dir: &TempDir, procs: &SlowProcs) -> Rig {
    let (reply, rx) = mpsc::channel();
    let clock = Arc::new(Mutex::new(Instant::now()));
    let worker = Worker::spawn(WorkerParts {
        focus_deadline: SWITCH,
        switch_deadline: SWITCH,
        remote: Ok(kitty.remote()),
        tmpdir: dir.path().to_path_buf(),
        procs: Box::new(procs.clone()),
        own_uid: uid_of(dir),
        reply,
        now: Box::new(Instant::now),
    });
    Rig { worker, rx, clock }
}

#[test]
fn every_walk_step_runs_under_the_switchs_own_deadline() {
    let dir = TempDir::new("w-one-end");
    let main = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let procs = SlowProcs {
        parents: HashMap::from([(50, 40), (40, 200)]),
        ..SlowProcs::default()
    };
    let rig = rig(&main, &dir, &procs);
    assert_eq!(rig.switch(50), switched(50, Ok(())));
    let left = procs.left();
    assert_eq!(left.len(), 2, "{left:?}");
    assert!(left.iter().all(|l| *l <= SWITCH), "{left:?}");
}

#[test]
fn a_switch_slow_at_every_step_gives_up_at_its_one_deadline() {
    let dir = TempDir::new("w-slow");
    let main = FakeKitty::serve(dir.path().join("main"), LS_A, SWITCH / 3);
    // The `ls` takes a third of the deadline and the walk four steps of a quarter each, so
    // the walk alone would take the whole deadline.
    let procs = SlowProcs {
        parents: HashMap::from([(50, 40), (40, 30), (30, 20), (20, 200)]),
        step: SWITCH / 4,
        ..SlowProcs::default()
    };
    let rig = rig(&main, &dir, &procs);
    let Input::Switched { pid: 50, result } = rig.switch(50) else {
        panic!("not the answer to the switch");
    };
    assert!(result.is_err(), "{result:?}");
    let bodies = main.bodies();
    assert!(
        bodies.iter().all(|b| !b.contains("focus-window")),
        "{bodies:?}"
    );
    let left = procs.left();
    assert!(left.iter().all(|l| *l <= SWITCH), "{left:?}");
}

#[test]
fn stop_at_hides_only_the_kitty_as_a_parent_and_passes_environments_through() {
    let mut procs = Procs::default().with(50, Some(9), None);
    procs.parents.extend([(50, 77), (60, 61)]);
    let walk = StopAt {
        procs: &procs,
        kitty: Some(77),
        end: None,
    };
    let end = Instant::now() + Duration::from_secs(60);
    assert_eq!(walk.parent(50, end), None);
    assert_eq!(walk.parent(60, end), Some(61));
    assert_eq!(walk.environ(50), procs.environ(50));
    assert!(
        walk.environ(50)
            .is_some_and(|e| e.contains("KITTY_WINDOW_ID=9"))
    );
}

#[test]
fn the_walk_stops_at_the_sessions_own_kitty() {
    let dir = TempDir::new("w-stop");
    // Kitty 77 has no socket and was started from shell 200, which is window 4 of the main
    // instance: walking past 77 would raise the window that launched it.
    let main = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let mut procs = Procs::default();
    procs
        .envs
        .insert(50, "claude KITTY_WINDOW_ID=9 KITTY_PID=77".into());
    procs.parents.extend([(50, 60), (60, 77), (77, 200)]);
    let rig = Rig::new(Ok(main.remote()), &dir, &procs);
    assert_eq!(rig.switch(50), switched(50, Err(NO_WINDOW)));
    let bodies = main.bodies();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert!(bodies[0].contains(r#""cmd":"ls""#), "{bodies:?}");
    assert_eq!(procs.parents(), 2);
}

#[test]
fn the_walk_still_reaches_a_shell_below_the_sessions_kitty() {
    let dir = TempDir::new("w-below");
    let main = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
    let mut procs = Procs::default();
    procs.envs.insert(50, "claude KITTY_PID=77".into());
    procs.parents.extend([(50, 40), (40, 200), (200, 77)]);
    let rig = Rig::new(Ok(main.remote()), &dir, &procs);
    assert_eq!(rig.switch(50), switched(50, Ok(())));
    let bodies = main.bodies();
    assert!(bodies[1].contains(r#""match":"id:4""#), "{bodies:?}");
}

#[test]
fn without_a_usable_kitty_pid_the_walk_is_not_stopped() {
    for env in ["claude", "claude KITTY_PID=abc"] {
        let dir = TempDir::new("w-nopid");
        let main = FakeKitty::serve(dir.path().join("main"), LS_A, Duration::ZERO);
        let mut procs = Procs::default();
        procs.envs.insert(50, env.into());
        procs.parents.extend([(50, 60), (60, 77), (77, 200)]);
        let rig = Rig::new(Ok(main.remote()), &dir, &procs);
        assert_eq!(rig.switch(50), switched(50, Ok(())), "{env}");
        let bodies = main.bodies();
        assert!(bodies[1].contains(r#""match":"id:4""#), "{env}: {bodies:?}");
    }
}
