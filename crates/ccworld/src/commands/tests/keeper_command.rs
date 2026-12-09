//! A run of the fleet whose keeper profile has a `command` (docs/decisions/0061): it starts and
//! quits without opening the directory's rule file, and writes none of the keeper's files, and
//! the keeper key runs the command, once, as the profile gives it.

use super::keeper::{press_o_until, shows};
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

/// Every answer the keeper key can end in.
const ANSWERS: [&str; 3] = ["keeper opened", "keeper focused", "keeper not opened"];

/// A program that records its directory and arguments in the file named by its first argument,
/// and counts its runs beside it.
const RECORDER: &str = "#!/bin/sh\n\
    out=\"$1\"\n\
    { echo \"cwd=$(pwd -P)\"; for a in \"$@\"; do echo \"arg=$a\"; done; } > \"$out.tmp\"\n\
    echo run >> \"$out.count\"\n\
    mv \"$out.tmp\" \"$out\"\n";

/// A world whose settings name the keeper profile `extra` (members after `dir`) in a directory
/// of its own, with the recorder as `bin/start` and the file it writes, `out`.
fn keeper_world(extra: impl Fn(&Path, &Path) -> String) -> (World, PathBuf, PathBuf) {
    let w = World::new();
    let agent = w.dir.path().join("agent");
    fs::create_dir_all(&agent).unwrap();
    let start = w.dir.write("bin/start", RECORDER);
    fs::set_permissions(&start, fs::Permissions::from_mode(0o755)).unwrap();
    let out = w.dir.path().join("out");
    let members = extra(&start, &out);
    let settings = format!(r#"{{"keeper":{{"dir":"{}"{members}}}}}"#, agent.display());
    w.dir.write(".config/ccworld/settings.json", &settings);
    (w, start, out)
}

/// The text of `file` once it exists.
fn appears(file: &Path) -> String {
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while !file.exists() && std::time::Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    fs::read_to_string(file).unwrap()
}

fn last_frame_shows(shared: &Shared, want: &str) -> bool {
    let term = shared.term.borrow();
    term.frames.last().is_some_and(|f| shows(f, want))
}

#[test]
fn the_keeper_key_runs_the_profiles_command_once_and_says_the_keeper_opened() {
    let (w, start, out) = keeper_world(|start, out| {
        let words = [start.display().to_string(), out.display().to_string()];
        format!(
            r#","command":["{}","{}","a b","$HOME"]"#,
            words[0], words[1]
        )
    });
    let shared = press_o_until(&w, &ANSWERS);
    assert!(last_frame_shows(&shared, "keeper opened"));
    let work = fs::canonicalize(w.dir.path().join("agent")).unwrap();
    let want = format!(
        "cwd={}\narg={}\narg=a b\narg=$HOME\n",
        work.display(),
        out.display()
    );
    assert_eq!(appears(&out), want, "{}", start.display());
    let count = fs::read_to_string(format!("{}.count", out.display())).unwrap();
    assert_eq!(count, "run\n", "run once");
}

#[test]
fn the_keeper_key_does_not_run_the_command_while_the_named_keeper_lives() {
    let (w, _start, out) = keeper_world(|start, out| {
        let file = out.with_file_name("keeper-id");
        let words = [start.display().to_string(), out.display().to_string()];
        let file = file.display();
        format!(
            r#","session_file":"{file}","command":["{}","{}"]"#,
            words[0], words[1]
        )
    });
    let pid = std::process::id();
    w.dir.write("keeper-id", "mine-1\n");
    let session = format!(r#"{{"pid":{pid},"sessionId":"mine-1","cwd":"/work/mine"}}"#);
    w.dir
        .write(&format!(".claude/sessions/{pid}.json"), &session);
    let shared = press_o_until(&w, &ANSWERS);
    // No tab can be focused here, so the key says so; it does not start the command.
    assert!(!last_frame_shows(&shared, "keeper opened"));
    assert!(last_frame_shows(&shared, "keeper not opened"));
    std::thread::sleep(Duration::from_millis(500));
    assert!(!out.exists() && !out.with_extension("count").exists());
}

#[test]
fn without_a_command_the_keeper_key_still_asks_for_a_tab() {
    let (w, _start, out) = keeper_world(|_, _| String::new());
    let shared = press_o_until(&w, &ANSWERS);
    let unsupported = format!("keeper not opened: {}", ccworld_term::Reason::Unsupported);
    assert!(last_frame_shows(&shared, &unsupported));
    assert!(!out.exists());
}

#[test]
fn a_command_that_cannot_be_used_is_said_so_and_nothing_is_started() {
    for (command, why) in [
        (r"[]", "the list is empty"),
        (r#"["", "x"]"#, "the program, the first, is empty"),
        (
            r#"["/srv/start", 1]"#,
            "an element is not a string without a NUL",
        ),
        (r#""/srv/start""#, "it is not a list of strings"),
    ] {
        let (w, _start, out) = keeper_world(|_, _| format!(r#","command":{command}"#));
        let shared = press_o_until(&w, &ANSWERS);
        let want = format!("keeper not opened: keeper command in settings is invalid: {why}");
        assert!(last_frame_shows(&shared, &want), "{command}");
        assert!(!w.dir.path().join(".config/ccworld/keeper").exists());
        assert!(!w.state().join("keeper-settings.json").exists());
        assert!(!out.exists());
    }
}

#[test]
fn a_command_without_a_dir_is_refused_even_when_the_built_in_directory_exists() {
    let w = World::new();
    let start = w.dir.write("bin/start", RECORDER);
    fs::set_permissions(&start, fs::Permissions::from_mode(0o755)).unwrap();
    let out = w.dir.path().join("out");
    let settings = format!(
        r#"{{"keeper":{{"command":["{}","{}"]}}}}"#,
        start.display(),
        out.display()
    );
    w.dir.write(".config/ccworld/settings.json", &settings);
    // As left by an earlier run of the built-in keeper.
    w.dir
        .write(".config/ccworld/keeper/CLAUDE.md", "built-in notes");
    let shared = press_o_until(&w, &ANSWERS);
    assert!(last_frame_shows(&shared, "directory is ccworld's own"));
    std::thread::sleep(Duration::from_millis(300));
    assert!(!out.exists(), "the command was not run");
}
