//! A run of the fleet whose keeper profile has a `command` (docs/decisions/0061): it starts and
//! quits without opening the directory's rule file, and writes none of the keeper's files.

use super::*;

const ALLOW: &str = r#"{"permissions":{"allow":["SendMessage","Read"]}}"#;

/// A run that starts and quits, with the keeper profile `extra` (members after `dir`) in a
/// directory of its own that holds a saved approval; returns the world and that rule file.
fn run_with_profile(extra: &str) -> (World, PathBuf) {
    let w = World::new();
    let agent = w.dir.path().join("agent");
    let rules = w.dir.write("agent/.claude/settings.local.json", ALLOW);
    fs::create_dir_all(agent.join(".git")).unwrap();
    let settings = format!(r#"{{"keeper":{{"dir":"{}"{extra}}}}}"#, agent.display());
    w.dir.write(".config/ccworld/settings.json", &settings);
    let done = run_on_terminal(&w, &script(quit_after_one_tick()));
    assert_eq!(done.code, 0, "{}", done.err);
    (w, rules)
}

#[test]
fn a_start_and_a_quit_leave_the_directorys_settings_as_they_were() {
    let (w, rules) = run_with_profile(r#","command":["/opt/owner/start","--resume"]"#);
    assert_eq!(fs::read_to_string(&rules).unwrap(), ALLOW);
    assert!(!w.dir.path().join(".config/ccworld/keeper").exists());
    assert!(!w.state().join("keeper-settings.json").exists());
}

#[test]
fn without_a_command_the_same_run_removes_the_saved_approval() {
    let (_w, rules) = run_with_profile("");
    let left = fs::read_to_string(&rules).unwrap();
    assert!(!left.contains("SendMessage"), "{left}");
}
