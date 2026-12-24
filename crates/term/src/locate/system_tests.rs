//! Tests for `locate` that touch the machine: sockets bound in a temporary directory, a
//! hand-written `/proc` tree, and `ps` and `/proc` asked about this test process's parent and
//! one variable of its environment whose value is known when the test is compiled.

use super::tests::{later, no_env};
use super::{
    KittyEnv, ProcessInfo, SUN_PATH, SystemProcesses, instance_socket, kitty_env, parse_environ,
    parse_ps_env, window_for,
};
use crate::testutil::TempDir;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A fake `ps`: the program and the arguments that go before the ones asked for.
fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(ToString::to_string).collect()
}

/// The machine's `ps`, from the directories every supported system keeps it in.
fn real_ps() -> Option<PathBuf> {
    crate::tty::find_program("ps", Some("/bin:/usr/bin"), &|p| p.is_file())
}

fn uid_of(dir: &TempDir) -> u32 {
    fs::metadata(dir.path()).unwrap().uid()
}

fn env_socket(listen_on: Option<String>, kitty_pid: Option<u32>) -> KittyEnv {
    KittyEnv {
        window_id: None,
        listen_on,
        kitty_pid,
    }
}

#[test]
fn instance_socket_uses_a_trusted_unix_listen_address() {
    let dir = TempDir::new("loc-listen");
    let path = dir.path().join("k");
    let _l = UnixListener::bind(&path).unwrap();
    let env = env_socket(Some(format!("unix:{}", path.display())), None);
    let uid = uid_of(&dir);
    assert_eq!(instance_socket(&env, dir.path(), uid), Some(path));
    assert_eq!(instance_socket(&env, dir.path(), uid + 1), None);
}

#[test]
fn instance_socket_falls_back_to_the_kitty_pid_socket() {
    let dir = TempDir::new("loc-pid");
    let by_pid = dir.path().join("kitty-42");
    let _l = UnixListener::bind(&by_pid).unwrap();
    let uid = uid_of(&dir);
    let tcp = env_socket(Some("tcp:localhost:1".into()), Some(42));
    assert_eq!(instance_socket(&tcp, dir.path(), uid), Some(by_pid.clone()));
    let abstract_name = env_socket(Some("unix:@kitty".into()), Some(42));
    assert_eq!(
        instance_socket(&abstract_name, dir.path(), uid),
        Some(by_pid)
    );
    assert_eq!(instance_socket(&tcp, dir.path(), uid + 1), None);
}

#[test]
fn instance_socket_skips_what_is_not_a_socket() {
    let dir = TempDir::new("loc-file");
    let file = dir.write("kitty-42", "not a socket");
    let env = env_socket(Some(format!("unix:{}", file.display())), Some(42));
    assert_eq!(instance_socket(&env, dir.path(), uid_of(&dir)), None);
    let nothing = env_socket(None, None);
    assert_eq!(instance_socket(&nothing, dir.path(), uid_of(&dir)), None);
}

#[test]
fn instance_socket_refuses_a_relative_path() {
    let dir = TempDir::new("loc-rel");
    let sock = dir.path().join("s");
    let _l = UnixListener::bind(&sock).unwrap();
    // The same socket reached from the working directory by a relative path, so only the
    // absolute-path rule can refuse it.
    let cwd = std::env::current_dir().unwrap();
    let up = "../".repeat(cwd.components().count() - 1);
    let rel = format!("{up}{}", sock.display().to_string().trim_start_matches('/'));
    assert!(Path::new(&rel).exists());
    let env = env_socket(Some(format!("unix:{rel}")), None);
    assert_eq!(instance_socket(&env, dir.path(), uid_of(&dir)), None);
}

/// A path to `<dir>/s` padded with extra slashes to exactly `len` bytes.
fn padded_to(dir: &Path, len: usize) -> String {
    let base = format!("{}/", dir.display());
    format!("{base}{}s", "/".repeat(len - base.len() - 1))
}

#[test]
fn instance_socket_drops_a_path_too_long_for_sun_path() {
    let dir = TempDir::new("loc-long");
    let _l = UnixListener::bind(dir.path().join("s")).unwrap();
    let uid = uid_of(&dir);
    let fits = padded_to(dir.path(), SUN_PATH - 1);
    let env = env_socket(Some(format!("unix:{fits}")), None);
    assert_eq!(
        instance_socket(&env, dir.path(), uid),
        Some(PathBuf::from(fits))
    );
    let too_long = padded_to(dir.path(), SUN_PATH);
    let env = env_socket(Some(format!("unix:{too_long}")), None);
    assert_eq!(instance_socket(&env, dir.path(), uid), None);
}

