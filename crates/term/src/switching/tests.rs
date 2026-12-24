//! Tests for `switching`, with made-up environments and sockets in a `TempDir`.

use super::*;
use crate::testutil::TempDir;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;

fn env_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect()
}

fn uid_of(dir: &TempDir) -> u32 {
    std::fs::metadata(dir.path()).unwrap().uid()
}

#[test]
fn inside_a_kitty_that_does_not_listen_both_lines_and_a_restart_are_named() {
    let dir = TempDir::new("sw-off");
    let tmp = dir.path().to_str().unwrap();
    for (name, value) in [("KITTY_WINDOW_ID", "1"), ("TERM", "xterm-kitty")] {
        let env = env_of(&[(name, value), ("TMPDIR", tmp)]);
        let step = switching_step(&env, uid_of(&dir)).unwrap();
        assert!(step.contains("allow_remote_control socket-only"), "{step}");
        assert!(step.contains("listen_on unix:kitty"), "{step}");
        assert!(step.contains("quit kitty and start it again"), "{step}");
        assert!(!step.contains("not a kitty window"), "{step}");
    }
}

#[test]
fn outside_kitty_the_step_says_where_ccworld_runs() {
    let dir = TempDir::new("sw-out");
    let env = env_of(&[("TMPDIR", dir.path().to_str().unwrap())]);
    let step = switching_step(&env, uid_of(&dir)).unwrap();
    assert!(step.contains("not a kitty window"), "{step}");
    assert!(step.contains("listen_on unix:kitty"), "{step}");
}

#[test]
fn a_socket_that_answers_the_lookup_leaves_nothing_to_do() {
    let dir = TempDir::new("sw-on");
    let path = dir.path().join("k");
    let _listener = UnixListener::bind(&path).unwrap();
    let address = format!("unix:{}", path.display());
    let env = env_of(&[("KITTY_WINDOW_ID", "1"), ("KITTY_LISTEN_ON", &address)]);
    assert_eq!(switching_step(&env, uid_of(&dir)), None);
}
