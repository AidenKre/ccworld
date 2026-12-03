//! Tests for `locate`. A fake process table and hand-built `ls` answers stand in for the
//! machine; only the `SystemProcesses` tests look at a real process, and that is this one.

use super::{
    KittyEnv, MAX_PARENT_STEPS, ProcessInfo, SystemProcesses, WindowRef, instance_socket,
    kitty_env, parse_environ, parse_ppid, parse_proc_stat_ppid, parse_ps_env, window_for,
};
use crate::ls::{OsWindow, Tab, Window};
use crate::testutil::TempDir;
use std::cell::Cell;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};

/// A process table from maps, counting how often each question is asked.
#[derive(Default)]
struct Fake {
    env: HashMap<u32, String>,
    parents: HashMap<u32, u32>,
    environ_calls: Cell<u32>,
    parent_calls: Cell<u32>,
}

impl ProcessInfo for Fake {
    fn environ(&self, pid: u32) -> Option<String> {
        self.environ_calls.set(self.environ_calls.get() + 1);
        self.env.get(&pid).cloned()
    }
    fn parent(&self, pid: u32) -> Option<u32> {
        self.parent_calls.set(self.parent_calls.get() + 1);
        self.parents.get(&pid).copied()
    }
}

fn window(id: u64, is_focused: bool, pid: u32, fg: &[u32]) -> Window {
    Window {
        id,
        is_focused,
        pid: Some(pid),
        foreground_pids: fg.to_vec(),
    }
}

/// OS window 1 has focus: its active tab 10 holds window 100 (active) and 101; its other tab
/// 11 holds window 110 (active in that tab). OS window 2 has no focus; its active tab 20
/// holds window 200 (active).
fn two_os_windows() -> Vec<OsWindow> {
    let tab10 = Tab {
        id: 10,
        is_focused: true,
        windows: vec![
            window(100, true, 500, &[501]),
            window(101, false, 600, &[601]),
        ],
    };
    let tab11 = Tab {
        id: 11,
        is_focused: false,
        windows: vec![window(110, true, 700, &[701])],
    };
    let tab20 = Tab {
        id: 20,
        is_focused: true,
        windows: vec![window(200, true, 800, &[801])],
    };
    vec![
        OsWindow {
            id: 1,
            is_focused: true,
            tabs: vec![tab10, tab11],
        },
        OsWindow {
            id: 2,
            is_focused: false,
            tabs: vec![tab20],
        },
    ]
}

fn env_with_id(id: u64) -> KittyEnv {
    KittyEnv {
        window_id: Some(id),
        listen_on: Some("unix:/k".to_string()),
        kitty_pid: None,
    }
}

fn no_env() -> KittyEnv {
    KittyEnv {
        window_id: None,
        listen_on: None,
        kitty_pid: None,
    }
}

fn hit(window_id: u64, focused: bool, listen_on: Option<&str>) -> WindowRef {
    let listen_on = listen_on.map(str::to_string);
    WindowRef {
        window_id,
        focused,
        listen_on,
    }
}

#[test]
fn ps_env_finds_a_variable_after_the_arguments() {
    let out = "claude --x KITTY_WINDOW_ID=7 TERM=xterm-kitty\n";
    assert_eq!(parse_ps_env(out, "KITTY_WINDOW_ID"), Some("7".into()));
    assert_eq!(parse_ps_env(out, "TERM"), Some("xterm-kitty".into()));
}

#[test]
fn ps_env_takes_the_last_match_so_an_argument_cannot_pose_as_the_variable() {
    let out = "claude --say KITTY_WINDOW_ID=5 HOME=/h KITTY_WINDOW_ID=7 TERM=x";
    assert_eq!(parse_ps_env(out, "KITTY_WINDOW_ID"), Some("7".into()));
}

#[test]
fn ps_env_needs_the_whole_name() {
    let out = "claude XKITTY_WINDOW_ID=5 KITTY_WINDOW_ID_X=6";
    assert_eq!(parse_ps_env(out, "KITTY_WINDOW_ID"), None);
    assert_eq!(parse_ps_env("claude", "KITTY_WINDOW_ID"), None);
    assert_eq!(parse_ps_env("", "KITTY_WINDOW_ID"), None);
}

#[test]
fn ps_env_value_ends_at_whitespace_and_may_be_empty() {
    assert_eq!(parse_ps_env("c A=1\tB=2", "A"), Some("1".into()));
    assert_eq!(parse_ps_env("c A= B=2", "A"), Some(String::new()));
    assert_eq!(parse_ps_env("c B=2 A=", "A"), Some(String::new()));
}

#[test]
fn environ_finds_a_nul_separated_entry() {
    let bytes = b"A=1\0KITTY_WINDOW_ID=12\0";
    assert_eq!(parse_environ(bytes, "KITTY_WINDOW_ID"), Some("12".into()));
    assert_eq!(parse_environ(bytes, "A"), Some("1".into()));
}