#[test]
fn sun_path_matches_the_platform() {
    let want = if cfg!(target_os = "linux") { 108 } else { 104 };
    assert_eq!(SUN_PATH, want);
}

#[test]
fn system_processes_pick_proc_only_when_it_exists() {
    let with = SystemProcesses::new(true, Some(Path::new("/x/ps")));
    assert_eq!(with.proc_root, Some(PathBuf::from("/proc")));
    assert_eq!(with.ps, ["/x/ps"]);
    let without = SystemProcesses::new(false, None);
    assert_eq!(without.proc_root, None);
    assert_eq!(without.ps, Vec::<String>::new());
}

#[test]
fn without_ps_nothing_is_known_about_any_process() {
    let procs = SystemProcesses::new(false, None);
    let own = std::process::id();
    assert_eq!(procs.environ(own), None);
    assert_eq!(procs.parent(own, later()), None);
    assert_eq!(procs.started(&[own], later()), HashMap::new());
}

fn proc_tree(dir: &TempDir) -> SystemProcesses {
    SystemProcesses {
        proc_root: Some(dir.path().to_path_buf()),
        ps: Vec::new(),
    }
}

#[test]
fn system_processes_read_a_proc_tree() {
    let dir = TempDir::new("loc-proc");
    dir.write("77/environ", "A=1\0KITTY_WINDOW_ID=4\0");
    dir.write("77/stat", "77 (claude) S 76 77 77 0");
    let procs = proc_tree(&dir);
    let env = kitty_env(77, &procs);
    assert_eq!(env.window_id, Some(4));
    assert_eq!(procs.parent(77, later()), Some(76));
    assert_eq!(procs.environ(78), None);
    assert_eq!(procs.parent(78, later()), None);
}

#[test]
fn system_processes_read_start_times_from_a_proc_tree() {
    let dir = TempDir::new("loc-start");
    let fields: Vec<String> = (3..=21).map(|n| n.to_string()).collect();
    dir.write(
        "77/stat",
        &format!("77 (a) b) {} 4242 99", fields.join(" ")),
    );
    dir.write("78/stat", "78 (sh) S 1");
    let got = proc_tree(&dir).started(&[77, 78, 79], later());
    assert_eq!(got, HashMap::from([(77, "4242".to_string())]));
}

#[test]
fn ps_reads_all_start_times_in_one_call() {
    // Answers only when asked for exactly pids 10 and 11, in one list.
    let procs = SystemProcesses {
        proc_root: None,
        ps: words(&[
            "/bin/sh",
            "-c",
            r#"[ "$1 $2 $3 $4" = "-o pid=,lstart= -p 10,11" ] && printf ' 10 Sat\n 11 Sun\n'"#,
            "sh",
        ]),
    };
    let got = procs.started(&[10, 11], later());
    let want = HashMap::from([(10, "Sat".to_string()), (11, "Sun".to_string())]);
    assert_eq!(got, want);
    assert_eq!(procs.started(&[10], later()), HashMap::new());
}

#[test]
fn ps_is_not_run_for_no_pids() {
    let procs = SystemProcesses {
        proc_root: None,
        ps: words(&["/bin/sh", "-c", "echo 1 Sat", "sh"]),
    };
    assert_eq!(procs.started(&[], later()), HashMap::new());
}

#[test]
fn system_processes_read_this_process_start_time() {
    let own = std::process::id();
    for procs in [
        SystemProcesses::new(Path::new("/proc/self").exists(), real_ps().as_deref()),
        SystemProcesses::new(false, real_ps().as_deref()),
    ] {
        let got = procs.started(&[own], later());
        assert!(got.get(&own).is_some_and(|t| !t.is_empty()), "{got:?}");
        assert_eq!(procs.started(&[own], later()), got);
    }
}

/// An environment of exactly `n` bytes that ends with `KITTY_WINDOW_ID=4`.
fn environ_of_size(n: usize) -> String {
    let tail = "KITTY_WINDOW_ID=4\0";
    format!("P={}\0{tail}", "x".repeat(n - tail.len() - 3))
}

#[test]
fn a_proc_file_of_one_mib_is_read_and_one_byte_more_is_not() {
    let dir = TempDir::new("loc-cap");
    dir.write("5/environ", &environ_of_size(1_048_576));
    dir.write("6/environ", &environ_of_size(1_048_577));
    let procs = proc_tree(&dir);
    assert_eq!(procs.environ(5).map(|e| e.len()), Some(1_048_576));
    assert_eq!(kitty_env(5, &procs).window_id, Some(4));
    assert_eq!(procs.environ(6), None);
    assert_eq!(kitty_env(6, &procs), no_env());
}

