//! A keeper the user started themselves, named by the profile's `session_file`
//! (docs/decisions/0060): the key focuses its tab and never starts a second keeper.

use super::*;
use std::cell::Cell;

mod command;

/// What one press did: its answer, and how often each way of reaching a tab was called.
struct Press {
    answer: Result<Outcome, Reason>,
    opened: u32,
    focused: u32,
}

impl World {
    /// A session file of Claude Code's for process `pid`, written by hand.
    fn session(&self, pid: u32, id: &str) {
        let name = format!("home/.claude/sessions/{pid}.json");
        let body = format!(r#"{{"pid":{pid},"sessionId":"{id}","cwd":"/work/mine"}}"#);
        self.tmp.write(&name, &body);
    }

    /// A profile that names `file` for its keeper, a file of this world.
    fn adopting(&self, file: &str) -> Profile {
        Profile {
            session_file: Some(self.tmp.path().join(file)),
            ..self.profile()
        }
    }

    /// Presses the keeper key for `profile`, with a terminal that gives `focus` for a focus.
    fn press(&self, profile: &Profile, focus: &Result<Outcome, Reason>) -> Press {
        self.press_at(profile, focus, NOW, "/bin:/usr/bin")
    }

    /// [`press`](Self::press) at time `now` with `path` as the PATH of the environment.
    fn press_at(
        &self,
        profile: &Profile,
        focus: &Result<Outcome, Reason>,
        now: u64,
        path: &str,
    ) -> Press {
        let (opened, focused) = (Cell::new(0), Cell::new(0));
        let open_tab = |_: &TabRequest, _: &mut dyn FnMut() -> Result<TabProgram, String>| {
            opened.set(opened.get() + 1);
            Ok(Outcome::Opened)
        };
        let focus_tab = |request: &TabRequest| {
            assert_eq!(request.mark, "ccworld_keeper");
            focused.set(focused.get() + 1);
            focus.clone()
        };
        // `ps` has to be found: the liveness of the named session is asked of it.
        let mut env = self.env.clone();
        env.insert("PATH".to_string(), path.to_string());
        let keeper = Keeper {
            env: &env,
            focus_tab: &focus_tab,
            ..self.keeper(&open_tab)
        };
        let answer = keeper.open_or_focus(profile, now);
        Press {
            answer,
            opened: opened.get(),
            focused: focused.get(),
        }
    }
}

/// A process id that existed and was reaped.
fn gone_pid() -> u32 {
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let pid = child.id();
    child.wait().unwrap();
    pid
}

#[test]
fn a_live_named_session_is_focused_and_nothing_is_started() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    w.tmp.write("ids/keeper", "mine-1\n");
    let press = w.press(&w.adopting("ids/keeper"), &Ok(Outcome::Focused));
    assert_eq!(press.answer, Ok(Outcome::Focused));
    assert_eq!((press.opened, press.focused), (0, 1));
    assert!(!w.settings().exists(), "no launch file");
    assert!(!w.paths.state_dir.exists(), "no state directory made");
}

#[test]
fn with_no_tab_marked_the_press_says_so_and_starts_nothing() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    w.tmp.write("ids/keeper", "mine-1\n");
    let none = Err(Reason::Unmarked("ccworld_keeper".to_string()));
    let press = w.press(&w.adopting("ids/keeper"), &none);
    assert_eq!((press.opened, press.focused), (0, 1));
    let words = press.answer.unwrap_err().to_string();
    assert_eq!(
        words,
        "the keeper runs outside ccworld, and no tab carries the ccworld_keeper mark"
    );
    assert!(!w.settings().exists());
}

#[test]
fn another_failure_to_focus_is_reported_as_it_is() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    w.tmp.write("ids/keeper", "mine-1\n");
    let press = w.press(&w.adopting("ids/keeper"), &Err(Reason::Unsupported));
    assert_eq!(press.answer, Err(Reason::Unsupported));
    assert_eq!((press.opened, press.focused), (0, 1));
}

#[test]
fn a_dead_named_session_is_no_keeper_so_one_is_opened_as_today() {
    let w = World::new();
    w.session(gone_pid(), "mine-1");
    w.tmp.write("ids/keeper", "mine-1\n");
    let press = w.press(&w.adopting("ids/keeper"), &Ok(Outcome::Focused));
    assert_eq!(press.answer, Ok(Outcome::Opened));
    assert_eq!((press.opened, press.focused), (1, 0));
}

#[test]
fn a_session_that_runs_under_another_id_is_not_the_one_named() {
    let w = World::new();
    w.session(std::process::id(), "someone-else");
    w.tmp.write("ids/keeper", "mine-1\n");
    let press = w.press(&w.adopting("ids/keeper"), &Ok(Outcome::Focused));
    assert_eq!((press.opened, press.focused), (1, 0));
}

#[test]
fn a_blank_missing_or_unreadable_file_changes_nothing() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    w.tmp.write("ids/blank", "  \n");
    fs::create_dir_all(w.tmp.path().join("ids/folder")).unwrap();
    for file in ["ids/blank", "ids/missing", "ids/folder"] {
        let press = w.press(&w.adopting(file), &Ok(Outcome::Focused));
        assert_eq!(press.answer, Ok(Outcome::Opened), "{file}");
        assert_eq!((press.opened, press.focused), (1, 0), "{file}");
    }
}

#[test]
fn a_profile_without_a_session_file_opens_as_today() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    let press = w.press(&w.profile(), &Ok(Outcome::Focused));
    assert_eq!((press.opened, press.focused), (1, 0));
}

#[test]
fn the_file_is_read_again_at_each_press() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    let profile = w.adopting("ids/keeper");
    w.tmp.write("ids/keeper", "mine-1\n");
    let first = w.press(&profile, &Ok(Outcome::Focused));
    assert_eq!((first.opened, first.focused), (0, 1));
    w.tmp.write("ids/keeper", "mine-2\n");
    let second = w.press(&profile, &Ok(Outcome::Focused));
    assert_eq!((second.opened, second.focused), (1, 0));
    w.session(std::process::id(), "mine-2");
    let third = w.press(&profile, &Ok(Outcome::Focused));
    assert_eq!((third.opened, third.focused), (0, 1));
}

#[test]
fn when_it_cannot_be_told_whether_the_keeper_runs_the_press_starts_nothing() {
    let w = World::new();
    w.session(std::process::id(), "mine-1");
    w.tmp.write("ids/keeper", "mine-1\n");
    let program = w.script("owner/start", "#!/bin/sh\ntouch \"$1\"\n");
    let ran = w.tmp.path().join("ran");
    let own = w.adopting("ids/keeper");
    let with_command = Profile {
        command: Some(Ok(vec![text(&program), text(&ran)])),
        ..w.adopting("ids/keeper")
    };
    // No `ps` on this PATH, so the named session's process cannot be looked up.
    for profile in [&own, &with_command] {
        let press = w.press_at(profile, &Ok(Outcome::Focused), NOW, "");
        let words = press.answer.unwrap_err().to_string();
        assert!(words.contains("cannot tell whether the keeper"), "{words}");
        assert!(words.contains("ps failed"), "{words}");
        assert_eq!((press.opened, press.focused), (0, 0));
    }
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!ran.exists(), "the command was not run");
    assert!(!w.paths.state_dir.exists(), "nothing was prepared");
}

#[test]
fn a_file_that_names_nothing_needs_no_ps() {
    let w = World::new();
    w.tmp.write("ids/blank", "\n");
    let press = w.press_at(&w.adopting("ids/blank"), &Ok(Outcome::Focused), NOW, "");
    assert_eq!(press.answer, Ok(Outcome::Opened));
}