#[test]
fn environ_needs_the_whole_name_at_the_start_of_an_entry() {
    let bytes = b"XA=1\0AB=2\0A\0B=A=3\0";
    assert_eq!(parse_environ(bytes, "A"), None);
    assert_eq!(parse_environ(b"", "A"), None);
    assert_eq!(parse_environ(b"A=x=y\0", "A"), Some("x=y".into()));
}

#[test]
fn ppid_from_ps_is_trimmed() {
    assert_eq!(parse_ppid("  4321\n"), Some(4321));
    assert_eq!(parse_ppid(""), None);
    assert_eq!(parse_ppid("x"), None);
}

#[test]
fn ppid_from_proc_stat_skips_a_name_holding_parentheses() {
    assert_eq!(parse_proc_stat_ppid("12 (a) b) S 7 12 12 0"), Some(7));
    assert_eq!(parse_proc_stat_ppid("12 (sh) R 1 12"), Some(1));
    assert_eq!(parse_proc_stat_ppid("12 (sh) R"), None);
    assert_eq!(parse_proc_stat_ppid("12 sh R 1"), None);
    assert_eq!(parse_proc_stat_ppid("12 (sh) R x"), None);
}

#[test]
fn kitty_env_reads_ps_output_with_one_call() {
    let mut fake = Fake::default();
    let text = "claude KITTY_WINDOW_ID=5 KITTY_WINDOW_ID=7 KITTY_LISTEN_ON=unix:/t/k KITTY_PID=42";
    fake.env.insert(9, text.to_string());
    let want = KittyEnv {
        window_id: Some(7),
        listen_on: Some("unix:/t/k".into()),
        kitty_pid: Some(42),
    };
    assert_eq!(kitty_env(9, &fake), want);
    assert_eq!(fake.environ_calls.get(), 1);
    assert_eq!(fake.parent_calls.get(), 0);
}

#[test]
fn kitty_env_reads_proc_environ_text() {
    let mut fake = Fake::default();
    let text = "X=claude KITTY_WINDOW_ID=5\0KITTY_WINDOW_ID=12\0KITTY_PID=3\0";
    fake.env.insert(9, text.to_string());
    let want = KittyEnv {
        window_id: Some(12),
        listen_on: None,
        kitty_pid: Some(3),
    };
    assert_eq!(kitty_env(9, &fake), want);
    assert_eq!(fake.environ_calls.get(), 1);
}

#[test]
fn kitty_env_is_empty_when_unreadable_or_not_numbers() {
    let mut fake = Fake::default();
    fake.env
        .insert(9, "c KITTY_WINDOW_ID=x KITTY_PID=-1".to_string());
    assert_eq!(kitty_env(9, &fake), no_env());
    assert_eq!(kitty_env(8, &fake), no_env());
    assert_eq!(fake.environ_calls.get(), 2);
}

#[test]
fn env_id_in_the_list_takes_focus_from_window_tab_and_os_window() {
    let windows = two_os_windows();
    let listen = Some("unix:/k");
    assert_eq!(
        window_for(1, &env_with_id(100), &windows, None),
        Some(hit(100, true, listen))
    );
    assert_eq!(
        window_for(1, &env_with_id(101), &windows, None),
        Some(hit(101, false, listen))
    );
    assert_eq!(
        window_for(1, &env_with_id(110), &windows, None),
        Some(hit(110, false, listen))
    );
    assert_eq!(
        window_for(1, &env_with_id(200), &windows, None),
        Some(hit(200, false, listen))
    );
}

#[test]
fn env_id_wins_over_a_foreground_match() {
    let windows = two_os_windows();
    assert_eq!(
        window_for(501, &env_with_id(200), &windows, None),
        Some(hit(200, false, Some("unix:/k")))
    );
}

#[test]
fn env_id_missing_from_the_list_is_kept_unfocused_for_its_own_instance() {
    let fake = Fake::default();
    let got = window_for(1, &env_with_id(999), &two_os_windows(), Some(&fake));
    assert_eq!(got, Some(hit(999, false, Some("unix:/k"))));
    assert_eq!(fake.parent_calls.get(), 0);
}

#[test]
fn without_env_a_foreground_pid_finds_its_window() {
    let windows = two_os_windows();
    assert_eq!(
        window_for(501, &no_env(), &windows, None),
        Some(hit(100, true, None))
    );
    assert_eq!(
        window_for(801, &no_env(), &windows, None),
        Some(hit(200, false, None))
    );
}

#[test]
fn without_env_a_window_root_pid_finds_its_window() {
    let windows = two_os_windows();
    assert_eq!(
        window_for(600, &no_env(), &windows, None),
        Some(hit(101, false, None))
    );
}

