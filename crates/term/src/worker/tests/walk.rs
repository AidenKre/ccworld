//! Tests for a switch's parent walk: where it stops, and the deadline it runs under.

use super::{FakeKitty, LS_A, Procs, Rig, switched};
use crate::locate::ProcessInfo;
use crate::testutil::TempDir;
use crate::worker::{NO_WINDOW, StopAt};
use std::time::{Duration, Instant};

#[test]
fn stop_at_hides_only_the_kitty_as_a_parent_and_passes_environments_through() {
    let mut procs = Procs::default().with(50, Some(9), None);
    procs.parents.extend([(50, 77), (60, 61)]);
    let walk = StopAt {
        procs: &procs,
        kitty: Some(77),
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
