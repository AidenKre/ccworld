//! Tests for `locate` on its pure parts: a fake process table and hand-built `ls` answers
//! stand in for the machine. `system_tests` holds the ones that touch it.

use super::{
    KittyEnv, MAX_PARENT_STEPS, ProcessInfo, WindowRef, kitty_env, parse_environ, parse_ppid,
    parse_proc_stat_ppid, parse_proc_stat_start, parse_ps_env, parse_ps_started, tab_hidden,
    window_for,
};
use crate::ls::{OsWindow, Tab, Window};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A process table from maps, counting how often each question is asked and keeping the
/// deadline each `parent` call was given.
#[derive(Default)]
struct Fake {
    env: HashMap<u32, String>,
    parents: HashMap<u32, u32>,
    environ_calls: Cell<u32>,
    parent_calls: Cell<u32>,
    ends: RefCell<Vec<Instant>>,
}

impl ProcessInfo for Fake {
    fn environ(&self, pid: u32) -> Option<String> {
        self.environ_calls.set(self.environ_calls.get() + 1);
        self.env.get(&pid).cloned()
    }
    fn parent(&self, pid: u32, end: Instant) -> Option<u32> {
        self.parent_calls.set(self.parent_calls.get() + 1);
        self.ends.borrow_mut().push(end);
        self.parents.get(&pid).copied()
    }
}

/// Far enough ahead that no test reaches it.
pub(super) fn later() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

fn window(id: u64, is_focused: bool, pid: u32, fg: &[u32]) -> Window {
    Window {
        id,
        is_focused,
        pid: Some(pid),
        foreground_pids: fg.to_vec(),
        in_alternate_screen: None,
        cells: None,
        user_vars: std::collections::BTreeMap::new(),
    }
}

/// OS window 1 has focus: its active tab 10 holds window 100 (active) and 101; its other tab
/// 11 holds window 110 (active in that tab). OS window 2 has no focus; its active tab 20
/// holds window 200 (active).
fn two_os_windows() -> Vec<OsWindow> {
    let tab10 = Tab {
        id: 10,
        is_focused: true,
        is_active: true,
        windows: vec![
            window(100, true, 500, &[501]),
            window(101, false, 600, &[601]),
        ],
    };
    let tab11 = Tab {
        id: 11,
        is_focused: false,
        is_active: false,
        windows: vec![window(110, true, 700, &[701])],
    };
    let tab20 = Tab {
        id: 20,
        is_focused: true,
        is_active: true,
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

pub(super) fn no_env() -> KittyEnv {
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
fn start_from_proc_stat_is_field_22_after_a_name_holding_parentheses() {
    let fields: Vec<String> = (3..=21).map(|n| n.to_string()).collect();
    let stat = format!("12 (a) b) {} 4242 99", fields.join(" "));
    assert_eq!(parse_proc_stat_start(&stat).as_deref(), Some("4242"));
    assert_eq!(
        parse_proc_stat_start(&format!("12 (sh) {}", fields.join(" "))),
        None
    );
    assert_eq!(parse_proc_stat_start(&stat.replace(')', " ")), None);
}

#[test]
fn start_times_from_ps_keep_each_date_as_text() {
    let out = "   10 Sat Dec  6 10:00:00 2026  \n 11 Mon Dec  7 01:00:00 2026\nx y\n12\n\n";
    let want = HashMap::from([
        (10, "Sat Dec  6 10:00:00 2026".to_string()),
        (11, "Mon Dec  7 01:00:00 2026".to_string()),
    ]);
    assert_eq!(parse_ps_started(out), want);
}

#[test]
fn a_process_table_knows_no_start_times_by_default() {
    assert_eq!(Fake::default().started(&[1], later()), HashMap::new());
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
        is_active: true,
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

#[test]
fn the_whole_walk_shares_one_deadline_of_one_second() {
    let (fake, windows) = chain(3);
    let before = Instant::now();
    let got = window_for(1000, &no_env(), &windows, Some(&fake));
    let after = Instant::now();
    assert_eq!(got, Some(hit(7, true, None)));
    let ends = fake.ends.borrow();
    assert_eq!(ends.len(), 3);
    assert!(ends.iter().all(|e| *e == ends[0]));
    let second = Duration::from_secs(1);
    assert!(ends[0] >= before + second && ends[0] <= after + second);
}

#[test]
fn a_tab_is_hidden_only_behind_another_that_is_showing_in_its_os_window() {
    let mut windows = two_os_windows();
    // Pid 700 is in the tab behind; 701 is in its foreground group.
    assert!(tab_hidden(700, &windows));
    assert!(tab_hidden(701, &windows));
    // 600 shares the showing tab as a split without focus; 800 shows in an unfocused window.
    assert!(!tab_hidden(600, &windows));
    assert!(!tab_hidden(800, &windows));
    // No window holds it: not kitty's, or under tmux.
    assert!(!tab_hidden(5, &windows));
    // Nothing is said to be showing, as from a kitty whose `ls` lacks `is_active`.
    windows[0].tabs[0].is_active = false;
    assert!(!tab_hidden(700, &windows));
}
