//! Opening the keeper over a fake tab opener, in a temp directory that is its own repository,
//! so that no rule file outside it is looked at.

use super::*;
use crate::testutil::TempDir;
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const ALLOW: &str = r#"{"permissions":{"allow":["SendMessage","Read"]}}"#;
const NOW: u64 = 1_700_000_000_000;

struct World {
    tmp: TempDir,
    paths: Paths,
    env: BTreeMap<String, String>,
    uid: u32,
    exe: PathBuf,
}

fn text(path: &Path) -> String {
    path.to_str().unwrap().to_string()
}

impl World {
    fn new() -> World {
        let tmp = TempDir::new("keeper-launch");
        fs::create_dir(tmp.path().join(".git")).unwrap();
        tmp.write("bin/claude", "");
        let bin = text(&tmp.path().join("bin"));
        let env = BTreeMap::from([
            ("HOME".to_string(), text(&tmp.path().join("home"))),
            // The relative entry must never be used.
            ("PATH".to_string(), format!("bin:{bin}")),
            // Where a terminal's socket is looked for: nowhere outside the test.
            ("TMPDIR".to_string(), text(tmp.path())),
        ]);
        let paths = Paths::from_env(&env).unwrap();
        let uid = fs::metadata(tmp.path()).unwrap().uid();
        World {
            tmp,
            paths,
            env,
            uid,
            exe: PathBuf::from("/opt/tools/ccworld"),
        }
    }

    /// A profile in a directory of its own that is a repository.
    fn profile(&self) -> Profile {
        let directory = self.tmp.path().join("work");
        fs::create_dir_all(directory.join(".git")).unwrap();
        Profile::new(directory)
    }

    fn keeper<'a>(&'a self, open_tab: OpenTab<'a>) -> Keeper<'a> {
        Keeper {
            paths: &self.paths,
            env: &self.env,
            uid: self.uid,
            proc_exists: false,
            exe: &self.exe,
            open_tab,
        }
    }

    /// Opens the keeper through a fake that always asks for a program, and returns it.
    fn open(&self, profile: &Profile) -> (Result<Outcome, Reason>, Option<TabProgram>) {
        let asked = RefCell::new(None);
        let open_tab =
            |request: &TabRequest, plan: &mut dyn FnMut() -> Result<TabProgram, String>| {
                assert_eq!(request.mark, "ccworld_keeper");
                assert_eq!(request.state_dir, self.paths.state_dir);
                assert_eq!(request.own_uid, self.uid);
                assert_eq!(request.env, &self.env);
                *asked.borrow_mut() = Some(plan().map_err(Reason::Refused)?);
                Ok(Outcome::Opened)
            };
        let result = self.keeper(&open_tab).open_or_focus(profile, NOW);
        (result, asked.into_inner())
    }

    fn settings(&self) -> PathBuf {
        self.paths.state_dir.join("keeper-settings.json")
    }

    fn refusal(&self, profile: &Profile) -> String {
        let (result, program) = self.open(profile);
        assert_eq!(program, None);
        assert!(!self.settings().exists());
        match result {
            Err(Reason::Refused(words)) => words,
            other => panic!("not refused: {other:?}"),
        }
    }
}

#[test]
fn claude_is_started_by_absolute_path_with_the_generated_arguments() {
    let w = World::new();
    let mut profile = w.profile();
    profile.extra_args = vec!["--verbose".to_string()];
    let (result, program) = w.open(&profile);
    assert_eq!(result, Ok(Outcome::Opened));
    let program = program.unwrap();
    assert_eq!(program.program, w.tmp.path().join("bin/claude"));
    assert_eq!(program.directory, profile.directory);
    let hooks = hook::keeper::commands(&w.exe, &profile.directory).unwrap();
    let launch = generate(&profile, &hooks).unwrap();
    let mut want = launch.command_args(&w.settings());
    want.insert(2, "--session-id".into());
    want.insert(3, program.session.as_str().into());
    assert_eq!(program.args, want);
    assert_eq!(program.args.last().unwrap(), "--verbose");
    assert_eq!(fs::read_to_string(w.settings()).unwrap(), launch.settings);
    assert_eq!(fs::metadata(w.settings()).unwrap().mode() & 0o777, 0o600);
}