#[test]
fn a_slow_ps_cannot_stretch_the_walk_past_its_deadline() {
    // Each step answers pid + 1 after 0.3 s, so 32 steps with a second each would take 9.6 s.
    let procs = SystemProcesses {
        proc_root: None,
        ps: words(&["/bin/sh", "-c", "sleep 0.3; echo $(($4 + 1))", "sh"]),
    };
    let start = Instant::now();
    assert_eq!(window_for(1000, &no_env(), &[], Some(&procs)), None);
    let took = start.elapsed();
    let ok = took >= Duration::from_millis(900) && took < Duration::from_millis(2500);
    assert!(ok, "{took:?}");
}

/// What the real environment text says `name` is, read with the parser its form needs.
fn value_in(env: &str, name: &str) -> Option<String> {
    if env.contains('\0') {
        parse_environ(env.as_bytes(), name)
    } else {
        parse_ps_env(env, name)
    }
}

// The known variable is `CARGO_PKG_NAME`, which cargo puts in the environment of every test
// process it starts; `env!` gives the expected value at compile time, so the test reads no
// environment of its own. A spawned probe would not do: macOS's `ps -E` shows no
// environment for Apple's own binaries such as `/bin/sleep`.

#[test]
fn system_processes_read_a_known_variable_of_this_process() {
    let procs = SystemProcesses::new(Path::new("/proc/self").exists(), real_ps().as_deref());
    let env = procs.environ(std::process::id());
    let got = env.as_deref().and_then(|e| value_in(e, "CARGO_PKG_NAME"));
    assert_eq!(got.as_deref(), Some(env!("CARGO_PKG_NAME")));
}

#[test]
fn system_processes_read_this_process_parent() {
    let own = std::process::id();
    let procs = SystemProcesses::new(Path::new("/proc/self").exists(), real_ps().as_deref());
    let parent = procs.parent(own, later());
    assert_eq!(parent, Some(std::os::unix::process::parent_id()));
}

#[test]
fn ps_reads_this_process_parent() {
    let own = std::process::id();
    let procs = SystemProcesses::new(false, real_ps().as_deref());
    let parent = procs.parent(own, later());
    assert_eq!(parent, Some(std::os::unix::process::parent_id()));
}

#[test]
fn ps_reads_a_known_variable_of_this_process_on_macos() {
    // Only macOS's ps prints the environment with -E.
    if cfg!(target_os = "macos") {
        let env = SystemProcesses::new(false, real_ps().as_deref()).environ(std::process::id());
        let got = env
            .as_deref()
            .and_then(|e| parse_ps_env(e, "CARGO_PKG_NAME"));
        assert_eq!(got.as_deref(), Some(env!("CARGO_PKG_NAME")));
    }
}

#[test]
fn ps_of_a_missing_pid_gives_none() {
    let procs = SystemProcesses::new(false, real_ps().as_deref());
    assert_eq!(procs.parent(u32::MAX - 1, later()), None);
}

#[test]
fn system_processes_read_the_terminal_from_the_first_descriptor() {
    let dir = TempDir::new("loc-tty");
    for (pid, target) in [(77, "/dev/pts/3"), (78, "/dev/null"), (79, "pipe:[9]")] {
        let fds = dir.path().join(format!("{pid}/fd"));
        std::fs::create_dir_all(&fds).unwrap();
        std::os::unix::fs::symlink(target, fds.join("0")).unwrap();
    }
    let procs = proc_tree(&dir);
    assert_eq!(procs.tty(77), Some("pts/3".to_string()));
    assert_eq!(procs.tty(78), None);
    assert_eq!(procs.tty(79), None);
    assert_eq!(procs.tty(80), None);
}

#[test]
fn without_proc_ps_names_the_terminal_and_a_process_with_none_has_none() {
    let ps = |answer: &str| SystemProcesses {
        proc_root: None,
        ps: words(&[
            "/bin/sh",
            "-c",
            &format!(r#"[ "$1 $2 $3 $4" = "-o tty= -p 10" ] && echo '{answer}'"#),
            "sh",
        ]),
    };
    assert_eq!(ps("ttys004  ").tty(10), Some("ttys004".to_string()));
    assert_eq!(ps("??").tty(10), None);
    assert_eq!(ps("ttys004").tty(11), None);
}