#[test]
fn the_parent_walk_runs_only_when_procs_is_given() {
    let mut fake = Fake::default();
    fake.parents.insert(900, 901);
    fake.parents.insert(901, 700);
    let windows = two_os_windows();
    assert_eq!(window_for(900, &no_env(), &windows, None), None);
    assert_eq!(fake.parent_calls.get(), 0);
    let got = window_for(900, &no_env(), &windows, Some(&fake));
    assert_eq!(got, Some(hit(110, false, None)));
    assert_eq!(fake.parent_calls.get(), 2);
}

#[test]
fn the_parent_walk_does_not_match_foreground_pids() {
    let mut fake = Fake::default();
    fake.parents.insert(900, 501);
    fake.parents.insert(501, 500);
    let got = window_for(900, &no_env(), &two_os_windows(), Some(&fake));
    assert_eq!(got, Some(hit(100, true, None)));
    assert_eq!(fake.parent_calls.get(), 2);
}

#[test]
fn a_parent_cycle_stops_the_walk() {
    let mut fake = Fake::default();
    fake.parents.insert(900, 901);
    fake.parents.insert(901, 902);
    fake.parents.insert(902, 901);
    assert_eq!(
        window_for(900, &no_env(), &two_os_windows(), Some(&fake)),
        None
    );
    assert_eq!(fake.parent_calls.get(), 3);
}

#[test]
fn a_walk_back_to_the_start_stops() {
    let mut fake = Fake::default();
    fake.parents.insert(900, 900);
    assert_eq!(
        window_for(900, &no_env(), &two_os_windows(), Some(&fake)),
        None
    );
    assert_eq!(fake.parent_calls.get(), 1);
}

/// A chain 1000 → 1001 → … and one window whose shell is `1000 + depth`.
fn chain(depth: u32) -> (Fake, Vec<OsWindow>) {
    let mut fake = Fake::default();
    for n in 1000..1100 {
        fake.parents.insert(n, n + 1);
    }
    let tab = Tab {
        id: 1,
        is_focused: true,
        windows: vec![window(7, true, 1000 + depth, &[])],
    };
    let os = OsWindow {
        id: 1,
        is_focused: true,
        tabs: vec![tab],
    };
    (fake, vec![os])
}

#[test]
fn the_walk_reaches_a_shell_32_steps_up() {
    assert_eq!(MAX_PARENT_STEPS, 32);
    let (fake, windows) = chain(32);
    assert_eq!(
        window_for(1000, &no_env(), &windows, Some(&fake)),
        Some(hit(7, true, None))
    );
    assert_eq!(fake.parent_calls.get(), 32);
}

#[test]
fn the_walk_gives_up_on_a_shell_33_steps_up() {
    let (fake, windows) = chain(33);
    assert_eq!(window_for(1000, &no_env(), &windows, Some(&fake)), None);
    assert_eq!(fake.parent_calls.get(), 32);
}

#[test]
fn nothing_found_gives_none() {
    let fake = Fake::default();
    assert_eq!(
        window_for(5, &no_env(), &two_os_windows(), Some(&fake)),
        None
    );
    assert_eq!(window_for(5, &no_env(), &[], None), None);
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
fn system_processes_pick_proc_only_when_it_exists() {
    let with = SystemProcesses::new(true);
    assert_eq!(with.proc_root, Some(PathBuf::from("/proc")));
    assert_eq!(SystemProcesses::new(false).proc_root, None);
}

#[test]
fn system_processes_read_a_proc_tree() {
    let dir = TempDir::new("loc-proc");
    dir.write("77/environ", "A=1\0KITTY_WINDOW_ID=4\0");
    dir.write("77/stat", "77 (claude) S 76 77 77 0");
    let procs = SystemProcesses {
        proc_root: Some(dir.path().to_path_buf()),
    };
    let env = kitty_env(77, &procs);
    assert_eq!(env.window_id, Some(4));
    assert_eq!(procs.parent(77), Some(76));
    assert_eq!(procs.environ(78), None);
    assert_eq!(procs.parent(78), None);
}

#[test]
fn system_processes_read_this_process() {
    let own = std::process::id();
    let procs = SystemProcesses::new(Path::new("/proc/self").exists());
    let env = procs.environ(own).unwrap();
    assert!(env.contains("HOME="), "{env}");
    assert_eq!(procs.parent(own), Some(std::os::unix::process::parent_id()));
}

#[test]
fn ps_reads_this_process() {
    let own = std::process::id();
    let procs = SystemProcesses::new(false);
    assert_eq!(procs.parent(own), Some(std::os::unix::process::parent_id()));
    // Only macOS's ps prints the environment with -E.
    if cfg!(target_os = "macos") {
        let env = procs.environ(own).unwrap();
        assert!(env.contains(" HOME="), "{env}");
    }
}

#[test]
fn ps_of_a_missing_pid_gives_none() {
    let procs = SystemProcesses::new(false);
    assert_eq!(procs.parent(u32::MAX - 1), None);
}