#[test]
fn a_users_double_dash_does_not_swallow_the_session_id() {
    let w = World::new();
    let mut profile = w.profile();
    profile.safety = false;
    profile.extra_args = vec!["--".to_string(), "hello".to_string()];
    let program = w.open(&profile).1.unwrap();
    let at = |arg: &str| program.args.iter().position(|a| a == arg).unwrap();
    assert!(at("--session-id") < at("--"));
}

#[test]
fn every_launch_is_given_ccworlds_own_hooks_for_its_directory() {
    let w = World::new();
    let mut profile = w.profile();
    for safety in [true, false] {
        profile.safety = safety;
        w.open(&profile).1.unwrap();
        let settings = fs::read_to_string(w.settings()).unwrap();
        let directory = profile.directory.display();
        let approval = format!("'/opt/tools/ccworld' keeper-hook approval '{directory}'");
        assert_eq!(settings.contains(&approval), safety, "{settings}");
        for which in ["status", "sent"] {
            let command = format!("'/opt/tools/ccworld' keeper-hook {which}");
            assert!(settings.contains(&command), "{settings}");
        }
    }
}

#[test]
fn a_ccworld_whose_path_cannot_go_into_a_hook_launches_nothing() {
    let mut w = World::new();
    w.exe = PathBuf::from("/opt/it's/ccworld");
    assert_eq!(
        w.refusal(&w.profile()),
        "the path of ccworld holds a quote or a control character"
    );
}

#[test]
fn the_keepers_hooks_find_the_state_and_honour_an_approval_saved_there() {
    let mut w = World::new();
    let state_home = text(&w.tmp.path().join("xdg"));
    w.env.insert("XDG_STATE_HOME".to_string(), state_home);
    // The real `ps` is wanted: the record of this run is written only if it can be asked.
    let path = format!("{}:/bin:/usr/bin", text(&w.tmp.path().join("bin")));
    w.env.insert("PATH".to_string(), path);
    w.paths = Paths::from_env(&w.env).unwrap();
    let profile = w.profile();
    let program = w.open(&profile).1.unwrap();

    // The tab's environment is the terminal's, which knows nothing of `XDG_STATE_HOME`.
    let mut tab: BTreeMap<String, String> = program.env.into_iter().collect();
    tab.insert("HOME".to_string(), w.env["HOME"].clone());
    let hooks_see = Paths::from_env(&tab).unwrap().state_dir;
    assert_eq!(hooks_see, w.tmp.path().join("xdg/ccworld"));

    // "Don't ask again", chosen after the launch.
    w.tmp.write("work/.claude/settings.local.json", ALLOW);
    let ps = find_program("ps", Some("/bin:/usr/bin"), &|p| p.is_file());
    let probe = |pids: &[u32], now_s| probe_starts(pids, now_s, false, ps.as_deref());
    let mut send: &[u8] = br#"{"tool_name":"SendMessage"}"#;
    let answer = hook::keeper::approval(
        &mut send,
        &hooks_see,
        w.uid,
        &profile.directory,
        NOW,
        &probe,
    );
    assert!(answer.is_some());
}

#[test]
fn the_tab_is_given_the_path_and_the_directories_but_nothing_else() {
    let mut w = World::new();
    w.env
        .insert("CLAUDE_CONFIG_DIR".to_string(), "/srv/claude".to_string());
    w.env.insert("SECRET".to_string(), "x".to_string());
    let program = w.open(&w.profile()).1.unwrap();
    let want = vec![
        ("PATH".to_string(), w.env["PATH"].clone()),
        ("CLAUDE_CONFIG_DIR".to_string(), "/srv/claude".to_string()),
        ("CCWORLD_STATE_DIR".to_string(), text(&w.paths.state_dir)),
    ];
    assert_eq!(program.env, want);
}

#[test]
fn every_launch_has_a_session_id_of_its_own() {
    let w = World::new();
    let profile = w.profile();
    let first = w.open(&profile).1.unwrap().session;
    let second = w.open(&profile).1.unwrap().session;
    assert_ne!(first, second);
    assert_eq!(first.len(), 36);
}

#[test]
fn a_uuid_says_it_is_random() {
    assert_eq!(uuid_v4(0, 0), "00000000-0000-4000-8000-000000000000");
    assert_eq!(
        uuid_v4(u64::MAX, u64::MAX),
        "ffffffff-ffff-4fff-bfff-ffffffffffff"
    );
    assert_eq!(
        uuid_v4(0x0123_4567_89ab_cdef, 0x0123_4567_89ab_cdef),
        "01234567-89ab-4def-8123-456789abcdef"
    );
}

#[test]
fn a_saved_approval_is_cleared_before_the_launch() {
    let w = World::new();
    let profile = w.profile();
    let rules = w.tmp.write("work/.claude/settings.local.json", ALLOW);
    assert_eq!(w.open(&profile).0, Ok(Outcome::Opened));
    let left = fs::read_to_string(rules).unwrap();
    assert!(!left.contains("SendMessage"), "{left}");
    assert!(left.contains("Read"), "{left}");
}

#[test]
fn a_cleanup_that_fails_stops_a_safe_keeper_only() {
    let w = World::new();
    let mut profile = w.profile();
    w.tmp.write("work/.claude/settings.local.json", "not json");
    let words = w.refusal(&profile);
    assert!(
        words.starts_with("cannot clear the saved approval in "),
        "{words}"
    );
    assert!(words.contains("settings.local.json"), "{words}");
    profile.safety = false;
    assert_eq!(w.open(&profile).0, Ok(Outcome::Opened));
}

#[test]
fn what_cannot_be_launched_is_refused_in_words() {
    let w = World::new();
    let mut profile = w.profile();
    profile.extra_args = vec!["--resume".to_string()];
    assert_eq!(
        w.refusal(&profile),
        "--resume is not allowed while the keeper's safety is on"
    );
    let bad = [w.tmp.path().join("gone"), PathBuf::new(), ".".into()];
    for directory in bad {
        let words = w.refusal(&Profile::new(directory));
        assert!(
            words.starts_with("the keeper's directory does not exist"),
            "{words}"
        );
    }
    let mut w = World::new();
    w.env.insert("PATH".to_string(), "bin".to_string());
    assert_eq!(w.refusal(&w.profile()), "claude was not found on PATH");
}

#[test]
fn the_built_in_directory_is_made_on_the_first_launch() {
    let w = World::new();
    let profile = builtin_profile(&w.paths);
    assert_eq!(profile.directory, w.paths.config_dir.join("keeper"));
    assert!(!profile.directory.exists());
    let program = w.open(&profile).1.unwrap();
    assert_eq!(program.directory, profile.directory);
    let mode = fs::metadata(&profile.directory).unwrap().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_built_in_directory_that_cannot_be_made_is_the_reason() {
    let w = World::new();
    w.tmp.write("home/.config/ccworld/keeper", "a file");
    let words = w.refusal(&builtin_profile(&w.paths));
    assert!(
        words.starts_with("cannot make the keeper's directory"),
        "{words}"
    );
}

#[test]
fn a_state_directory_that_cannot_be_used_stops_before_the_terminal() {
    let w = World::new();
    w.tmp.write("home/.local/state/ccworld", "a file");
    let open_tab =
        |_: &TabRequest, _: &mut dyn FnMut() -> Result<TabProgram, String>| Err(Reason::Elsewhere);
    let got = w.keeper(&open_tab).open_or_focus(&w.profile(), 1_000);
    let words = got.unwrap_err().to_string();
    assert!(
        words.starts_with("will not use the state directory"),
        "{words}"
    );
}

#[test]
fn settings_that_cannot_be_written_stop_the_launch() {
    let w = World::new();
    let profile = w.profile();
    ensure_private_dir(&w.paths.state_dir, w.uid).unwrap();
    fs::create_dir(w.settings()).unwrap();
    let (result, program) = w.open(&profile);
    assert_eq!(program, None);
    let words = result.unwrap_err().to_string();
    assert!(
        words.starts_with("cannot write the keeper's settings"),
        "{words}"
    );
}

#[test]
fn another_terminal_gets_its_reason_and_nothing_is_prepared() {
    let w = World::new();
    let profile = w.profile();
    let rules = w.tmp.write("work/.claude/settings.local.json", ALLOW);
    let keeper = w.keeper(&ccworld_term::open_or_focus);
    assert_eq!(
        keeper.open_or_focus(&profile, 1_000),
        Err(Reason::Unsupported)
    );
    assert!(!w.settings().exists());
    assert_eq!(fs::read_to_string(rules).unwrap(), ALLOW);
}
